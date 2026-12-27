use super::*;
extern crate alloc;
use alloc::{sync::Arc, task::Wake};
use core::{
    cell::Cell,
    future::poll_fn,
    pin::pin,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
    task::{Context, Poll, Waker},
};
use display::{Error, on_spi1_interrupt};

#[derive(Default)]
struct Wakes(AtomicU32);
impl Wake for Wakes {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Relaxed);
    }
}

#[derive(Default)]
struct Alarm {
    fired: Cell<bool>,
    waker: Cell<Option<Waker>>,
}
impl embedded_hal_async::delay::DelayNs for &Alarm {
    async fn delay_ns(&mut self, _: u32) {
        poll_fn(|cx| {
            if self.fired.get() {
                Poll::Ready(())
            } else {
                self.waker.set(Some(cx.waker().clone()));
                Poll::Pending
            }
        })
        .await;
    }
}

fn complete_dma() {
    CHIP.with_borrow_mut(|chip| chip.dma_stuck = false);
    on_spi1_interrupt();
}

#[test]
fn cancelled_fill_keeps_its_strip_until_dma_finishes() {
    let _display = DISPLAY.lock().expect("exclusive display");
    let mut lcd = display_port().init().expect("working SPI");
    let alarm = Alarm::default();
    let mut delay = &alarm;
    let mut writer = lcd.as_async(&mut delay).expect("idle LCD");
    let wakes = Arc::new(Wakes::default());
    let waker = Waker::from(wakes.clone());
    let mut cx = Context::from_waker(&waker);
    CHIP.with_borrow_mut(|chip| {
        chip.hold_irq_dma = true;
        chip.transfers.clear();
    });
    assert_eq!(
        pin!(writer.fill_rect(240, 240, 0, 0, 0)).poll(&mut cx),
        Poll::Ready(Ok(()))
    );
    assert_eq!(
        pin!(writer.fill_rect(239, 0, 2, 1, 0)).poll(&mut cx),
        Poll::Ready(Err(Error::InvalidRegion))
    );
    CHIP.with_borrow(|chip| assert!(chip.transfers.is_empty()));
    {
        let mut fill = pin!(writer.fill_rect(0, 0, 240, 16, 0xabcd));
        assert!(fill.as_mut().poll(&mut cx).is_pending());
    }
    let mut next = pin!(writer.fill_rect(0, 0, 239, 9, 0x1234));
    assert!(next.as_mut().poll(&mut cx).is_pending());
    for _ in 0..2 {
        complete_dma();
        assert!(next.as_mut().poll(&mut cx).is_pending());
    }
    complete_dma();
    assert_eq!(next.as_mut().poll(&mut cx), Poll::Ready(Ok(())));
    assert_eq!(wakes.0.load(Relaxed), 3);
    CHIP.with_borrow(|chip| {
        let windows = chip
            .transfers
            .iter()
            .filter(|(data, v)| !data && v.as_slice() == [0x2c])
            .count();
        assert_eq!(windows, 2); // One RAMWR for each fill, including the cancelled one.
        let strips: Vec<_> = chip
            .transfers
            .iter()
            .filter(|(data, v)| *data && v.len() > 4)
            .collect();
        assert_eq!(strips.len(), 3);
        for ((_, bytes), (len, color)) in strips.into_iter().zip([
            (3840, [0xab, 0xcd]),
            (3840, [0x12, 0x34]),
            (239 * 9 * 2 - 3840, [0x12, 0x34]),
        ]) {
            assert_eq!(bytes.len(), len);
            assert!(bytes.as_chunks::<2>().0.iter().all(|pixel| *pixel == color));
        }
        assert!(chip.dma.is_none());
    });
}

#[test]
fn interrupt_wakes_the_waiter_and_early_completion_stays_latched() {
    const IRQ: u32 = 1 << 13;
    const DONE: u32 = 1 << 15;
    let _display = DISPLAY.lock().expect("exclusive display");
    let mut lcd = display_port().init().expect("working SPI");
    let alarm = Alarm::default();
    let mut delay = &alarm;
    let mut writer = lcd.as_async(&mut delay).expect("idle LCD");
    let wakes = Arc::new(Wakes::default());
    let waker = Waker::from(wakes.clone());
    let mut cx = Context::from_waker(&waker);
    CHIP.with_borrow_mut(|chip| chip.hold_irq_dma = true);
    let pixels = [0x34; 240 * 9 * 2];
    {
        let mut write = pin!(writer.write_rect_buffered(0, 0, 240, 9, &pixels));
        assert!(write.as_mut().poll(&mut cx).is_pending());
        on_spi1_interrupt(); // spurious IRQ while the first strip is busy
        assert_eq!(wakes.0.load(Relaxed), 0);
        assert_eq!(read(0x11d00) & (IRQ | DONE), IRQ);
        complete_dma();
        on_spi1_interrupt();
        assert_eq!(wakes.0.load(Relaxed), 1);
        assert_eq!(read(0x11d00) & (IRQ | DONE), DONE);
        assert_eq!(write.as_mut().poll(&mut cx), Poll::Ready(Ok(())));
    }
    assert_eq!(read(0x11d00) & (IRQ | DONE), IRQ);
    complete_dma(); // last strip is ready before flush registers a waker
    assert_eq!(read(0x11d00) & (IRQ | DONE), DONE);
    assert_eq!(pin!(writer.flush()).poll(&mut cx), Poll::Ready(Ok(())));
    assert_eq!(read(0x11d00) & (IRQ | DONE), 0);
    CHIP.with_borrow(|chip| {
        let data: Vec<_> = chip
            .transfers
            .iter()
            .filter(|(data, v)| *data && v.len() > 4)
            .collect();
        assert_eq!(data[0].1, pixels[..3840]);
        assert_eq!(data[1].1, pixels[3840..]);
    });

    // Skip the writer's interrupt cleanup altogether. A blocking draw must
    // still finish the pending transfer before reusing the staging strip.
    assert_eq!(
        pin!(writer.write_rect_buffered(0, 0, 1, 1, &[0xab, 0xcd])).poll(&mut cx),
        Poll::Ready(Ok(()))
    );
    core::mem::forget(writer);
    assert_eq!(read(0x11d00) & (IRQ | DONE), IRQ);
    let before = CHIP.with_borrow_mut(|chip| {
        chip.dma_stuck = false;
        chip.transfers.len()
    });
    lcd.write_rect(0, 0, 1, 1, &[0x12, 0x34])
        .expect("blocking draw");
    CHIP.with_borrow(|chip| {
        assert_eq!(chip.transfers[before], (true, std::vec![0xab, 0xcd]));
    });
    assert_eq!(read(0x11d00) & (IRQ | DONE), 0);
}

#[test]
fn cancelled_wait_can_be_finished_synchronously_and_a_stall_times_out() {
    let _display = DISPLAY.lock().expect("exclusive display");
    let mut lcd = display_port().init().expect("working SPI");
    let alarm = Alarm::default();
    let mut delay = &alarm;
    let wakes = Arc::new(Wakes::default());
    let waker = Waker::from(wakes.clone());
    let mut cx = Context::from_waker(&waker);
    CHIP.with_borrow_mut(|chip| chip.hold_irq_dma = true);
    for cancel in [true, false] {
        let mut writer = lcd.as_async(&mut delay).expect("idle LCD");
        assert_eq!(
            pin!(writer.write_rect_buffered(1, 2, 1, 1, &[1, 2])).poll(&mut cx),
            Poll::Ready(Ok(()))
        );
        {
            let mut wait = pin!(writer.flush());
            assert!(wait.as_mut().poll(&mut cx).is_pending());
            if !cancel {
                CHIP.with_borrow_mut(|chip| chip.ticks = chip.ticks.wrapping_add(50 * 24_000));
                alarm.fired.set(true);
                alarm
                    .waker
                    .take()
                    .expect("independent timeout armed")
                    .wake();
                assert_eq!(
                    wait.as_mut().poll(&mut cx),
                    Poll::Ready(Err(Error::Timeout))
                );
            }
        }
        drop(writer);
        assert_eq!(read(0x11d00) & (1 << 13), 0);
        if cancel {
            CHIP.with_borrow(|chip| assert!(chip.dma.is_some()));
            complete_dma();
            assert_eq!(wakes.0.load(Relaxed), 0);
            lcd.flush().expect("finish the cancelled wait");
        }
    }
    assert_eq!(lcd.flush(), Err(Error::Timeout));
    assert_eq!(read(0x11d00) & 1, 0);
    assert_ne!(read(PC + OUT) & (1 << 7), 0);
}

#[test]
fn full_screen_uses_one_window_and_alternating_rows() {
    let _display = DISPLAY.lock().expect("exclusive display");
    let mut lcd = display_port().init().expect("working SPI");
    let alarm = Alarm::default();
    let mut delay = &alarm;
    let mut writer = lcd.as_async(&mut delay).expect("idle LCD");
    let mut cx = Context::from_waker(Waker::noop());
    CHIP.with_borrow_mut(|chip| {
        chip.hold_irq_dma = true;
        chip.transfers.clear();
    });
    let next = Cell::new(0);
    let mut draw = pin!(writer.write_rect_rows(0, 0, 240, 240, |y, line| {
        assert_eq!(next.get(), y);
        next.set(y.saturating_add(1));
        assert_eq!(line.len(), 240);
        line.fill(y.to_be_bytes());
    }));
    assert!(draw.as_mut().poll(&mut cx).is_pending());
    // The second half has already been packed. The controller model
    // reads the first half only when complete_dma runs.
    assert_eq!(next.get(), 8);
    for _ in 1..60 {
        complete_dma();
        assert!(draw.as_mut().poll(&mut cx).is_pending());
    }
    complete_dma();
    assert_eq!(draw.as_mut().poll(&mut cx), Poll::Ready(Ok(())));
    assert_eq!(next.get(), 240);

    CHIP.with_borrow(|chip| {
        let trace = &chip.transfers;
        assert!(chip.dma.is_none());
        assert_eq!(trace.len(), 66);
        assert_eq!(trace[0], (false, std::vec![0x2a]));
        assert_eq!(trace[1], (true, std::vec![0, 0, 0, 239]));
        assert_eq!(trace[2], (false, std::vec![0x2b]));
        assert_eq!(trace[3], (true, std::vec![0, 0, 0, 239]));
        assert_eq!(trace[4], (false, std::vec![0x2c]));
        assert_eq!(trace[65], (false, std::vec![0x29]));
        let mut expected = 0_u16..240;
        for (data, bytes) in &trace[5..65] {
            assert!(*data);
            assert_eq!(bytes.len(), 1920);
            for row in bytes.as_chunks::<2>().0.as_chunks::<240>().0 {
                let color = expected.next().expect("one copy of each row").to_be_bytes();
                assert!(row.iter().all(|pixel| *pixel == color));
            }
        }
        assert!(expected.next().is_none());
    });
}

#[test]
fn cancelled_rows_reserve_either_half_and_discard_unsent_pixels() {
    let _display = DISPLAY.lock().expect("exclusive display");
    let mut lcd = display_port().init().expect("working SPI");
    let alarm = Alarm::default();
    let mut delay = &alarm;
    let mut cx = Context::from_waker(Waker::noop());
    CHIP.with_borrow_mut(|chip| chip.hold_irq_dma = true);

    // Stop at every wait, including the final short transfer. A spurious
    // or repeated IRQ must not advance the stream or overwrite the source.
    for submitted in 1..=3 {
        let mut writer = lcd.as_async(&mut delay).expect("idle LCD");
        CHIP.with_borrow_mut(|chip| chip.transfers.clear());
        {
            let mut draw = pin!(writer.write_rect_rows(1, 3, 239, 9, |y, line| {
                assert_eq!(line.len(), 239);
                line.fill(y.to_be_bytes());
            }));
            assert!(draw.as_mut().poll(&mut cx).is_pending());
            for _ in 1..submitted {
                complete_dma();
                on_spi1_interrupt();
                assert!(draw.as_mut().poll(&mut cx).is_pending());
            }
            on_spi1_interrupt();
            assert!(draw.as_mut().poll(&mut cx).is_pending());
        }
        core::mem::forget(writer);
        let before = CHIP.with_borrow_mut(|chip| {
            assert!(chip.dma.is_some());
            assert_eq!(chip.transfers[1], (true, std::vec![0, 1, 0, 239]));
            assert_eq!(chip.transfers[3], (true, std::vec![0, 3, 0, 11]));
            chip.dma_stuck = false;
            chip.transfers.len()
        });
        lcd.write_rect(0, 0, 1, 1, &[0xab, 0xcd]).expect("restart");
        CHIP.with_borrow(|chip| {
            let (data, bytes) = &chip.transfers[before];
            assert!(*data);
            let (first, len) = match submitted {
                1 => (3_u16, 1912),
                2 => (7, 1912),
                _ => (11, 478),
            };
            assert_eq!(bytes.len(), len);
            assert_eq!(bytes[..2], first.to_be_bytes());
            let payloads = chip
                .transfers
                .iter()
                .filter(|(data, bytes)| *data && bytes.len() > 4)
                .count();
            assert_eq!(payloads, submitted);
            assert_eq!(chip.transfers.last(), Some(&(true, std::vec![0xab, 0xcd])));
        });
    }
}

#[test]
fn row_timeout_quarantines_both_halves_even_after_late_done() {
    let _display = DISPLAY.lock().expect("exclusive display");
    let mut lcd = display_port().init().expect("working SPI");
    let alarm = Alarm::default();
    let mut delay = &alarm;
    let mut writer = lcd.as_async(&mut delay).expect("idle LCD");
    let mut cx = Context::from_waker(Waker::noop());
    CHIP.with_borrow_mut(|chip| {
        chip.hold_irq_dma = true;
        chip.transfers.clear();
    });
    fn never(_: u16, _: &mut [[u8; 2]]) {
        unreachable!()
    }
    assert_eq!(
        pin!(writer.write_rect_rows(240, 240, 0, 0, never)).poll(&mut cx),
        Poll::Ready(Ok(()))
    );
    assert_eq!(
        pin!(writer.write_rect_rows(239, 0, 2, 1, never)).poll(&mut cx),
        Poll::Ready(Err(Error::InvalidRegion))
    );
    CHIP.with_borrow(|chip| assert!(chip.transfers.is_empty()));
    {
        let mut draw = pin!(writer.write_rect_rows(0, 0, 240, 9, |y, line| {
            line.fill(y.to_be_bytes());
        }));
        assert!(draw.as_mut().poll(&mut cx).is_pending());
        complete_dma();
        assert!(draw.as_mut().poll(&mut cx).is_pending());
        CHIP.with_borrow_mut(|chip| chip.ticks = chip.ticks.wrapping_add(50 * 24_000));
        alarm.fired.set(true);
        assert_eq!(
            draw.as_mut().poll(&mut cx),
            Poll::Ready(Err(Error::Timeout))
        );
    }
    CHIP.with_borrow_mut(|chip| {
        chip.complete_spi_dma();
        let (_, bytes) = chip.transfers.last().expect("late read");
        assert_eq!(bytes.len(), 1920);
        assert_eq!(bytes[..2], 4_u16.to_be_bytes());
    });
    on_spi1_interrupt();
    assert_eq!(
        pin!(writer.write_rect_rows(0, 0, 1, 1, never)).poll(&mut cx),
        Poll::Ready(Err(Error::Timeout))
    );
    drop(writer);
    assert_eq!(lcd.fill_rect(0, 0, 1, 1, 0), Err(Error::Timeout));
}

#[test]
fn small_rectangles_use_one_pixel_dma_up_to_eight_full_rows() {
    let _display = DISPLAY.lock().expect("exclusive display");
    let mut lcd = display_port().init().expect("working SPI");
    let alarm = Alarm::default();
    let mut delay = &alarm;
    let mut writer = lcd.as_async(&mut delay).expect("idle LCD");
    let mut cx = Context::from_waker(Waker::noop());
    for (width, height, len) in [(1, 1, 2), (240, 6, 2880), (240, 8, 3840)] {
        CHIP.with_borrow_mut(|chip| {
            chip.hold_irq_dma = true;
            chip.transfers.clear();
        });
        let mut draw = pin!(writer.write_rect_rows(0, 7, width, height, |y, line| {
            assert_eq!(line.len(), usize::from(width));
            line.fill(y.to_be_bytes());
        }));
        assert!(draw.as_mut().poll(&mut cx).is_pending());
        complete_dma();
        assert_eq!(draw.as_mut().poll(&mut cx), Poll::Ready(Ok(())));
        CHIP.with_borrow(|chip| {
            let mut data = chip.transfers.iter().filter(|(is_data, _)| *is_data);
            let (_, bytes) = data.nth(2).expect("two parameters then pixels");
            assert_eq!(bytes.len(), len);
            assert_eq!(bytes[..2], 7_u16.to_be_bytes());
            assert!(data.next().is_none());
        });
    }
}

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

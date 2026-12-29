//! Replay the real Embassy IN future, SIE and CPU0 hooks. The producer
//! supplies payloads, interrupts and status independently. No physical
//! DMA retirement or IRQ latency is modeled.
extern crate alloc;
extern crate std;

use super::super::{
    CSR0, EP0_ADR, EP0_CNT, EP1_RX, INDEX, RX_ADDRESSES, RX_BYTES, Rx, bus_address,
};
use super::*;
use crate::{
    Board,
    registers::write,
    test_board::{usb_device as sie, with_chip},
    usb::{CON1, IO, tests::USB},
    usb_host::{InterruptStorageHost, Pipe, Port},
};
use alloc::{boxed::Box, sync::Arc, task::Wake};
use core::{
    mem::forget,
    panic::AssertUnwindSafe,
    pin::pin,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
    task::Context,
};
use embassy_futures::poll_once;
use embassy_usb_driver::{
    EndpointInfo, EndpointInterval, EndpointType,
    host::{PipeError, UsbHostAllocator, UsbPipe, pipe},
};
use std::panic::catch_unwind;

#[allow(clippy::cast_possible_truncation, reason = "64 packets per batch")]
const PACKETS: u8 = (BATCH / 64) as u8;

fn host() -> InterruptStorageHost {
    let port = Board::init().take_usb().expect("USB0");
    // SAFETY: The fixture below owns all modeled writes, including the
    // payload between ReqPkt and RxPktRdy. No background DMA exists.
    unsafe { port.into_interrupt_storage_host() }
}

fn attach<'d, 'h: 'd>(port: &'d Port<'h>) -> Pipe<'d, 'h> {
    sie::start();
    write(CON0, 0x25 | (1 << 16));
    let io = Controller::new(port.bulk_in_stats().is_some());
    io.bind_rx();
    port.test_attach(io);
    bulk(port)
}

fn bulk<'d, 'h: 'd>(port: &'d Port<'h>) -> Pipe<'d, 'h> {
    port.alloc_pipe::<pipe::Bulk, pipe::In>(
        1,
        &EndpointInfo::new(0x82.into(), EndpointType::Bulk, 64, EndpointInterval::NONE),
        None,
    )
    .expect("bulk pipe")
}

async fn input(pipe: &mut Pipe<'_, '_>, buf: &mut [u8]) -> Result<usize, PipeError> {
    UsbPipe::<pipe::Bulk, pipe::In>::request_in(pipe, buf).await
}

fn event(status: u8, n: u16, tag: u8, edge: bool) {
    let [lo, hi] = n.to_le_bytes();
    // SAFETY: The test port lock serializes all uses of INPUT. The test
    // device overwrites the full allowed 2 KiB before publishing status,
    // even for a short or rejected packet. There is no concurrent DMA.
    unsafe {
        (&raw mut super::super::INPUT)
            .cast::<u8>()
            .write_bytes(tag, RX_BYTES)
    };
    sie::set(1, COUNT, lo);
    sie::set(1, COUNT + 1, hi);
    sie::set(1, RXCSR, status);
    if edge {
        sie::set(1, INTR_RX, EP1);
        on_usb0_interrupt();
    }
}

fn tick_ms(ms: u32) {
    with_chip(|c| c.timer_step = Some(ms.saturating_mul(Timers::CRYSTAL_HZ / 1000)));
    on_usb0_tick();
    with_chip(|c| c.timer_step = None);
}

fn detached() {
    assert_eq!((read(CON0), read(IO)), (0, 0x0c));
    let previous = read(CON1);
    // Deliver a late completion to the old, permanently reserved address.
    event(1, 64, 0xee, true);
    on_usb0_tick();
    assert_eq!(read(CON1), previous);
    assert_eq!((read(CON0), read(IO)), (0, 0x0c));
}

// Wake and final drop can call back into both handlers.
#[derive(Default)]
struct Reenter(AtomicUsize);
impl Wake for Reenter {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Relaxed);
        on_usb0_interrupt();
    }
}
impl Drop for Reenter {
    fn drop(&mut self) {
        on_usb0_interrupt();
        on_usb0_tick();
    }
}

// Complete SETUP, IN, and the empty OUT status in separate polls. Observe
// the programmed address at publication, including the second EP0 TX.
fn descriptor(ep0: &mut Pipe<'_, '_>, arena: Rx, tag: u8) {
    let setup = [0x80, 6, 0, 1, 0, 0, 8, 0];
    let mut data = [0; 8];
    let address = bus_address(arena.ptr());
    {
        let mut r = pin!(UsbPipe::<pipe::Control, pipe::InOut>::control_in(
            ep0, &setup, &mut data
        ));
        assert!(poll_once(r.as_mut()).is_pending());
        assert_eq!(read(EP0_ADR), address);
        assert_eq!(read(EP0_CNT), 8);
        // SAFETY: The test owns the USB lock and the fake SIE does no
        // DMA. SETUP is published in the first eight initialized bytes
        // of this aligned arena and the sender has yielded.
        assert_eq!(unsafe { arena.ptr().cast::<[u8; 8]>().read() }, setup);
        sie::set(0, CSR0, 0);
        assert!(poll_once(r.as_mut()).is_pending());
        // SAFETY: The test emulates the sole producer before setting
        // RxPktRdy. The whole 2 KiB allocation may be overwritten.
        unsafe { arena.ptr().cast::<u8>().write_bytes(tag, RX_BYTES) };
        sie::set(0, COUNT, 8);
        sie::set(0, CSR0, 1);
        assert!(poll_once(r.as_mut()).is_pending());
        assert_eq!(read(EP0_ADR), address);
        assert_eq!(read(EP0_CNT), 0);
        sie::set(0, CSR0, 0);
        assert_eq!(poll_once(r), Poll::Ready(Ok(8)));
    }
    assert_eq!(data, [tag; 8]);
}

fn control<'d, 'h: 'd>(port: &'d Port<'h>) -> Pipe<'d, 'h> {
    port.alloc_pipe::<pipe::Control, pipe::InOut>(
        1,
        &EndpointInfo::new(0.into(), EndpointType::Control, 64, EndpointInterval::NONE),
        None,
    )
    .expect("control")
}

// Exercise the same mode selection as real enumeration, even when the
// previous role left every RX register pointing at the other allocation.
fn enumerate_root(port: &Port<'_>, old: Rx) {
    use embassy_usb_driver::{
        Speed,
        host::{DeviceEvent, UsbHostController},
    };
    sie::start();
    for reg in core::iter::once(EP0_ADR).chain(RX_ADDRESSES) {
        write(reg, bus_address(old.ptr()));
    }
    with_chip(|chip| chip.timer_step = Some(Timers::CRYSTAL_HZ / 100));
    let mut root = port.controller();
    let mut ready = pin!(root.wait_for_device_event());
    let result = (0..128).find_map(|_| {
        if read(CON0) & 0x25 == 0x25 {
            write(CON0, read(CON0) | (1 << 16));
        }
        match poll_once(ready.as_mut()) {
            Poll::Pending => None,
            Poll::Ready(event) => Some(event),
        }
    });
    with_chip(|chip| chip.timer_step = None);
    assert!(matches!(result, Some(DeviceEvent::Connected(Speed::Full))));
}

#[test]
fn eight_sector_input_excludes_ep0_through_both_interrupt_batches() {
    let _claim = USB.lock().expect("port");
    let mut h = host();
    h.with_port(|port| {
        enumerate_root(port, Rx::Control);
        let mut pipe = bulk(port);
        let mut ep0 = control(port);
        let addr = bus_address(Rx::Input.ptr());
        assert_eq!(read(EP0_ADR), addr);
        for reg in RX_ADDRESSES {
            assert_eq!(read(reg), addr);
        }
        descriptor(&mut ep0, Rx::Input, 0xb1);
        let mut data = [0; 2 * BATCH];
        {
            let mut r = pin!(input(&mut pipe, &mut data));
            for half in 0..2 {
                assert!(poll_once(r.as_mut()).is_pending());
                assert_eq!(read(EP1_RX), addr);
                for packet in 0..PACKETS {
                    assert_eq!(rd(RXCSR), Ok(0x20));
                    event(1, 64, half * PACKETS + packet, true);
                }
                // Done is unclaimed here. The next control request must
                // fail before it can select EP0 or touch either arena.
                assert_eq!(
                    poll_once(UsbPipe::<pipe::Control, pipe::InOut>::control_out(
                        &mut ep0,
                        &[0; 8],
                        &[]
                    )),
                    Poll::Ready(Err(PipeError::Canceled))
                );
                assert_eq!(rd(INDEX), Ok(1));
                assert_eq!(read(EP0_ADR), addr);
                assert_eq!(rd(RX_ENABLE), Ok(0));
            }
            assert_eq!(poll_once(r), Poll::Ready(Ok(2 * BATCH)));
        }
        assert_eq!(
            port.bulk_in_stats().expect("irq").irq_packets,
            2 * u32::from(PACKETS)
        );
        assert_eq!(
            port.diagnostics().data_bytes,
            u32::try_from(2 * BATCH).expect("small")
        );
        #[cfg(feature = "usb-command-bench")]
        assert_eq!(
            port.probe_take_timings().bins.iter().sum::<u32>(),
            2 * u32::from(PACKETS)
        );
        descriptor(&mut ep0, Rx::Input, 0xb2);
        for (tag, chunk) in (0u8..).zip(data.as_chunks::<64>().0) {
            assert_eq!(chunk, &[tag; 64]);
        }
    });

    // The very same binary must still support a separate polled EP0,
    // even with a stale USB0 vector and the periodic hook installed.
    // SAFETY: The mock port is detached, the test owns all events and
    // no hardware DMA exists. The idle hooks perform no SIE operations.
    let mut polled = unsafe { h.into_port().into_storage_host() };
    {
        let port = polled.embassy_port();
        enumerate_root(&port, Rx::Input);
        let mut ep0 = control(&port);
        assert_ne!(read(EP0_ADR), read(EP1_RX));
        on_usb0_interrupt();
        on_usb0_tick();
        descriptor(&mut ep0, Rx::Control, 0xb3);
    }
    // SAFETY: The poller detached. The serialized mock owns the port and
    // all payloads, as in host(). No driver has retained a live request.
    let mut again = unsafe { polled.into_port().into_interrupt_storage_host() };
    again.with_port(|port| {
        enumerate_root(port, Rx::Control);
        assert_eq!(read(EP0_ADR), read(EP1_RX));
        descriptor(&mut control(port), Rx::Input, 0xb4);
    });
}

#[test]
fn full_batch_rearms_in_irq_and_wakes_only_the_latest_waiter() {
    let _claim = USB.lock().expect("port");
    host().with_port(|port| {
        let mut pipe = attach(port);
        let counter = Arc::new(Reenter::default());
        let waker = Waker::from(counter.clone());
        let mut cx = Context::from_waker(&waker);
        let mut data = [0; BATCH + 64];
        {
            let mut read_in = pin!(input(&mut pipe, &mut data));
            let old = Waker::from(Arc::new(Reenter::default()));
            assert!(
                read_in
                    .as_mut()
                    .poll(&mut Context::from_waker(&old))
                    .is_pending()
            );
            drop(old);
            assert!(read_in.as_mut().poll(&mut cx).is_pending());
            assert!(port.bulk_in_armed());
            assert_eq!(rd(RX_ENABLE), Ok(EP1));
            assert_ne!(read(CON0) & SIEIE, 0);
            // A stale edge, followed by a duplicate without a new latch.
            sie::set(1, INTR_RX, EP1);
            on_usb0_interrupt();
            on_usb0_interrupt();
            for i in 0..PACKETS {
                assert_eq!(rd(RXCSR), Ok(0x20));
                assert_eq!(counter.0.load(Relaxed), 0);
                event(1, 64, i, true);
                on_usb0_interrupt();
            }
            assert_eq!(counter.0.load(Relaxed), 1);
            assert!(!port.bulk_in_armed());
            assert_eq!(rd(RX_ENABLE), Ok(0));
            assert_eq!(rd(RXCSR), Ok(0));
            assert_eq!(read(CON0) & SIEIE, 0);
            assert!(read_in.as_mut().poll(&mut cx).is_pending());
            event(1, 64, PACKETS, true);
            assert_eq!(counter.0.load(Relaxed), 2);
            assert_eq!(read_in.poll(&mut cx), Poll::Ready(Ok(BATCH + 64)));
        }
        for (tag, chunk) in (0u8..).zip(data.as_chunks::<64>().0) {
            assert_eq!(chunk, &[tag; 64]);
        }
        assert_eq!(
            port.bulk_in_stats().expect("irq").irq_packets,
            u32::from(PACKETS) + 1
        );
        assert_eq!(
            port.diagnostics().data_bytes,
            u32::try_from(BATCH + 64).expect("small")
        );
    });
}

#[test]
fn completion_during_waker_handoff_registers_the_next_batch_or_returns_ready() {
    let _claim = USB.lock().expect("port");
    // DJFM coalesces wrapper polls using a no-op waker. The interrupt
    // can finish a whole batch after the armed snapshot and before the
    // next poll with the actual waker. Exercise each boundary in turn.
    for early_first in [true, false] {
        host().with_port(|port| {
            let mut pipe = attach(port);
            let counter = Arc::new(Reenter::default());
            let waker = Waker::from(counter.clone());
            let mut task = Context::from_waker(&waker);
            let mut local = Context::from_waker(Waker::noop());
            let mut data = [0; BATCH + 128];
            {
                let mut r = pin!(input(&mut pipe, &mut data));
                assert!(r.as_mut().poll(&mut local).is_pending());
                assert!(port.bulk_in_armed());
                if !early_first {
                    assert!(r.as_mut().poll(&mut task).is_pending());
                }
                for i in 0..PACKETS {
                    event(1, 64, i, true);
                }
                assert!(!port.bulk_in_armed());
                assert_eq!(counter.0.load(Relaxed), usize::from(!early_first));
                // The pending poll consumes Done and arms the next batch.
                // Only the real waiter can now schedule a sleeping reader.
                let cx = if early_first { &mut task } else { &mut local };
                assert!(r.as_mut().poll(cx).is_pending());
                assert!(port.bulk_in_armed());
                event(1, 64, PACKETS, true);
                event(1, 64, PACKETS + 1, true);
                assert_eq!(counter.0.load(Relaxed), 1);
                assert!(!port.bulk_in_armed());
                assert_eq!(r.poll(&mut task), Poll::Ready(Ok(BATCH + 128)));
            }
            for (tag, chunk) in (0u8..).zip(data.as_chunks::<64>().0) {
                assert_eq!(chunk, &[tag; 64]);
            }
        });
    }
}

#[test]
fn interrupt_and_timer_orders_deliver_each_packet_once() {
    let _claim = USB.lock().expect("port");
    let mut owner = host();
    for order in 0..8u8 {
        owner.with_port(|port| {
            let mut pipe = attach(port);
            let mut data = [0; 192];
            {
                let mut r = pin!(input(&mut pipe, &mut data));
                assert!(poll_once(r.as_mut()).is_pending());
                for i in 0..3 {
                    let edge = order & (1 << i) != 0;
                    event(1, 64, i, edge);
                    if !edge {
                        tick_ms(10);
                    }
                    sie::set(1, INTR_RX, EP1);
                    on_usb0_interrupt(); // late or duplicated edge
                }
                assert_eq!(poll_once(r), Poll::Ready(Ok(192)));
            }
            assert_eq!(data, [[0; 64], [1; 64], [2; 64]].as_flattened());
            let stats = port.bulk_in_stats().expect("IRQ");
            assert_eq!(stats.irq_packets, order.count_ones());
            assert_eq!(
                stats.assisted_packets,
                3u32.wrapping_sub(order.count_ones())
            );
        });
    }
}

#[test]
fn errors_beat_ready_and_only_released_bytes_count() {
    let _claim = USB.lock().expect("port");
    let mut owner = host();
    for (status, n, expected, bytes) in [
        (0x41, 64, Error::Stall, 64),
        (1, 65, Error::Protocol, 64),
        (1, 256, Error::Protocol, 64),
        (1, 0, Error::Protocol, 64),
        (1, 3, Error::Protocol, 67),
    ] {
        owner.with_port(|port| {
            let mut pipe = attach(port);
            let mut data = [0; 128];
            {
                let mut r = pin!(input(&mut pipe, &mut data));
                assert!(poll_once(r.as_mut()).is_pending());
                event(1, 64, 1, true);
                event(status, n, 2, true);
                assert!(matches!(poll_once(r), Poll::Ready(Err(_))));
            }
            assert_eq!(port.last_error(), Some(expected));
            assert_eq!(port.diagnostics().data_bytes, bytes);
            assert_eq!(&data[..64], &[1; 64]);
            assert_eq!(&data[67..], &[0; 61]);
            if expected != Error::Stall {
                detached();
            }
        });
    }
}

#[test]
fn retries_keep_the_deadline_and_budget() {
    let _claim = USB.lock().expect("port");
    let mut owner = host();
    for exhaust in [false, true] {
        owner.with_port(|port| {
            let mut pipe = attach(port);
            let mut data = [0; 128];
            let mut r = pin!(input(&mut pipe, &mut data));
            assert!(poll_once(r.as_mut()).is_pending());
            for _ in 0..15 {
                event(0x05, 64, 1, true);
                assert_eq!(rd(RXCSR), Ok(0x20));
            }
            if exhaust {
                event(0x05, 64, 1, true);
            } else {
                tick_ms(400); // Expired since request, but not since retry.
            }
            assert!(matches!(poll_once(r), Poll::Ready(Err(_))));
            assert_eq!(port.diagnostics().data_bytes, 0);
            assert_eq!(port.diagnostics().packet_retries, 15);
            if exhaust {
                assert_eq!(port.last_error(), Some(Error::Transfer));
            } else {
                assert!(matches!(
                    port.last_error(),
                    Some(Error::PacketTimeout { .. })
                ));
            }
        });
    }
}

#[test]
fn register_timeout_quiesces_before_repoll_and_late_irq_is_inert() {
    let _claim = USB.lock().expect("port");
    for write_failure in [0x20, 0x10] {
        host().with_port(|port| {
            let mut pipe = attach(port);
            let mut data = [0; 128];
            sie::fail_write(RXCSR, write_failure);
            let mut r = pin!(input(&mut pipe, &mut data));
            if write_failure == 0x10 {
                assert!(poll_once(r.as_mut()).is_pending());
                event(1, 64, 1, true);
                detached();
            }
            assert!(matches!(poll_once(r), Poll::Ready(Err(PipeError::Timeout))));
            assert_eq!(port.diagnostics().data_bytes, 0);
            assert_eq!(
                port.last_error(),
                Some(Error::RegisterTimeout {
                    register: RXCSR,
                    write: true
                })
            );
            detached();
        });
    }
}

#[test]
fn normal_cancellation_can_reborrow_and_change_role() {
    let _claim = USB.lock().expect("port");
    let mut h = host();
    for completed in [false, true] {
        {
            let mut run = pin!(h.with_port_async(async |port| {
                let mut pipe = attach(port);
                input(&mut pipe, &mut [0; 128]).await
            }));
            assert!(poll_once(run.as_mut()).is_pending());
            event(1, 64, 1, true);
            if completed {
                event(1, 64, 2, true);
            }
        }
        detached();
    }
    drop(h.into_port());
    detached();
}

#[test]
fn cancelling_a_second_batch_cannot_publish_it_or_poison_the_next_read() {
    let _claim = USB.lock().expect("port");
    let mut h = host();
    let mut data = [0xa5; 2 * BATCH];
    h.with_port(|port| {
        let mut pipe = attach(port);
        let mut r = pin!(input(&mut pipe, &mut data));
        assert!(poll_once(r.as_mut()).is_pending());
        for _ in 0..PACKETS {
            event(1, 64, 1, true);
        }
        assert!(poll_once(r.as_mut()).is_pending());
        event(1, 64, 2, true);
        // Cancel after the task drained the first half but while the
        // next packet in batch two is still outstanding.
    });
    detached();
    assert_eq!(&data[..BATCH], &[1; BATCH]);
    assert_eq!(&data[BATCH..], &[0xa5; BATCH]);
    h.with_port(|port| {
        let mut pipe = attach(port);
        let mut r = pin!(input(&mut pipe, &mut data[..128]));
        assert!(poll_once(r.as_mut()).is_pending());
        event(1, 64, 3, true);
        event(1, 64, 4, true);
        assert_eq!(poll_once(r), Poll::Ready(Ok(128)));
    });
    assert_eq!(&data[..64], &[3; 64]);
    assert_eq!(&data[64..128], &[4; 64]);
}

// These cases intentionally leak pinned allocations. Run just this test
// with -Zmiri-ignore-leaks, keeping the normal suite leak-checked.
#[test]
#[cfg_attr(miri, ignore = "intentional Box leaks, run separately")]
fn forgotten_request_or_outer_scope_fails_closed_on_reuse() {
    let _claim = USB.lock().expect("port");
    for timed_out in [false, true] {
        let mut h = host();
        let mut data = [0; 128];
        let mut run = Box::pin(h.with_port_async(async |port| {
            let mut pipe = attach(port);
            input(&mut pipe, &mut data).await
        }));
        assert!(poll_once(run.as_mut()).is_pending());
        forget(run);
        data.fill(7); // Safe code already has the destination back.
        if timed_out {
            tick_ms(501); // No callback, poll or Drop from the reader.
            detached();
        } else {
            event(1, 64, 1, true);
        }
        assert!(catch_unwind(AssertUnwindSafe(|| h.with_port(|_| ()))).is_err());
        detached();
        assert_eq!(data, [7; 128]);
        drop(h);
    }

    let mut polled = host();
    polled.with_port(|port| {
        let mut pipe = attach(port);
        let mut status = [0; 13];
        let mut r = Box::pin(input(&mut pipe, &mut status));
        assert!(poll_once(r.as_mut()).is_pending());
        forget(r);
    });
    detached();
    assert!(catch_unwind(AssertUnwindSafe(|| drop(polled))).is_err());
    detached();

    let mut h = host();
    h.with_port(|port| {
        let mut pipe = attach(port);
        let mut ep0 = control(port);
        let mut data = [0; 2 * BATCH];
        let mut r = Box::pin(input(&mut pipe, &mut data));
        assert!(poll_once(r.as_mut()).is_pending());
        for _ in 0..PACKETS {
            event(1, 64, 1, true);
        }
        assert!(poll_once(r.as_mut()).is_pending());
        forget(r);
        data.fill(7);
        for _ in 0..PACKETS {
            event(1, 64, 2, true);
        }
        // Batch two finished but is unclaimed. No controller handoff.
        assert_eq!(
            poll_once(UsbPipe::<pipe::Control, pipe::InOut>::control_out(
                &mut ep0,
                &[0; 8],
                &[]
            )),
            Poll::Ready(Err(PipeError::Canceled))
        );
        assert_eq!(data, [7; 2 * BATCH]);
    });
    detached();
    assert!(catch_unwind(AssertUnwindSafe(|| h.into_port())).is_err());
    detached();
}

#[test]
fn ready_before_registration_is_observed_and_stale_ready_prevents_arming() {
    let _claim = USB.lock().expect("port");
    let mut h = host();
    h.with_port(|port| {
        let _pipe = attach(port);
        wr(INDEX, 1).expect("select");
        sie::set(1, INTR_RX, EP1);
        sie::set(1, RXCSR, 1);
        assert_eq!(
            locked(|p| p.begin(128, Timers::CRYSTAL_HZ / 2)),
            Err(Error::Protocol)
        );
        assert_eq!(read(CON0) & SIEIE, 0);
        sie::set(1, RXCSR, 0);
        locked(|p| p.begin(128, Timers::CRYSTAL_HZ / 2)).expect("packet");
        event(1, 64, 1, true);
        event(1, 64, 2, true);
        assert_eq!(poll_once(wait()), Poll::Ready(Ok(())));
        assert!(stop().0);
    });
}

#[test]
fn a_missing_completion_and_a_dead_clock_still_bound_a_register_access() {
    let _claim = USB.lock().expect("port");
    sie::start();
    sie::timeout();
    with_chip(|c| c.timer_step = Some(0));
    assert_eq!(
        rd(INTR_RX),
        Err(Error::RegisterTimeout {
            register: INTR_RX,
            write: false
        })
    );
    with_chip(|c| c.timer_step = None);
}

#[cfg(feature = "usb-host-command")]
mod whole {
    #[cfg(feature = "usb-host-queue")]
    mod queued;
    use super::super::super::{EP1_CNT, EP1_TX, OUTPUT, TX_ENABLE, TXCSR};
    use super::*;
    const TX: u8 = 2;
    const TAG: u32 = 0x8000_0000;

    fn pair<'d, 'h: 'd>(port: &'d Port<'h>) -> (Pipe<'d, 'h>, Pipe<'d, 'h>) {
        let mut rx = attach(port);
        let mut tx = port
            .alloc_pipe::<pipe::Bulk, pipe::Out>(
                1,
                &EndpointInfo::new(3.into(), EndpointType::Bulk, 64, EndpointInterval::NONE),
                None,
            )
            .expect("OUT");
        // Exercise both ordinary paths first, as during READ CAPACITY.
        let mut cbw = [0; 31];
        cbw[..4].copy_from_slice(b"USBC");
        cbw[14] = 6;
        {
            let mut out = pin!(UsbPipe::<pipe::Bulk, pipe::Out>::request_out(
                &mut tx, &cbw, false
            ));
            assert!(poll_once(out.as_mut()).is_pending());
            sie::set(1, TXCSR, 0);
            assert_eq!(poll_once(out), Poll::Ready(Ok(())));
        }
        let mut status = [0; 13];
        {
            let mut r = pin!(input(&mut rx, &mut status));
            assert!(poll_once(r.as_mut()).is_pending());
            event(1, 13, 0, false);
            assert_eq!(poll_once(r), Poll::Ready(Ok(13)));
        }
        (rx, tx)
    }

    fn tx_event(csr: u8) {
        sie::set(1, TXCSR, csr);
        sie::set(1, TX, EP1);
        on_usb0_interrupt();
    }
    fn csw(tag: u32, corrupt: Option<usize>, irq: bool) {
        let mut bytes = [0; 13];
        bytes[..4].copy_from_slice(b"USBS");
        bytes[4..8].copy_from_slice(&tag.to_le_bytes());
        if let Some(i) = corrupt {
            bytes[i] ^= 1;
        }
        event(1, 13, 0xdd, false);
        // SAFETY: Under the USB fixture lock there is no physical DMA or
        // other producer. The whole first 13 bytes of the 2 KiB INPUT are
        // initialized by this write before the sole simulated IRQ or tick.
        unsafe {
            (&raw mut super::super::super::INPUT)
                .cast::<[u8; 13]>()
                .write(bytes);
        }
        if irq {
            sie::set(1, INTR_RX, EP1);
            on_usb0_interrupt();
        } else {
            tick_ms(12);
        }
    }
    fn payload(n: u8) {
        for i in 0..n {
            assert_eq!(rd(RXCSR), Ok(0x20));
            event(1, 64, i, true);
        }
    }

    #[cfg(feature = "usb-command-bench")]
    #[test]
    fn finish_and_discard_reuses_destination_and_connection() {
        use crate::usb_host::ProbeTarget;
        let _claim = USB.lock().expect("port");
        let mut h = host();
        for n in 0u8..=66 {
            if cfg!(miri) && !matches!(n, 1 | 66) {
                continue;
            }
            h.with_port(|port| {
                let (_rx, _tx) = pair(port);
                let mut old = [[0x97; 512]; 8];
                let mut next = [[0; 512]; 8];
                {
                    let t = ProbeTarget::new(&mut old);
                    let mut job = pin!(port.probe_finish_eight(7, &t));
                    assert!(poll_once(job.as_mut()).is_pending());
                    if n > 0 {
                        tx_event(0);
                        payload((n - 1).min(64));
                    }
                    if n == 66 {
                        csw(TAG, None, true);
                    }
                    let returned = t.withdraw().expect("reclaim");
                    assert!(t.withdraw().is_none());
                    assert_eq!(*returned, [[0x97; 512]; 8]);
                    returned.fill([0x73; 512]);
                    assert_eq!(
                        poll_once(port.probe_finish_eight(9, &t)),
                        Poll::Ready(Err(Error::NotReady))
                    );
                    assert_eq!(
                        poll_once(port.read_eight_irq(9, &mut next)),
                        Poll::Ready(Err(Error::NotReady))
                    );
                    if n < 66 {
                        assert!(poll_once(job.as_mut()).is_pending());
                        if n == 0 {
                            tx_event(0);
                        }
                        for i in n.saturating_sub(1)..64 {
                            event(1, 64, i, true);
                        }
                        csw(TAG, None, true);
                    }
                    assert_eq!(poll_once(job), Poll::Ready(Ok(())));
                    assert_eq!(*returned, [[0x73; 512]; 8]);
                    assert!(t.withdraw().is_none());
                }
                {
                    let target = ProbeTarget::new(&mut next);
                    let mut job = pin!(port.probe_finish_eight(9, &target));
                    assert!(poll_once(job.as_mut()).is_pending());
                    tx_event(0);
                    payload(64);
                    csw(TAG + 1, None, true);
                    assert_eq!(poll_once(job), Poll::Ready(Ok(())));
                    assert!(target.withdraw().is_none());
                }
                assert_eq!(old, [[0x73; 512]; 8]);
                for (v, packet) in (0u8..).zip(next.as_flattened().as_chunks::<64>().0) {
                    assert_eq!(packet, &[v; 64]);
                }
                assert_ne!(read(CON0), 0);
            });
        }
    }

    #[cfg(feature = "usb-command-bench")]
    #[test]
    fn finish_and_discard_rejects_invalid_status_and_presubmit_withdrawal() {
        use crate::usb_host::ProbeTarget;
        let _claim = USB.lock().expect("port");
        let mut h = host();
        h.with_port(|port| {
            let (_rx, _tx) = pair(port);
            let mut old = [[0x97; 512]; 8];
            let t = ProbeTarget::new(&mut old);
            let dst = t.withdraw().expect("owned target");
            assert_eq!(
                poll_once(port.probe_finish_eight(0, &t)),
                Poll::Ready(Err(Error::NotReady))
            );
            assert!(port.command_sample().is_none());
            let t = ProbeTarget::new(dst);
            let mut job = pin!(port.probe_finish_eight(0, &t));
            assert!(poll_once(job.as_mut()).is_pending());
            tx_event(0);
            let returned = t.withdraw().expect("owned target");
            returned.fill([0x27; 512]);
            payload(64);
            csw(TAG + 1, None, true);
            assert_eq!(poll_once(job), Poll::Ready(Err(Error::Protocol)));
            assert_eq!(
                poll_once(port.read_eight_irq(9, returned)),
                Poll::Ready(Err(Error::NotReady))
            );
            detached();
            assert_eq!(*returned, [[0x27; 512]; 8]);
        });
    }

    #[test]
    fn one_loan_one_wake_and_no_repoll_across_66_packets() {
        let _claim = USB.lock().expect("port");
        host().with_port(|port| {
            let (_rx, _tx) = pair(port);
            let mut ep0 = control(port);
            let mut dst = [[0xa5; 512]; 8];
            for tag in [TAG, TAG + 1] {
                let counter = Arc::new(Reenter::default());
                let waker = Waker::from(counter.clone());
                let mut cx = Context::from_waker(&waker);
                {
                    let mut job = pin!(port.read_eight_irq(0x1234_5678, &mut dst));
                    assert!(job.as_mut().poll(&mut cx).is_pending());
                    assert_eq!(read(EP1_CNT), 31);
                    assert_eq!(read(EP1_TX), bus_address(&raw const OUTPUT));
                    assert_eq!(rd(TX_ENABLE), Ok(EP1));
                    // SAFETY: The fake SIE never accesses RAM. USB lock
                    // held, OUTPUT fully initialized, 31 bytes fit in 68.
                    let cbw = unsafe { (&raw const OUTPUT).cast::<[u8; 31]>().read() };
                    assert_eq!(&cbw[..4], b"USBC");
                    assert_eq!(cbw[4..8], tag.to_le_bytes());
                    assert_eq!(
                        cbw[8..],
                        [
                            0, 16, 0, 0, 128, 0, 10, 40, 0, 18, 52, 86, 120, 0, 0, 8, 0, 0, 0, 0,
                            0, 0, 0
                        ]
                    );
                    // Duplicate latched edges and FIFO still draining.
                    tx_event(1);
                    tx_event(2);
                    assert_eq!(rd(RXCSR), Ok(0));
                    tx_event(0);
                    assert_eq!(rd(TX_ENABLE), Ok(0));
                    assert_eq!(rd(RX_ENABLE), Ok(EP1));
                    on_usb0_interrupt();
                    payload(64);
                    assert_eq!(counter.0.load(Relaxed), 0);
                    assert!(port.bulk_in_armed());
                    assert_eq!(rd(RXCSR), Ok(0x20));
                    assert_eq!(port.command_sample().expect("live").bytes, 4096);
                    csw(tag, None, true);
                    assert_eq!(counter.0.load(Relaxed), 1);
                    let snapshot = port.command_sample().expect("sample");
                    assert!(snapshot.received && snapshot.sent && snapshot.assisted == 0);
                    assert!(!port.bulk_in_armed());
                    assert_eq!(rd(RX_ENABLE), Ok(0));
                    // Done is still owned. A second command and EP0 cannot
                    // disturb the payload before validation and publication.
                    let mut other = [[0; 512]; 8];
                    assert_eq!(
                        poll_once(port.read_eight_irq(2, &mut other)),
                        Poll::Ready(Err(Error::NotReady))
                    );
                    assert_eq!(
                        poll_once(UsbPipe::<pipe::Control, pipe::InOut>::control_out(
                            &mut ep0,
                            &[0; 8],
                            &[]
                        )),
                        Poll::Ready(Err(PipeError::Canceled))
                    );
                    event(1, 13, 0xee, true); // late change cannot affect either copy
                    sie::set(1, RXCSR, 0);
                    assert_eq!(job.as_mut().poll(&mut cx), Poll::Ready(Ok(())));
                }
                for (i, packet) in (0u8..).zip(dst.as_flattened().as_chunks::<64>().0) {
                    assert_eq!(packet, &[i; 64]);
                }
                #[cfg(feature = "usb-command-bench")]
                {
                    assert_eq!(port.probe_take_timings().bins.iter().sum::<u32>(), 64);
                    assert_eq!(port.probe_take_timings().bins, [0; 8]);
                }
                assert_eq!(port.diagnostics().data_bytes, 4096);
                assert_eq!(counter.0.load(Relaxed), 1);
            }
        });
    }

    #[test]
    fn no_publication_on_invalid_status_or_incomplete_transfer() {
        let _claim = USB.lock().expect("port");
        for case in 0..23 {
            host().with_port(|port| {
                let (_rx, _tx) = pair(port);
                let mut dst = [[0x77; 512]; 8];
                {
                    let mut job = pin!(port.read_eight_irq(0, &mut dst));
                    assert!(poll_once(job.as_mut()).is_pending());
                    if case == 13 {
                        tx_event(0x20);
                    } else if case == 14 {
                        tick_ms(501);
                    } else if case == 15 {
                        sie::fail_write(RXCSR, 0x20);
                        tx_event(0);
                    } else {
                        tx_event(0);
                        match case {
                            16 => event(1, 63, 5, true),
                            17 => event(1, 65, 5, true),
                            18 => event(0x41, 64, 5, true),
                            _ => {
                                payload(64);
                                match case {
                                    19 => event(1, 12, 0, true),
                                    20 => event(1, 14, 0, true),
                                    21 => tick_ms(501),
                                    22 => {
                                        sie::fail_write(RXCSR, 0x10);
                                        csw(TAG, None, true);
                                    }
                                    _ => csw(TAG, Some(case), true),
                                }
                            }
                        }
                    }
                    assert!(matches!(poll_once(job), Poll::Ready(Err(_))));
                }
                assert_eq!(dst, [[0x77; 512]; 8]);
                assert_eq!(port.diagnostics().data_bytes, 0);
                detached();
                assert_eq!(
                    poll_once(port.read_eight_irq(1, &mut dst)),
                    Poll::Ready(Err(Error::NotReady))
                );
            });
        }
    }

    #[cfg(feature = "usb-command-bench")]
    fn inject_ep0_timeout(port: &Port<'_>, address: u8) {
        enumerate_root(port, Rx::Input);
        assert!(port.command_sample().is_none());
        assert_eq!(port.probe_control_timeout(), None);
        let mut ep0 = port
            .alloc_pipe::<pipe::Control, pipe::InOut>(
                address,
                &EndpointInfo::new(0.into(), EndpointType::Control, 8, EndpointInterval::NONE),
                None,
            )
            .expect("control");
        let setup = [0x80, 6, 0, 1, 0, 0, 8, 0];
        let mut data = [0x91; 8];
        {
            let mut op = pin!(UsbPipe::<pipe::Control, pipe::InOut>::control_in(
                &mut ep0, &setup, &mut data
            ));
            assert!(poll_once(op.as_mut()).is_pending());
            sie::set(0, CSR0, 0);
            assert!(poll_once(op.as_mut()).is_pending());
            assert_eq!(port.probe_control_timeout(), None);
            // The fixture normally models device-mode CSR0. Inject the
            // observed host ReqPkt without ever setting RxPktRdy.
            sie::set(0, CSR0, 0x20);
            with_chip(|chip| chip.timer_step = Some(Timers::CRYSTAL_HZ));
            let _now = cycles();
            with_chip(|chip| chip.timer_step = None);
            let result = (0..6).find_map(|_| match poll_once(op.as_mut()) {
                Poll::Pending => None,
                Poll::Ready(r) => Some(r),
            });
            assert_eq!(result, Some(Err(PipeError::Timeout)));
        }
        assert!(
            matches!(
                port.last_error(),
                Some(Error::PacketTimeout {
                    packet: "CTRL IN",
                    status: 0x20
                })
            ),
            "{:?}",
            port.last_error()
        );
        assert_eq!(port.probe_control_timeout(), Some((address, setup)));
        assert_eq!(read(CON0), 0);
        let retry = [0x80, 6, 0, 2, 0, 0, 8, 0];
        assert_eq!(
            poll_once(UsbPipe::<pipe::Control, pipe::InOut>::control_in(
                &mut ep0, &retry, &mut data
            )),
            Poll::Ready(Err(PipeError::Canceled))
        );
        assert_eq!(port.probe_control_timeout(), Some((address, setup)));
        assert_eq!(data, [0x91; 8]);
    }
    #[cfg(feature = "usb-command-bench")]
    #[test]
    fn enumeration_timeout_preserves_failed_request_across_dead_pipe_retry() {
        let _lock = USB.lock().expect("port");
        for (shared, address) in [(false, 0), (false, 1), (true, 0), (true, 1)] {
            let mut h = host();
            let mut dst = [[0x91; 512]; 8];
            h.with_port(|port| {
                let (_rx, _tx) = pair(port);
                {
                    let mut job = pin!(port.read_eight_irq(1, &mut dst));
                    assert!(poll_once(job.as_mut()).is_pending());
                    tx_event(0);
                    assert_eq!(rd(RXCSR), Ok(0x20));
                }
                let sample = port.command_sample().expect("retained prefix");
                assert!(sample.sent && sample.bytes == 0 && !sample.received);
                assert_eq!(dst, [[0x91; 512]; 8]);
                dst.fill([0x2b; 512]);
                detached();
            });
            if shared {
                h.with_port(|p| inject_ep0_timeout(p, address));
            } else {
                // SAFETY: The mock has detached and the exclusive USB test
                // lock protects both arenas. No real device DMA exists.
                let mut poll = unsafe { h.into_port().into_storage_host() };
                inject_ep0_timeout(&poll.embassy_port(), address);
            }
            assert_eq!(dst, [[0x2b; 512]; 8]);
        }
    }

    #[test]
    fn drops_revoke_cbw_data_csw_and_completed_but_undrained() {
        let _claim = USB.lock().expect("port");
        let mut h = host();
        for cut in [0, 1, 32, 33, 34, 64, 65, 66] {
            h.with_port(|port| {
                let (_rx, _tx) = pair(port);
                let mut dst = [[0x91; 512]; 8];
                {
                    let mut job = pin!(port.read_eight_irq(1, &mut dst));
                    assert!(poll_once(job.as_mut()).is_pending());
                    if cut > 0 {
                        tx_event(0);
                        payload((cut - 1).min(64));
                    }
                    if cut == 66 {
                        csw(TAG, None, true);
                    }
                }
                dst.fill([0x2b; 512]);
                tx_event(0);
                detached();
                assert_eq!(dst, [[0x2b; 512]; 8]);
            });
        }
    }

    #[test]
    fn watchdog_can_retire_either_wrapper_without_reissuing() {
        let _claim = USB.lock().expect("port");
        host().with_port(|port| {
            let (mut rx, _tx) = pair(port);
            let mut dst = [[0; 512]; 8];
            assert_eq!(
                poll_once(port.read_eight_irq(u32::MAX, &mut dst)),
                Poll::Ready(Err(Error::OutOfBounds))
            );
            {
                let mut job = pin!(port.read_eight_irq(1, &mut dst));
                assert!(poll_once(job.as_mut()).is_pending());
                tx_event(0x80);
                assert_eq!(rd(TXCSR), Ok(1));
                sie::set(1, TXCSR, 0);
                tick_ms(12);
                payload(64);
                csw(TAG, None, false);
                assert_eq!(poll_once(job), Poll::Ready(Ok(())));
            }
            assert_eq!(port.command_sample().expect("sample").assisted, 3);
            assert_eq!(port.diagnostics().packet_retries, 1);
            UsbPipe::<pipe::Bulk, pipe::In>::reset_data_toggle(&mut rx);
            assert_eq!(
                poll_once(port.read_eight_irq(0, &mut dst)),
                Poll::Ready(Err(Error::NotReady))
            );
        });
    }

    #[test]
    #[cfg_attr(miri, ignore = "intentional Box leak, run separately")]
    fn forgotten_request_or_outer_scope_whole_command() {
        let _claim = USB.lock().expect("port");
        let mut h = host();
        h.with_port(|port| {
            let (_rx, _tx) = pair(port);
            let mut dst = [[0x34; 512]; 8];
            let mut job = Box::pin(port.read_eight_irq(0, &mut dst));
            assert!(poll_once(job.as_mut()).is_pending());
            forget(job);
            dst.fill([0xb1; 512]);
            tx_event(0);
            payload(64);
            csw(TAG, None, true);
            assert_eq!(dst, [[0xb1; 512]; 8]);
        });
        detached();
        assert!(catch_unwind(AssertUnwindSafe(|| h.with_port(|_| ()))).is_err());
        detached();
    }

    #[test]
    #[cfg(feature = "usb-command-bench")]
    fn each_forced_notification_needs_a_real_ready_packet() {
        let _claim = USB.lock().expect("port");
        host().with_port(|port| {
            let (_rx, _tx) = pair(port);
            for (tag, index) in (TAG..).zip([0u8, 32, 64, 65]) {
                let mut dst = [[0; 512]; 8];
                port.probe_force_tick(index).expect("idle");
                let mut job = pin!(port.read_eight_irq(1, &mut dst));
                assert!(poll_once(job.as_mut()).is_pending());
                for i in 0..=65 {
                    let before = port.command_sample().expect("job");
                    assert_eq!(read(CON0) & SIEIE == 0, i == index);
                    if i == index {
                        tick_ms(12); // no clean completion yet
                        assert_eq!(port.command_sample(), Some(before));
                    }
                    match i {
                        0 => tx_event(0),
                        65 => csw(tag, None, true),
                        _ => event(1, 64, i, true),
                    }
                    if i == index {
                        assert_eq!(port.command_sample(), Some(before));
                        tick_ms(12);
                    }
                }
                assert_eq!(poll_once(job), Poll::Ready(Ok(())));
                let sample = port.command_sample().expect("complete");
                assert!(sample.received);
                assert_eq!(
                    sample.assisted,
                    match index {
                        0 => 1,
                        65 => 2,
                        _ => 0,
                    }
                );
            }
            assert_eq!(port.bulk_in_stats().expect("counts").assisted_packets, 2);
            assert_eq!(port.probe_gap().0, 5);
            assert_eq!(port.probe_gap().2, 2);
        });
    }
}

#[test]
#[cfg(feature = "usb-command-bench")]
fn wait_buckets_are_half_open_and_saturate() {
    let mut timing = BenchTiming::default();
    for edge in [60, 80, 100, 150, 300, 1000, 3000] {
        let ticks = edge * (Timers::CRYSTAL_HZ / 1_000_000);
        timing.record(ticks - 1);
        timing.record(ticks);
    }
    assert_eq!(timing.bins, [1, 2, 2, 2, 2, 2, 2, 1]);
    timing.bins[7] = u32::MAX;
    timing.record(u32::MAX);
    assert_eq!(timing.bins[7], u32::MAX);
}

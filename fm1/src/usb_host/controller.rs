// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Leo Kuroshita (@kurogedelic), Hügelton Instruments
// Copyright (C) 2026 Kerem Kilic (Ellic Studio)
// Copyright (C) 2026 Adrien Tibi (Recursive Field Instruments)
// Copyright (C) 2026 Midlife Crisis Management (mlcmgmt)
//! AC791N USB0 host. PHY and packet sequences adapted from felucca-bsp
//! eb01a61 (chip/fm1_usb.h, chip/usb_host.c) with the fm1-usb-stick
//! upstream mass-storage patch. One CPU0 task owns the indexed registers.
//! A register access has its own short deadline in the shared SIE driver.
//! Waiting for the far end of the cable yields to the executor.

use super::{Error, delay_ms, yield_once};
use crate::{
    registers::{bus_address, clear, csync, read, set, ssync, write},
    time::{Timers, cycles},
    usb::{
        self as sie, CLOCK, CON0, CON1, COUNT, CSR0, EP0_ADR, EP0_CNT, EP1_CNT, EP1_RX, EP1_TX,
        FADDR, INDEX, IO, MAX_PACKET, POWER, RX_ADDRESSES, RX_ENABLE, RX_MAX, RXCSR, TX_ENABLE,
        TX_MAX, TXCSR, USB_ENABLE, detach,
    },
};

const DEVCTL: u8 = 15;
const TX_TYPE: u8 = 24;
const RX_TYPE: u8 = 26;

mod probe;

fn rd(reg: u8) -> Result<u8, Error> {
    sie::rd(reg).map_err(|_| Error::RegisterTimeout {
        register: reg,
        write: false,
    })
}

fn wr(reg: u8, value: u8) -> Result<(), Error> {
    sie::wr(reg, value).map_err(|_| Error::RegisterTimeout {
        register: reg,
        write: true,
    })
}

// The 64-byte protocol limit does not establish a hardware write bound.
// Keep the same 2 KiB RX budget as the device driver, in *separate* arenas
// so no host packet touches a copied-mode MIDI buffer. Even a forgotten
// future leaves USB pointing at permanent storage, never a caller's slice.
#[repr(C, align(32))]
struct Buffer<const N: usize>([u8; N]);
static mut CONTROL: Buffer<2048> = Buffer([0; 2048]);
static mut INPUT: Buffer<2048> = Buffer([0; 2048]);
static mut OUTPUT: Buffer<68> = Buffer([0; 68]);

fn receive(control: bool, dst: &mut [u8], count: usize) -> Result<(), Error> {
    if count > MAX_PACKET || count > dst.len() {
        return Err(Error::Protocol);
    }
    let src = if control {
        &raw const CONTROL
    } else {
        &raw const INPUT
    };
    ssync();
    for (i, byte) in dst[..count].iter_mut().enumerate() {
        // SAFETY: the caller observed RxPktRdy. Under the port's DMA contract
        // SSYNC hands these initialized bytes to CPU0 until packet release.
        // Both permanent arrays start at offset zero and hold >= MAX_PACKET.
        *byte = unsafe { src.cast::<u8>().add(i).read_volatile() };
    }
    Ok(())
}

fn transmit(control: bool, src: &[u8]) -> Result<(), Error> {
    if src.len() > MAX_PACKET {
        return Err(Error::Protocol);
    }
    let (dst, addr, count) = if control {
        ((&raw mut CONTROL).cast::<u8>(), EP0_ADR, EP0_CNT)
    } else {
        ((&raw mut OUTPUT).cast::<u8>(), EP1_TX, EP1_CNT)
    };
    for (i, byte) in src.iter().enumerate() {
        // SAFETY: the exclusive port owner has no outstanding packet. Each
        // static starts with at least MAX_PACKET bytes. No CPU references to
        // these arenas are live when CSYNC publishes the packet to USB.
        unsafe { dst.add(i).write_volatile(*byte) };
    }
    csync();
    write(addr, bus_address(dst));
    write(
        count,
        u32::try_from(src.len()).map_err(|_| Error::Protocol)?,
    );
    Ok(())
}

#[derive(Clone, Copy)]
enum Packet {
    Setup,
    ControlIn,
    StatusIn,
    StatusOut,
    BulkIn,
    BulkOut,
}

impl Packet {
    fn name(self) -> &'static str {
        match self {
            Self::Setup => "SETUP",
            Self::ControlIn => "CTRL IN",
            Self::StatusIn => "STATUS IN",
            Self::StatusOut => "STATUS OUT",
            Self::BulkIn => "BULK IN",
            Self::BulkOut => "BULK OUT",
        }
    }

    fn command(self) -> (u8, u8) {
        match self {
            Self::Setup => (CSR0, 0x0a),     // SetupPkt | TxPktRdy
            Self::ControlIn => (CSR0, 0x20), // ReqPkt
            Self::StatusIn => (CSR0, 0x60),  // StatusPkt | ReqPkt
            Self::StatusOut => (CSR0, 0x42), // StatusPkt | TxPktRdy
            Self::BulkIn => (RXCSR, 0x20),
            Self::BulkOut => (TXCSR, 0x01),
        }
    }

    // A NAK timeout on OUT keeps the same payload and data toggle, and
    // spends only the time budget. Never accept stale ready bits on error.
    fn progress(self, status: u8, retries: &mut u8) -> Result<Progress, Error> {
        use Progress::*;
        match self {
            Self::BulkIn if status & 0x40 != 0 => Err(Error::Stall),
            Self::BulkOut if status & 0x20 != 0 => Err(Error::Stall),
            Self::BulkIn if status & 0x0c != 0 => retry(retries),
            Self::BulkOut if status & 0x04 != 0 => retry(retries),
            Self::BulkOut if status & 0x80 != 0 => Ok(Retry),
            Self::BulkIn => Ok(ready(status & 1 != 0)),
            Self::BulkOut => Ok(ready(status & 3 == 0)),
            _ if status & 4 != 0 => Err(Error::Stall),
            _ if status & 0x10 != 0 => Err(Error::Transfer),
            Self::ControlIn | Self::StatusIn => Ok(ready(status & 1 != 0)),
            Self::Setup | Self::StatusOut => Ok(ready(status & 2 == 0)),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Progress {
    Pending,
    Retry,
    Done,
}

fn ready(done: bool) -> Progress {
    if done {
        Progress::Done
    } else {
        Progress::Pending
    }
}

fn retry(left: &mut u8) -> Result<Progress, Error> {
    *left = left.checked_sub(1).ok_or(Error::Transfer)?;
    Ok(Progress::Retry)
}

#[derive(Debug)]
pub(super) struct Controller {
    address: u8,
    pub(super) packet_retries: u32,
    pub(super) packet_ticks: u32,
    pub(super) bulk_in_probe: Option<super::BulkInProbe>,
    // Set before a DMA request. Cancellation or an indeterminate register
    // timeout must prevent all reuse of these buffers until detach.
    busy: bool,
}

impl Drop for Controller {
    fn drop(&mut self) {
        detach();
        csync();
    }
}

impl Controller {
    pub(super) async fn attach() -> Result<Self, Error> {
        // Construct the drop guard before the first await. The PHY requires
        // at least 20 ms on either side of switching to the host role.
        let host = Self {
            address: 0,
            packet_retries: 0,
            packet_ticks: Timers::CRYSTAL_HZ / 2,
            bulk_in_probe: None,
            busy: false,
        };
        detach();
        delay_ms(25).await;
        clear(CLOCK, 3); // 48 MHz PLL
        write(EP0_ADR, bus_address(&raw const CONTROL));
        for addr in RX_ADDRESSES {
            write(addr, bus_address(&raw const INPUT));
        }
        write(CON0, 0);
        write(CON1, 0);
        write(IO, 0);
        set(IO, 0x630); // digital inputs and pulldowns on both lines
        set(CON0, 0x25); // PHY on, release SIE reset, VBUS valid (externally powered)
        delay_ms(25).await;
        for enable in [
            USB_ENABLE,
            TX_ENABLE,
            TX_ENABLE + 1,
            RX_ENABLE,
            RX_ENABLE + 1,
        ] {
            wr(enable, 0)?; // all bus, TX, and RX interrupts masked
        }
        clear(CON0, 0x1f << 19);
        wr(FADDR, 0)?;
        wr(DEVCTL, 3)?; // start session, request host mode
        // The reference driver allows 500 ms for the stick to power up.
        for _ in 0..25 {
            delay_ms(20).await;
            if !host.connected() {
                return Err(Error::Disconnected);
            }
        }
        Ok(host)
    }

    pub(super) fn connected(&self) -> bool {
        // EOP can sample as zero too. The caller debounces line changes.
        read(CON0) & (3 << 16) != 0
    }

    pub(super) async fn reset(&mut self) -> Result<(), Error> {
        // The first reset can leave the WL82 frame counter stopped. Allow
        // progressively longer recovery intervals before declaring failure.
        // Three full-speed frames should pass between samples, so even an
        // 11-bit counter rollover gives two different values on a live bus.
        for recovery_ms in [100, 200, 400, 800, 1600] {
            self.reset_root().await?;
            delay_ms(recovery_ms).await;
            let frame = sie::frame_number().map_err(|_| Error::FrameTimeout)?;
            delay_ms(3).await;
            if sie::frame_number().map_err(|_| Error::FrameTimeout)? != frame {
                return Ok(());
            }
        }
        Err(Error::NoFrames)
    }

    async fn reset_root(&mut self) -> Result<(), Error> {
        if rd(DEVCTL)? & 0x20 != 0 {
            return Err(Error::Unsupported); // low-speed USB has no bulk pipes
        }
        // USB 2.0 section 7.1.7.5 gives 50 ms for a root-port reset.
        // Enumeration waits for the device to recover after reset release.
        wr(POWER, 8)?;
        delay_ms(50).await;
        wr(POWER, 0)?;
        Ok(())
    }

    fn select(&self, address: u8, index: u8) -> Result<(), Error> {
        if self.busy {
            return Err(Error::Transfer);
        }
        wr(FADDR, address)?;
        wr(INDEX, index)
    }

    async fn packet(&mut self, packet: Packet) -> Result<(), Error> {
        let (reg, command) = packet.command();
        self.busy = true;
        wr(reg, command)?;
        let start = cycles();
        let mut retries = 15;
        loop {
            // Sample expiry before the CSR so a completion during preemption
            // takes precedence over a stale pending status.
            let expired = cycles().wrapping_sub(start) >= self.packet_ticks;
            let status = rd(reg)?;
            let pending_in = expired && matches!(packet, Packet::BulkIn) && status == 0x20;
            let status = match &mut self.bulk_in_probe {
                Some(probe) if pending_in => probe.observe(start).await?,
                _ => status,
            };
            match packet.progress(status, &mut retries) {
                Ok(Progress::Done) => {
                    if pending_in && let Some(probe) = &mut self.bulk_in_probe {
                        probe.late_packets = probe.late_packets.saturating_add(1);
                    }
                    self.busy = false;
                    return Ok(());
                }
                Err(error) => {
                    // An explicit controller error ends the packet. Clear
                    // EP0 before another setup, including stall recovery.
                    if matches!(
                        packet,
                        Packet::Setup | Packet::ControlIn | Packet::StatusIn | Packet::StatusOut
                    ) {
                        wr(CSR0, 0)?;
                    }
                    self.busy = false;
                    return Err(error);
                }
                Ok(Progress::Retry) if !expired => {
                    wr(reg, command)?;
                    self.packet_retries = self.packet_retries.saturating_add(1);
                }
                Ok(Progress::Pending | Progress::Retry) => {}
            }
            if expired {
                return Err(if self.connected() {
                    Error::PacketTimeout {
                        packet: packet.name(),
                        status,
                    }
                } else {
                    Error::Disconnected
                });
            }
            yield_once().await;
        }
    }

    pub(super) async fn control(
        &mut self,
        address: u8,
        setup: [u8; 8],
        packet_size: u8,
        data: &mut [u8],
    ) -> Result<usize, Error> {
        // USB 2.0 section 8.5.3. This host only sends no-data requests
        // and control reads. The status stage runs in the opposite direction.
        let length = usize::from(u16::from_le_bytes([setup[6], setup[7]]));
        if length != data.len()
            || (length != 0 && setup[0] & 0x80 == 0)
            || !matches!(packet_size, 8 | 16 | 32 | 64)
        {
            return Err(Error::Protocol);
        }
        self.select(address, 0)?;
        transmit(true, &setup)?;
        self.packet(Packet::Setup).await?;
        if data.is_empty() {
            self.packet(Packet::StatusIn).await?;
            let count = rd(COUNT)?;
            ssync();
            wr(CSR0, 0)?;
            if count != 0 {
                return Err(Error::Protocol);
            }
            return Ok(0);
        }
        let mut left = data;
        while !left.is_empty() {
            self.packet(Packet::ControlIn).await?;
            let count = rd(COUNT)?;
            let result = receive(true, left, usize::from(count));
            wr(CSR0, 0)?;
            result?;
            if count > packet_size {
                return Err(Error::Protocol);
            }
            left = &mut left[usize::from(count)..];
            if count < packet_size {
                break;
            }
        }
        // EP0 shares its count register with SETUP. The OUT status stage
        // is a zero-length packet even after an eight-byte SETUP.
        transmit(true, &[])?;
        self.packet(Packet::StatusOut).await?;
        Ok(length.wrapping_sub(left.len()))
    }

    pub(super) fn configure_input(&mut self, address: u8, input: u8) -> Result<(), Error> {
        self.address = address;
        self.select(address, 1)?;
        // The AC79 SDK programs MAXP to 0xff, even at full speed. The
        // bidirectional local endpoint uses independent remote pipe numbers.
        write(EP1_RX, bus_address(&raw const INPUT));
        wr(RX_MAX, 0xff)?;
        wr(RXCSR, 0x90)?; // clear data toggle and flush FIFO
        wr(RXCSR + 1, 0)?;
        wr(RX_TYPE, 0x20 | (input & 15))?;
        wr(RX_TYPE + 1, 0)?;
        Ok(())
    }

    pub(super) fn configure_output(&mut self, address: u8, output: u8) -> Result<(), Error> {
        self.address = address;
        self.select(address, 1)?;
        write(EP1_TX, bus_address(&raw const OUTPUT));
        wr(TX_MAX, 0xff)?;
        wr(TXCSR, 0x48)?;
        wr(TXCSR + 1, 0x20)?; // MODE, enable the TX half
        wr(TX_TYPE, 0x20 | (output & 15))?;
        wr(TX_TYPE + 1, 0)?;
        clear(CON0, 1 << 20);
        Ok(())
    }

    pub(super) async fn bulk_in(
        &mut self,
        data: &mut [u8],
        completed: &mut u32,
    ) -> Result<usize, Error> {
        self.select(self.address, 1)?;
        let length = data.len();
        let mut left = data;
        while !left.is_empty() {
            self.packet(Packet::BulkIn).await?;
            let count = u16::from_le_bytes([rd(COUNT)?, rd(COUNT + 1)?]);
            let result = receive(false, left, usize::from(count));
            wr(RXCSR, 0x10)?; // release *after* copying the completed packet
            result?;
            *completed = completed.saturating_add(u32::from(count));
            left = &mut left[usize::from(count)..];
            if usize::from(count) < MAX_PACKET {
                break;
            }
        }
        Ok(length.wrapping_sub(left.len()))
    }

    pub(super) async fn bulk_out(&mut self, data: &[u8], completed: &mut u32) -> Result<(), Error> {
        self.select(self.address, 1)?;
        // Even if every packet completes on its first poll, give the DAC
        // a turn between sectors. Keep the controller until the run ends.
        for (i, sector) in data.chunks(512).enumerate() {
            if i != 0 {
                yield_once().await;
            }
            for chunk in sector.chunks(MAX_PACKET) {
                transmit(false, chunk)?;
                self.packet(Packet::BulkOut).await?;
                // A timeout can leave the last packet's fate unknown.
                // Count only packets the controller actually retired.
                let bytes = u32::try_from(chunk.len()).map_err(|_| Error::Protocol)?;
                *completed = completed.saturating_add(bytes);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(all(feature = "usb-embassy", feature = "usb-host-write"))]
    #[test]
    fn timed_out_write_reports_only_the_retired_prefix() {
        use crate::{test_board::usb_device, usb::tests::USB};
        use core::{pin::pin, task::Poll};
        use embassy_futures::poll_once;

        let _usb = USB.lock().expect("exclusive test port");
        usb_device::start();
        write(CON0, 1 << 16); // The stick remains attached.
        let mut io = Controller {
            address: 1,
            packet_retries: 0,
            packet_ticks: Timers::CRYSTAL_HZ / 2,
            bulk_in_probe: None,
            busy: false,
        };
        let mut completed = 0;
        {
            let mut send = pin!(io.bulk_out(&[0; 512], &mut completed));
            assert!(poll_once(send.as_mut()).is_pending());
            usb_device::set(1, TXCSR, 0); // Retire packet one.
            // Leave packet two pending. Each TIMER4 read advances the
            // simulated clock by 1 ms. Bound the wait independently.
            let result = (0..600).find_map(|_| match poll_once(send.as_mut()) {
                Poll::Pending => None,
                Poll::Ready(result) => Some(result),
            });
            assert_eq!(
                result,
                Some(Err(Error::PacketTimeout {
                    packet: "BULK OUT",
                    status: 1
                }))
            );
        }
        assert_eq!(completed, 64);
        assert!(io.busy);
    }

    #[test]
    fn register_deadlines_preserve_operation_and_offset() {
        assert_eq!(
            rd(RXCSR),
            Err(Error::RegisterTimeout {
                register: RXCSR,
                write: false
            })
        );
        assert_eq!(
            wr(INDEX, 1),
            Err(Error::RegisterTimeout {
                register: INDEX,
                write: true
            })
        );
    }

    #[test]
    fn control_and_bulk_status_bits_depend_on_direction() {
        // IN completes with RxPktRdy, OUT when the hardware drains its FIFO.
        // A stall takes precedence even when the same CSR looks complete.
        let mut retries = 1;
        for phase in [Packet::ControlIn, Packet::StatusIn, Packet::BulkIn] {
            assert_eq!(phase.progress(0, &mut retries), Ok(Progress::Pending));
            assert_eq!(phase.progress(1, &mut retries), Ok(Progress::Done));
        }
        for phase in [Packet::Setup, Packet::StatusOut, Packet::BulkOut] {
            assert_eq!(phase.progress(2, &mut retries), Ok(Progress::Pending));
            assert_eq!(phase.progress(0, &mut retries), Ok(Progress::Done));
        }
        for (phase, status) in [
            (Packet::ControlIn, 5),
            (Packet::BulkIn, 0x41),
            (Packet::BulkOut, 0x20),
        ] {
            assert_eq!(phase.progress(status, &mut retries), Err(Error::Stall));
        }
    }

    #[test]
    fn only_transient_bulk_errors_consume_the_retry_budget() {
        let mut retries = 1;
        assert_eq!(
            Packet::BulkOut.progress(0x80, &mut retries),
            Ok(Progress::Retry)
        );
        assert_eq!(
            Packet::BulkOut.progress(4, &mut retries),
            Ok(Progress::Retry)
        );
        assert_eq!(
            Packet::BulkOut.progress(4, &mut retries),
            Err(Error::Transfer)
        );
        assert_eq!(
            Packet::BulkIn.progress(9, &mut retries),
            Err(Error::Transfer)
        );
    }

    #[test]
    fn oversized_packets_are_rejected_before_any_copy() {
        let mut slot = [0xa5; 65];
        assert_eq!(receive(false, &mut slot, 65), Err(Error::Protocol));
        assert_eq!(receive(true, &mut slot[..8], 9), Err(Error::Protocol));
        assert_eq!(transmit(false, &slot), Err(Error::Protocol));
        assert_eq!(slot, [0xa5; 65]);
    }
}

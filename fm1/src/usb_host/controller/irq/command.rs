//! One READ(10), eight sectors, one controller loan. Independent prior art
//! on this board is substatica's FLUTTER USB0 command state machine (see
//! the BSP README). The only destinations here are permanent BSP storage.
//! During the command INDEX remains 1. One service step can retire at most
//! one packet. No ISR has a reference or pointer to a future's destination.
#![forbid(unsafe_code)]

use super::super::{TX_ENABLE, TXCSR, transmit};
use super::*;
const INTR_TX: u8 = 2; // low byte, read to clear (as in usb_midi)
const _: () = assert!(BATCH == 4096 && MAX_PACKET == 64);

/// Observations in wrapping TIMER4 ticks. Subtract adjacent timestamps
/// with wrapping_sub. Only compare samples from one live attachment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommandSample {
    /// Command tag as submitted on the wire.
    pub tag: u32,
    /// Just before setting TxPktRdy for the CBW.
    pub submitted: u32,
    /// Just before requesting the first data packet.
    pub first_in: u32,
    /// Last data packet released, just before requesting status.
    pub data_end: u32,
    /// CSW released. Only meaningful when status is present.
    pub status_end: u32,
    /// Data bytes retired. This excludes both wrappers.
    pub bytes: usize,
    /// CBW retired by USB0 or its watchdog.
    pub sent: bool,
    /// A 13-byte CSW was received and released. This alone does not authorize delivery.
    pub received: bool,
    /// Bit 0 for CBW, bit 1 for CSW. Set on watchdog retirement.
    pub assisted: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    Plain,
    Cbw,
    Data,
    Csw,
    Received,
}

pub(super) struct Command {
    pub(super) step: Step,
    pub(super) tag: u32,
    pub(super) submitted: u32,
    first_in: u32,
    data_end: u32,
    pub(super) status_end: u32,
    pub(super) assisted: u8,
    // Private CPU storage. A full payload leaves no room in CONTROL.
    pub(super) status: [u8; 13],
}
impl Command {
    pub(super) const EMPTY: Self = Self {
        step: Step::Plain,
        tag: 0,
        submitted: 0,
        first_in: 0,
        data_end: 0,
        status_end: 0,
        assisted: 0,
        status: [0; 13],
    };
    pub(super) fn validate(&self, tag: u32, used: usize) -> Result<(), Error> {
        let csw = &self.status;
        if self.step != Step::Received
            || self.tag != tag
            || used != BATCH
            || &csw[..4] != b"USBS"
            || csw[4..8] != tag.to_le_bytes()
            || csw[8..12] != [0; 4]
        {
            return Err(Error::Protocol);
        }
        match csw[12] {
            0 => Ok(()),
            1 => Err(Error::CommandFailed),
            _ => Err(Error::Protocol),
        }
    }
}

pub(in crate::usb_host) fn sample() -> Option<CommandSample> {
    locked(|p| {
        let c = &p.command;
        (c.step != Step::Plain).then_some(CommandSample {
            tag: c.tag,
            submitted: c.submitted,
            first_in: c.first_in,
            data_end: c.data_end,
            status_end: c.status_end,
            bytes: p.used,
            sent: c.step != Step::Cbw,
            received: c.step == Step::Received,
            assisted: c.assisted,
        })
    })
}

// USB Mass Storage Bulk-Only Transport 1.0 sections 5.1 and 5.2.
// Generate all fields here. No arbitrary SCSI commands or data OUT.
fn wrapper(lba: u32, tag: u32) -> [u8; 31] {
    let mut cbw = [0; 31];
    cbw[..4].copy_from_slice(b"USBC");
    cbw[4..8].copy_from_slice(&tag.to_le_bytes());
    cbw[8..12].copy_from_slice(&4096u32.to_le_bytes());
    cbw[12] = 0x80;
    cbw[14] = 10;
    cbw[15] = 0x28;
    cbw[17..21].copy_from_slice(&lba.to_be_bytes());
    cbw[22..24].copy_from_slice(&8u16.to_be_bytes());
    cbw
}

impl Pump {
    pub(super) fn submit(&mut self, lba: u32, tag: u32) -> Result<(), Error> {
        if self.phase != Phase::Idle {
            return Err(Error::Protocol);
        }
        rd(INTR_TX)?;
        rd(INTR_RX)?;
        // Reject a busy FIFO or sticky terminal error before touching OUTPUT.
        if rd(TXCSR)? & 0xa7 != 0 || rd(RXCSR)? & 0x6d != 0 {
            return Err(Error::Protocol);
        }
        self.command = Command {
            step: Step::Cbw,
            tag,
            ..Command::EMPTY
        };
        self.used = 0;
        self.limit = BATCH;
        self.reissued = 0;
        self.ticks = Timers::CRYSTAL_HZ / 2;
        self.retries = 15;
        // transmit copies into OUTPUT and executes CSYNC before publishing
        // its address and count. No stack reference survives the call.
        transmit(None, &wrapper(lba, tag))?;
        wr(TX_ENABLE, EP1)?;
        set(CON0, SIEIE);
        csync();
        self.command.submitted = cycles();
        wr(TXCSR, 1)?;
        self.start = self.command.submitted;
        #[cfg(feature = "usb-command-bench")]
        self.gate_for_test();
        self.phase = Phase::Armed;
        Ok(())
    }

    #[inline(never)]
    pub(super) fn retire_cbw(&mut self, irq: bool) -> Result<Progress, Error> {
        ssync();
        if rd(INTR_TX)? & EP1 == 0 && irq {
            return Ok(Progress::Pending);
        }
        let expired = cycles().wrapping_sub(self.start) >= self.ticks;
        let status = rd(TXCSR)?;
        match Packet::BulkOut.progress(status, &mut self.retries)? {
            Progress::Done => {}
            _ if expired => {
                return Err(if read(CON0) & (3 << 16) == 0 {
                    Error::Disconnected
                } else {
                    Error::PacketTimeout {
                        packet: "CBW",
                        status,
                    }
                });
            }
            Progress::Retry => {
                // Same bytes, data toggle and deadline. No second publish.
                wr(TXCSR, 1)?;
                self.reissued = self.reissued.saturating_add(1);
                return Ok(Progress::Pending);
            }
            Progress::Pending => return Ok(Progress::Pending),
        }
        wr(TX_ENABLE, 0)?;
        rd(INTR_RX)?;
        if rd(RXCSR)? & 0x6d != 0 {
            return Err(Error::Protocol);
        }
        wr(RX_ENABLE, EP1)?;
        self.command.assisted = u8::from(!irq);
        self.command.step = Step::Data;
        self.command.first_in = cycles();
        self.request()?;
        Ok(Progress::Pending)
    }

    pub(super) fn request_csw(&mut self) -> Result<Progress, Error> {
        if self.used != BATCH {
            return Err(Error::Protocol);
        }
        self.command.step = Step::Csw;
        self.command.data_end = cycles();
        self.request()?;
        Ok(Progress::Pending)
    }

    #[inline(never)]
    pub(super) fn retire_csw(
        &mut self,
        irq: bool,
        count: usize,
        status: u8,
    ) -> Result<Progress, Error> {
        if self.used != BATCH || count != 13 || status & 0x20 != 0 {
            return Err(Error::Protocol);
        }
        super::super::receive(super::super::Rx::Input, &mut self.command.status, count)?;
        wr(RXCSR, 0x10)?;
        self.command.status_end = cycles();
        self.command.assisted |= u8::from(!irq) << 1;
        self.command.step = Step::Received;
        Ok(Progress::Done)
    }
}

impl Controller {
    pub(in crate::usb_host) async fn command8<'a>(
        &mut self,
        address: u8,
        lba: u32,
        tag: u32,
        dst: impl crate::usb_host::ReadDestination<'a>,
    ) -> Result<(), Error> {
        if self.ep0 != super::super::Rx::Input || self.bulk_in_probe.is_some() {
            return Err(Error::NotReady);
        }
        self.select(address, 1)?;
        self.busy = true;
        locked(|p| {
            let result = p.submit(lba, tag);
            if result.is_err() {
                // The TxPktRdy write may have reached the device. Revoke
                // before leaving the lock, even on register timeout.
                detach();
                csync();
            }
            result
        })?;
        wait().await?;
        let retries = locked(|p| {
            if p.phase != Phase::Done(Ok(())) {
                return Err(Error::Protocol);
            }
            p.command.validate(tag, p.used)?;
            #[cfg(feature = "usb-command-bench")]
            {
                p.clock.release(p.command.submitted, p.command.status_end);
                p.clock.assists = p
                    .clock
                    .assists
                    .saturating_add(p.command.assisted.count_ones());
            }
            Ok(p.reissued)
        })?;
        self.packet_retries = self.packet_retries.saturating_add(retries);
        // Every path validates the transport. Only the task can take
        // this one-shot destination. No callback, await or ISR access
        // between the decision and publication or discard.
        if let Some(buf) = dst.for_copy() {
            drain(buf.as_flattened_mut());
        }
        locked(|p| p.phase = Phase::Idle);
        self.busy = false;
        Ok(())
    }
}

#[cfg(kani)]
mod proofs;

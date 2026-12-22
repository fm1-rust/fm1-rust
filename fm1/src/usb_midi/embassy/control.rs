//! USB0 events, including events that interrupt an EP0 data stage.
//!
//! Embassy drives standard requests and dispatches class requests. The
//! peripheral handles status on DATAEND. SET_ADDRESS takes effect only
//! after the IN status packet has gone out at the previous address.

use super::*;
use hw::{COUNT, CSR0, INTR_RX, INTR_TX, INTR_USB, MAX_PACKET};
use usb::{EndpointDisabledError, Unsupported};

const RX_READY: u8 = 1;
const TX_READY: u8 = 2;
const SENT_STALL: u8 = 4;
const SETUP_END: u8 = 0x10;
const ACK_RX: u8 = 0x40;
const ACCEPT: u8 = ACK_RX | 8;
const REJECT: u8 = ACK_RX | 0x20;

impl State {
    fn suspension(&mut self, suspended: bool) -> hw::Result<Option<Event>> {
        if self.suspended == suspended {
            return Ok(None);
        }
        self.suspended = suspended;
        self.address = None;
        if suspended {
            self.ep0 = false;
            // A paused capture must not deliver its last frame after resume.
            // Preserve the bulk toggles across a genuine USB suspend.
            #[cfg(feature = "usb-audio-capture")]
            if self.enabled & Slot::Capture.bit() != 0 {
                self.enable_slot(Slot::Capture, true)?;
            }
            Ok(Some(Event::Suspend))
        } else {
            Ok(Some(Event::Resume))
        }
    }

    // INTR registers clear on read. Retain a simultaneous EP0 indication
    // until the reset has been delivered to Embassy. Other pipes use the
    // level of RXPKTRDY/TXPKTRDY, independent of the interrupt latch.
    fn sample(&mut self) -> hw::Result<Option<Event>> {
        let flags = rd(INTR_USB)?;
        let control = rd(INTR_TX)? & 1 != 0;
        let _ = rd(INTR_RX)?;
        if flags & hw::RESET != 0 {
            self.reset();
            hw::reset()?;
            self.ep0 = control;
            return Ok(Some(Event::Reset(Speed::Full)));
        }
        if flags & hw::DISCONNECT != 0 {
            self.lost();
            return Ok(Some(Event::PowerRemoved));
        }
        self.ep0 |= control;
        if flags & (hw::RESUME | hw::SUSPEND) != 0 {
            // A frame observed before the suspend interrupt is not evidence
            // that the bus has resumed. Sample a fresh baseline now.
            self.frame = hw::frame_number()?;
            self.sampled = cycles();
            self.advanced = self.sampled;
            return self.suspension(flags & hw::RESUME == 0);
        }

        // The AC791N may leave SOF pending after unplug. Use the advancing
        // 11-bit frame number just as the synchronous MIDI driver does.
        let now = cycles();
        let elapsed = now.wrapping_sub(self.sampled);
        if (self.enabled != 0 || self.suspended) && elapsed >= Timers::CRYSTAL_HZ / 100 {
            self.sampled = now;
            let frame = hw::frame_number()?;
            if frame != self.frame {
                self.frame = frame;
                self.advanced = now;
                return self.suspension(false);
            }
            if elapsed >= 2 * Timers::CRYSTAL_HZ {
                self.advanced = now;
            } else if now.wrapping_sub(self.advanced) >= Timers::CRYSTAL_HZ / 10 {
                return self.suspension(true);
            }
        }
        Ok(None)
    }

    fn next(&mut self) -> hw::Result<Option<Event>> {
        if let Some(event) = self.pending.take() {
            return Ok(Some(event));
        }
        match self.link {
            Link::Detached { since, delay } if cycles().wrapping_sub(since) >= delay => {
                self.link = Link::Powered;
                return Ok(Some(Event::PowerDetected));
            }
            Link::Lost => return Ok(Some(Event::PowerRemoved)),
            Link::Attached => {}
            _ => return Ok(None),
        }
        self.buffers.check();
        if let Some(event) = self.sample()? {
            return Ok(Some(event));
        }
        if self.suspended || !core::mem::take(&mut self.ep0) {
            return Ok(None);
        }
        wr(INDEX, 0)?;
        let csr = rd(CSR0)?;
        if csr & SETUP_END != 0 {
            wr(CSR0, 0x80)?;
            self.address = None;
        } else if let Some(address) = self.address.take() {
            wr(hw::FADDR, address)?;
        }
        if csr & SENT_STALL != 0 {
            wr(CSR0, 0)?;
        }
        if csr & RX_READY == 0 {
            return Ok(None);
        }
        let count = rd(COUNT)?;
        hw::check_packet_count("EP0 setup", u16::from(count));
        if count == 8 {
            let (setup, valid) = hw::setup(&mut self.buffers);
            if valid {
                // Leave RXPKTRDY set until we know which stage comes next.
                return Ok(Some(Event::Setup(setup)));
            }
        }
        wr(CSR0, REJECT)?;
        Ok(None)
    }

    // No Bus::poll runs during the data stage. Abort on a bus event or a
    // replacement SETUP, leaving that event for the next call to poll.
    fn control_status(&mut self) -> hw::Result<Option<u8>> {
        if !matches!(self.link, Link::Attached) || self.pending.is_some() {
            return Ok(None);
        }
        if let Some(event) = self.sample()? {
            self.pending = Some(event);
            return Ok(None);
        }
        wr(INDEX, 0)?;
        let csr = rd(CSR0)?;
        if csr & (SETUP_END | SENT_STALL) != 0 {
            self.ep0 = true;
            return Ok(None);
        }
        self.ep0 = false;
        Ok(Some(csr))
    }

    fn status(&mut self, command: u8, address: Option<u8>) -> hw::Result<()> {
        if self.control_status()?.is_some() {
            self.address = address;
            wr(CSR0, command)?;
        }
        Ok(())
    }
}

impl Bus<'_> {
    fn status(&mut self, command: u8, address: Option<u8>) {
        let mut state = self.0.borrow_mut();
        if state.status(command, address).is_err() {
            state.lost();
        }
    }

    // Select EP0 afresh on every poll. Class tasks use the same INDEX
    // register while we are waiting for the next token.
    async fn control<T>(
        &mut self,
        mut step: impl FnMut(&mut State, u8) -> hw::Result<Option<T>>,
    ) -> Result<T, EndpointDisabledError> {
        wait(|| {
            let mut state = self.0.borrow_mut();
            let result = state.control_status().and_then(|csr| match csr {
                Some(csr) => step(&mut state, csr).map(|r| r.map(Ok)),
                None => Ok(Some(Err(EndpointDisabledError))),
            });
            result.unwrap_or_else(|_| {
                state.lost();
                Some(Err(EndpointDisabledError))
            })
        })
        .await
    }
}

impl usb::Bus for Bus<'_> {
    async fn enable(&mut self) {
        let mut state = self.0.borrow_mut();
        if hw::attach().is_ok() {
            state.link = Link::Attached;
        } else {
            state.lost();
        }
    }

    async fn disable(&mut self) {
        let mut state = self.0.borrow_mut();
        let retry = matches!(state.link, Link::Lost);
        state.stop();
        if retry {
            state.link = Link::Detached {
                since: cycles(),
                delay: Timers::CRYSTAL_HZ / 4,
            };
        }
    }

    async fn poll(&mut self) -> Event {
        wait(|| {
            let mut state = self.0.borrow_mut();
            state.next().unwrap_or_else(|_| {
                state.lost();
                Some(Event::PowerRemoved)
            })
        })
        .await
    }

    fn control_max_packet_size(&self) -> usize {
        MAX_PACKET
    }

    async fn control_data_out(&mut self, buf: &mut [u8]) -> Result<usize, EndpointError> {
        self.control(|_, _| wr(CSR0, ACK_RX).map(Some)).await?;
        let mut used = 0;
        loop {
            let done = self
                .control(|state, csr| {
                    if csr & RX_READY == 0 {
                        return Ok(None);
                    }
                    let n = rd(COUNT)?;
                    hw::check_packet_count("EP0 data", u16::from(n));
                    let n = usize::from(n);
                    let (bytes, valid) = state.packet(hw::Endpoint::Control, n);
                    if !valid || n > buf.len().saturating_sub(used) {
                        wr(CSR0, REJECT)?;
                        return Ok(Some(Err(if valid {
                            EndpointError::BufferOverflow
                        } else {
                            EndpointError::Disabled
                        })));
                    }
                    buf[used..][..n].copy_from_slice(&bytes[..n]);
                    used = used.saturating_add(n);
                    let last = used == buf.len() || n < MAX_PACKET;
                    if !last {
                        wr(CSR0, ACK_RX)?;
                    }
                    // The final packet is acknowledged by accept/reject.
                    Ok(Some(Ok(last)))
                })
                .await??;
            if done {
                return Ok(used);
            }
        }
    }

    async fn control_data_in(
        &mut self,
        mut data: &[u8],
        needs_zlp: bool,
    ) -> Result<(), EndpointDisabledError> {
        let mut first = true;
        loop {
            let (packet, rest) = data.split_at(data.len().min(MAX_PACKET));
            let last = rest.is_empty() && (!needs_zlp || packet.len() < MAX_PACKET);
            self.control(|state, csr| {
                if first {
                    wr(CSR0, ACK_RX)?;
                } else if csr & RX_READY != 0 {
                    state.ep0 = true;
                    return Ok(Some(Err(EndpointDisabledError)));
                } else if csr & TX_READY != 0 {
                    return Ok(None);
                }
                hw::control_in(&mut state.buffers, packet, last)?;
                Ok(Some(Ok(())))
            })
            .await??;
            if last {
                return Ok(());
            }
            first = false;
            data = rest;
        }
    }

    async fn control_accept(&mut self) {
        self.status(ACCEPT, None);
    }
    async fn control_reject(&mut self) {
        self.status(REJECT, None);
    }
    async fn control_accept_set_address(&mut self, addr: u8) {
        self.status(ACCEPT, Some(addr));
    }

    async fn endpoint_set_enabled(&mut self, addr: EndpointAddress, enabled: bool) {
        let mut state = self.0.borrow_mut();
        if let Some(slot) = Slot::from_addr(addr)
            && state.enable_slot(slot, enabled).is_err()
        {
            state.lost();
        }
    }

    fn endpoint_is_enabled(&mut self, addr: EndpointAddress) -> bool {
        Slot::from_addr(addr).is_some_and(|slot| self.0.borrow().active(slot))
    }

    async fn endpoint_set_stalled(&mut self, addr: EndpointAddress, stalled: bool) {
        if let Some(slot) = Slot::from_addr(addr) {
            self.0.borrow_mut().stall(slot, stalled);
        }
    }

    fn endpoint_is_stalled(&mut self, addr: EndpointAddress) -> bool {
        Slot::from_addr(addr).is_some_and(|slot| self.0.borrow().stalled & slot.bit() != 0)
    }

    async fn remote_wakeup(&mut self) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
}

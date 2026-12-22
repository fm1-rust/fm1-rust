//! Packet transfers. Never lend an application buffer to USB0, even for
//! a single poll. A canceled IN can leave a packet queued in permanent
//! storage. The next writer must wait for that packet to retire.

use super::*;
use crate::usb::{RXCSR, TXCSR};

impl State {
    pub(super) fn packet(&mut self, ep: hw::Endpoint, n: usize) -> ([u8; copied::BLOCK], bool) {
        #[cfg(test)]
        if matches!(self.buffers, hw::Buffers::Direct) {
            return crate::test_board::usb_device::packet(n);
        }
        let hw::Buffers::Copied(engine) = &mut self.buffers else {
            unreachable!("Embassy requires copied DMA")
        };
        engine.packet(ep, n)
    }

    fn receive(&mut self, buf: &mut [u8]) -> hw::Result<Option<Result<usize, EndpointError>>> {
        wr(INDEX, 1)?;
        let csr = rd(RXCSR)?;
        if csr & 1 == 0 {
            return Ok(None);
        }
        let n = hw::rx_count()?;
        hw::check_packet_count("EP1 data", n);
        let n = usize::from(n);
        let (bytes, valid) = self.packet(hw::Endpoint::Out, n);
        hw::acknowledge_rx(csr)?;
        if !valid {
            // USB0 may already have ACKed this packet. Dropping bytes and
            // concatenating the next packet could splice two MSC commands.
            self.lost();
            return Ok(Some(Err(EndpointError::Disabled)));
        }
        let Some(dst) = buf.get_mut(..n) else {
            return Ok(Some(Err(EndpointError::BufferOverflow)));
        };
        dst.copy_from_slice(&bytes[..n]);
        Ok(Some(Ok(n)))
    }

    fn transmit(&mut self, slot: Slot, packet: &[u8], csr: u8) -> hw::Result<()> {
        let endpoint = match slot {
            Slot::Rx => unreachable!("OUT pipe"),
            Slot::Tx => hw::Endpoint::In,
            Slot::Notify => hw::Endpoint::Notify,
            #[cfg(feature = "usb-audio-capture")]
            Slot::Capture => {
                let mut padded = [0; super::super::capture::MAX_BYTES];
                padded[..packet.len()].copy_from_slice(packet);
                let Ok(n) = u8::try_from(packet.len()) else {
                    unreachable!("one audio packet");
                };
                return hw::publish_capture(&mut self.buffers, &padded, n);
            }
        };
        hw::publish(&mut self.buffers, endpoint, packet);
        wr(TXCSR, csr | 1)
    }
}

impl<const IN: bool> usb::Endpoint for Pipe<'_, IN> {
    fn info(&self) -> EndpointInfo {
        self.info
    }

    async fn wait_enabled(&mut self) {
        wait(|| self.is_enabled().then_some(())).await;
    }

    fn is_enabled(&self) -> bool {
        self.state.borrow().active(self.slot)
    }

    async fn set_stalled(&mut self, stalled: bool) {
        self.state.borrow_mut().stall(self.slot, stalled);
    }

    fn is_stalled(&self) -> bool {
        self.state.borrow().stalled & self.slot.bit() != 0
    }
}

impl<const IN: bool> Pipe<'_, IN> {
    async fn transfer<T>(
        &self,
        mut step: impl FnMut(&mut State) -> hw::Result<Option<Result<T, EndpointError>>>,
    ) -> Result<T, EndpointError> {
        // Deconfiguration and reconfiguration can both happen between
        // polls. Testing the enable bit alone would resume old requests.
        let index = self.slot as usize;
        let generation = self.state.borrow().generation[index];
        wait(|| {
            let mut state = self.state.borrow_mut();
            if state.enabled & self.slot.bit() == 0 || state.generation[index] != generation {
                return Some(Err(EndpointError::Disabled));
            }
            // Suspend preserves bulk FIFO contents and data toggles. Keep
            // the transfer cursor too, including any packet awaiting ACK.
            // EP4 is separately invalidated when its stream is suspended.
            if state.suspended || state.stalled & self.slot.bit() != 0 {
                return None;
            }
            step(&mut state).unwrap_or_else(|_| {
                state.lost();
                Some(Err(EndpointError::Disabled))
            })
        })
        .await
    }
}

impl usb::EndpointOut for Pipe<'_, false> {
    async fn read_transfer(&mut self, buf: &mut [u8]) -> Result<usize, EndpointError> {
        let mut used = 0;
        self.transfer(|state| {
            let Some(packet) = state.receive(&mut buf[used..])? else {
                return Ok(None);
            };
            let n = match packet {
                Ok(n) => n,
                Err(e) => return Ok(Some(Err(e))),
            };
            used = used.saturating_add(n);
            Ok((used == buf.len() || n < hw::MAX_PACKET).then_some(Ok(used)))
        })
        .await
    }
}

impl usb::EndpointIn for Pipe<'_, true> {
    async fn write_transfer(
        &mut self,
        mut buf: &[u8],
        needs_zlp: bool,
    ) -> Result<(), EndpointError> {
        let max = usize::from(self.info.max_packet_size);
        let iso = self.info.ep_type == EndpointType::Isochronous;
        if iso && buf.len() > max {
            return Err(EndpointError::BufferOverflow);
        }
        let index = u8::from(self.info.addr) & 0x7f;
        let mut last_queued = false;
        self.transfer(|state| {
            wr(INDEX, index)?;
            let csr = rd(TXCSR)?;
            if csr & 1 != 0 {
                return Ok(None);
            }
            // Report completion only after TXPKTRDY falls. This paces
            // capture and lets MSC safely detach after the eject reply.
            if last_queued {
                return Ok(Some(Ok(())));
            }
            let (packet, rest) = buf.split_at(buf.len().min(max));
            state.transmit(self.slot, packet, csr)?;
            last_queued = rest.is_empty() && (iso || !needs_zlp || packet.len() < max);
            buf = rest;
            Ok(None)
        })
        .await
    }
}

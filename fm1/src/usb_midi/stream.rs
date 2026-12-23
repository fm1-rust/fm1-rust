// SPDX-License-Identifier: MPL-2.0
//! Stereo recording over an Embassy USB device, using the FM-1 audio clock.
//!
//! Embassy USB 0.7's UAC1 source sizes packets in bytes. For 44,100 Hz
//! stereo PCM16 it reserves ceil(44,100 x 4 / 1000) + 4 = 181 bytes.
//! The FM-1 corrects clock drift in whole stereo frames. A 45-frame
//! interval plus one correction frame needs 46 x 4 = 184 bytes. Use
//! Embassy's interface builder to request that exact endpoint size.

#![forbid(unsafe_code)]

pub use super::capture::Writer;
use super::capture::{CaptureBuffer, MAX_BYTES, Stream};
use core::fmt;
use embassy_usb::{
    Builder, EndpointOptions,
    class::uac::terminal_type::TerminalType,
    descriptor::{SynchronizationType, UsageType},
    driver::{Driver, EndpointError, EndpointIn},
};

const AUDIO: u8 = 1;
const CONTROL: u8 = 1;
const STREAMING: u8 = 2;
const CS_INTERFACE: u8 = 0x24;
const CS_ENDPOINT: u8 = 0x25;

/// Add a fixed-rate UAC1 function and split its FIFO between the renderer
/// and the USB task. Pass the writer to the renderer and poll [`Source::run`]
/// alongside the USB device. This uses two interfaces and EP4 IN.
/// Once both halves are gone you can lend the same FIFO to a new
/// device. Only private CPU storage is borrowed. USB DMA always uses
/// the controller's permanent endpoint area.
///
/// # Panics
///
/// If the builder lacks descriptor space, interfaces, or the required
/// 184-byte, full-speed isochronous IN endpoint.
pub fn source<'d, 'a, D: Driver<'d>>(
    builder: &mut Builder<'d, D>,
    buffer: &'a mut CaptureBuffer,
) -> (Writer<'a>, Source<'a, D::EndpointIn>) {
    let mut function = builder.function(AUDIO, CONTROL, 0);
    let mut control = function.interface();

    // UAC1 4.3.1. Embassy assigns consecutive interfaces. The collection
    // names just our streaming interface, even when MIDI precedes audio.
    // The header and two terminal descriptors occupy 9 + 12 + 9 bytes.
    let number = u8::from(control.interface_number())
        .checked_add(1)
        .expect("no interface left for audio streaming");
    let mut ac = control.alt_setting(AUDIO, CONTROL, 0, None);
    ac.descriptor(CS_INTERFACE, &[1, 0, 1, 30, 0, 1, number]);

    // A stereo line input (terminal 1, front left and right) feeds the USB
    // streaming terminal (2) directly. There are no volume or mute controls.
    let [lo, hi] = u16::from(TerminalType::ExtLineConnector).to_le_bytes();
    ac.descriptor(CS_INTERFACE, &[2, 1, lo, hi, 0, 2, 3, 0, 0, 0]);
    let [lo, hi] = u16::from(TerminalType::UsbStreaming).to_le_bytes();
    ac.descriptor(CS_INTERFACE, &[3, 2, lo, hi, 0, 1, 0]);

    // UAC1 4.5.1. The default alternate uses no bandwidth. Selecting
    // alternate 1 enables capture from terminal 2 as Type I stereo PCM16.
    let mut audio = function.interface();
    audio.alt_setting(AUDIO, STREAMING, 0, None);
    let mut active = audio.alt_setting(AUDIO, STREAMING, 0, None);
    active.descriptor(CS_INTERFACE, &[1, 2, 1, 1, 0]);
    let [a, b, c, _] = 44_100_u32.to_le_bytes();
    active.descriptor(CS_INTERFACE, &[2, 1, 2, 2, 16, 1, a, b, c]);

    // UAC1 4.6.1. The producer's clock determines how many frames fit
    // each millisecond. There is no feedback endpoint or rate control.
    let endpoint = active.endpoint_isochronous_in(
        Some(0x84.into()),
        u16::try_from(MAX_BYTES).expect("UAC packet size fits wMaxPacketSize"),
        1,
        SynchronizationType::Asynchronous,
        UsageType::DataEndpoint,
        &[0, 0],
        EndpointOptions::new(),
    );
    active.descriptor(CS_ENDPOINT, &[1, 0, 0, 0, 0]);
    let (writer, stream) = buffer.split();
    (writer, Source { endpoint, stream })
}

/// Consumer of a [`CaptureBuffer`] attached to an isochronous IN endpoint.
pub struct Source<'a, E: EndpointIn> {
    endpoint: E,
    stream: Stream<'a>,
}

impl<E: EndpointIn> fmt::Debug for Source<'_, E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Source")
            .field("endpoint", &self.endpoint.info())
            .finish_non_exhaustive()
    }
}

// Closing the FIFO also invalidates a concurrent producer's pending write.
// Do this on cancellation as well as on a host-initiated close or reset.
struct Recording<'r, 'a>(&'r mut Stream<'a>);

impl Drop for Recording<'_, '_> {
    fn drop(&mut self) {
        self.0.select(false);
    }
}

impl<E: EndpointIn> Source<'_, E> {
    /// Send audio until the host closes the stream, then wait for it to
    /// reopen. Dropping this future closes the FIFO. Each new recording
    /// starts with silence until the renderer supplies fresh samples.
    ///
    /// The FM-1 driver completes each write after the host collects the
    /// packet. This keeps the DAC drift correction paced by USB frames.
    ///
    /// # Panics
    ///
    /// If the driver rejects a packet that fits the allocated endpoint.
    pub async fn run(&mut self) -> ! {
        let mut packet = [0; MAX_BYTES];
        loop {
            self.endpoint.wait_enabled().await;
            self.stream.select(true);
            let recording = Recording(&mut self.stream);
            loop {
                let len = recording.0.packet(crate::time::cycles(), &mut packet);
                let data = &packet[..usize::from(len)];
                match self.endpoint.write_transfer(data, false).await {
                    Ok(()) => {}
                    Err(EndpointError::Disabled) => break,
                    Err(error) => unreachable!("UAC endpoint rejected a bounded packet: {error}"),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate alloc;

    use self::alloc::vec::Vec;
    use super::*;
    use crate::usb_midi::embassy::Controller;
    use core::{
        cell::{Cell, RefCell},
        future::poll_fn,
        pin::pin,
        task::{Context, Poll, Waker},
    };
    use embassy_usb::{
        Config, EndpointInterval,
        class::midi::device::{MidiClass, MidiClassConfig},
        driver::{Endpoint, EndpointInfo, EndpointType},
    };
    use static_cell::ConstStaticCell;

    #[test]
    fn composite_capture_follows_midi_and_reserves_a_full_correction_frame() {
        static FIFO: ConstStaticCell<CaptureBuffer> = ConstStaticCell::new(CaptureBuffer::new());
        let mut controller = Controller::test_driver();
        let mut config = [0; 256];
        let mut bos = [0; 64];
        let mut control = [0; 64];
        let len = {
            let mut builder = Builder::new(
                controller.driver(),
                Config::new(0x1209, 1),
                &mut config,
                &mut bos,
                &mut [],
                &mut control,
            );
            let _midi = MidiClass::new(&mut builder, MidiClassConfig::default());
            let (_writer, _source) = source(&mut builder, FIFO.take());
            builder.build().buffer_usage().config_descriptor_used
        };
        assert_eq!(len, usize::from(u16::from_le_bytes([config[2], config[3]])));
        assert_eq!(config[4], 4);
        #[rustfmt::skip]
        let audio = [
            8, 11, 2, 2, 1, 1, 0, 0,                // IAD for AC 2 and AS 3
            9, 4, 2, 0, 0, 1, 1, 0, 0,
            9, 0x24, 1, 0, 1, 30, 0, 1, 3,         // Exactly one streaming interface
            12, 0x24, 2, 1, 3, 6, 0, 2, 3, 0, 0, 0,
            9, 0x24, 3, 2, 1, 1, 0, 1, 0,
            9, 4, 3, 0, 0, 1, 2, 0, 0,             // Closed
            9, 4, 3, 1, 1, 1, 2, 0, 0,             // Open
            7, 0x24, 1, 2, 1, 1, 0,
            11, 0x24, 2, 1, 2, 2, 16, 1, 0x44, 0xac, 0,
            9, 5, 0x84, 5, 184, 0, 1, 0, 0,        // Asynchronous EP4 IN
            7, 0x25, 1, 0, 0, 0, 0,
        ];
        assert!(config[..len].ends_with(&audio));
    }

    // Each manual poll models a host action. A packet remains pending
    // until the host collects it or disables its streaming interface.
    #[derive(Default)]
    struct Host {
        enabled: Cell<bool>,
        packet: RefCell<Vec<u8>>,
    }

    impl Endpoint for &Host {
        fn info(&self) -> EndpointInfo {
            EndpointInfo::new(
                0x84.into(),
                EndpointType::Isochronous,
                184,
                EndpointInterval::from_ms(1),
            )
        }

        async fn wait_enabled(&mut self) {
            poll_fn(|_| {
                if self.is_enabled() {
                    Poll::Ready(())
                } else {
                    Poll::Pending
                }
            })
            .await;
        }

        fn is_enabled(&self) -> bool {
            self.enabled.get()
        }

        async fn set_stalled(&mut self, _: bool) {}

        fn is_stalled(&self) -> bool {
            false
        }
    }

    impl EndpointIn for &Host {
        async fn write_transfer(&mut self, data: &[u8], zlp: bool) -> Result<(), EndpointError> {
            assert!(!zlp);
            assert!(self.is_enabled());
            assert!(data.len() <= usize::from(self.info().max_packet_size));
            assert!(self.packet.borrow().is_empty());
            self.packet.borrow_mut().extend_from_slice(data);
            poll_fn(|_| {
                if !self.is_enabled() {
                    self.packet.borrow_mut().clear();
                    Poll::Ready(Err(EndpointError::Disabled))
                } else if self.packet.borrow().is_empty() {
                    Poll::Ready(Ok(()))
                } else {
                    Poll::Pending
                }
            })
            .await
        }
    }

    #[test]
    fn rebuilding_the_device_cannot_replay_the_previous_recording() {
        let mut fifo = CaptureBuffer::new();
        let host = Host::default();
        host.enabled.set(true);
        let frames = [[0x123400, -256]; 384];
        {
            // Model a forgotten recording future by leaving the FIFO
            // selected without running the cancellation guard.
            let (mut writer, mut stream) = fifo.split();
            stream.select(true);
            assert_eq!(writer.write_q23(&frames), frames.len());
        }
        for _ in 0..2 {
            let (mut writer, stream) = fifo.split();
            assert_eq!(writer.write_q23(&frames), 0);
            let mut source = Source {
                endpoint: &host,
                stream,
            };
            let mut run = pin!(source.run());
            let mut cx = Context::from_waker(Waker::noop());
            assert!(run.as_mut().poll(&mut cx).is_pending());
            assert_eq!(host.packet.take(), [0; 176]);
            assert_eq!(writer.write_q23(&frames), frames.len());
        }
    }

    #[test]
    fn pump_tracks_host_polls_reopens_with_silence_and_closes_on_cancel() {
        static FIFO: ConstStaticCell<CaptureBuffer> = ConstStaticCell::new(CaptureBuffer::new());
        let (mut writer, stream) = FIFO.take().split();
        let host = Host::default();
        let mut source = Source {
            endpoint: &host,
            stream,
        };
        let frames = [[0x123400, -256]; 384];
        {
            let mut run = pin!(source.run());
            let mut cx = Context::from_waker(Waker::noop());
            let mut pump = || assert!(run.as_mut().poll(&mut cx).is_pending());
            pump();
            assert_eq!(writer.write_q23(&frames), 0);
            host.enabled.set(true);
            pump();
            assert_eq!(host.packet.borrow().as_slice(), &[0; 176]);

            // Keep the FIFO full. Phase first carries on packet 9, so the
            // high watermark takes that packet from 45 to 46 frames.
            for packet in 2..=9 {
                assert!(writer.write_q23(&frames) > 0);
                host.packet.borrow_mut().clear();
                pump();
                let data = host.packet.borrow();
                assert_eq!(data.len(), if packet == 9 { 184 } else { 180 });
                assert_eq!(data[..4], [0x34, 0x12, 0xff, 0xff]);
            }
            host.enabled.set(false);
            pump();
            assert_eq!(writer.write_q23(&frames), 0);
            host.enabled.set(true);
            pump();
            assert_eq!(host.packet.borrow().as_slice(), &[0; 176]);
            assert_eq!(writer.write_q23(&frames), frames.len());
        }
        assert_eq!(writer.write_q23(&frames), 0);
    }
}

// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Leo Kuroshita (@kurogedelic), Hügelton Instruments
//! Full-speed USB-MIDI 1.0 device with one bidirectional virtual cable.
//!
//! Move the board's USB port into one task. Enable `async-usb` to wait for USB0
//! interrupts, or call [`MidiDevice::poll`] about every millisecond. Both paths
//! receive and send complete four-byte event packets without an allocator.
//! Use [`UsbPort::try_into_midi`] when the instrument can run without USB.
//! The AC791N currently returns [`UsbError::DmaProtectionUnavailable`].

#[cfg(feature = "async-usb")]
mod asynchronous;
#[cfg(feature = "async-usb")]
pub use asynchronous::on_usb0_interrupt;
#[cfg(feature = "usb-audio-capture")]
mod capture;
mod control;
mod controller;
#[cfg(feature = "usb-embassy")]
pub mod embassy;
#[cfg(feature = "usb-embassy")]
pub mod export;
#[cfg(any(
    all(test, feature = "usb-host", feature = "usb-embassy"),
    all(kani, feature = "usb-host")
))]
pub(crate) mod fixtures;
#[cfg(all(
    kani,
    feature = "usb-host",
    feature = "firmware-update",
    feature = "usb-log"
))]
mod proofs;
#[cfg(all(feature = "usb-embassy", feature = "usb-audio-capture"))]
pub mod stream;
#[cfg(feature = "usb-audio-capture")]
pub use capture::{CaptureBuffer, CaptureWriter};
#[cfg(feature = "usb-midi-copy")]
mod copied;
#[cfg(feature = "usb-midi-copy")]
pub use copied::{CopyFault, CopyFaultKind, CopyStatus, copy_fault, copy_fault_status};
mod status;
mod sysex;
pub use sysex::{SysEx, SysExPackets, SysExTx};
#[cfg(feature = "usb-host")]
mod unplug;
#[cfg(feature = "firmware-update")]
pub mod update;
#[cfg(feature = "usb-window-probe")]
mod window;
pub use status::{ControlStall, EnumerationStage, UsbStatus};
#[cfg(feature = "usb-dma-probe")]
mod dma_probe;
#[cfg(feature = "usb-dma-probe")]
pub use dma_probe::{ProbeDisplay, ProbeProfile, ProbeReading};
#[cfg(feature = "usb-log")]
mod log;
use crate::time::{Timers, cycles};
pub use crate::usb::{RegisterTimeout, UsbPort};
use control::{Control, Interface, Reply};
use controller::{CSR0, INDEX, rd, wr};
use core::sync::atomic::{AtomicU32, Ordering};
#[cfg(feature = "usb-log")]
pub use log::{InvalidLogLine, UsbLog};

/// A USB-MIDI 1.0 event packet. Byte 0 contains the cable (high nibble,
/// zero for this device) and Code Index Number; bytes 1..=3 carry MIDI.
pub type EventPacket = [u8; 4];
/// Number of four-byte events that fit in one advertised 64-byte EP1 packet.
pub const MAX_EVENTS: usize = controller::MAX_PACKET / 4;
/// Caller-owned storage for events copied by [`MidiDevice::receive`].
/// USB0 writes to a separate DMA staging area maintained by the driver.
pub type PacketBuffer = [EventPacket; MAX_EVENTS];

// Services can outlive the driver and miss every poll while USB0 hosts a
// drive. Allocate from one sequence for the whole boot, even if the port
// was dropped and reclaimed. The USB0 claim serializes owners, so the
// counter only supplies identity and need not publish any buffer contents.
static EPOCH: AtomicU32 = AtomicU32::new(0);

fn next_epoch() -> u32 {
    EPOCH.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
}

/// Device descriptors supplied by the firmware. Strings use up to 31 UTF-16 code units each.
#[derive(Clone, Copy, Debug)]
pub struct Identity {
    /// USB vendor ID.
    pub vendor_id: u16,
    /// USB product ID allocated by the vendor.
    pub product_id: u16,
    /// Manufacturer string.
    pub manufacturer: &'static str,
    /// Product name shown by the host.
    pub product: &'static str,
}

/// Reason the BSP could not start a USB-MIDI device.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum UsbError {
    /// The BSP cannot guarantee USB0 receive DMA bounds and CPU ownership
    /// of the endpoint buffers on this board. USB remains detached.
    DmaProtectionUnavailable,
}

impl core::fmt::Display for UsbError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::DmaProtectionUnavailable => {
                f.write_str("USB0 receive DMA protection unavailable")
            }
        }
    }
}

impl core::error::Error for UsbError {}

/// An exclusive port whose owner has established the normal MIDI RX DMA contract.
/// It has no public fields and can be consumed once to start a MIDI device.
/// Dropping it unused releases the port without starting USB0.
#[derive(Debug)]
pub struct QualifiedMidiPort(UsbPort);

impl UsbPort {
    /// Start normal USB-MIDI with the board's receive DMA protection.
    /// Use [`Self::try_into_midi`] to continue running if protection is unavailable.
    ///
    /// # Panics
    /// Panics on the same startup error returned by [`Self::try_into_midi`],
    /// after detaching USB0. This is the current behavior on AC791N.
    #[must_use]
    #[track_caller]
    pub fn into_midi(self, identity: Identity) -> MidiDevice {
        self.try_into_midi(identity).expect("USB-MIDI startup")
    }

    /// Start normal USB-MIDI if the BSP can confine every receive write and
    /// establish exclusive CPU/device handoffs for the lifetime of the device,
    /// including resets and reconnects. The first attachment is deferred to
    /// USB service. No host qualification is required.
    ///
    /// # Errors
    /// Returns [`UsbError::DmaProtectionUnavailable`] on the current AC791N
    /// BSP. This detaches USB0 and releases the port without arming receive DMA.
    ///
    /// ```
    /// #![forbid(unsafe_code)]
    /// use fm1::{Board, usb_midi::{Identity, MidiDevice}};
    ///
    /// fn optional_midi(board: &Board, identity: Identity) -> Option<MidiDevice> {
    ///     board.take_usb()?.try_into_midi(identity).ok()
    /// }
    /// ```
    pub fn try_into_midi(self, _identity: Identity) -> Result<MidiDevice, UsbError> {
        // The bootloader may have left D+ asserted. Stop USB0 before releasing
        // the claim, without touching endpoint storage or scheduling attachment.
        controller::detach();
        controller::sync_tx();
        // USB0 crossed the tested WL82 write window on the black FM-1. The BSP
        // lacks an independent write bound and a verified endpoint handoff.
        // See docs/usb-dma/window.md.
        Err(UsbError::DmaProtectionUnavailable)
    }

    /// Start normal USB-MIDI on a qualified FM-1 using private CPU snapshots.
    /// USB owns its endpoint SRAM permanently. A second DMA engine copies
    /// payloads in both directions. Replacements may tear a packet.
    ///
    /// # Safety
    /// This interface assumes a genuine FM-1 running trusted board firmware.
    /// Board identity can be taken on trust. The following DMA properties
    /// must hold on the actual silicon and in the running firmware.
    ///
    /// From before startup through reset, suspend, reconnect, detach, and any
    /// outstanding activity after drop or forget, USB0 must restrict accesses
    /// to its programmed permanent endpoint areas. This build reserves 2048
    /// data bytes plus 16 guard bytes per receive area. EP1 IN may only read
    /// from its 68-byte area.
    /// USB0 may access those areas during a copy. Arbitration must preserve
    /// access confinement even when their contents tear. No other USB writes
    /// may reach Rust storage, including the copy descriptor and staging.
    ///
    /// Give CPU0 exclusive use of the WL82 memory-copy peripheral and its IRQ,
    /// initially idle. It must honor the four-word descriptor and its 68-byte
    /// payload or 16-byte guard length, order SRAM with CSYNC/SSYNC, and report fresh DONE only when all
    /// descriptor and payload accesses have retired. No other bus master or
    /// core may access private staging or the descriptor. Preserve these
    /// obligations across bootloader handoff and before any restart clears RAM.
    /// A failed copy permanently quarantines the storage for this boot.
    ///
    /// # Panics
    /// Detaches and panics if calibration, a guard or the copy engine fails,
    /// or if direct USB DMA already used the shared arenas in this boot.
    /// A reset is required to change between direct and copied DMA.
    ///
    /// ```compile_fail,E0133
    /// # use fm1::usb_midi::{Identity, UsbPort};
    /// fn start(port: UsbPort, id: Identity) {
    ///     let _ = port.into_midi_with_dma_copy(id);
    /// }
    /// ```
    #[cfg(feature = "usb-midi-copy")]
    #[must_use]
    pub unsafe fn into_midi_with_dma_copy(self, identity: Identity) -> MidiDevice {
        // SAFETY: the caller assigns and initially quiesces both peripherals,
        // provides bounded DMA and orders and retires each private copy.
        let engine = unsafe { copied::Engine::new() };
        // SAFETY: the boot mode latch dedicates these arenas to USB. No CPU payload
        // access conflicts with USB0. The caller supplies the bus contracts.
        unsafe { MidiDevice::detached(self, identity, controller::Buffers::Copied(engine)) }
    }

    /// Start USB MIDI and a class-compliant 44.1 kHz, 16-bit stereo audio input.
    /// Give the writer to the audio producer and service the device after each USB0
    /// interrupt (or poll faster than once per millisecond while capturing).
    /// Switching roles drops the capture stream. The writer can outlive USB0,
    /// so a later capture device needs another static buffer. For repeated
    /// capture sessions with a borrowed FIFO, see the Embassy `stream` module.
    ///
    /// # Safety
    /// Uphold the board and DMA contract of [`Self::into_midi_with_dma_copy`].
    /// In addition, EP4 IN must only read its dedicated permanent 192-byte
    /// allocation. The copy engine must also honor and retire 184-byte jobs.
    /// These obligations cover reset, suspend, detach and bootloader handoff.
    /// EP4 OUT is never advertised and its DMA address stays in the guarded RX arena.
    ///
    /// # Panics
    /// Has the same startup and bus fault behavior as [`Self::into_midi_with_dma_copy`].
    #[cfg(feature = "usb-audio-capture")]
    #[must_use]
    pub unsafe fn into_midi_with_audio_capture(
        self,
        identity: Identity,
        buffer: &'static mut CaptureBuffer,
    ) -> (MidiDevice, CaptureWriter) {
        // SAFETY: the caller supplies the copied-MIDI contract and EP4 read bounds.
        let mut device = unsafe { self.into_midi_with_dma_copy(identity) };
        let (writer, stream) = buffer.split();
        device.capture = Some(stream);
        (device, writer)
    }

    /// Qualify normal MIDI for a controlled bench setup. This only moves the
    /// owned port. The resulting [`QualifiedMidiPort`] can start USB later.
    ///
    /// # Safety
    /// Every USB0 RX store must land in its programmed data area (2048 bytes
    /// each for normal EP0 and EP1, 8192 in the stress build), including CRC,
    /// padding, rejected packets and stores without an interrupt. The trailing
    /// guard words belong to the CPU. A ready EP0 SETUP or EP1 prefix must
    /// remain stable until acknowledgement. USB0 must leave CPU-owned bytes
    /// alone while the CPU prepares a response, and old transfers must be
    /// quiescent before the storage is reused. These requirements start before
    /// enumeration and cover reset, suspend, reconnect and outstanding writes
    /// after detach.
    ///
    /// Safe code can hold this port through a cable change, start it later, or
    /// forget the active device. Keep the assurance valid for every such use.
    /// Restricting traffic through a controlled fixture requires control of
    /// the physical connection and the host stack throughout that interval.
    /// Standard enumeration and 64-byte bulk packetization alone cannot
    /// establish the controller's SRAM write bounds or ownership handoffs.
    ///
    /// ```compile_fail,E0133
    /// # use fm1::usb_midi::UsbPort;
    /// fn qualify(raw: UsbPort) {
    ///     let _port = raw.assume_midi_dma();
    /// }
    /// ```
    #[must_use]
    pub unsafe fn assume_midi_dma(self) -> QualifiedMidiPort {
        QualifiedMidiPort(self)
    }

    /// Start a timing diagnostic with separate EP1 OUT arenas. The MIDI profile
    /// uses the normal class descriptors and receive handling between trials.
    ///
    /// # Panics
    /// A changed staging guard retained from a previous session is fatal.
    ///
    /// # Safety
    /// The caller must uphold the receive DMA contract of [`Self::assume_midi_dma`]
    /// for all normal destinations and the probe's EP1 arena (2048 bytes for
    /// RXD3, 8192 for RXS1). With the stress image, an isolated fixture must
    /// finish its bounded EP1 traffic before the snapshot gate.
    /// On the qualified board, a gate and retarget must stop writes to the
    /// old EP1 destination within the three-millisecond drain used for capture
    /// and reuse. RXD3 uses one isochronous packet per transfer. RXS1's
    /// host submits at most 4096 payload bytes per acquisition.
    /// This stimulus limit bounds the experiment, subject to the board's
    /// behavior with retries, trailers and writes already in progress.
    ///
    /// ```compile_fail,E0133
    /// # use fm1::usb_midi::{Identity, ProbeProfile, UsbPort};
    /// fn arm_probe(port: UsbPort, id: Identity) {
    ///     let _device = port.into_dma_probe(id, ProbeProfile::Iso);
    /// }
    /// ```
    #[cfg(feature = "usb-dma-probe")]
    #[must_use]
    pub unsafe fn into_dma_probe(self, identity: Identity, profile: ProbeProfile) -> MidiDevice {
        // SAFETY: this constructor passes the full DMA obligation to its caller.
        // No endpoint is attached until a later service pass.
        let mut device = unsafe { self.assume_midi_dma() }.into_midi(identity);
        device.probe = Some(dma_probe::Probe::new(profile));
        device
    }
}

impl QualifiedMidiPort {
    /// Start the normal USB-MIDI device on the previously qualified port.
    /// The first service pass after 25 ms enables the D+ pull-up. The
    /// diagnostic alternate settings require a separate unsafe activation.
    ///
    /// # Panics
    /// A changed receive guard retained from a previous session is fatal.
    /// When built with `usb-midi-copy`, selecting direct DMA after copied DMA
    /// requires a fresh boot.
    ///
    /// ```
    /// use fm1::usb_midi::{Identity, MidiDevice, QualifiedMidiPort};
    ///
    /// fn start_instrument(port: QualifiedMidiPort, identity: Identity) -> MidiDevice {
    ///     port.into_midi(identity)
    /// }
    /// ```
    #[must_use]
    pub fn into_midi(self, identity: Identity) -> MidiDevice {
        // SAFETY: the consumed qualification covers all direct DMA accesses.
        unsafe { MidiDevice::detached(self.0, identity, controller::Buffers::Direct) }
    }
}

impl MidiDevice {
    /// # Safety
    /// The selected mode must be qualified at startup and for every future
    /// service, reset and drop. Direct requires exclusive CPU handoffs.
    /// Copied requires the caller's confinement and copy-retirement contract.
    unsafe fn detached(
        port: UsbPort,
        identity: Identity,
        mut buffers: controller::Buffers,
    ) -> Self {
        controller::detach();
        controller::sync_tx();
        buffers.init();
        Self {
            port: Some(port),
            buffers,
            #[cfg(feature = "usb-dma-probe")]
            probe: None,
            identity,
            #[cfg(feature = "usb-window-probe")]
            window: false,
            status: UsbStatus::default(),
            wait: Some((cycles(), Timers::CRYSTAL_HZ / 40)),
            control: Control::new(),
            #[cfg(feature = "usb-audio-capture")]
            capture: None,
            interface: Interface::default(),
            address: None,
            epoch: 0,
            suspended: false,
            rx_pending: false,
            frame: 0,
            frame_sample: 0,
            frame_changed: 0,
            #[cfg(feature = "usb-host")]
            unplug: unplug::Detector::default(),
        }
    }
}

/// One owned USB device. The owning task selects the indexed registers and
/// manages the endpoint buffers. Dropping the handle detaches the device.
#[derive(Debug)]
pub struct MidiDevice {
    // Only the consuming handoff can take this claim. Keep Drop active
    // so the controller always detaches before another role can start.
    port: Option<UsbPort>,
    buffers: controller::Buffers,
    #[cfg(feature = "usb-dma-probe")]
    probe: Option<dma_probe::Probe>,
    identity: Identity,
    #[cfg(feature = "usb-window-probe")]
    window: bool,
    status: UsbStatus,
    wait: Option<(u32, u32)>,
    control: Control,
    #[cfg(feature = "usb-audio-capture")]
    capture: Option<capture::Stream<'static>>,
    interface: Interface,
    address: Option<u8>,
    epoch: u32,
    suspended: bool,
    rx_pending: bool,
    frame: u16,
    frame_sample: u32,
    frame_changed: u32,
    #[cfg(feature = "usb-host")]
    unplug: unplug::Detector,
}

impl MidiDevice {
    /// Detach MIDI and return the still claimed USB0 port. For example,
    /// resume `UsbPort::probe` with the `usb-host` feature if a possible
    /// host never configured MIDI.
    /// Stop servicing USB interrupts before changing roles.
    ///
    /// This has the same DMA lifetime requirements as dropping the device.
    /// It does not clear a copy fault or permit changing the MIDI DMA mode.
    #[must_use]
    #[allow(
        clippy::missing_panics_doc,
        reason = "Only this consuming method can take the port from a live MIDI device."
    )]
    pub fn into_port(mut self) -> UsbPort {
        // The return value keeps the port claimed while Drop runs.
        self.port.take().expect("live MIDI device owns USB0")
    }

    /// Read the on-board display values without a host transaction.
    #[cfg(feature = "usb-dma-probe")]
    #[must_use]
    pub fn probe_display(&self) -> Option<ProbeDisplay> {
        self.probe
            .as_ref()
            .map(|p| p.display(self.session().is_some()))
    }

    /// On the MIDI diagnostic, arm a local three-second capture at the
    /// production RX_MAX. Captures the first ready packet or the quiet timeout.
    #[cfg(feature = "usb-dma-probe")]
    pub fn probe_listen(&mut self) {
        if self.session().is_none() || self.interface.out_halted {
            return;
        }
        if let Some(p) = &mut self.probe
            && p.profile == ProbeProfile::Midi
            && !p.active()
        {
            let token = p.next_token();
            self.rx_pending = false;
            if let Err(error) = p.arm(
                token,
                0xff,
                token.to_le_bytes()[0].wrapping_sub(1) & 1,
                None,
            ) {
                self.retry(error);
            }
        }
    }

    /// Run one bounded service pass. Attach, enumeration, suspend and cable
    /// reconnection progress even when the application has no MIDI to send.
    ///
    /// # Panics
    /// Detaches and panics on a changed receive guard or an oversized packet
    /// count observed on a normal endpoint.
    pub fn poll(&mut self) {
        if let Err(error) = self.service(true) {
            self.retry(error);
        }
    }

    /// Snapshot enumeration and controller timeouts for a local display or trace.
    /// Copies observations from normal USB service without touching the hardware.
    #[must_use]
    pub fn status(&self) -> UsbStatus {
        let mut status = self.status;
        if status.stage == EnumerationStage::Configured && self.suspended {
            status.stage = EnumerationStage::Suspended;
        }
        status
    }

    /// Identifies the current active host configuration. A reset, suspend or
    /// detected disconnect invalidates it. Release notes and discard queued
    /// events from the previous session when this value changes.
    ///
    /// Session numbers span driver replacements within a boot. Compare for
    /// equality only. Discard retained state before a full cycle of 2^32
    /// configuration and suspend transitions, or before restarting the board.
    #[must_use]
    pub fn session(&self) -> Option<u32> {
        (self.interface.configured && !self.suspended).then_some(self.epoch)
    }

    /// Receive up to 16 events from the host. Returns the initialized prefix.
    /// An empty slice means there is currently no transfer to deliver.
    ///
    /// # Panics
    /// A changed receive guard or a ready normal MIDI packet over 64 bytes
    /// is fatal before its payload is copied.
    pub fn receive<'a>(&mut self, buffer: &'a mut PacketBuffer) -> &'a [EventPacket] {
        #[cfg(feature = "usb-dma-probe")]
        if self
            .probe
            .as_ref()
            .is_some_and(|p| p.active() || p.profile != ProbeProfile::Midi)
        {
            return &[];
        }
        let mut n = 0;
        if self.session().is_some() && !self.interface.out_halted && self.rx_pending {
            self.buffers.check();
            self.rx_pending = false;
            match controller::receive(&mut self.buffers, buffer) {
                Ok(count) => n = count,
                Err(error) => self.retry(error),
            }
        }
        &buffer[..n]
    }

    /// Queue the longest prefix that fits in one bulk transfer. Retain and
    /// retry the suffix. Returns zero when disconnected or the endpoint is busy.
    ///
    /// # Panics
    /// A changed receive guard is fatal before queuing an IN transfer.
    #[must_use]
    pub fn send(&mut self, events: &[EventPacket]) -> usize {
        if self.session().is_none() || self.interface.in_halted {
            return 0;
        }
        self.buffers.check();
        match controller::send(&mut self.buffers, events) {
            Ok(n) => n,
            Err(error) => {
                self.retry(error);
                0
            }
        }
    }

    fn retry(&mut self, error: RegisterTimeout) {
        self.status.stage = EnumerationStage::Retry;
        self.status.retries = self.status.retries.saturating_add(1);
        self.status.last_timeout = Some(error);
        #[cfg(feature = "usb-dma-probe")]
        if let Some(p) = &mut self.probe {
            p.retries = p.retries.saturating_add(1);
        }
        controller::detach();
        self.bus_reset();
        self.wait = Some((cycles(), Timers::CRYSTAL_HZ / 4));
    }

    fn bus_reset(&mut self) {
        #[cfg(feature = "usb-host")]
        self.unplug.stop();
        #[cfg(feature = "usb-audio-capture")]
        if let Some(s) = &mut self.capture {
            s.select(false);
        }
        #[cfg(feature = "usb-dma-probe")]
        if let Some(p) = &mut self.probe {
            p.reset();
        }
        self.interface = Interface::default();
        self.rx_pending = false;
        self.suspended = false;
        self.control.sending = false;
        self.address = None;
    }

    fn service(&mut self, sample_frames: bool) -> controller::Result<()> {
        self.buffers.check();
        let now = cycles();
        if let Some((since, delay)) = self.wait {
            if now.wrapping_sub(since) < delay {
                return Ok(());
            }
            controller::attach()?;
            self.status.stage = EnumerationStage::Attached;
            #[cfg(feature = "usb-dma-probe")]
            if let Some(p) = &mut self.probe {
                p.stage = p.stage.max(1);
            }
            self.wait = None;
        }
        let flags = rd(controller::INTR_USB)?;
        // INTR_USB clears on read. Retain the indication even if a later
        // indexed access times out before the reset can be serviced.
        if flags & controller::RESET != 0 {
            self.status.resets = self.status.resets.saturating_add(1);
            self.status.stage = EnumerationStage::Reset;
        } else if flags & controller::DISCONNECT != 0 {
            self.status.stage = EnumerationStage::Disconnected;
        }
        let ep0 = rd(controller::INTR_TX)? & 1 != 0;
        let rx = rd(controller::INTR_RX)? & 2 != 0;
        if flags & (controller::RESET | controller::DISCONNECT) != 0 {
            self.bus_reset();
            controller::reset()?;
            if flags & controller::RESET == 0 {
                return Ok(()); // Endpoint flags from the disconnected host are stale.
            }
        }
        if flags & controller::SUSPEND != 0 {
            self.suspend(true)?;
            if sample_frames {
                self.frame = controller::frame_number()?;
            }
            self.frame_sample = now;
        }
        if flags & controller::RESUME != 0 {
            self.suspend(false)?;
        }
        self.rx_pending |= rx;
        #[cfg(feature = "usb-dma-probe")]
        let normal_midi = self.probe.is_none();
        #[cfg(not(feature = "usb-dma-probe"))]
        let normal_midi = true;
        if rx && normal_midi && self.interface.configured {
            controller::check_ready_midi_count()?;
        }
        if ep0 {
            self.endpoint_zero(now)?;
        }

        // The SOF pending bit can stay active with the cable out. Felucca
        // checks the 11-bit frame counter, which only advances with a host.
        let elapsed = now.wrapping_sub(self.frame_sample);
        if sample_frames && self.interface.configured && elapsed >= Timers::CRYSTAL_HZ / 100 {
            self.frame_sample = now;
            let frame = controller::frame_number()?;
            if frame != self.frame {
                self.frame = frame;
                self.frame_changed = now;
                self.suspend(false)?;
            } else if elapsed >= 2 * Timers::CRYSTAL_HZ {
                // Allow for the 2.048 s frame-counter wrap when sampling resumes after a gap.
                self.frame_changed = now;
            } else if now.wrapping_sub(self.frame_changed) >= Timers::CRYSTAL_HZ / 10 {
                self.suspend(true)?;
            }
        }
        #[cfg(feature = "usb-dma-probe")]
        if let Some(p) = &mut self.probe
            && p.active()
        {
            p.advance(cycles(), &mut self.rx_pending)?;
        }
        if self.suspended && self.rx_pending && !self.interface.out_halted {
            // A packet already in the FIFO belongs to the old session. Free
            // it without resetting the bulk endpoint's data toggle.
            controller::discard_rx()?;
            self.rx_pending = false;
        }
        #[cfg(feature = "usb-audio-capture")]
        if !self.suspended
            && let Some(s) = &mut self.capture
            && s.selected
        {
            controller::service_capture(s, &mut self.buffers, now)?;
        }
        Ok(())
    }

    fn suspend(&mut self, suspended: bool) -> controller::Result<()> {
        #[cfg(feature = "usb-host")]
        if !suspended {
            self.unplug.stop();
        }
        #[cfg(feature = "usb-audio-capture")]
        if self.suspended != suspended
            && let Some(s) = &mut self.capture
            && s.selected
        {
            s.restart(!suspended);
            controller::configure_capture(!suspended, self.interface.configured)?;
        }
        if suspended && !self.suspended {
            #[cfg(feature = "usb-dma-probe")]
            if let Some(p) = &mut self.probe {
                p.cancel()?;
            }
            self.epoch = next_epoch();
        }
        self.suspended = suspended;
        Ok(())
    }

    fn setup_reply(&mut self, setup: [u8; 8]) -> Reply {
        self.status.last_setup = Some(setup);
        if !matches!(
            self.status.stage,
            EnumerationStage::Addressed | EnumerationStage::Configured
        ) {
            self.status.stage = EnumerationStage::Setup;
        }
        #[cfg(feature = "usb-dma-probe")]
        if let Some(probe) = &mut self.probe {
            probe.stage = probe.stage.max(2);
            #[cfg(feature = "usb-window-probe")]
            if self.window && setup[0] & 0x60 == 0x40 {
                return window::request(&mut self.control, self.interface, probe.alt, setup);
            }
            if let Some(reply) =
                probe.request(&mut self.control, &self.identity, self.interface, setup)
            {
                return reply;
            }
        }
        #[cfg(feature = "usb-audio-capture")]
        if let Some(stream) = &self.capture
            && let Some(reply) =
                stream.request(&mut self.control, &self.identity, self.interface, setup)
        {
            return reply;
        }
        self.control.request(&self.identity, self.interface, setup)
    }

    fn stall_control(&mut self, reason: ControlStall) -> controller::Result<()> {
        wr(CSR0, 0x60)?;
        self.status.last_stall = Some(reason);
        Ok(())
    }

    fn endpoint_zero(&mut self, now: u32) -> controller::Result<()> {
        wr(INDEX, 0)?;
        let csr = rd(CSR0)?;
        if csr & 0x10 != 0 {
            wr(CSR0, 0x80)?; // SetupEnd: a new SETUP can already be waiting.
            self.control.sending = false;
            self.address = None;
        } else if let Some(address) = self.address.take() {
            // The host completed SET_ADDRESS's IN status stage at the old address.
            wr(controller::FADDR, address)?;
            self.status.stage = if address == 0 {
                EnumerationStage::Setup
            } else {
                EnumerationStage::Addressed
            };
            #[cfg(feature = "usb-dma-probe")]
            if let Some(p) = &mut self.probe {
                p.stage = p.stage.max(3);
            }
        }
        if csr & 4 != 0 {
            wr(CSR0, 0)?;
            self.control.sending = false;
        }
        if csr & 1 == 0 {
            if self.control.sending && csr & 2 == 0 {
                let (bytes, last) = self.control.chunk();
                controller::control_in(&mut self.buffers, bytes, last)?;
            }
            return Ok(());
        }
        let count = rd(controller::COUNT)?;
        controller::check_packet_count("EP0 byte count", u16::from(count));
        if count != 8 {
            return self.stall_control(ControlStall::ByteCount(count));
        }
        let (setup, valid) = controller::setup(&mut self.buffers);
        if !valid {
            return self.stall_control(ControlStall::Request(setup));
        }
        let requested = u16::from_le_bytes([setup[6], setup[7]]);
        self.control.sending = false;
        let reply = self.setup_reply(setup);
        match reply {
            Reply::Data(available) if requested != 0 => {
                wr(CSR0, 0x40)?;
                self.control.start(available, requested);
                let (bytes, last) = self.control.chunk();
                return controller::control_in(&mut self.buffers, bytes, last);
            }
            #[cfg(feature = "usb-window-probe")]
            Reply::WindowTrial { case, token } => {
                return window::run(case, token);
            }
            Reply::Address(address) => self.address = Some(address),
            Reply::Configure(configured) => {
                let enabled = configured;
                #[cfg(feature = "usb-dma-probe")]
                let enabled = if let Some(p) = &mut self.probe {
                    controller::probe::gate();
                    p.reset();
                    configured && p.endpoint_enabled()
                } else {
                    enabled
                };
                controller::configure(enabled)?;
                #[cfg(feature = "usb-audio-capture")]
                if let Some(s) = &mut self.capture {
                    s.select(false);
                    controller::configure_capture(false, enabled)?;
                }
                self.interface = Interface {
                    configured,
                    ..Interface::default()
                };
                self.epoch = next_epoch();
                self.rx_pending = false;
                #[cfg(feature = "usb-host")]
                self.unplug.stop();
                self.suspended = false;
                self.frame = controller::frame_number()?;
                self.frame_changed = now;
                self.frame_sample = now;
                wr(INDEX, 0)?;
            }
            #[cfg(feature = "usb-dma-probe")]
            Reply::Arm {
                token,
                max,
                flags,
                requested,
            } => {
                self.probe.as_mut().expect("diagnostic arm").arm(
                    token,
                    max,
                    flags,
                    Some(requested),
                )?;
                self.rx_pending = false;
                wr(INDEX, 0)?; // ARM selected EP1. EP0 owns the control status stage.
            }
            #[cfg(feature = "usb-dma-probe")]
            Reply::Alternate(alt) => {
                let p = self.probe.as_mut().expect("diagnostic alternate");
                controller::probe::gate();
                p.reset();
                p.alt = alt;
                controller::configure(alt != 0)?;
                self.rx_pending = false;
                self.interface.in_halted = false;
                self.interface.out_halted = false;
                wr(INDEX, 0)?;
            }
            #[cfg(feature = "usb-audio-capture")]
            Reply::CaptureAlternate(active) => {
                let stream = self.capture.as_mut().expect("capture descriptor selected");
                stream.select(active);
                controller::configure_capture(active, self.interface.configured)?;
                wr(INDEX, 0)?;
            }
            Reply::Halt { input, halted } => {
                #[cfg(feature = "usb-dma-probe")]
                if let Some(p) = &mut self.probe {
                    p.cancel()?;
                }
                controller::halt(input, halted)?;
                if input {
                    self.interface.in_halted = halted;
                } else {
                    self.interface.out_halted = halted;
                }
                wr(INDEX, 0)?;
            }
            Reply::Ack | Reply::Data(_) => {}
            Reply::Stall => return self.stall_control(ControlStall::Request(setup)),
        }
        wr(CSR0, 0x48)?; // ServicedRxPktRdy | DataEnd, status IN sent by hardware.
        if let Reply::Configure(configured) = reply {
            self.status.stage = if configured {
                EnumerationStage::Configured
            } else {
                EnumerationStage::Addressed
            };
        }
        #[cfg(feature = "usb-dma-probe")]
        if reply == Reply::Configure(true)
            && let Some(p) = &mut self.probe
        {
            p.stage = 4;
        }
        Ok(())
    }
}

impl Drop for MidiDevice {
    fn drop(&mut self) {
        #[cfg(feature = "usb-audio-capture")]
        if let Some(s) = &mut self.capture {
            s.select(false);
        }
        // Disabling USB0 requests detach. The activation contract also
        // covers outstanding writes before a later owner can reuse the buffers.
        controller::detach();
        controller::sync_tx();
    }
}

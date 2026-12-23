use super::*;

pub(in super::super) struct Fixture(RefCell<State>);

impl Controller {
    pub(in super::super) fn test_driver() -> Fixture {
        Fixture(RefCell::new(State::new(hw::Buffers::Direct)))
    }
}

impl Fixture {
    pub(in super::super) fn driver(&mut self) -> Driver<'_> {
        Driver::new(&self.0)
    }
}

use crate::{
    registers::read,
    test_board::usb_device as sie,
    usb::{EP0_CNT, EP1_CNT, FADDR, TXCSR, tests::USB},
};
use core::pin::pin;
use embassy_futures::poll_once;
use usb::{
    Bus as _, Driver as _, Endpoint as _, EndpointIn as _, EndpointInterval, EndpointOut as _,
};

fn ready<T>(f: impl Future<Output = T>) -> T {
    let Poll::Ready(value) = poll_once(f) else {
        unreachable!("operation must finish in one poll")
    };
    value
}

fn bulk() -> EndpointConfig {
    EndpointConfig::new(None, EndpointType::Bulk, 64, EndpointInterval::from_ms(0))
}

// Guarded by USB. This models packet contents and SIE behavior separately
// from the copy engine, whose hardware contract remains a bench assumption.
fn connected(f: &mut Fixture) -> (Bus<'_>, Pipe<'_, true>, Pipe<'_, false>) {
    sie::start();
    hw::init_rx_guards();
    let mut driver = f.driver();
    let tx = driver.alloc_endpoint_in(&bulk()).expect("TX");
    let rx = driver.alloc_endpoint_out(&bulk()).expect("RX");
    let mut bus = driver.start(64);
    ready(bus.enable());
    ready(bus.endpoint_set_enabled(tx.info().addr, true));
    ready(bus.endpoint_set_enabled(rx.info().addr, true));
    (bus, tx, rx)
}

fn setup(bytes: &[u8; 8], csr: u8) {
    hw::publish(&mut hw::Buffers::Direct, hw::Endpoint::Control, bytes);
    sie::set(0, hw::COUNT, 8);
    sie::set(0, hw::CSR0, csr);
    sie::set(0, hw::INTR_TX, 1);
}

#[test]
fn allocation_rejects_conflicts_without_consuming_another_slot() {
    let mut fixture = Controller::test_driver();
    let mut driver = fixture.driver();
    let mut cfg = bulk();
    cfg.addr = Some(Slot::Rx.address());
    assert!(driver.alloc_endpoint_in(&cfg).is_err());
    assert!(driver.alloc_endpoint_out(&cfg).is_ok());
    assert!(driver.alloc_endpoint_out(&bulk()).is_err());
    cfg.addr = None;
    cfg.max_packet_size = 512;
    assert!(driver.alloc_endpoint_in(&cfg).is_err());
    assert_eq!(
        driver.alloc_endpoint_in(&bulk()).expect("EP1").info().addr,
        Slot::Tx.address()
    );
    let notify = EndpointConfig::new(
        None,
        EndpointType::Interrupt,
        16,
        EndpointInterval::from_ms(255),
    );
    assert_eq!(
        driver.alloc_endpoint_in(&notify).expect("EP2").info().addr,
        Slot::Notify.address()
    );
}

#[test]
fn control_keeps_simultaneous_reset_setup_and_defers_the_address() {
    let _usb = USB.lock().expect("exclusive test port");
    let mut fixture = Controller::test_driver();
    let (mut bus, tx, rx) = connected(&mut fixture);
    let request = [0, 5, 42, 0, 0, 0, 0, 0];
    setup(&request, 1);
    sie::set(0, hw::INTR_USB, hw::RESET);
    assert!(matches!(ready(bus.poll()), Event::Reset(Speed::Full)));
    assert!(!tx.is_enabled() && !rx.is_enabled());
    assert!(matches!(ready(bus.poll()), Event::Setup(data) if data == request));
    ready(bus.control_accept_set_address(42));
    assert_eq!(rd(FADDR), Ok(0));
    sie::set(0, hw::INTR_TX, 1);
    assert!(poll_once(bus.poll()).is_pending());
    assert_eq!(rd(FADDR), Ok(42));
}

#[test]
fn setup_and_reset_can_interrupt_a_control_transfer() {
    let _usb = USB.lock().expect("exclusive test port");
    let mut fixture = Controller::test_driver();
    let (mut bus, _, _) = connected(&mut fixture);
    let request = [0x21, 32, 0, 0, 0, 0, 7, 0];
    {
        let mut send = pin!(bus.control_data_in(&[7; 128], false));
        assert!(poll_once(send.as_mut()).is_pending());
        assert_eq!(read(EP0_CNT), 64);
        setup(&request, 0x11);
        assert!(ready(send).is_err());
    }
    assert!(matches!(ready(bus.poll()), Event::Setup(data) if data == request));
    let mut dst = [0; 7];
    {
        let mut receive = pin!(bus.control_data_out(&mut dst));
        assert!(poll_once(receive.as_mut()).is_pending());
        sie::out(0, &[0, 194, 1, 0, 0, 0, 8], true);
        assert_eq!(ready(receive), Ok(7));
    }
    assert_eq!(dst, [0, 194, 1, 0, 0, 0, 8]);
    ready(bus.control_accept());
    {
        let mut receive = pin!(bus.control_data_out(&mut dst));
        assert!(poll_once(receive.as_mut()).is_pending());
        sie::set(0, hw::INTR_USB, hw::RESET);
        assert_eq!(ready(receive), Err(EndpointError::Disabled));
    }
    assert!(matches!(ready(bus.poll()), Event::Reset(Speed::Full)));
}

#[test]
fn suspend_preserves_the_queued_bulk_packet_cursor_and_zlp() {
    let _usb = USB.lock().expect("exclusive test port");
    let mut fixture = Controller::test_driver();
    let (mut bus, mut tx, _) = connected(&mut fixture);
    let mut send = pin!(tx.write_transfer(&[1; 128], true));
    assert!(poll_once(send.as_mut()).is_pending());
    assert_eq!(read(EP1_CNT), 64);
    sie::set(0, hw::INTR_USB, hw::SUSPEND);
    assert!(matches!(ready(bus.poll()), Event::Suspend));
    sie::set(1, TXCSR, 0);
    assert!(poll_once(send.as_mut()).is_pending());
    sie::set(0, hw::INTR_USB, hw::RESUME);
    assert!(matches!(ready(bus.poll()), Event::Resume));
    assert!(poll_once(send.as_mut()).is_pending());
    assert_eq!(read(EP1_CNT), 64);
    sie::set(1, TXCSR, 0);
    assert!(poll_once(send.as_mut()).is_pending());
    assert_eq!(read(EP1_CNT), 0);
    sie::set(1, TXCSR, 0);
    assert_eq!(ready(send), Ok(()));
}

#[test]
fn canceled_and_disabled_writes_cannot_overwrite_a_queued_packet() {
    let _usb = USB.lock().expect("exclusive test port");
    let mut fixture = Controller::test_driver();
    let (mut bus, mut tx, rx) = connected(&mut fixture);
    assert!(poll_once(tx.write_transfer(&[1; 13], false)).is_pending());
    let addr = tx.info().addr;
    let mut send = pin!(tx.write_transfer(&[2; 32], false));
    assert!(poll_once(send.as_mut()).is_pending());
    assert_eq!(read(EP1_CNT), 13);
    ready(bus.endpoint_set_enabled(addr, false));
    ready(bus.endpoint_set_enabled(addr, true));
    assert_eq!(ready(send), Err(EndpointError::Disabled));
    assert!(rx.is_enabled());
    ready(bus.endpoint_set_stalled(addr, true));
    assert!(bus.endpoint_is_stalled(addr));
    ready(bus.endpoint_set_stalled(addr, false));
    assert!(!bus.endpoint_is_stalled(addr));
}

#[test]
fn reads_stop_at_short_packets_and_reject_a_bad_copy() {
    let _usb = USB.lock().expect("exclusive test port");
    let mut fixture = Controller::test_driver();
    let (mut bus, tx, mut rx) = connected(&mut fixture);
    let mut buf = [0; 128];
    {
        let mut receive = pin!(rx.read_transfer(&mut buf));
        sie::out(1, &[1; 64], true);
        assert!(poll_once(receive.as_mut()).is_pending());
        sie::out(1, &[2; 3], true);
        assert_eq!(ready(receive), Ok(67));
    }
    assert_eq!(buf[..64], [1; 64]);
    assert_eq!(buf[64..67], [2; 3]);
    sie::out(1, &[], true);
    assert_eq!(ready(rx.read_transfer(&mut [])), Ok(0));
    sie::out(1, &[0; 8], true);
    assert_eq!(
        ready(rx.read_transfer(&mut buf[..7])),
        Err(EndpointError::BufferOverflow)
    );
    sie::out(1, &[0; 8], false);
    assert_eq!(
        ready(rx.read_transfer(&mut buf)),
        Err(EndpointError::Disabled)
    );
    assert!(!tx.is_enabled());
    assert!(matches!(ready(bus.poll()), Event::PowerRemoved));
}

#[test]
fn sie_timeout_invalidates_both_directions() {
    let _usb = USB.lock().expect("exclusive test port");
    let mut fixture = Controller::test_driver();
    let (mut bus, mut tx, rx) = connected(&mut fixture);
    sie::timeout();
    assert_eq!(
        ready(tx.write_transfer(&[1], false)),
        Err(EndpointError::Disabled)
    );
    assert!(!rx.is_enabled());
    assert!(matches!(ready(bus.poll()), Event::PowerRemoved));
}

fn start_device(task: &mut core::pin::Pin<&mut impl Future>) {
    // The detached driver waits for D+ to have been low for 25 ms. The
    // fixture advances TIMER4 by 1 ms per sample.
    for _ in 0..30 {
        assert!(poll_once(task.as_mut()).is_pending());
    }
    sie::set(0, hw::INTR_USB, hw::RESET);
    setup(&[0, 5, 7, 0, 0, 0, 0, 0], 1);
    assert!(poll_once(task.as_mut()).is_pending());
    sie::set(0, hw::INTR_TX, 1);
    assert!(poll_once(task.as_mut()).is_pending());
    assert_eq!(rd(FADDR), Ok(7));
    setup(&[0, 9, 1, 0, 0, 0, 0, 0], 1);
    assert!(poll_once(task.as_mut()).is_pending());
}

#[cfg(feature = "usb-audio-capture")]
#[test]
fn switching_classes_detaches_and_rebuilds_the_endpoint_map() {
    use super::super::{CaptureBuffer, stream};
    use embassy_usb::{
        Builder, Config,
        class::{cdc_acm::device as cdc, midi::device as midi, msc::device as msc},
    };

    let _usb = USB.lock().expect("exclusive test port");
    sie::start();
    hw::init_rx_guards();
    let mut controller = Controller::test_driver();
    let mut fifo = CaptureBuffer::new();

    // Reuse the same register bank, including any state left by the
    // previous class. Leave capture selected on the first detach.
    for extra in [
        Some(Slot::Capture),
        Some(Slot::Notify),
        None,
        Some(Slot::Capture),
    ] {
        {
            let (mut descriptors, mut bos, mut control) = ([0; 256], [0; 32], [0; 64]);
            let mut serial = cdc::State::new();
            let mut disk = msc::State::new();
            let mut builder = Builder::new(
                controller.driver(),
                Config::new(0x1209, 1),
                &mut descriptors,
                &mut bos,
                &mut [],
                &mut control,
            );
            match extra {
                Some(Slot::Capture) => {
                    let _midi =
                        midi::MidiClass::new(&mut builder, midi::MidiClassConfig::default());
                    let _audio = stream::source(&mut builder, &mut fifo);
                }
                Some(Slot::Notify) => {
                    let _cdc = cdc::CdcAcmClass::new(&mut builder, &mut serial, cdc::Config::new());
                }
                None => {
                    let _msc = msc::MscClass::new(&mut builder, &mut disk, msc::Config::new());
                }
                _ => unreachable!(),
            }
            let mut device = builder.build();
            let mut task = pin!(device.run());
            start_device(&mut task);
            assert_eq!(rd(RX_ENABLE), Ok(2));
            assert_eq!(
                rd(TX_ENABLE),
                Ok(if extra == Some(Slot::Notify) { 7 } else { 3 })
            );
            if extra == Some(Slot::Capture) {
                // SET_INTERFACE on the streaming interface after MIDI.
                setup(&[1, 11, 1, 0, 3, 0, 0, 0], 1);
                assert!(poll_once(task.as_mut()).is_pending());
                assert_eq!(rd(TX_ENABLE), Ok(0x13));
            }
        }
        assert_eq!(read(crate::usb::CON0), 0);
        assert_eq!(controller.0.borrow().enabled, 0);
    }
}

#[test]
fn cdc_line_coding_and_dtr_reach_the_embassy_class() {
    use embassy_usb::{Builder, Config, class::cdc_acm::device as cdc};
    let _usb = USB.lock().expect("exclusive test port");
    sie::start();
    hw::init_rx_guards();
    let mut controller = Controller::test_driver();
    let (mut descriptors, mut bos, mut control) = ([0; 128], [0; 32], [0; 64]);
    let mut state = cdc::State::new();
    let mut builder = Builder::new(
        controller.driver(),
        Config::new(0x1209, 1),
        &mut descriptors,
        &mut bos,
        &mut [],
        &mut control,
    );
    let serial = cdc::CdcAcmClass::new(&mut builder, &mut state, cdc::Config::new());
    let mut device = builder.build();
    let mut task = pin!(device.run());
    start_device(&mut task);
    assert_eq!(rd(TX_ENABLE), Ok(7));
    setup(&[0x21, 32, 0, 0, 0, 0, 7, 0], 1);
    assert!(poll_once(task.as_mut()).is_pending());
    sie::out(0, &[0, 194, 1, 0, 0, 0, 8], true);
    assert!(poll_once(task.as_mut()).is_pending());
    assert_eq!(
        serial.line_coding().expect("line coding").data_rate(),
        115200
    );
    setup(&[0x21, 34, 1, 0, 0, 0, 0, 0], 1);
    assert!(poll_once(task.as_mut()).is_pending());
    assert!(serial.dtr());
}

#[test]
fn msc_reads_a_sector_and_retires_status_before_eject() {
    use super::super::export::ExportVolume;
    use embassy_usb::{Builder, Config, class::msc::device as msc};
    let _usb = USB.lock().expect("exclusive test port");
    sie::start();
    hw::init_rx_guards();
    let mut controller = Controller::test_driver();
    let (mut descriptors, mut bos, mut control) = ([0; 64], [0; 32], [0; 64]);
    let mut state = msc::State::new();
    let mut cfg = Config::new(0x1209, 1);
    cfg.composite_with_iads = false;
    cfg.device_class = 0;
    cfg.device_sub_class = 0;
    cfg.device_protocol = 0;
    let mut builder = Builder::new(
        controller.driver(),
        cfg,
        &mut descriptors,
        &mut bos,
        &mut [],
        &mut control,
    );
    let mut class = msc::MscClass::new(&mut builder, &mut state, msc::Config::new());
    let mut device = builder.build();
    let mut task = pin!(device.run());
    start_device(&mut task);
    let mut volume = ExportVolume::new(b"info", b"log", b"preset").expect("volume");
    let mut sector = [0; 512];
    let mut storage = pin!(class.run(&mut volume, &mut sector));

    // READ(10), LBA 0, one sector. Each poll retires exactly one IN
    // packet, including the 13-byte command status wrapper.
    let mut command = [0; 31];
    command[..4].copy_from_slice(b"USBC");
    command[8..12].copy_from_slice(&512u32.to_le_bytes());
    command[12] = 0x80;
    command[14] = 10;
    command[15] = 0x28;
    command[23] = 1;
    sie::out(1, &command, true);
    for count in [64, 64, 64, 64, 64, 64, 64, 64, 13] {
        assert!(poll_once(storage.as_mut()).is_pending());
        assert_eq!(read(EP1_CNT), count);
        sie::set(1, TXCSR, 0);
    }
    assert!(poll_once(storage.as_mut()).is_pending());

    // START STOP UNIT, LoEj = 1, Start = 0.
    command[8..].fill(0);
    command[14] = 6;
    command[15] = 0x1b;
    command[19] = 2;
    sie::out(1, &command, true);
    assert!(poll_once(storage.as_mut()).is_pending());
    assert_eq!(read(EP1_CNT), 13);
    sie::set(1, TXCSR, 0);
    assert!(poll_once(storage.as_mut()).is_ready());
}

//! Host fixture for the chip entry points and registers touched by board startup.
//! Tests drive interrupt deliveries and SPI completions explicitly.
extern crate std;
use self::std::{
    collections::{BTreeMap, VecDeque},
    vec::Vec,
};
use super::*;
use core::cell::RefCell;
use embedded_hal::digital::{InputPin, OutputPin, StatefulOutputPin};
use registers::*;

#[derive(Default)]
pub(crate) struct Chip {
    #[cfg(feature = "bluetooth")]
    radio_trace: Option<RadioTrace>,
    #[cfg(feature = "bluetooth")]
    radio_ready: bool,
    #[cfg(feature = "bluetooth")]
    pub(crate) rf_spi_stall_on: Option<usize>,
    #[cfg(feature = "bluetooth")]
    pub(crate) rf_spi_stuck: bool,
    regs: BTreeMap<usize, u32>,
    timer2_writes: Vec<(usize, u32)>,
    ticks: u32,
    /// Override the TIMER4 increment when one driver poll reads it many times.
    pub(crate) timer_step: Option<u32>,
    usb_reply: Option<u8>,
    #[cfg(feature = "usb-host")]
    usb_trace: Option<Vec<(usize, u32)>>,
    #[cfg(feature = "usb-embassy")]
    usb_device: Option<usb_device::Sie>,
    p33_output: Vec<u8>,
    p33_input: VecDeque<u8>,
    p33_frame_start: usize,
    p33_busy_reads: usize,
    p33_stall_at: Option<usize>,
    p33_stall_from: Option<usize>,
    // TIMER4 count at the last supply step and its settling time in cycles.
    p33_settle: Option<(u32, u32)>,
    // When present, P33 commands act on these registers.
    p33_regs: Option<BTreeMap<u8, u8>>,
    spi_done: bool,
    dma_stuck: bool,
    preempt_until_after_spi_timeout: bool,
    #[cfg(feature = "async-display")]
    hold_irq_dma: bool,
    published: Option<(*const u8, usize)>,
    dma: Option<(*const u8, usize)>,
    transfers: Vec<(bool, Vec<u8>)>,
    #[cfg(feature = "m-card")]
    card: sd_card::Card,
    shifted: u16,
    gpio_trace: Option<Vec<(usize, u32)>>,
    latched: Vec<u16>,
    last_key_sample: Option<(u16, u32)>,
    /// Nonzero until a managed CPU1 worker is confirmed stopped.
    pub(crate) cpu1_live_reply: u32,
    /// Writes to the cache-way registers that still take effect.
    pub(crate) cache_way_writes: Option<u32>,
    /// A data-cache word with bits that always read as zero.
    pub(crate) cache_stuck: Option<(usize, u32)>,
}
impl Chip {
    fn complete_spi_dma(&mut self) {
        if let Some((ptr, len)) = self.dma.take() {
            #[cfg(feature = "m-card")]
            // SAFETY: The display tests serialize this permanent strip under
            // DISPLAY. CNT accepted only the published pointer and length.
            // The driver reserves it even if the card transfer timed out.
            if unsafe { self.card_dma(ptr, len) } {
                self.spi_done = true;
                return;
            }
            // SAFETY: the SPI stub records the driver's permanent SRAM strip and
            // transfer length. Display tests hold DISPLAY while the strip is live.
            let bytes = unsafe { core::slice::from_raw_parts(ptr, len) }.to_vec();
            self.transfers.push((true, bytes));
            self.spi_done = true;
        }
    }
}
std::thread_local! { static CHIP: RefCell<Chip> = RefCell::default(); }
// The registers are thread-local, but the real driver's DMA strip is shared.
static DISPLAY: std::sync::Mutex<()> = std::sync::Mutex::new(());
static POWER: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn display_port() -> display::DisplayPort {
    display::DisplayPort::new(gpio::PortC::split().display)
}

fn trace_gpio<T>(run: impl FnOnce() -> T) -> (T, Vec<(usize, u32)>) {
    CHIP.with_borrow_mut(|chip| chip.gpio_trace = Some(Vec::new()));
    let result = run();
    let trace = CHIP.with_borrow_mut(|chip| chip.gpio_trace.take().expect("GPIO writes"));
    (result, trace)
}

#[cfg(feature = "async-display")]
mod async_display;

#[cfg(feature = "usb-embassy")]
pub(crate) mod usb_device;

#[cfg(feature = "usb-host")]
mod usb_probe;

#[cfg(feature = "embedded-graphics")]
mod graphics;

#[cfg(feature = "m-card")]
mod sd_card;

pub(crate) fn complete_usb_on_timer_read(value: u8) {
    CHIP.with_borrow_mut(|chip| chip.usb_reply = Some(value));
}

pub(crate) fn read(addr: usize) -> u32 {
    CHIP.with_borrow_mut(|chip| match addr {
        #[cfg(feature = "bluetooth")]
        0x14028 if chip.rf_spi_stuck => 1 << 20,
        #[cfg(feature = "bluetooth")]
        0x11978 if chip.radio_ready => {
            // A detector transition at the first group's upper endpoint
            // and a ready filter let startup exercise its success path.
            let bank = (chip.regs[&0x11938] >> 19) & 0x7f;
            0x20 | (u32::from(bank != 15) << 18)
        }
        addr if addr == PA + IN => {
            // The PLAY switch can only pull PA6 low when its LED drive is blank.
            let raw = chip.regs.get(&addr).copied().unwrap_or(0);
            let drive = chip.regs.get(&(PA + OUT)).copied().unwrap_or(0);
            chip.last_key_sample = chip.latched.last().map(|&column| (column, drive));
            if drive & (1 << 10) != 0 {
                raw | (1 << 6)
            } else {
                raw
            }
        }
        0x10804 => {
            if core::mem::take(&mut chip.preempt_until_after_spi_timeout) {
                // The transfer completes while the CPU is preempted.
                chip.complete_spi_dma();
                chip.dma_stuck = false;
                // A higher-priority interrupt prevents the CPU from resuming for 51 ms.
                chip.ticks = chip.ticks.wrapping_add(51 * 24_000);
            }
            // Resolve the 100 us ramp steps in the supply model. Other
            // fixtures use a millisecond per TIMER4 sample.
            let step = if chip.p33_regs.is_some() { 240 } else { 24_000 };
            chip.ticks = chip.ticks.wrapping_add(chip.timer_step.unwrap_or(step));
            // Complete an outstanding SIE read while a millisecond elapses in an ISR.
            if chip.regs.get(&0x11804).is_some_and(|v| v & 0x4000 != 0)
                && let Some(value) = chip.usb_reply.take()
            {
                chip.regs.insert(0x11804, 0x8000 | u32::from(value));
            }
            chip.ticks
        }
        0x13e08 if chip.p33_busy_reads != 0 && chip.regs[&addr] & 1 != 0 => {
            chip.p33_busy_reads = chip.p33_busy_reads.saturating_sub(1);
            chip.regs[&addr] | 2
        }
        0x11d00 => {
            if !chip.dma_stuck {
                chip.complete_spi_dma();
            }
            chip.regs[&addr] | (u32::from(chip.spi_done) << 15)
        }
        // SPI1 BAUD is write-only. A session must remember its divider.
        0x11d04 => 0xdead_beef,
        _ => {
            let value = chip.regs.get(&addr).copied().unwrap_or_default();
            match chip.cache_stuck {
                Some((stuck, bits)) if stuck == addr => value & !bits,
                _ => value,
            }
        }
    })
}
pub(crate) fn with_chip<R>(f: impl FnOnce(&mut Chip) -> R) -> R {
    CHIP.with_borrow_mut(f)
}

#[cfg(feature = "bluetooth")]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RadioEvent {
    Write(usize, u32),
    WaitCycles(u32),
}

#[cfg(feature = "bluetooth")]
struct RadioTrace {
    events: Vec<RadioEvent>,
    check_pll: fn(u32),
}

#[cfg(feature = "bluetooth")]
pub(crate) fn record_radio_start(
    ready: bool,
    check_pll: fn(u32),
    start: impl FnOnce(),
) -> Vec<RadioEvent> {
    with_chip(|chip| {
        *chip = Chip::default();
        // Seed unrelated clock and path fields left by the bootloader.
        chip.regs.insert(0x10010, 0x5aa5_ffff);
        chip.regs.insert(0x14000, 0xa51f_0300);
        chip.radio_ready = ready;
        chip.radio_trace = Some(RadioTrace {
            events: Vec::new(),
            check_pll,
        });
    });
    start();
    with_chip(|chip| {
        chip.radio_ready = false;
        chip.radio_trace.take().expect("radio trace").events
    })
}

#[cfg(feature = "bluetooth")]
pub(crate) fn record_wait(span: u32) {
    with_chip(|chip| {
        if let Some(trace) = &mut chip.radio_trace {
            trace.events.push(RadioEvent::WaitCycles(span));
        }
    });
}

pub(crate) fn write(addr: usize, mut value: u32) {
    CHIP.with_borrow_mut(|chip| {
        #[cfg(feature = "usb-host")]
        if let Some(trace) = &mut chip.usb_trace {
            trace.push((addr, value));
        }

        // Count the falling edges of RF SPI_CONTROL bit 4. On the selected
        // command, the busy bit stays high even after the strobe ends.
        #[cfg(feature = "bluetooth")]
        if addr == 0x14028
            && let Some(left) = &mut chip.rf_spi_stall_on
            && value & 0x10 == 0
            && chip.regs.get(&addr).is_some_and(|old| old & 0x10 != 0)
        {
            *left = left.saturating_sub(1);
            if *left == 0 {
                chip.rf_spi_stuck = true;
            }
        }
        #[cfg(feature = "bluetooth")]
        if let Some(trace) = &mut chip.radio_trace {
            if addr == 0x2fc88 {
                // The radio can consume the PLL table as soon as we publish it.
                (trace.check_pll)(value);
            }
            trace.events.push(RadioEvent::Write(addr, value));
        }
        #[cfg(feature = "usb-embassy")]
        if addr == usb::CON1
            && let Some(sie) = &mut chip.usb_device
        {
            value = sie.command(value);
        }
        #[cfg(feature = "bluetooth")]
        if addr == 0x3101c {
            // Acknowledge a BBP command without simulating the RF front end.
            value &= !(1 << 17);
        }

        if matches!(addr, 0x01ee_e00c | 0x01ee_e010)
            && let Some(left) = &mut chip.cache_way_writes
        {
            if *left == 0 {
                return;
            }
            *left = left.saturating_sub(1);
        }

        if addr == 0x13e08 && value & 0x11 == 1 {
            if let Some((start, minimum)) = chip.p33_settle.take() {
                let elapsed = chip.ticks.wrapping_sub(start);
                assert!(
                    elapsed >= minimum,
                    "P33 supply step settled for {elapsed} cycles, expected at least {minimum}"
                );
            }
            // A retry selects P33 again, even after an incomplete command.
            chip.p33_frame_start = chip.p33_output.len();
        }

        if addr == 0x13e08 && value & 0x10 != 0 {
            assert_eq!(value & 0x101, 1, "P33 selected outside the RTC domain");
            let byte = chip.regs[&0x13e0c].to_le_bytes()[0];
            chip.p33_output.push(byte);
            value &= !0x10;
            let byte_count = chip.p33_output.len();
            if chip.p33_stall_at == Some(byte_count)
                || chip.p33_stall_from.is_some_and(|first| byte_count >= first)
            {
                value |= 2;
            }
            if let Some(reply) = chip.p33_input.pop_front() {
                chip.regs.insert(0x13e0c, u32::from(reply));
            }
            if let Some(p33) = &mut chip.p33_regs
                && let [command, address, data] = &chip.p33_output[chip.p33_frame_start..]
            {
                // The simulated counter advances even when disabled. Check
                // that the supply ramp can actually use TIMER4 for its delays.
                if *address == 0x06 {
                    assert_eq!(chip.regs.get(&0x10800), Some(&0x4009), "TIMER4 not running");
                }
                // Model a write taking effect even if the last byte times
                // out. A new attempt still has to respect that step's delay.
                chip.p33_settle = match (*command, *address, *data) {
                    (0, 0x06 | 0x09, _) => Some((chip.ticks, 2_400)),
                    (0x20, 0, 4 | 8) | (0x40, 0, 0xfb) => Some((chip.ticks, 24_000)),
                    _ => None,
                };
                let reg = p33.entry(*address).or_default();
                match command {
                    0x80 => {}
                    0x00 => *reg = *data,
                    0x20 => *reg |= data,
                    _ => {
                        assert_eq!(*command, 0x40, "unknown P33 command");
                        *reg &= data;
                    }
                }
                chip.regs.insert(0x13e0c, u32::from(*reg));
            }
        }

        if let Some(trace) = &mut chip.gpio_trace
            && (PA..PH + 0x40).contains(&addr)
        {
            trace.push((addr, value));
        }

        if addr == PA + OUT {
            let last = chip.regs.get(&addr).copied().unwrap_or_default();
            let rising = value & !last;
            if rising & 8 != 0 {
                chip.shifted = chip.shifted << 1 | u16::from(value & 16 != 0);
            }
            if rising & 2 != 0 {
                chip.latched.push(chip.shifted);
            }
        }

        if addr == PC + OUT && chip.dma.is_some() && chip.regs[&0x11d00] & 1 != 0 {
            // A timeout can release CS only after disabling the controller.
            assert_eq!(
                value & 0x180,
                chip.regs[&addr] & 0x180,
                "CS or DC changed during SPI1 DMA"
            );
        }

        if (0x10600..0x10610).contains(&addr) {
            chip.timer2_writes.push((addr, value));
        }

        if addr == 0x10600 {
            let pending = chip.regs.get(&addr).copied().unwrap_or_default() & (1 << 15);
            let clear = value & (1 << 14) != 0;
            value &= !0xc000;
            if !clear {
                value |= pending;
            }
        }

        if addr == 0x11d00 {
            if value & (1 << 14) != 0 {
                chip.spi_done = false;
            }
            value &= !((1 << 14) | (1 << 15));
        }

        if addr == 0x11d08 {
            assert!(!chip.spi_done, "stale DONE at SPI1 command");
            assert!(chip.dma.is_none(), "SPI1 command before DMA finished");
            assert_eq!(chip.regs[&0x11d00] & 0x2001, 1); // enabled, polling
            #[cfg(feature = "m-card")]
            if chip.card_session() {
                value = chip.card_byte(value);
                chip.spi_done = !chip.stall_release();
                chip.regs.insert(addr, value);
                return;
            }
            assert_eq!(chip.regs[&(PC + OUT)] & 0x180, 0); // CS and DC low
            chip.transfers.push((
                false,
                std::vec![u8::try_from(value).expect("8-bit SPI command")],
            ));
            chip.spi_done = true;
        }

        if addr == 0x11d0c {
            let (ptr, _) = chip.published.expect("publish before programming ADR");
            assert_eq!(value, bus_address(ptr));
        }

        if addr == 0x11d10 {
            // A stale completion must be acknowledged before arming DMA.
            // Clearing it here would hide a missing ACK in the driver.
            assert!(!chip.spi_done, "stale DONE at SPI1 DMA start");
            assert_ne!(chip.regs[&0x11d00] & 1, 0);
            let (ptr, len) = chip.published.take().expect("publish before writing CNT");
            assert_eq!(chip.regs[&0x11d0c], bus_address(ptr));
            assert_eq!(value as usize, len);
            assert!(chip.dma.replace((ptr, len)).is_none());
            #[cfg(feature = "m-card")]
            if chip.card_session() {
                chip.start_card_dma();
            }
            #[cfg(feature = "async-display")]
            if chip.hold_irq_dma && chip.regs[&0x11d00] & (1 << 13) != 0 {
                chip.dma_stuck = true;
            }
        }
        chip.regs.insert(addr, value);
    })
}

#[test]
fn p33_poll_budget_excludes_the_posted_read() {
    let _lock = POWER.lock().expect("P33 fixture");
    let mut power = Board::init().take_power().expect("exclusive P33 owner");
    const CON: usize = 0x13e08;
    const IDLE: u32 = 0x108;
    write(CON, IDLE);
    // A posted read followed by 0..1023 busy polls must still leave
    // room for a successful last poll. The next case must time out.
    for busy in 0..=1024 {
        CHIP.with_borrow_mut(|chip| chip.p33_busy_reads = 1 + busy);
        let result = power.supply_status().map(|_| ());
        if busy < 1024 {
            assert_eq!(result, Ok(()));
        } else {
            assert_eq!(result, Err(power::Error::Timeout));
        }
        assert_eq!(read(CON), IDLE);
    }
}

#[test]
fn p33_reads_only_status_registers_and_releases_the_bridge_after_timeout() {
    use crate::power::Error;
    const CON: usize = 0x13e08;
    const IDLE: u32 = 0x108; // An unrelated control bit and the original RTC bank.
    let _lock = POWER.lock().expect("P33 fixture");
    let board = Board::init();
    let mut power = board.take_power().expect("exclusive P33 owner");
    assert!(board.take_power().is_none());
    write(CON, IDLE);

    for bits in 0..8u8 {
        let (supply, enabled, full) = (bits & 4 != 0, bits & 2 != 0, bits & 1 != 0);
        CHIP.with_borrow_mut(|chip| {
            chip.p33_output.clear();
            chip.p33_input.extend([
                0,
                0,
                0xdf | (u8::from(supply) << 5),
                0,
                0,
                0xfe | u8::from(enabled),
                0,
                0,
                0xfe | u8::from(full),
            ]);
        });
        let status = power.supply_status().expect("P33 read");
        assert_eq!(
            (
                status.external_power,
                status.charger_enabled,
                status.charge_full
            ),
            (supply, enabled, full)
        );
        assert_eq!(status.is_charging(), supply && enabled && !full);
        CHIP.with_borrow(|chip| {
            assert_eq!(
                chip.p33_output,
                [0x80, 0xa1, 0x5e, 0x80, 0x1a, 0x5e, 0x80, 0x19, 0x5e]
            )
        });
        assert_eq!(read(CON), IDLE);
    }
    for byte in 1..=9 {
        CHIP.with_borrow_mut(|chip| {
            chip.p33_output.clear();
            chip.p33_stall_at = Some(byte);
        });
        assert_eq!(power.supply_status(), Err(Error::Timeout));
        CHIP.with_borrow(|chip| assert_eq!(chip.p33_output.len(), byte));
        assert_eq!(read(CON), IDLE);
    }
    for occupied in [IDLE | 1, IDLE | 2] {
        write(CON, occupied);
        assert_eq!(power.supply_status(), Err(Error::Busy));
        assert_eq!(read(CON), occupied);
    }
    write(CON, IDLE);
    CHIP.with_borrow_mut(|chip| chip.p33_stall_at = None);
    assert!(power.supply_status().is_ok());
    drop(power);
    assert!(board.take_power().is_some());
}

// P33 values left by m-bootloader on one FM-1.
fn boot_supplies() -> BTreeMap<u8, u8> {
    BTreeMap::from([
        (0x00, 0x77),
        (0x01, 0x60),
        (0x02, 0x18),
        (0x05, 0x47),
        (0x06, 0x03),
        (0x09, 0x0b),
        (0x16, 0x00),
    ])
}

// Expected settings after the V15 startup sequence used by Felucca.
fn configured_supplies() -> BTreeMap<u8, u8> {
    BTreeMap::from([
        (0x00, 0xfb),
        (0x01, 0x20),
        (0x02, 0x58),
        (0x05, 0x44),
        (0x06, 0x07),
        (0x07, 0xa5),
        (0x08, 0x96),
        (0x09, 0x0f),
        (0x16, 0x00),
        (0x74, 0xc0),
    ])
}

#[test]
fn board_startup_configures_supplies_and_retries_an_interrupted_ramp() {
    // Call the same startup path that hands out the radio. A direct call
    // to set_up_supplies would miss a board that skipped this step (#222).
    // Byte six completes the first write. Byte seven starts the next read.
    for (stall_at, attempts) in [(None, 1), (Some(6), 2), (Some(7), 2)] {
        CHIP.with_borrow_mut(|chip| {
            *chip = Chip {
                p33_regs: Some(boot_supplies()),
                p33_stall_at: stall_at,
                ..Chip::default()
            };
        });
        let board = Board::init();
        assert_eq!(
            board.supply_setup,
            power::SupplySetup::Complete { attempts }
        );
        CHIP.with_borrow(|chip| {
            assert_eq!(
                chip.p33_regs,
                Some(configured_supplies()),
                "stall at {stall_at:?}"
            );
        });
    }
}

#[test]
fn board_startup_limits_retries_and_resumes_the_ramp_after_reset() {
    CHIP.with_borrow_mut(|chip| {
        chip.p33_regs = Some(boot_supplies());
        chip.p33_stall_from = Some(7);
    });
    let board = Board::init();
    assert_eq!(
        board.supply_setup,
        power::SupplySetup::Failed(power::Error::Timeout)
    );
    CHIP.with_borrow_mut(|chip| {
        // The first increment took effect. The next read and both retries
        // timed out on their first byte. The bridge must be deselected.
        assert_eq!(chip.p33_output, [0x80, 6, 0x5e, 0, 6, 4, 0x80, 0x80, 0x80]);
        assert_eq!(chip.regs[&0x13e08], 0);
        let retained = chip.p33_regs.take().expect("P33 registers");
        assert_eq!(retained[&0x06], 4);
        *chip = Chip {
            p33_regs: Some(retained),
            ..Chip::default()
        };
    });
    let board = Board::init();
    assert_eq!(
        board.supply_setup,
        power::SupplySetup::Complete { attempts: 1 }
    );
    CHIP.with_borrow(|chip| assert_eq!(chip.p33_regs, Some(configured_supplies())));
}

#[test]
fn board_startup_reports_a_busy_bridge_without_disturbing_it() {
    const CON: usize = 0x13e08;
    for occupied in [1, 2] {
        write(CON, occupied);
        let board = Board::init();
        assert_eq!(read(CON), occupied);
        write(CON, 0);
        assert_eq!(
            board.supply_setup,
            power::SupplySetup::Failed(power::Error::Busy)
        );
        CHIP.with_borrow(|chip| assert!(chip.p33_output.is_empty()));
    }
}

#[test]
fn board_startup_finishes_a_regulator_switch_interrupted_by_reset() {
    // The converter starts before the linear regulator stops. A reset
    // between the two writes can leave both enabled in the P33 domain.
    let mut retained = boot_supplies();
    retained.insert(0x06, 7);
    retained.insert(0x09, 15);
    retained.insert(0x00, 0x77 | (1 << 3));
    CHIP.with_borrow_mut(|chip| chip.p33_regs = Some(retained));
    let board = Board::init();
    assert_eq!(
        board.supply_setup,
        power::SupplySetup::Complete { attempts: 1 }
    );
    CHIP.with_borrow(|chip| assert_eq!(chip.p33_regs, Some(configured_supplies())));
}

#[test]
fn supplies_reach_the_stock_levels_and_recover_from_a_failed_transfer() {
    use crate::power::Error;
    let _lock = POWER.lock().expect("P33 fixture");
    let _board = Board::init();
    let stock = configured_supplies();
    let start = |stall_at| {
        CHIP.with_borrow_mut(|chip| {
            chip.p33_output.clear();
            chip.p33_input.clear();
            chip.p33_stall_at = stall_at;
            chip.p33_regs = Some(boot_supplies());
        });
    };
    let regs = || CHIP.with_borrow(|chip| chip.p33_regs.clone().expect("P33 registers"));
    let sent = || CHIP.with_borrow(|chip| chip.p33_output.clone());
    let writes = |address| {
        sent()
            .chunks(3)
            .filter(|c| c[0] != 0x80 && c[1] == address)
            .map(|c| (c[0], c[2]))
            .collect::<Vec<_>>()
    };

    start(None);
    power::set_up_supplies().expect("P33");
    assert_eq!(regs(), stock);
    let count = sent().len();
    // One level at a time, and the converter starts before the regulator stops.
    assert_eq!(writes(0x06), [(0, 4), (0, 5), (0, 6), (0, 7)]);
    assert_eq!(writes(0x09), [(0, 12), (0, 13), (0, 14), (0, 15)]);
    assert_eq!(
        writes(0x00),
        [(0x20, 4), (0x20, 8), (0x40, !4), (0x20, 0x80)]
    );

    // Lose each byte in turn. The next attempt must finish the job.
    for byte in 1..=count {
        start(Some(byte));
        assert_eq!(power::set_up_supplies(), Err(Error::Timeout));
        CHIP.with_borrow_mut(|chip| {
            chip.p33_output.clear();
            chip.p33_stall_at = None;
        });
        power::set_up_supplies().expect("second attempt");
        assert_eq!(regs(), stock);
    }

    // With the supplies already up, neither the levels nor the regulator move.
    CHIP.with_borrow_mut(|chip| chip.p33_output.clear());
    power::set_up_supplies().expect("settled");
    assert_eq!(regs(), stock);
    assert_eq!((writes(0x06), writes(0x09)), (Vec::new(), Vec::new()));
    assert_eq!(writes(0x00), [(0x20, 0x80)]);
}

#[test]
fn watchdog_commands_and_boot_reset_flags() {
    use crate::power::{Error, WatchdogTimeout};
    let _lock = POWER.lock().expect("P33 fixture");
    let board = Board::init();
    let mut power = board.take_power().expect("P33");
    const CON: usize = 0x13e08;
    const IDLE: u32 = 0x108;
    write(CON, IDLE);
    write(0x100c0, 0x8000_0000);
    CHIP.with_borrow_mut(|chip| chip.p33_input.extend([0, 0, 0x85]));
    power::snapshot_reset_cause();
    let cause = power.reset_cause();
    assert_eq!(cause.p33, Some(0x85));
    assert_eq!(cause.system, 0x8000_0000);
    assert_eq!(cause.power_on(), Some(true));
    assert_eq!(cause.watchdog(), Some(true));
    assert_eq!(cause.software(), Some(false));
    // A later peripheral write or a new handle cannot change the boot snapshot.
    write(0x100c0, 1 << 5);
    drop(power);
    power = board.take_power().expect("reclaim P33");
    assert_eq!(power.reset_cause(), cause);
    for (timeout, selector) in [
        (WatchdogTimeout::Sec1, 0xa),
        (WatchdogTimeout::Sec2, 0xb),
        (WatchdogTimeout::Sec4, 0xc),
        (WatchdogTimeout::Sec8, 0xd),
        (WatchdogTimeout::Sec16, 0xe),
        (WatchdogTimeout::Sec32, 0xf),
    ] {
        CHIP.with_borrow_mut(|chip| chip.p33_output.clear());
        power.arm_watchdog(timeout).expect("arm");
        power.feed_watchdog().expect("feed");
        power.disarm_watchdog().expect("disarm");
        power::request_chip_reset().expect("chip reset command");
        CHIP.with_borrow(|chip| {
            assert_eq!(
                chip.p33_output,
                [
                    0,
                    0x80,
                    0,
                    0x40,
                    0x17,
                    0xbf,
                    0,
                    0x80,
                    selector | 0x40,
                    0x20,
                    0x80,
                    0x10,
                    0x20,
                    0x80,
                    0x40,
                    0,
                    0x80,
                    0,
                    0x20,
                    0xa0,
                    0x10,
                ]
            )
        });
        assert_eq!(read(CON), IDLE);
    }
    for byte in 1..=12 {
        CHIP.with_borrow_mut(|chip| {
            chip.p33_output.clear();
            chip.p33_stall_at = Some(byte);
        });
        assert_eq!(
            power.arm_watchdog(WatchdogTimeout::Sec1),
            Err(Error::Timeout)
        );
        CHIP.with_borrow(|chip| assert_eq!(chip.p33_output.len(), byte));
        assert_eq!(read(CON), IDLE);
    }
    write(CON, IDLE | 1);
    assert_eq!(power.feed_watchdog(), Err(Error::Busy));
    power::snapshot_reset_cause();
    let cause = power.reset_cause();
    assert_eq!(cause.p33, None);
    assert_eq!(cause.power_on(), None);
    assert_eq!(cause.watchdog(), None);
    assert_eq!(cause.software(), Some(true));
    write(0x100c0, 0);
    power::snapshot_reset_cause();
    assert_eq!(power.reset_cause().software(), None);
    write(CON, IDLE);
    CHIP.with_borrow_mut(|chip| {
        chip.p33_stall_at = None;
        chip.p33_input.extend([0, 0, 0x44]);
    });
    power::snapshot_reset_cause();
    let cause = power.reset_cause();
    assert_eq!(
        (cause.software(), cause.watchdog()),
        (Some(true), Some(true))
    );
}
#[cfg(feature = "bluetooth")]
#[unsafe(no_mangle)]
extern "C" fn fm1_irq_save() -> u32 {
    // The SRAM burst must restore this value through fm1_set_icfg.
    0x300
}
#[unsafe(no_mangle)]
extern "C" fn fm1_set_icfg(value: u32) {
    assert_eq!(value, 0x300);
}
#[unsafe(no_mangle)]
extern "C" fn fm1_timer5_isr() {
    time::rust_timer5_tick();
}
/// # Safety
/// Hold the display test lock. Until the mock finishes or discards the
/// transfer, reserve the `n` bytes at `p` for initialized reads (TX) or
/// exclusive writes (RX).
#[unsafe(no_mangle)]
unsafe extern "C" fn fm1_dma_publish(p: *const u8, n: u32) {
    CHIP.with_borrow_mut(|chip| {
        if cfg!(feature = "m-card") && chip.regs[&0x11d00] & 8 != 0 {
            assert_ne!(chip.regs[&(PC + OUT)] & 0x80, 0); // card selected
            assert_ne!(chip.regs[&(PC + DIR)] & 0x100, 0); // PC8 is an input
        } else {
            assert_eq!(chip.regs[&(PC + OUT)] & 0x180, 0x100); // CS low, DC high
        }
        assert!((1..=3_840).contains(&n), "SPI1 strip length");
        assert_eq!(p.addr() % 4, 0, "SPI1 strip alignment");
        // Require an ADR write for each transfer, even with the same strip.
        chip.regs.remove(&0x11d0c);
        assert!(chip.published.replace((p, n as usize)).is_none());
    })
}

#[test]
fn timer_startup_replaces_retained_counter_and_tick_settings() {
    CHIP.with_borrow_mut(|chip| {
        for addr in [0x10800, 0x10804, 0x10808, 0x10900, 0x10904, 0x10908] {
            chip.regs.insert(addr, 0xdead_beef);
        }
    });
    let board = Board::init();
    CHIP.with_borrow(|chip| {
        let timer = |base| {
            (
                chip.regs[&base],
                chip.regs[&(base + 4)],
                chip.regs[&(base + 8)],
            )
        };
        assert_eq!(timer(0x10800), (0x4009, 0, u32::MAX));
        assert_eq!(timer(0x10900), (0x4019, 0, 59_999));
    });
    let start = board.timers.cycles();
    assert_eq!(time::cycles().wrapping_sub(start), 24_000);
}

#[test]
fn unused_timer2_keeps_the_bootloaders_settings() {
    CHIP.with_borrow_mut(|chip| {
        chip.regs.insert(0x10600, 0x8009);
    });
    {
        let _board = Board::init();
    }
    CHIP.with_borrow(|chip| assert!(chip.timer2_writes.is_empty()));
    assert_eq!(read(0x10600), 0x8009);
}

#[test]
fn timer2_alarm_arms_acknowledges_and_leaves_other_timers_alone() {
    CHIP.with_borrow_mut(|chip| {
        chip.regs.insert(0x10600, 0x8009);
    });
    let board = Board::init();
    let _clocks = board.timers;
    let clocks = (read(0x10800), read(0x10900));
    let mut alarm = board.timer2.into_alarm();
    assert_eq!(read(0x10600), 0);
    alarm.arm_after(500_000);
    assert_eq!(
        (read(0x10600), read(0x10604), read(0x10608)),
        (9, 0, 500_000)
    );
    CHIP.with_borrow_mut(|chip| {
        chip.regs.insert(0x10600, 0x8009);
        chip.regs.insert(0x10604, 123);
        chip.timer2_writes.clear();
    });
    alarm.arm_after(0);
    CHIP.with_borrow(|chip| {
        assert_eq!(
            chip.timer2_writes,
            [(0x10600, 0x4000), (0x10604, 0), (0x10608, 1), (0x10600, 9)]
        );
    });
    assert_eq!(read(0x10600), 9);
    assert_eq!(read(0x10608), 1);
    alarm.cancel();
    assert_eq!(read(0x10600), 0);
    alarm.arm_after(u32::MAX);
    assert_eq!(read(0x10608), u32::MAX);
    CHIP.with_borrow_mut(|chip| {
        chip.regs.insert(0x10600, 9 | (1 << 15));
    });
    drop(alarm);
    assert_eq!(read(0x10600), 0);
    assert_eq!((read(0x10800), read(0x10900)), clocks);
}

#[test]
fn selector_starts_low_before_enabling_outputs_even_on_restart() {
    // PA1, PA3, and PA4 drive the shift registers. PA2 must also idle low.
    const PINS: u32 = 0x1e;
    const OTHER: u32 = 1 << 12;
    CHIP.with_borrow_mut(|chip| {
        chip.regs.insert(PA + OUT, OTHER | PINS);
        chip.regs.insert(PA + DIR, OTHER | PINS);
        chip.regs.insert(PA + DIE, OTHER);
    });

    // The second startup inherits the last shifted data bit and the
    // enabled PLAY switch and LED lines from the first.
    for _ in 0..2 {
        let enabled = read(PA + DIE);
        let direction = read(PA + DIR);
        let (_, writes) = trace_gpio(Board::init);
        assert_eq!(
            &writes[..3],
            [
                (PA + DIE, enabled | PINS),
                (PA + OUT, OTHER),
                (PA + DIR, direction & !PINS),
            ]
        );
        assert_eq!(read(PA + OUT), OTHER | (1 << 4));
        assert_eq!(read(PA + DIR), OTHER | (1 << 6));
        assert_eq!(read(PA + DIE), OTHER | PINS | (1 << 6) | (3 << 9));
    }
}

#[test]
fn selector_shifts_each_column_msb_first_and_latches_only_after_sixteen_clocks() {
    const OTHER: u32 = 1 << 12;
    const LATCH: u32 = 1 << 1;
    const CLOCK: u32 = 1 << 3;
    const DATA: u32 = 1 << 4;
    write(PA + OUT, OTHER | (1 << 2));
    let mut matrix = panel::Play::init().into_matrix();

    // The first two columns each have an extra active-low octave bit.
    let words = [
        0xf7fe_u16, 0xeffd, 0xfffb, 0xfff7, 0xffef, 0xffdf, 0xffbf, 0xff7f, 0xfeff, 0xfdff, 0xfbff,
    ];
    assert_eq!(words.len(), usize::from(panel::Column::COUNT));
    for initial in [0, DATA] {
        for (index, word) in (0..panel::Column::COUNT).zip(words) {
            // Start with all LED drivers on and either retained DATA level.
            // Both banks must blank before clocking. PA2 stays low throughout.
            write(PA + OUT, OTHER | initial | (3 << 9));
            write(PH + OUT, OTHER | (1 << 6) | (1 << 9));
            let (_, writes) =
                trace_gpio(|| matrix.select(panel::Column::new(index).expect("panel column")));
            assert_eq!(
                &writes[..2],
                [(PA + OUT, OTHER | initial), (PH + OUT, OTHER)]
            );

            let mut edges = writes[2..].iter().copied();
            let mut last = None;
            for bit in (0..16).rev() {
                let level = OTHER | if word & (1 << bit) != 0 { DATA } else { 0 };
                if last != Some(level) {
                    assert_eq!(edges.next(), Some((PA + OUT, level)));
                    last = Some(level);
                }
                assert_eq!(edges.next(), Some((PA + OUT, level | CLOCK)));
                assert_eq!(edges.next(), Some((PA + OUT, level)));
            }
            let level = last.expect("sixteen bits");
            assert_eq!(edges.next(), Some((PA + OUT, level | LATCH)));
            assert_eq!(edges.next(), Some((PA + OUT, level)));
            assert_eq!(edges.next(), None);
            let data_writes = match index {
                0 => 4,
                1 => 5,
                _ => 3,
            };
            assert_eq!(writes.len(), 2 + data_writes + 32 + 2);
            CHIP.with_borrow(|chip| assert_eq!(chip.latched.last(), Some(&word)));
        }
    }
}

#[test]
fn green_play_indicator_restores_its_column_after_sampling() {
    use panel::PlayColor::{Amber, Green};

    const LED_LINES: u32 = (1 << 9) | (1 << 10);
    let mut panel = panel::Play::init();
    panel.led().set_color(Green);
    assert!(panel.led().is_set_low().unwrap());
    panel.led().set_high().unwrap();
    write(PA + IN, !(1 << 6));
    assert!(panel.button().is_pressed());
    CHIP.with_borrow(|chip| {
        let (column, drive) = chip.last_key_sample.expect("PLAY was sampled");
        assert_eq!(column, 0xfbff); // switch on column 10
        assert_eq!(drive & LED_LINES, 0);
        assert_eq!(chip.latched.last(), Some(&0xfeff)); // green on column 8
    });
    assert_eq!(read(PA + OUT) & LED_LINES, 1 << 9);

    panel.led().set_color(Amber);
    assert_eq!(read(PA + OUT) & LED_LINES, 1 << 10);
    CHIP.with_borrow(|chip| assert_eq!(chip.latched.last(), Some(&0xfbff)));
    panel.led().set_color(Green);
    let _matrix = panel.into_matrix();
    assert_eq!(read(PA + OUT) & LED_LINES, 0);
    CHIP.with_borrow(|chip| assert_eq!(chip.latched.last(), Some(&0xfbff)));
}

#[test]
fn blink_and_display_use_the_board_api() {
    let _display = DISPLAY.lock().expect("exclusive display");
    // SAFETY: the thread-local chip starts at reset and only this test delivers
    // its interrupts. DISPLAY guards the shared SPI staging buffer.
    let mut board = unsafe { Board::from_reset() };
    assert_eq!(read(0x10908), 59_999);
    assert_eq!(read(0x01ee_f100 + 28), 3 << 28);
    CHIP.with_borrow(|chip| assert_eq!(chip.latched, [0xfbff]));
    assert_eq!(board.timers.ticks(), 0);
    for _ in 0..50 {
        fm1_timer5_isr();
    }
    assert_eq!(board.timers.ticks(), 50);

    board.panel.led().set_high().unwrap();
    write(PA + IN, !0);
    assert!(!board.panel.button().is_pressed());
    write(PA + IN, !(1 << 6));
    assert!(board.panel.button().is_low().unwrap());
    assert!(board.panel.led().is_set_high().unwrap());
    board.panel.led().toggle().unwrap();
    assert!(board.panel.led().is_set_low().unwrap());
    write(PB + IN, !0);
    assert!(!board.headphones.is_inserted());
    write(PB + IN, !(1 << 5));
    assert!(board.headphones.is_inserted());

    let mut matrix = board.panel.into_matrix();
    matrix.select(panel::Column::new(3).expect("valid column"));
    CHIP.with_borrow(|chip| assert_eq!(chip.latched.last(), Some(&0xfff7)));
    matrix.set_led(panel::LedRow::Pa8, true);
    assert_eq!(matrix.sample(), 1 << 2);
    assert_ne!(read(PH + OUT) & (1 << 9), 0);

    let mut lcd = board.display.init().expect("working SPI");
    let pixels: Vec<_> = (0..=u8::MAX).cycle().take(4800).collect();
    lcd.write_rect(0, 2, 240, 10, &pixels)
        .expect("valid rectangle");
    CHIP.with_borrow(|chip| {
        let commands: Vec<_> = chip
            .transfers
            .iter()
            .filter(|(data, _)| !data)
            .map(|(_, v)| v[0])
            // A card session before the panel's reset opens with a NOP.
            .skip(usize::from(cfg!(feature = "m-card")))
            .collect();
        assert_eq!(
            commands,
            [1, 0x11, 0x3a, 0x36, 0x21, 0x13, 0x2a, 0x2b, 0x2c, 0x29]
        );
        let data: Vec<_> = chip
            .transfers
            .iter()
            .filter(|(data, _)| *data)
            .map(|(_, v)| v.as_slice())
            .collect();
        assert_eq!(
            data,
            [
                &[0x55][..],
                &[0],
                &[0, 0, 0, 239],
                &[0, 2, 0, 11],
                &pixels[..3840],
                &pixels[3840..]
            ]
        );
    });
    let before = CHIP.with_borrow(|c| c.transfers.len());
    assert_eq!(
        lcd.write_rect_buffered(0, 0, 1, 1, &[0]),
        Err(display::Error::InvalidRegion)
    );
    lcd.fill_rect(240, 240, 0, 0, 0).expect("empty fill");
    CHIP.with_borrow(|c| assert_eq!(c.transfers.len(), before));

    let mut pixel = [0x12, 0x34];
    lcd.write_rect_buffered(1, 1, 1, 1, &pixel)
        .expect("stage the caller's pixel");
    pixel.fill(0);
    CHIP.with_borrow(|c| assert!(c.dma.is_some()));
    lcd.fill_rect(0, 0, 239, 9, 0xabcd)
        .expect("finish old DMA and repeat a strip");
    CHIP.with_borrow(|c| {
        let data: Vec<_> = c.transfers[before..]
            .iter()
            .filter(|(d, _)| *d)
            .map(|(_, v)| v.as_slice())
            .collect();
        assert_eq!(data[2], [0x12, 0x34]);
        assert_eq!(data[5].len(), 3840);
        assert_eq!(data[6].len(), 239 * 9 * 2 - 3840);
        for chunk in &data[5..] {
            assert!(chunk.as_chunks::<2>().0.iter().all(|p| *p == [0xab, 0xcd]));
        }
        assert_eq!(
            c.transfers
                .iter()
                .filter(|(d, v)| !d && v == &[0x29])
                .count(),
            1
        );
    });

    lcd.write_rect_buffered(0, 0, 1, 1, &[0x56, 0x78])
        .expect("launch without waiting");
    CHIP.with_borrow_mut(|chip| chip.dma_stuck = true);
    assert_eq!(lcd.flush(), Err(display::Error::Timeout));
    assert_eq!(read(0x11d00) & 1, 0);
    assert_ne!(read(PC + OUT) & (1 << 7), 0);
    let transfers = CHIP.with_borrow(|chip| chip.transfers.len());
    assert_eq!(
        lcd.write_rect(0, 0, 1, 1, &[0, 0]),
        Err(display::Error::Timeout)
    );
    CHIP.with_borrow(|chip| assert_eq!(chip.transfers.len(), transfers));

    // Model one final DMA read after the timeout and the attempted retry.
    // The original pixel must still be there, and even late DONE cannot
    // make the failed display available for another submission.
    CHIP.with_borrow_mut(|chip| {
        chip.complete_spi_dma();
        assert_eq!(chip.transfers[transfers], (true, std::vec![0x56, 0x78]));
    });
    assert_eq!(read(0x11d00) & 0x8001, 0x8000);
    assert_eq!(lcd.flush(), Err(display::Error::Timeout));
    assert_eq!(
        lcd.fill_rect(0, 0, 1, 1, 0xabcd),
        Err(display::Error::Timeout)
    );
    CHIP.with_borrow(|chip| assert_eq!(chip.transfers.len(), transfers + 1));
}

#[test]
fn display_pins_leave_the_codec_lines_alone() {
    let _display = DISPLAY.lock().expect("exclusive display");
    // PC0, PC1, PC2, and PC6 belong to the audio driver. Keep a mixture
    // of high and low levels so both accidental sets and clears are visible.
    const CODEC: u32 = 0x47;
    write(PC + OUT, 0x745);
    write(PC + DIR, 0x7c2);
    // Simulate a retained SPI1 completion with its interrupt still enabled.
    write(0x11d00, 0x2021);
    CHIP.with_borrow_mut(|chip| chip.spi_done = true);
    let (board, startup) = trace_gpio(Board::init);
    assert_eq!(read(0x11d00), 0xa021);
    // PB5 already works as an input. Neither the headphone switch nor
    // the unstarted display and audio drivers need to write their banks.
    assert!(
        startup
            .iter()
            .all(|(addr, _)| !(PB..PC + 0x40).contains(addr))
    );
    let (_, writes) = trace_gpio(|| {
        let mut lcd = board.display.init().expect("SPI init");
        lcd.write_rect(0, 0, 1, 1, &[0xab, 0xcd]).expect("draw");
    });
    // Deassert CS before clearing data/command and bus levels, then
    // enable all four outputs. Even transient writes must spare the codec.
    assert_eq!(
        &writes[..3],
        [(PC + OUT, 0x7c5), (PC + OUT, 0xc5), (PC + DIR, 0x42)]
    );
    // For every transfer, set DC while CS is high, assert CS, then
    // release it. Check intermediate levels against the actual SPI trace
    // so a transient change to a codec line cannot hide in the final word.
    CHIP.with_borrow(|chip| {
        let edges = &writes[3..];
        const STEPS: usize = if cfg!(feature = "m-card") { 4 } else { 3 };
        #[cfg(feature = "m-card")]
        let edges = {
            // The card session sits between the NOP and the panel reset.
            // Check its writes to the shared bank, then match both panel
            // commands and every subsequent transfer to their exact edges.
            assert_eq!(chip.transfers[0], (false, std::vec![0]));
            let (session, panel) = edges.split_at(edges.len() - STEPS * (chip.transfers.len() - 1));
            for &(addr, value) in &session[STEPS..] {
                let expected = match addr {
                    a if a == PC + OUT => 0x45,
                    a if a == PC + DIR => 0x42,
                    _ => 0,
                };
                assert_eq!(value & CODEC, expected);
            }
            [&session[..STEPS], panel].concat()
        };
        let (edges, tail) = edges.as_chunks::<STEPS>();
        assert!(tail.is_empty());
        assert_eq!(edges.len(), chip.transfers.len());
        for (edge, (data, _)) in edges.iter().zip(&chip.transfers) {
            let selected = 0x45 | (u32::from(*data) << 8);
            let idle = selected | (1 << 7);
            #[cfg(feature = "m-card")]
            assert_eq!(
                *edge,
                [
                    (PC + OUT, idle),
                    (PC + OUT, selected),
                    (PC + OUT, 0x145),
                    (PC + OUT, 0x1c5)
                ]
            );
            #[cfg(not(feature = "m-card"))]
            assert_eq!(
                *edge,
                [(PC + OUT, idle), (PC + OUT, selected), (PC + OUT, idle)]
            );
        }
    });
    assert_eq!(read(PC + DIR), 0x42);
    assert_eq!(read(PC + OUT) & CODEC, 0x45);
    assert_ne!(read(PC + OUT) & (1 << 7), 0);
}

#[test]
fn completion_before_resuming_after_preemption_wins() {
    let _display = DISPLAY.lock().expect("exclusive display");
    let mut lcd = display_port().init().expect("SPI init");
    lcd.write_rect_buffered(0, 0, 1, 1, &[0x12, 0x34])
        .expect("submit");
    CHIP.with_borrow_mut(|chip| {
        chip.dma_stuck = true;
        chip.preempt_until_after_spi_timeout = true;
    });
    let result = lcd.flush();
    CHIP.with_borrow(|chip| {
        assert!(chip.transfers.contains(&(true, std::vec![0x12, 0x34])));
    });
    assert_eq!(result, Ok(()));
}

#![no_std]
#![cfg_attr(all(fm1, feature = "flash-storage"), feature(asm_experimental_arch))]
#![doc = include_str!("../README.md")]

pub use embedded_hal;
#[cfg(any(feature = "async-display", feature = "async-usb"))]
pub use embedded_hal_async;
pub use embedded_hal_nb;
#[cfg(feature = "embedded-io")]
pub use embedded_io;

#[cfg(feature = "audio")]
pub mod audio;
#[cfg(feature = "bluetooth")]
pub mod bluetooth;
pub mod cache_ram;
#[cfg(any(
    feature = "bluetooth",
    feature = "flash-storage",
    feature = "usb-midi-copy"
))]
mod checksum;
mod cpu0;
#[cfg(feature = "cpu1-probe")]
pub mod cpu1;
#[cfg(any(fm1, kani))]
mod cpu1_hold;
pub use cpu0::Cpu0;
pub mod display;
mod dma;
#[cfg(feature = "fft")]
pub mod fft;
mod gpio;
pub mod identity;
pub mod panel;
pub mod power;
#[cfg(feature = "bluetooth")]
pub mod radio;
mod registers;
pub mod stack;
#[cfg(feature = "flash-storage")]
pub mod storage;
#[cfg(test)]
mod test_board;
pub mod time;
pub mod trs_midi;
pub mod usb;
#[cfg(feature = "usb-host")]
pub mod usb_host;
pub mod usb_midi;
use core::marker::PhantomData;
use embedded_hal::digital::{ErrorType, InputPin};

/// A private token keeps peripheral access on the core which acquired it.
#[derive(Debug)]
struct Token(PhantomData<*mut ()>);
impl Token {
    fn new() -> Self {
        Self(PhantomData)
    }
}

/// Resources handed to the application once, after RAM and timers are ready.
///
/// Move individual peripherals into their drivers. Use `..` when matching
/// the board so the same code works as more peripherals become available.
///
/// ```
/// fn split(board: fm1::Board) -> (fm1::panel::Play, fm1::time::Timers) {
///     let fm1::Board { panel, timers, .. } = board;
///     (panel, timers)
/// }
/// ```
#[derive(Debug)]
#[non_exhaustive]
pub struct Board {
    /// Outcome of the boot-time P33 supply sequence. Reading it requires no
    /// bridge access, even after moving a peripheral out of the board.
    pub supply_setup: power::SupplySetup,
    /// ALNK0 stereo output. Acquiring the board leaves the codec idle.
    #[cfg(feature = "audio")]
    pub audio: audio::AudioPort,
    /// Idle WL82 radio. Select its client once per boot on CPU0.
    #[cfg(feature = "bluetooth")]
    pub radio: radio::RadioPort,
    /// Shared 74HC595 column selector, PLAY LED and button.
    pub panel: panel::Play,
    /// Independent countdown in 24 MHz crystal cycles. Only converting
    /// the handle to an alarm touches TIMER2.
    ///
    /// ```compile_fail,E0382
    /// fn duplicate(board: fm1::Board) {
    ///     let alarm = board.timer2.into_alarm();
    ///     drop(alarm);
    ///     let again = board.timer2.into_alarm();
    /// }
    /// ```
    pub timer2: time::Timer2,
    /// Free-running crystal timer and 100 Hz interrupt clock.
    pub timers: time::Timers,
    /// Idle UART1 and the board's TRS MIDI input. Starting reception
    /// consumes this port, even if the receiver is dropped or forgotten.
    ///
    /// ```compile_fail,E0382
    /// fn duplicate(board: fm1::Board) {
    ///     let rx = board.trs_midi.into_rx();
    ///     drop(rx);
    ///     let second = board.trs_midi.into_rx();
    /// }
    /// ```
    pub trs_midi: trs_midi::TrsMidiPort,
    /// SPI1 and ST7789 panel. Call `init` when the screen is needed.
    pub display: display::DisplayPort,
    /// Raw headphone insertion switch (PB5).
    pub headphones: HeadphoneJack,
}

impl Board {
    /// Acquire the CPU0 peripherals once under an external interrupt runtime.
    ///
    /// Starts the two timers and leaves the interrupt controller to the runtime.
    /// Bind TIMER5 and call [`time::Timers::on_interrupt`] to maintain the 100 Hz
    /// tick count. Returns `None` on other cores, on a host, or if the board
    /// or its underlying [PAC](wl82_pac::take) has already been claimed.
    #[must_use]
    pub fn take() -> Option<Self> {
        #[cfg(fm1)]
        {
            if cpu0::on_cpu0() {
                return Some(Self::init(wl82_pac::take()?));
            }
        }
        None
    }

    /// Called once by the runtime at the bootloader entry point.
    ///
    /// If the PAC was already claimed, halt with interrupts masked before
    /// touching any peripheral. The application cannot safely recover with
    /// another set of handles.
    ///
    /// # Safety
    ///
    /// Requires an FM-1 running on CPU0 with interrupts disabled, .data
    /// initialized, .bss zeroed and exclusive ownership of these peripherals.
    #[doc(hidden)]
    #[must_use]
    pub unsafe fn from_reset() -> Self {
        #[cfg(fm1)]
        let Some(peripherals) = wl82_pac::take() else {
            unsafe extern "C" {
                fn fm1_board_claim_failed() -> !;
            }
            // SAFETY: CPU0 is still in the masked reset prefix. The CRT
            // halt touches no driver, stack data, or interrupt vector.
            unsafe { fm1_board_claim_failed() }
        };
        let board = Self::init(
            #[cfg(fm1)]
            peripherals,
        );
        time::install_tick_interrupt();
        board
    }

    fn init(#[cfg(fm1)] peripherals: wl82_pac::Peripherals) -> Self {
        #[cfg(any(fm1, kani))]
        power::snapshot_reset_cause();
        let panel = panel::Play::init(
            #[cfg(fm1)]
            peripherals.pa,
        );
        let pc = gpio::PortC::split(
            #[cfg(fm1)]
            peripherals.pc,
        );
        // Split the one PAC claim into board resources. Blocks still
        // accessed through the existing drivers remain reserved until reset.
        let timers = time::Timers::start(
            #[cfg(fm1)]
            peripherals.timer4,
            #[cfg(fm1)]
            peripherals.timer5,
        );
        // TIMER4 now provides the settling delays. Keep the last error
        // available to applications even if P33 remains inaccessible.
        #[cfg(any(fm1, test, kani))]
        let supply_setup = power::setup_with_retries(power::set_up_supplies);
        #[cfg(not(any(fm1, test, kani)))]
        let supply_setup = power::SupplySetup::Unavailable;
        Self {
            supply_setup,
            #[cfg(feature = "audio")]
            audio: audio::AudioPort::new(
                pc.audio,
                #[cfg(fm1)]
                peripherals.alnk0,
            ),
            #[cfg(feature = "bluetooth")]
            radio: radio::RadioPort {
                supply_setup,
                startup: radio::Startup::new(
                    #[cfg(fm1)]
                    peripherals.clock,
                ),
                #[cfg(fm1)]
                baseband: peripherals.baseband,
                #[cfg(fm1)]
                rng: peripherals.rng,
                #[cfg(all(fm1, feature = "bluetooth-aes"))]
                aes: peripherals.aes,
            },
            panel,
            #[cfg(fm1)]
            timer2: time::Timer2::new(peripherals.timer2),
            #[cfg(all(test, not(fm1)))]
            timer2: time::Timer2::simulated(test_board::write),
            #[cfg(not(any(fm1, test)))]
            timer2: time::Timer2::simulated(|_, _| {}),
            timers,
            trs_midi: trs_midi::TrsMidiPort::new(
                #[cfg(fm1)]
                peripherals.uart1,
            ),
            display: display::DisplayPort::new(
                pc.display,
                #[cfg(fm1)]
                peripherals.spi1,
            ),
            headphones: HeadphoneJack(gpio::headphones(
                #[cfg(fm1)]
                peripherals.pb,
            )),
        }
    }
}

/// Define the firmware entry. The supplied Rust function must be `fn(Board) -> !`.
#[cfg(fm1)]
#[macro_export]
macro_rules! entry {
    ($entry:path) => {
        #[unsafe(export_name = "main")]
        unsafe extern "C" fn __fm1_main() -> ! {
            let run: fn($crate::Board) -> ! = $entry;
            // SAFETY: crt0 invokes this once after setting up both stacks and RAM.
            run(unsafe { $crate::Board::from_reset() })
        }
    };
}

/// Type-check a firmware entry on the host. Running it requires the target build.
#[cfg(not(fm1))]
#[macro_export]
macro_rules! entry {
    ($entry:path) => {
        fn main() {
            let _: fn($crate::Board) -> ! = $entry;
            panic!("build this firmware for the FM-1 with fm1/scripts/build-example.sh");
        }
    };
}

/// Headphone insertion switch. The bootloader configures PB5 as an input.
/// Low means inserted. Mechanical bounce is visible to the caller.
#[derive(Debug)]
pub struct HeadphoneJack(gpio::Headphones);
impl HeadphoneJack {
    /// Whether headphones are plugged in.
    #[must_use]
    pub fn is_inserted(&self) -> bool {
        self.0.level() == embedded_hal::digital::PinState::Low
    }
}
impl ErrorType for HeadphoneJack {
    type Error = core::convert::Infallible;
}
impl InputPin for HeadphoneJack {
    fn is_high(&mut self) -> Result<bool, Self::Error> {
        Ok(!self.is_inserted())
    }
    fn is_low(&mut self) -> Result<bool, Self::Error> {
        Ok(self.is_inserted())
    }
}

/// Ask m-bootloader to enter USB download mode, then reset the chip.
///
/// # Panics
/// On a host this function panics because the bootloader is unavailable.
#[cfg_attr(
    not(fm1),
    allow(clippy::panic, reason = "A host has no FM-1 reset controller.")
)]
pub fn enter_download_mode() -> ! {
    #[cfg(not(fm1))]
    panic!("download mode requires an FM-1");
    #[cfg(fm1)]
    {
        prepare_reset();
        #[allow(
            clippy::arithmetic_side_effects,
            reason = "Four words fit in the bootloader mailbox."
        )]
        for (i, word) in b"usb_update_mode\0".as_chunks::<4>().0.iter().enumerate() {
            registers::write(0x01c7_fd80 + 4 * i, u32::from_le_bytes(*word));
        }
        reset_cores();
    }
}

#[cfg(fm1)]
fn prepare_reset() {
    unsafe extern "C" {
        fn fm1_cli();
    }
    // SAFETY: both callers own terminal reset paths and never return.
    unsafe { fm1_cli() };
    // Terminal reset can interrupt an active or forgotten receiver. Issue
    // only the UART1 stop command, without constructing a second handle.
    // No storage is returned to Rust on this path.
    registers::write(wl82_pac::Uart1::ptr().addr(), 0x3400);
    registers::csync();
    registers::write(wl82_pac::Timer5::ptr().addr(), 0x4000);
}

#[cfg(fm1)]
fn reset_cores() -> ! {
    registers::csync();
    registers::set(0x10000, 0x10);
    loop {
        core::hint::spin_loop();
    }
}

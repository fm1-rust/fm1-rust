//! FM-1 standalone CCM diagnostic. No radio, traffic, or user keys.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

mod adapter;
mod bench;
#[cfg(test)]
mod model;
mod screen;

use core::num::NonZeroU32;
use fm1::{
    Board,
    display::SpiClock,
    embedded_hal::delay::DelayNs,
    enter_download_mode, entry,
    panel::Play,
    power::SupplySetup,
    time::{Timers, cycles},
};
use screen::State;
use wl82_hal::aes::Aes128;

const LENGTHS: [usize; 7] = [1, 16, 17, 27, 64, 128, 251];

// Require a fresh press, even if PLAY was held through startup.
fn tap(panel: &mut Play, timers: &mut Timers) {
    let mut button = panel.button();
    for down in [false, true, false] {
        loop {
            while button.is_pressed() != down {}
            timers.delay_ms(15);
            if button.is_pressed() == down {
                break;
            }
        }
    }
}

entry!(check);
fn check(mut board: Board) -> ! {
    let mut lcd = board
        .display
        .init_mipidsi(SpiClock::Div1, &mut board.timers)
        .expect("LCD");
    let mut show = |state: State<'_>| screen::show(&mut lcd, state).expect("draw diagnostic");
    if matches!(board.supply_setup, SupplySetup::Complete { .. }) {
        show(State::Start);
        tap(&mut board.panel, &mut board.timers);
        show(State::Testing("CCM TX / RX"));

        // SAFETY: The sole CPU0 entry has already claimed the entire PAC.
        // Board::init drops its unused AES token without releasing that
        // claim. The BSP and tool use the same PAC. No second caller can
        // take it safely, and neither TIMER5 nor the display uses AES.
        // CPU1 stays held and no radio driver is linked. This one local
        // owner never starts DMA or shares the engine with an interrupt.
        let peripheral = unsafe { wl82_pac::Aes::steal() };
        let timeout = NonZeroU32::new(Timers::CRYSTAL_HZ / 1000).expect("1 ms");
        let mut device = Aes128::new(peripheral, cycles, timeout);
        match bench::run(&mut device, cycles) {
            Ok(rows) => show(State::Passed(&rows)),
            Err(bench::Failure {
                stage,
                reason,
                status,
                length,
            }) => {
                show(State::Failed {
                    stage,
                    reason,
                    status,
                    length,
                });
            }
        }
    } else {
        show(State::Failed {
            stage: "BOARD",
            reason: "P33 SETUP FAILED",
            status: 0,
            length: 0,
        });
    }
    tap(&mut board.panel, &mut board.timers);
    enter_download_mode()
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    enter_download_mode()
}

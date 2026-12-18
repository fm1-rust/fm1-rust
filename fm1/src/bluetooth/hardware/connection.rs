// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! WL82 connection setup, timing changes, and end-of-event processing.
//!
//! Both roles inherit the DMA slots programmed during discovery. They share
//! the link setup sequence but schedule the first anchor differently. During
//! a connection, apply each change one event before its wrapping instant.

use super::adapter::{Device, Radio};
use super::baseband::{BB, set_channels, set_priority, set_widening, set_window};
use super::registers::{elapsed_us, fm1_ble_col_rd, fm1_ble_col_wr};
use super::{Mode, sync_peripherals};
use crate::bluetooth::{Connection, ConnectionUpdate, Handler};
use crate::time::cycles;
use core::ptr::{read_volatile, write_volatile};

const SLOT_US: u32 = 625;
const UNIT_US: u32 = 2 * SLOT_US;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Central,
    Peripheral,
}

// The peer's sleep clock accuracy (SCA) class gives an upper bound in
// parts per million. Add the driver's 200 ppm local allowance because the
// clocks can drift in opposite directions over a connection interval.
fn widening_us(interval: u16, sca: u8) -> u32 {
    const PEER_PPM: [u32; 8] = [500, 250, 150, 100, 75, 50, 30, 20];
    let ppm = PEER_PPM[usize::from(sca & 7)] + 200;
    let interval_us = u32::from(interval) * UNIT_US;

    // Round up to whole microseconds by adding one less than the divisor.
    // Retain the original 32-bit wrap for out-of-range intervals.
    let drift_us = interval_us.wrapping_mul(ppm).wrapping_add(999_999) / 1_000_000;

    // Allow drift in either direction, plus the WL82 driver's two extra
    // microseconds and its minimum widening of 16 microseconds.
    (2 * drift_us + 2).max(16)
}

fn first_anchor(win_offset: u16, late_us: u32) -> u32 {
    // Each 1.25 ms offset unit spans two baseband slots. The WL82 startup
    // sequence adds four slots, then programs the preceding slot.
    let slots = 2 * u32::from(win_offset) + 4;

    // After a full slot has elapsed since the match, discount the driver's
    // 500 us allowance and round the remaining delay up to slots. Keep the
    // wrapping rounding step and never program an anchor below slot two.
    let elapsed = if late_us > SLOT_US {
        (late_us - 500).wrapping_add(SLOT_US - 1) / SLOT_US
    } else {
        0
    };
    slots - 1 - elapsed.min(slots - 3)
}

fn window_offset(offset: u16, role: Role) -> u32 {
    if offset == 0 {
        return 0;
    }
    // A nonzero offset enables the column. A peripheral opens one slot
    // earlier than the central's nominal transmit window.
    let slots = 2 * u32::from(offset);
    0x8000 | (slots - u32::from(role == Role::Peripheral))
}

fn set_interval(radio: &mut Radio, interval: u16) {
    // Convert from 1.25 ms units to slots, then latch the upper half last.
    let slots = 2 * u32::from(interval);
    // SAFETY: The radio borrow serializes these fixed link-zero columns.
    // The column writer masks the low word to 16 bits.
    unsafe {
        fm1_ble_col_wr(radio, 0, 1, slots);
        fm1_ble_col_wr(radio, 0, 15, 0x8000 | (slots >> 16));
    }
}

unsafe fn configure_link(radio: &mut Radio, conn: &Connection) {
    // SAFETY: The caller owns the CPU0 radio during the mode transition.
    // The aligned control block remains shared with the baseband. Keep
    // each read-modify-write separate so the hardware sees every step.
    unsafe {
        set_priority(28);
        write_volatile(&raw mut BB.block.cb.anchor, 0x8000);
        let toggle = &raw mut BB.block.cb.txtog;
        write_volatile(toggle, read_volatile(toggle) & !2);
        write_volatile(&raw mut BB.block.cb.rxtog, 0);
        write_volatile(&raw mut BB.block.cb.bdaddr[0], conn.aa as u16);
        write_volatile(&raw mut BB.block.cb.bdaddr[1], (conn.aa >> 16) as u16);
        write_volatile(&raw mut BB.block.cb.crcword[0], conn.crc_init as u16);
        write_volatile(
            &raw mut BB.block.cb.crcword[1],
            ((conn.crc_init >> 16) & 0xff) as u16,
        );

        let options = &raw mut BB.block.cb.optcntl;
        write_volatile(options, read_volatile(options) | 4);
        write_volatile(options, read_volatile(options) & !0x200);
        write_volatile(options, read_volatile(options) | 0xc00);
        write_volatile(options, read_volatile(options) | 0x1000);
        let frame = &raw mut BB.block.cb.intframe;
        write_volatile(frame, (read_volatile(frame) & !0x30) | 0x10);
        for index in 0..2 {
            let control = &raw mut BB.block.cb.txbufcntl[index];
            write_volatile(control, read_volatile(control) | 1);
        }
        let anchor = &raw mut BB.block.cb.anchor;
        write_volatile(anchor, (read_volatile(anchor) & 0x8000) | 4);
        fm1_ble_col_wr(radio, 0, 5, 0);
    }
}

unsafe fn schedule_first_event(radio: &mut Radio, conn: &Connection, role: Role) {
    // SAFETY: Link zero has been configured by the same radio owner. CPU0
    // cannot reenter the driver before the initial schedule is installed.
    unsafe {
        match role {
            Role::Central => {
                fm1_ble_col_wr(radio, 0, 4, 0);
                fm1_ble_col_wr(radio, 0, 7, 0);
                fm1_ble_col_wr(radio, 0, 0, 0);
                fm1_ble_col_wr(radio, 0, 14, 0);
                let anchor = first_anchor(conn.win_offset, elapsed_us(radio.state.matched_at));
                // The WL82 sequence writes both halves twice.
                for _ in 0..2 {
                    fm1_ble_col_wr(radio, 0, 0, anchor & 0xffff);
                    fm1_ble_col_wr(radio, 0, 14, 0x8000 | (anchor >> 16));
                }
                fm1_ble_col_wr(radio, 0, 2, 0x6000);
            }
            Role::Peripheral => {
                fm1_ble_col_wr(radio, 0, 4, window_offset(conn.win_offset, role));
                fm1_ble_col_wr(radio, 0, 2, 0x7000);
                radio.state.widening = widening_us(conn.interval, conn.sca) as u16;
                set_widening(u32::from(radio.state.widening));
            }
        }
        fm1_ble_col_wr(radio, 0, 8, 0);
        fm1_ble_col_wr(radio, 0, 3, 0);
        write_volatile(&raw mut BB.block.cb.evtcount, 0);

        // Both roles get one extra window unit for the first event.
        set_window((u32::from(conn.win_size) + 1) * UNIT_US);
        write_volatile(&raw mut BB.block.cb.wincntl2, 50);
        set_interval(radio, conn.interval);
        set_channels(conn.chm);
        let hop = u32::from(conn.hop);
        fm1_ble_col_wr(radio, 0, 6, 0x8000 | (hop << 8) | hop);
    }
}

unsafe fn start(radio: &mut Radio, conn: &Connection, role: Role) {
    // SAFETY: Advertising or initiating installed both slots before this
    // transition. The CPU0 radio borrow excludes conflicting slot updates.
    // Synchronize the headers before publishing the connected mode.
    unsafe {
        configure_link(radio, conn);
        schedule_first_event(radio, conn, role);
        write_volatile(&raw mut BB.block.cb.txahdr[1], 0);
        write_volatile(
            &raw mut BB.block.cb.txahdr[0],
            read_volatile(&raw const BB.block.cb.txahdr[1]),
        );
        match role {
            Role::Central => {
                // Sample the hardware toggle again for the other slot.
                let first = usize::from(read_volatile(&raw const BB.block.cb.txtog) & 1);
                write_volatile(&raw mut BB.block.cb.txdhdr[first], 1);
                let other = usize::from(read_volatile(&raw const BB.block.cb.txtog) & 1) ^ 1;
                write_volatile(&raw mut BB.block.cb.txdhdr[other], 5);
            }
            Role::Peripheral => {
                let toggle = read_volatile(&raw const BB.block.cb.txtog) & 1;
                let header = (toggle << 2) | 1;
                write_volatile(&raw mut BB.block.cb.txdhdr[0], header);
                write_volatile(&raw mut BB.block.cb.txdhdr[1], header ^ 4);
            }
        }
        sync_peripherals();
    }

    let state = &mut radio.state;
    state.mode = Mode::Connected;
    state.master = role == Role::Central;
    state.reconfigured = true;
    state.rx_next = 0;
    state.rx_sn = 0;
    state.rx_seen = false;
    state.tx_rec = [0; 2];
    state.tx_md = [0; 2];
    state.pending = Pending::new();
    state.win_wide = true;
    state.wide_from = 0;
    state.interval = conn.interval;
    state.sca = conn.sca;
    state.last_evt = u16::MAX;
    radio.stats.connects = radio.stats.connects.wrapping_add(1);
    radio.timing.conn_t0 = cycles();
    radio.timing.c3_seen = 0;
    radio.timing.first_rx = 0;
}

pub(super) unsafe fn start_central(
    radio: &mut Radio,
    device: &mut Device<impl Handler>,
    conn: &Connection,
) {
    // SAFETY: The initiating event matched the peer and both DMA slots
    // belong to this radio. Complete the transition before the callback.
    unsafe { start(radio, conn, Role::Central) }
    device.stack.central_connected(radio);
}

pub(super) fn start_peripheral(radio: &mut Radio, conn: &Connection) {
    if radio.state.mode == Mode::Advertising {
        // SAFETY: The radio borrow is exclusive. Advertising installed
        // the DMA addresses inherited by the peripheral.
        unsafe { start(radio, conn, Role::Peripheral) }
    }
}

// Advertising and connections share the same mode-dependent stop path.
pub(super) use super::advertising::stop;

struct ChannelUpdate {
    map: [u8; 5],
    instant: u16,
}

// Each independent change carries its own instant. Replacing a pending
// timing change leaves a pending channel map intact, and vice versa.
pub(super) struct Pending {
    channels: Option<ChannelUpdate>,
    timing: Option<ConnectionUpdate>,
}

impl Pending {
    pub(super) const fn new() -> Self {
        Self {
            channels: None,
            timing: None,
        }
    }

    fn is_empty(&self) -> bool {
        self.channels.is_none() && self.timing.is_none()
    }

    fn take_due(&mut self, counter: u16) -> Self {
        // Prepare the next event, including any changes whose event was
        // skipped. Leave more distant changes queued for a later interrupt.
        Self {
            channels: self.channels.take_if(|c| distance(c.instant, counter) <= 1),
            timing: self.timing.take_if(|t| distance(t.instant, counter) <= 1),
        }
    }
}

fn schedule_update(radio: &mut Radio, instant: u16) {
    // SAFETY: Both callers hold the connected radio and have saved the
    // pending change. Column five belongs to its active link.
    unsafe {
        fm1_ble_col_wr(radio, 0, 5, u32::from(instant));
        set_priority(30);
    }
}

pub(super) fn update(radio: &mut Radio, timing: &ConnectionUpdate) {
    if radio.state.mode == Mode::Connected {
        radio.state.pending.timing = Some(*timing);
        schedule_update(radio, timing.instant);
    }
}

pub(super) fn update_channels(radio: &mut Radio, map: &[u8; 5], instant: u16) {
    if radio.state.mode == Mode::Connected {
        radio.state.pending.channels = Some(ChannelUpdate { map: *map, instant });
        schedule_update(radio, instant);
    }
}

// Interpret the low 16 bits as a signed distance. The next event after
// 65535 is zero, and the half-range tie is negative as in the WL82 driver.
fn distance(to: u16, from: u16) -> i16 {
    to.wrapping_sub(from).cast_signed()
}

fn apply_instants(radio: &mut Radio, counter: u16) {
    // Apply the channel map first if both changes share the same instant.
    let due = radio.state.pending.take_due(counter);
    if let Some(channels) = due.channels {
        if distance(channels.instant, counter) < 1 {
            radio.stats.late_instant = radio.stats.late_instant.wrapping_add(1);
        }
        // SAFETY: CPU0 owns the connected radio between events. This map
        // was copied into the radio before the update was scheduled.
        unsafe { set_channels(channels.map) }
    }

    let Some(timing) = due.timing else {
        return;
    };
    if distance(timing.instant, counter) < 1 {
        radio.stats.late_instant = radio.stats.late_instant.wrapping_add(1);
    }

    // A timing change allows one extra slot, half the initial margin.
    // Only a peripheral adds drift to this receive window.
    let window = u32::from(timing.win_size) * UNIT_US + SLOT_US;
    // SAFETY: The event handler owns link zero and the control block
    // during the update. Preserve the role-specific order of writes.
    let wide_from = unsafe {
        if radio.state.master {
            fm1_ble_col_wr(radio, 0, 4, window_offset(timing.win_offset, Role::Central));
            set_window(window);
            write_volatile(&raw mut BB.block.cb.wincntl2, 50);
            fm1_ble_col_wr(radio, 0, 2, 0x6000);
            timing.instant.wrapping_add(2)
        } else {
            let widening = widening_us(timing.interval, radio.state.sca);
            set_window(window + widening);
            write_volatile(&raw mut BB.block.cb.wincntl2, 50);
            fm1_ble_col_wr(radio, 0, 2, 0x7000);
            set_widening(widening);
            radio.state.widening = widening as u16;
            fm1_ble_col_wr(
                radio,
                0,
                4,
                window_offset(timing.win_offset, Role::Peripheral),
            );
            timing.instant
        }
    };
    set_interval(radio, timing.interval);
    radio.state.interval = timing.interval;
    radio.state.win_wide = true;
    radio.state.wide_from = wide_from;
}

pub(super) unsafe fn event(radio: &mut Radio, device: &mut Device<impl Handler>) {
    if radio.state.mode != Mode::Connected {
        return;
    }
    // SAFETY: The event vector holds the active link. Column three is its
    // next event number, with zero reserved for startup or counter wrap.
    let next = unsafe { fm1_ble_col_rd(radio, 0, 3) } as u16;
    if next == 0 {
        radio.timing.c3_seen = 1;
        return;
    }
    let counter = next - 1;
    if counter == radio.state.last_evt {
        return;
    }

    radio.state.last_evt = counter;
    radio.stats.events = radio.stats.events.wrapping_add(1);
    let received = radio.state.rx_seen;
    radio.state.rx_seen = false;
    apply_instants(radio, counter);

    // Narrow the window only after a successful reception at or past
    // the role's threshold, with no further changes pending.
    if radio.state.win_wide
        && received
        && distance(counter, radio.state.wide_from) >= 0
        && radio.state.pending.is_empty()
    {
        // SAFETY: No handler can change link zero between these checks
        // and the final priority update. The callback runs afterwards.
        unsafe {
            if radio.state.master {
                set_window(0);
                write_volatile(&raw mut BB.block.cb.wincntl2, 30);
            } else {
                set_window(2 * u32::from(radio.state.widening) + 50);
            }
            fm1_ble_col_wr(radio, 0, 4, 0);
            set_priority(28);
        }
        radio.state.win_wide = false;
    }
    device.stack.event_end(radio, counter, received);
}

#[cfg(test)]
mod tests;

// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! WL82 connection setup, timing changes, and end-of-event processing.
//!
//! Both roles inherit the DMA slots programmed during discovery. They share
//! the link setup sequence but schedule the first anchor differently. During
//! a connection, apply each change one event before its wrapping instant.

use super::adapter::{Device, Radio};
use super::baseband::{BB, halfwords, set_channels, set_priority, set_widening, set_window};
use super::registers::elapsed_us;
use super::state::{DriverState, RxOrder, RxOrigin, TxSlot};
use super::{Mode, sync_peripherals};
use crate::bluetooth::{Connection, ConnectionUpdate, Handler};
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
#[allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    reason = "The drift calculation bounds the result to 8590 us"
)]
fn widening_us(interval: u16, sca: u8) -> u16 {
    const PEER_PPM: [u32; 8] = [500, 250, 150, 100, 75, 50, 30, 20];
    let ppm = PEER_PPM[usize::from(sca & 7)] + 200;
    let interval_us = u32::from(interval) * UNIT_US;

    // Round up to whole microseconds by adding one less than the divisor.
    // Retain the original 32-bit wrap for out-of-range intervals.
    let drift_us = interval_us.wrapping_mul(ppm).wrapping_add(999_999) / 1_000_000;

    // Allow drift in either direction, plus the WL82 driver's two extra
    // microseconds and its minimum widening of 16 microseconds.
    // Even a wrapped numerator gives at most floor(u32::MAX / 1_000_000)
    // = 4294 us of drift, so the full width fits in one halfword.
    (2 * drift_us + 2).max(16) as u16
}

#[allow(
    clippy::arithmetic_side_effects,
    reason = "The offset gives 4..=131074 slots and elapsed is clamped below"
)]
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
    #[allow(
        clippy::arithmetic_side_effects,
        reason = "A nonzero offset gives at least two slots"
    )]
    let delay = slots - u32::from(role == Role::Peripheral);
    0x8000 | delay
}

// The peer gives the window size in 1.25 ms units. The first event adds
// two 625 us slots, subsequent updates add one. Only a peripheral timing
// update adds clock drift directly to this window.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "Even 255 units plus 255 slots and 65535 us fit in u32"
)]
fn window_us(size: u8, extra_slots: u8, drift_us: u16) -> u32 {
    u32::from(size) * UNIT_US + u32::from(extra_slots) * SLOT_US + u32::from(drift_us)
}

fn set_interval(radio: &mut Radio, interval: u16) {
    // Convert from 1.25 ms units to slots, then latch the upper half last.
    let slots = 2 * u32::from(interval);
    // SAFETY: The radio borrow serializes these fixed link-zero columns.
    // The column writer masks the low word to 16 bits.
    unsafe {
        radio.link.write_column(1, slots);
        radio.link.write_column(15, 0x8000 | (slots >> 16));
    }
}

/// # Safety
/// CPU0 must own link zero during the transition from advertising or
/// initiating. Both DMA slot pairs must still be installed, and the
/// baseband must permit resetting the TX descriptors for the new link.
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
        let [low, high] = halfwords(conn.aa);
        write_volatile(&raw mut BB.block.cb.bdaddr[0], low);
        write_volatile(&raw mut BB.block.cb.bdaddr[1], high);
        let [low, high] = halfwords(conn.crc_init);
        write_volatile(&raw mut BB.block.cb.crcword[0], low);
        write_volatile(&raw mut BB.block.cb.crcword[1], high & 0xff);

        let options = &raw mut BB.block.cb.optcntl;
        write_volatile(options, read_volatile(options) | 4);
        write_volatile(options, read_volatile(options) & !0x200);
        write_volatile(options, read_volatile(options) | 0xc00);
        write_volatile(options, read_volatile(options) | 0x1000);
        let frame = &raw mut BB.block.cb.intframe;
        write_volatile(frame, (read_volatile(frame) & !0x30) | 0x10);
        for index in [0, 1] {
            let control = &raw mut BB.block.cb.txbufcntl[index];
            write_volatile(control, read_volatile(control) | 1);
        }
        let anchor = &raw mut BB.block.cb.anchor;
        write_volatile(anchor, (read_volatile(anchor) & 0x8000) | 4);
        radio.link.write_column(5, 0);
    }
}

/// # Safety
/// Keep exclusive CPU0 access to the link configured by [`configure_link`]
/// for this connection. Use the role that matches the preceding discovery
/// mode. For a central, `matched_at` must come from this attempt.
unsafe fn schedule_first_event(radio: &mut Radio, conn: &Connection, role: Role) {
    // SAFETY: Link zero has been configured by the same radio owner. CPU0
    // cannot reenter the driver before the initial schedule is installed.
    unsafe {
        match role {
            Role::Central => {
                radio.link.write_column(4, 0);
                radio.link.write_column(7, 0);
                radio.link.write_column(0, 0);
                radio.link.write_column(14, 0);
                let anchor = first_anchor(conn.win_offset, elapsed_us(radio.state.matched_at));
                // The WL82 sequence writes both halves twice.
                for _ in 0..2 {
                    radio.link.write_column(0, anchor & 0xffff);
                    radio.link.write_column(14, 0x8000 | (anchor >> 16));
                }
                radio.link.write_column(2, 0x6000);
            }
            Role::Peripheral => {
                radio
                    .link
                    .write_column(4, window_offset(conn.win_offset, role));
                radio.link.write_column(2, 0x7000);
                radio.state.widening = widening_us(conn.interval, conn.sca);
                set_widening(radio.state.widening);
            }
        }
        radio.link.write_column(8, 0);
        radio.link.write_column(3, 0);
        write_volatile(&raw mut BB.block.cb.evtcount, 0);

        // Both roles get one extra window unit for the first event.
        set_window(window_us(conn.win_size, 2, 0));
        write_volatile(&raw mut BB.block.cb.wincntl2, 50);
        set_interval(radio, conn.interval);
        set_channels(conn.chm);
        let hop = u32::from(conn.hop);
        radio.link.write_column(6, 0x8000 | (hop << 8) | hop);
    }
}

/// # Safety
/// Transition only from advertising to peripheral or from a matched
/// initiation to central. Preserve the slots required by [`configure_link`]
/// and exclude competing link changes until both headers and the new
/// connection state have been published.
unsafe fn start(radio: &mut Radio, conn: &Connection, role: Role) {
    // SAFETY: Advertising or initiating installed both slots before this
    // transition. The CPU0 radio borrow excludes conflicting slot updates.
    // Synchronize the headers before publishing the connected mode.
    unsafe {
        #[cfg(feature = "bluetooth-trace")]
        super::handoff::record(radio, None);
        // No connected event has been scheduled yet. Either discovery
        // slot may already have completed, including the one whose
        // callback we skipped. Return only slots acquired by their flags.
        for index in [0, 1] {
            if super::dma::rx_ready(index) {
                #[cfg(feature = "bluetooth-trace")]
                super::handoff::record(
                    radio,
                    Some((
                        index,
                        read_volatile(&raw const BB.block.cb.rxdhdr[index]),
                        read_volatile(&raw const BB.block.cb.rxstat[index]),
                    )),
                );
                super::dma::release_rx(index);
                radio.state.rx_origin[index] = RxOrigin::Returned;
            }
        }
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
    state.rx_order = RxOrder::Initial;
    state.rx_sn = 0;
    state.rx_credited = [false; 2];
    state.rx_seen = false;
    state.tx = [TxSlot::Idle; 2];
    state.pending = Pending::new();
    state.win_wide = true;
    state.wide_from = 0;
    state.interval = conn.interval;
    state.sca = conn.sca;
    state.last_evt = u16::MAX;
    radio.stats.connects = radio.stats.connects.wrapping_add(1);
    #[cfg(feature = "bluetooth-trace")]
    // SAFETY: Both vectors remain serialized through publication.
    unsafe {
        super::handoff::record(radio, None)
    };
}

/// # Safety
/// The CPU0 event handler must have taken the matched attempt for this
/// radio and device. Pass its connection parameters with the initiating
/// DMA slots still installed. The callback can change roles before return.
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
    if radio.state.mode == Mode::Advertising && core::mem::take(&mut radio.state.accepting_request)
    {
        // SAFETY: Only the serialized CONNECT_IND callback on this link
        // can reach this point. We rely on the WL82 permitting TX reset
        // at request acceptance, not at arbitrary times while advertising.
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
        radio.link.write_column(5, u32::from(instant));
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

    // SAFETY: The event handler owns link zero and the control block
    // during the update. Preserve the role-specific order of writes.
    let wide_from = unsafe {
        if radio.state.master {
            radio
                .link
                .write_column(4, window_offset(timing.win_offset, Role::Central));
            set_window(window_us(timing.win_size, 1, 0));
            write_volatile(&raw mut BB.block.cb.wincntl2, 50);
            radio.link.write_column(2, 0x6000);
            timing.instant.wrapping_add(2)
        } else {
            let widening = widening_us(timing.interval, radio.state.sca);
            set_window(window_us(timing.win_size, 1, widening));
            write_volatile(&raw mut BB.block.cb.wincntl2, 50);
            radio.link.write_column(2, 0x7000);
            set_widening(widening);
            radio.state.widening = widening;
            radio
                .link
                .write_column(4, window_offset(timing.win_offset, Role::Peripheral));
            timing.instant
        }
    };
    set_interval(radio, timing.interval);
    radio.state.interval = timing.interval;
    radio.state.win_wide = true;
    radio.state.wide_from = wide_from;
}

// Column three names the next event modulo 2^16. A zero sample completes
// event 65535. At startup last_evt is already 65535, so the same duplicate
// check ignores the initial zero without losing a reception for event 0.
pub(super) fn take_event(state: &mut DriverState, next: u16) -> Option<(u16, bool)> {
    let counter = next.wrapping_sub(1);
    if state.last_evt == counter {
        return None;
    }
    state.last_evt = counter;
    Some((counter, core::mem::take(&mut state.rx_seen)))
}

/// # Safety
/// Call from the serialized CPU0 event vector with the installed radio
/// and device after servicing RX. If the live mode is connected, the
/// handler must own link zero for the counter read and schedule updates.
pub(super) unsafe fn event(radio: &mut Radio, device: &mut Device<impl Handler>) {
    if radio.state.mode != Mode::Connected {
        return;
    }
    // SAFETY: The event vector holds the active connection's command port.
    let next = unsafe { radio.link.next_event() };
    let Some((counter, received)) = take_event(&mut radio.state, next) else {
        return;
    };

    radio.stats.events = radio.stats.events.wrapping_add(1);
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
                #[allow(
                    clippy::arithmetic_side_effects,
                    reason = "Twice a u16 plus 50 fits in u32"
                )]
                let window = 2 * u32::from(radio.state.widening) + 50;
                set_window(window);
            }
            radio.link.write_column(4, 0);
            set_priority(28);
        }
        radio.state.win_wide = false;
    }
    device.stack.event_end(radio, counter, received);
}

#[cfg(test)]
mod tests;

// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! A continuous reference tone and measurements of the work around it.

use super::Link;
use core::fmt::{Arguments, Write};
use fm1::{stack::Watermarks, time::Timers};
use fm1_audio::{FRAME_RATE, MasterLevel, OutputBlock, Stats};
use fm1_graphics::{Rgb565, TextGrid, palette};
use heapless::String;

const TICKS_PER_US: u32 = Timers::CRYSTAL_HZ / 1_000_000;
const BASE_HZ: u32 = 220;

#[derive(Default)]
pub(super) struct Tone {
    phase: u32,
}

impl Tone {
    pub fn render(&mut self, block: &mut OutputBlock, fx: bool) {
        // One turn is 2^32 units. Multiply turns per second by the exact
        // frame period (544 / 24 MHz) and round to the nearest phase unit.
        const STEP: u32 = (((BASE_HZ as u64) << 32) * FRAME_RATE.1 as u64 + FRAME_RATE.0 as u64 / 2)
            .div_euclid(FRAME_RATE.0 as u64) as u32;
        let step = if fx { STEP * 2 } else { STEP };
        for frame in block {
            // Fold the upper 16 bits around mid-cycle. The signed triangle
            // has a 15-bit magnitude. Shifting by four gives 19 bits, or
            // 1/16 of Q23 full scale before the MASTER gain ramp.
            let ramp = (self.phase >> 16) as i32;
            let sample = (32767 - (2 * ramp - 65535).abs()) << 4;
            *frame = [sample; 2];
            self.phase = self.phase.wrapping_add(step);
        }
    }
}

#[derive(Clone, Copy)]
pub struct Frame {
    pub trace: [u8; 224],
    pub stats: Stats,
    pub blocks: u32,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            trace: [32; 224],
            stats: Stats::default(),
            blocks: 0,
        }
    }
}

pub(super) fn capture(block: &OutputBlock) -> [u8; 224] {
    // Two columns per left sample. Map silence to the middle row and
    // 2^19 units of swing to about 26 pixels, leaving a small margin.
    core::array::from_fn(|i| (32 - block[i / 2][0] / 20_000).clamp(0, 63) as u8)
}

#[derive(Clone, Copy)]
pub struct PanelState {
    pub master: MasterLevel,
    pub fx: bool,
    peak_gap_us: u32,
}

impl Default for PanelState {
    fn default() -> Self {
        Self {
            master: MasterLevel::MIN,
            fx: false,
            peak_gap_us: 0,
        }
    }
}

#[derive(Default)]
pub(super) struct PanelMeter {
    last: Option<u32>,
    peak: u32,
}

impl PanelMeter {
    pub fn observe(&mut self, cycles: u32) {
        if let Some(last) = self.last.replace(cycles) {
            self.peak = self.peak.max(cycles.wrapping_sub(last));
        }
    }

    pub fn state(&self, master: Option<MasterLevel>, fx: bool) -> PanelState {
        PanelState {
            master: master.unwrap_or(MasterLevel::MIN),
            fx,
            peak_gap_us: self.peak / TICKS_PER_US,
        }
    }
}

fn line(grid: &mut TextGrid, y: usize, ink: Rgb565, args: Arguments<'_>) {
    // Pad once so a shorter value clears old digits without invalidating
    // unchanged cells. Keep the plot clear of text rows 7 through 10.
    let mut text = String::<48>::new();
    let _ = text.write_fmt(args);
    let mut row = [b' '; TextGrid::COLUMNS];
    let n = row.len().min(text.len());
    row[..n].copy_from_slice(&text.as_bytes()[..n]);
    grid.text(0, y, row, ink);
}

pub(super) fn status(grid: &mut TextGrid, (label, ink): crate::Status) {
    line(grid, 1, ink, format_args!("{label}"));
}

pub(super) fn draw(
    grid: &mut TextGrid,
    link: Link,
    frame: &Frame,
    panel: PanelState,
    stack: Option<Watermarks>,
    (polls, phase): (u32, &'static str),
) {
    use palette::{AMBER, CYAN, GREEN, MUTED, RED, WHITE};
    let title = if link.encrypted {
        "RTICX C / ENCRYPTED"
    } else {
        "RTICX C / BLE+AUDIO"
    };
    line(grid, 0, CYAN, format_args!("{title}"));
    status(grid, link.status);
    line(
        grid,
        2,
        WHITE,
        format_args!("R{} MTU {} MISS {}", link.round, link.mtu, link.misses),
    );
    line(
        grid,
        3,
        if link.bad == 0 { GREEN } else { RED },
        format_args!("EVENTS {} BAD {}", link.events, link.bad),
    );
    if link.hci != 0 {
        line(grid, 4, RED, format_args!("HCI {:02X}", link.hci));
    } else if let Some(att) = link.att {
        line(grid, 4, RED, format_args!("ATT {att:02X}"));
    } else if let Some([_, a, b, c]) = link.packet {
        line(grid, 4, CYAN, format_args!("MIDI {a:02X} {b:02X} {c:02X}"));
    } else {
        line(grid, 4, MUTED, format_args!("ADV + RSP {}", link.seen));
    }
    let stats = frame.stats;
    line(
        grid,
        5,
        if stats.overruns == 0 { GREEN } else { RED },
        format_args!(
            "XR {} GAP {}US",
            stats.overruns,
            stats.peak_gap_ticks / TICKS_PER_US
        ),
    );
    let hz = if panel.fx { 2 * BASE_HZ } else { BASE_HZ };
    line(
        grid,
        6,
        WHITE,
        format_args!("PANEL {}US {}HZ", panel.peak_gap_us, hz),
    );
    if let Some(s) = stack {
        let ink = if s.user_free.min(s.supervisor_free) < 2048 {
            AMBER
        } else {
            WHITE
        };
        line(
            grid,
            11,
            ink,
            format_args!("U {} S {} B", s.user_free, s.supervisor_free),
        );
    }
    line(grid, 12, WHITE, format_args!("BLOCKS {}", frame.blocks));
    line(grid, 13, CYAN, format_args!("POLL {polls} {phase}"));
    line(grid, 14, MUTED, format_args!("HOLD PLAY DOWNLOAD"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use fm1_audio::OUTPUT_FRAMES;

    #[test]
    fn redraw_preserves_the_plot_and_clears_stale_labels() {
        let mut grid = TextGrid::new();
        let mut link = Link::initial("DISCONNECTING", palette::AMBER);
        let frame = Frame::default();
        let panel = PanelState::default();
        let activity = (19, "WAIT");
        draw(&mut grid, link, &frame, panel, None, activity);
        let initial = grid.pending().unwrap();
        assert!(initial.cells().all(|c| !(112..176).contains(&c.y)));
        initial.commit();
        link.status = ("LINK LOST", palette::AMBER);
        draw(&mut grid, link, &frame, panel, None, activity);
        let dirty = grid.pending().unwrap();
        assert!(dirty.cells().all(|c| c.y == 16));
        assert!(dirty.cells().any(|c| c.x == 12 * 12 && c.ch == b' '));
        dirty.commit();
        draw(&mut grid, link, &frame, panel, None, activity);
        assert!(grid.pending().is_none());
    }

    #[test]
    fn tone_continues_across_blocks_and_pitch_changes() {
        let mut a = Tone::default();
        let mut b = Tone::default();
        let mut block = [[0; 2]; OUTPUT_FRAMES];
        a.render(&mut block, false);
        assert_eq!(block[0], [-524288; 2]);
        assert!(block.iter().all(|[l, r]| l == r && l.abs() <= 524288));
        a.render(&mut block, false);
        b.render(&mut block, true);
        assert_eq!(a.phase, b.phase);
        let mut next = block;
        a.render(&mut block, true);
        b.render(&mut next, false);
        assert_eq!(block[0], next[0]);
        assert_ne!(block[1], next[1]);
    }

    #[test]
    fn plot_uses_left_channel_and_stays_on_screen() {
        let mut block = [[0, i32::MAX]; OUTPUT_FRAMES];
        block[0][0] = i32::MIN;
        block[1][0] = i32::MAX;
        assert_eq!(capture(&block)[..6], [63, 63, 0, 0, 32, 32]);
    }

    #[test]
    fn panel_gap_survives_counter_wrap_and_missing_master_mutes_audio() {
        let mut panel = PanelMeter::default();
        panel.observe(u32::MAX - 2399);
        panel.observe(0);
        panel.observe(42);
        let state = panel.state(None, false);
        assert_eq!(state.peak_gap_us, 100);
        assert_eq!(state.master, MasterLevel::MIN);
        assert!(!state.fx);
        assert_eq!(Frame::default().trace, [32; 224]);
    }
}

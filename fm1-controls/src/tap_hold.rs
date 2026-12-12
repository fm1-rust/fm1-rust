use crate::{QueuedScan, Scan, Switch};

/// The single action produced by a press.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Gesture {
    /// A short press, or an immediate action when hold detection is disabled.
    Tap,
    /// The press reached the hold threshold.
    Hold,
}

#[derive(Clone, Copy, Debug)]
enum State<T> {
    Idle,
    Waiting { target: T, since: u32 },
    Held(T),
}

/// Recognize taps, holds, and momentary modifiers on a debounced switch.
///
/// Use one instance per switch. A pending press belongs to its original
/// target (for example, a page and channel). Changing the target cancels
/// the gesture, even if the switch stays down.
#[derive(Clone, Copy, Debug)]
pub struct TapHold<T = ()> {
    hold_ticks: u32,
    state: State<T>,
}

impl<T> TapHold<T> {
    /// Set the hold threshold in units of the timestamps passed to [`Self::update`].
    /// Zero recognizes a hold on the press itself.
    #[must_use]
    pub const fn new(hold_ticks: u32) -> Self {
        Self {
            hold_ticks,
            state: State::Idle,
        }
    }

    /// Discard a pending tap or end an active hold without issuing an action.
    pub fn cancel(&mut self) {
        self.state = State::Idle;
    }

    /// Whether the current press is acting as a hold or modifier.
    #[must_use]
    pub const fn is_held(&self) -> bool {
        matches!(self.state, State::Held(_))
    }
}

impl<T: Copy + Eq> TapHold<T> {
    /// Process a press edge and the current level on each sweep.
    ///
    /// Use `Some(())` for a fixed target. With `None`, any previous gesture
    /// is cancelled and a new press fires [`Gesture::Tap`] immediately.
    ///
    /// A short tap fires on release. A hold fires once, on the first sweep
    /// at or past the threshold, even if that sweep reports the release.
    /// The wrapping clock must advance less than one full cycle between
    /// the press and the decision.
    pub fn update(
        &mut self,
        target: Option<T>,
        pressed: bool,
        down: bool,
        now: u32,
    ) -> Option<Gesture> {
        let Some(target) = target else {
            self.cancel();
            return pressed.then_some(Gesture::Tap);
        };
        if pressed {
            self.state = State::Waiting { target, since: now };
        }
        match self.state {
            State::Waiting {
                target: owner,
                since,
            } if owner == target => {
                let held = now.wrapping_sub(since) >= self.hold_ticks;
                if down && !held {
                    return None;
                }
                self.state = if down {
                    State::Held(target)
                } else {
                    State::Idle
                };
                Some(if held { Gesture::Hold } else { Gesture::Tap })
            }
            State::Held(owner) if owner == target && down => None,
            _ => {
                self.cancel();
                None
            }
        }
    }

    /// Read the press edge and level of a button or piano key from a direct scan.
    /// Use [`Self::update`] when the application needs to filter either input.
    pub fn update_scan(
        &mut self,
        target: Option<T>,
        switch: impl Into<Switch>,
        scan: &Scan,
        now: u32,
    ) -> Option<Gesture> {
        let switch = switch.into();
        self.update(target, scan.pressed(switch), scan.is_down(switch), now)
    }

    /// Use the capture time and switch state from a queued sweep.
    ///
    /// Set the threshold in TIMER4 cycles. A gap cancels the previous gesture
    /// because a release or a new press may have been lost. A fresh press on
    /// the first sweep after the gap still counts.
    pub fn update_queued(
        &mut self,
        target: Option<T>,
        switch: impl Into<Switch>,
        frame: &QueuedScan,
    ) -> Option<Gesture> {
        if frame.missed_before != 0 {
            self.cancel();
        }
        self.update_scan(target, switch, &frame.scan, frame.captured_at)
    }

    /// Use the pending press as a modifier immediately, suppressing its tap.
    ///
    /// Call after updating the switch, including when the modified action
    /// arrives on the same sweep as the press. [`Self::is_held`] becomes true
    /// without a separate [`Gesture::Hold`] event.
    pub fn activate(&mut self) {
        if let State::Waiting { target, .. } = self.state {
            self.state = State::Held(target);
        }
    }
}

impl TapHold<()> {
    /// Time a level such as two buttons held together, without a press edge.
    ///
    /// Returns true on every sweep from the threshold until release. A false
    /// level always resets the timer, even if the threshold just passed.
    /// Use this instead of [`Self::update`] when only the held level matters.
    pub fn update_level(&mut self, down: bool, now: u32) -> bool {
        let pressed = down && matches!(self.state, State::Idle);
        self.update(Some(()), pressed, down, now);
        self.is_held()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Button;

    #[test]
    fn release_decides_at_the_threshold_across_clock_wrap() {
        let mut button = TapHold::new(60);
        for (now, action) in [(38, Gesture::Tap), (39, Gesture::Hold)] {
            assert_eq!(button.update(Some(()), true, true, u32::MAX - 20), None);
            assert_eq!(button.update(Some(()), false, false, now), Some(action));
            assert!(!button.is_held());
            assert_eq!(button.update(Some(()), false, false, now), None);
        }
    }

    #[test]
    fn a_hold_fires_once_and_consumes_the_release() {
        let mut button = TapHold::new(60);
        assert_eq!(button.update(Some(1), true, true, 10), None);
        assert_eq!(button.update(Some(1), false, true, 69), None);
        assert_eq!(button.update(Some(1), false, true, 70), Some(Gesture::Hold));
        assert!(button.is_held());
        assert_eq!(button.update(Some(1), false, true, 71), None);
        assert_eq!(button.update(Some(1), false, false, 72), None);
        assert!(!button.is_held());
    }

    #[test]
    fn a_modifier_can_be_used_on_the_first_sweep() {
        let mut button = TapHold::new(35);
        assert_eq!(button.update(Some(()), true, true, 1), None);
        button.activate();
        assert!(button.is_held());
        assert_eq!(button.update(Some(()), false, true, 36), None);
        assert_eq!(button.update(Some(()), false, false, 37), None);
        assert!(!button.is_held());
        button.activate();
        assert!(!button.is_held());
    }

    #[test]
    fn changing_a_target_cancels_a_pending_or_active_press() {
        let mut button = TapHold::new(60);
        for now in [59, 60] {
            button.update(Some((1, 2)), true, true, 0);
            button.update(Some((1, 2)), false, true, now);
            assert_eq!(button.is_held(), now == 60);
            assert_eq!(button.update(Some((1, 3)), false, true, 61), None);
            assert!(!button.is_held());
            assert_eq!(button.update(Some((1, 2)), false, false, 62), None);
        }
    }

    #[test]
    fn immediate_taps_and_cancellation_do_not_leave_pending_actions() {
        let mut button = TapHold::new(60);
        assert_eq!(button.update(None, true, true, 0), Some(Gesture::Tap));
        assert_eq!(button.update(Some(()), false, false, 80), None);
        button.update(Some(()), true, true, 81);
        button.cancel();
        assert_eq!(button.update(Some(()), false, true, 150), None);
        assert_eq!(button.update(Some(()), false, false, 151), None);
    }

    #[test]
    fn a_queue_gap_cancels_the_press_before_processing_the_next_scan() {
        let mut button = TapHold::new(60);
        for (missed_before, expected) in [(0, Some(Gesture::Tap)), (1, None)] {
            button.update(Some(()), true, true, 0);
            let frame = QueuedScan {
                scan: Scan::default(),
                captured_at: 59,
                missed_before,
            };
            assert_eq!(
                button.update_queued(Some(()), Button::Edit, &frame),
                expected
            );
        }
    }

    #[test]
    fn hold_level_requires_continuous_contact_and_resets_on_release() {
        let mut hold = TapHold::new(200);
        assert!(!hold.update_level(true, 0));
        assert!(!hold.update_level(false, 200));
        assert!(!hold.update_level(true, 210));
        assert!(!hold.update_level(true, 409));
        assert!(hold.update_level(true, 410));
        assert!(hold.update_level(true, 411));
        assert!(!hold.update_level(false, 412));
        assert!(TapHold::new(0).update_level(true, 0));
    }
}

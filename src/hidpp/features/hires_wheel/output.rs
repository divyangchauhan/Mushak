//! Per-connection wheel output. The HID thread timestamps individual reports.
//! The output worker can finish a smooth scroll while HID reads block.

use crate::config::{DeviceConfig, ScrollMode};
use crate::wheel_math::{self, Smoother, NOTCH};
use crate::{injector, state};
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use std::num::NonZeroU8;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const FRAME: Duration = Duration::from_millis(16);
const IDLE_MS: u64 = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Settings {
    pub mode: ScrollMode,
    pub speed: u8,
    pub invert: bool,
    multiplier: NonZeroU8,
    deadzone: u8,
}

impl Settings {
    pub fn new(config: &DeviceConfig, multiplier: NonZeroU8, can_invert: bool) -> Self {
        Self {
            mode: config.scroll_mode,
            speed: config.scroll_speed.min(100),
            invert: config.invert_scroll && can_invert,
            multiplier,
            deadzone: config.scroll_deadzone.min(multiplier.get()),
        }
    }
}

#[derive(Default)]
struct Motion {
    high: Option<bool>,
    carry: i32,
    pending: i32,
    direction: i32,
    last_ms: Option<u64>,
    filter: Smoother,
}

impl Motion {
    fn report(
        &mut self,
        settings: Settings,
        browser: bool,
        ms: u64,
        high: bool,
        count: i16,
    ) -> i32 {
        if count == 0 {
            return 0;
        }
        // Reports already in flight can have the previous resolution. Never
        // interpret their carry, deadzone or filter state in the new units.
        if self.high != Some(high) {
            *self = Self {
                high: Some(high),
                ..Self::default()
            };
        }
        let divisor = if high { settings.multiplier.get() } else { 1 };
        let mut count = i32::from(count);
        if settings.invert {
            count = -count;
        }
        if settings.mode == ScrollMode::HighResolution {
            if high {
                if self
                    .last_ms
                    .replace(ms)
                    .is_some_and(|last| ms - last >= IDLE_MS)
                {
                    self.pending = 0;
                    self.direction = 0;
                    self.carry = 0;
                }
                let (emit, pending, direction) = deadzone_step(
                    count,
                    i32::from(settings.deadzone),
                    self.pending,
                    self.direction,
                );
                self.pending = pending;
                self.direction = direction;
                let Some(delta) = emit else { return 0 };
                count = delta;
            }
            if settings.speed == 50 {
                let (out, carry) = scale_step(count, i32::from(divisor), self.carry);
                self.carry = carry;
                return out;
            }
        }

        let units = wheel_math::units(count, wheel_math::gain(settings.speed), divisor);
        match settings.mode {
            ScrollMode::HighResolution => units,
            ScrollMode::Smooth if browser => {
                self.filter.input(ms, units, divisor > 1);
                0
            }
            _ => {
                // Signed division requires the same travel in either direction.
                // Keep slow increments across pauses, even over 300 ms.
                self.carry += units;
                let out = self.carry / NOTCH * NOTCH;
                self.carry -= out;
                out
            }
        }
    }
}

/// Return movement to emit, pending counts and the established direction.
/// A start or reversal must clear the threshold. Once it does, release all
/// held counts. This also rejects a brief reverse twitch as free-spin ends.
fn deadzone_step(delta: i32, deadzone: i32, pending: i32, dir: i32) -> (Option<i32>, i32, i32) {
    if deadzone <= 0 {
        // Filter off: forward everything, still tracking direction so turning
        // the deadzone back on mid-scroll behaves.
        return (
            Some(delta),
            0,
            if delta != 0 { delta.signum() } else { dir },
        );
    }
    if dir != 0 && delta.signum() == dir {
        // Continuing the scroll abandons any partial reversal.
        return (Some(delta), 0, dir);
    }
    // Starting a scroll (dir == 0) or pushing against it: accumulate until the
    // threshold is crossed. Summing rather than taking the largest means a
    // finger rocking the wheel cancels itself out and never reaches it, which
    // is exactly the motion we are trying to ignore.
    let pending = pending + delta;
    if pending.abs() >= deadzone {
        (Some(pending), 0, pending.signum())
    } else {
        (None, pending, dir)
    }
}

/// Direct mode retains fractions of a Windows unit between reports. Drop
/// the fraction on reversal so it cannot shorten the first step back.
fn scale_step(delta: i32, mult: i32, remainder: i32) -> (i32, i32) {
    // Opposite signs mean the wheel just changed direction.
    let remainder = if remainder.signum() * delta.signum() < 0 {
        0
    } else {
        remainder
    };
    let scaled = delta * NOTCH + remainder;
    (scaled / mult, scaled % mult)
}

struct Movement {
    at: Instant,
    target: state::WheelTarget,
    high: bool,
    count: i16,
}

pub(super) struct Output {
    pub settings: Settings,
    tx: Sender<Option<Movement>>,
    stopped: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Output {
    pub fn start(settings: Settings) -> std::io::Result<Self> {
        let (tx, rx) = crossbeam_channel::bounded(256);
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&stopped);
        let thread = std::thread::Builder::new()
            .name("wheel-output".into())
            .spawn(move || run(settings, rx, &stop, state::wheel_target, injector::wheel))?;
        Ok(Self {
            settings,
            tx,
            stopped,
            thread: Some(thread),
        })
    }

    pub fn report(&self, high: bool, count: i16) {
        let Some(target) = state::wheel_target() else {
            return;
        };
        let movement = Movement {
            at: Instant::now(),
            target,
            high,
            count,
        };
        if self.tx.try_send(Some(movement)).is_err() {
            // A stalled injector must never stall the device request loop.
            state::report_wheel_injection_failure();
        }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        let _ = self.tx.try_send(None);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    settings: Settings,
    rx: Receiver<Option<Movement>>,
    stopped: &AtomicBool,
    current_target: impl Fn() -> Option<state::WheelTarget>,
    emit: impl Fn(i32),
) {
    let mut motion = Motion::default();
    let mut target = None;
    let mut origin = Instant::now();
    let mut next_frame = None;
    while !stopped.load(Ordering::Acquire) {
        // An incoming report must not postpone a frame already scheduled.
        // Once the filter settles the thread blocks without an idle timer.
        let event = match next_frame {
            Some(deadline) if Instant::now() >= deadline => Err(RecvTimeoutError::Timeout),
            Some(deadline) => rx.recv_deadline(deadline),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let delta = match event {
            Ok(Some(m)) => {
                if target != Some(m.target) {
                    motion = Motion::default();
                    target = Some(m.target);
                    origin = m.at;
                    next_frame = None;
                }
                let ms = m.at.duration_since(origin).as_millis() as u64;
                motion.report(settings, m.target.browser, ms, m.high, m.count)
            }
            Err(RecvTimeoutError::Timeout) => {
                next_frame = None;
                motion.filter.frame()
            }
            Ok(None) | Err(RecvTimeoutError::Disconnected) => break,
        };
        if stopped.load(Ordering::Acquire) {
            break;
        }
        if target != current_target() {
            motion = Motion::default();
            target = None;
            next_frame = None;
            continue;
        }
        // WM_MOUSEWHEEL carries a signed 16-bit delta. At 10x speed a
        // batched spin can exceed that and wrap into the opposite direction.
        const MAX_DELTA: i32 = i16::MAX as i32 / NOTCH * NOTCH;
        let mut remaining = delta;
        while remaining != 0 {
            let chunk = remaining.clamp(-MAX_DELTA, MAX_DELTA);
            emit(chunk);
            remaining -= chunk;
            if remaining != 0 && (stopped.load(Ordering::Acquire) || target != current_target()) {
                break;
            }
        }
        if motion.filter.pending() {
            next_frame.get_or_insert_with(|| Instant::now() + FRAME);
        } else {
            next_frame = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn master(mode: ScrollMode) -> Settings {
        Settings {
            mode,
            speed: 50,
            invert: false,
            multiplier: NonZeroU8::new(8).unwrap(),
            deadzone: 2,
        }
    }

    // MX Master 2S over Bluetooth. All 38 reports had flags 0x11.
    // Relative milliseconds, then count. The two slow notches include pauses
    // longer than the direct path's 300 ms nudge timeout.
    const UP: [u64; 8] = [0, 345, 562, 593, 615, 630, 675, 1643];
    const DOWN: [u64; 8] = [3450, 3562, 3637, 4080, 4455, 4477, 4507, 6850];
    const SPIN: [(u64, i16); 22] = [
        (8032, 2),
        (8039, 4),
        (8047, 12),
        (8049, 16),
        (8055, 8),
        (8062, 8),
        (8065, 8),
        (8071, 7),
        (8076, 7),
        (8084, 9),
        (8086, 4),
        (8092, 6),
        (8093, 15),
        (8099, 5),
        (8104, 5),
        (8110, 4),
        (8115, 4),
        (8122, 8),
        (8130, 3),
        (8137, 5),
        (8145, 4),
        (8152, 3),
    ];

    #[test]
    fn slow_detents_and_the_measured_spin_keep_their_distance_in_steps() {
        let settings = master(ScrollMode::Smooth);
        let mut motion = Motion::default();
        for (times, sign) in [(UP, 1), (DOWN, -1)] {
            for (i, ms) in times.into_iter().enumerate() {
                let out = motion.report(settings, false, ms, true, sign);
                assert_eq!(out, if i == 7 { i32::from(sign) * 120 } else { 0 });
            }
        }
        let steps: Vec<_> = SPIN
            .into_iter()
            .map(|(ms, count)| motion.report(settings, false, ms, true, count))
            .filter(|out| *out != 0)
            .collect();
        assert_eq!(
            steps,
            [240, 240, 120, 120, 120, 120, 120, 120, 120, 240, 120, 120, 120, 120, 120]
        );
        assert_eq!(steps.iter().sum::<i32>(), 2160);
        assert_eq!(motion.carry, 45);
        assert_eq!(motion.report(settings, false, 8200, true, 5), 120);
    }

    #[test]
    fn the_same_spin_in_a_browser_uses_each_report_time() {
        let mut motion = Motion::default();
        let mut spin = SPIN.into_iter().peekable();
        let frames: [i32; 17] = std::array::from_fn(|frame| {
            let deadline = SPIN[0].0 + (frame as u64 + 1) * 16;
            while let Some((ms, count)) = spin.next_if(|(ms, _)| *ms <= deadline) {
                motion.report(master(ScrollMode::Smooth), true, ms, true, count);
            }
            motion.filter.frame()
        });
        assert_eq!(
            frames,
            [187, 543, 326, 514, 132, 199, 96, 106, 32, 20, 12, 7, 4, 3, 1, 1, 1]
        );
    }

    #[test]
    fn standard_reports_bypass_the_direct_deadzone_and_reset_partial_motion() {
        let settings = master(ScrollMode::HighResolution);
        let mut motion = Motion::default();
        assert_eq!(motion.report(settings, false, 0, true, 1), 0);
        assert_eq!(motion.report(settings, false, 10, false, 1), 120);
        assert_eq!(motion.report(settings, false, 25, false, 1), 120);
        assert_eq!(motion.report(settings, false, 40, true, 1), 0);
        assert_eq!(motion.report(settings, false, 45, true, 1), 30);
        assert_eq!(motion.report(settings, false, 46, true, 1), 15);
        assert_eq!(motion.report(settings, false, 400, true, 1), 0);
    }

    #[test]
    fn speed_inversion_and_resolution_changes_apply_once() {
        let mut settings = master(ScrollMode::Standard);
        let mut motion = Motion::default();
        settings.invert = true;
        settings.speed = 0;
        for i in 0..10 {
            assert_eq!(
                motion.report(settings, true, i, false, 1),
                if i == 9 { -120 } else { 0 }
            );
        }
        settings.speed = 100;
        assert_eq!(motion.report(settings, false, 10, false, -1), 1200);
        assert_eq!(motion.report(settings, false, 11, true, 1), -120);
        assert_eq!(motion.carry, -30);
        assert_eq!(motion.report(settings, false, 12, false, 1), -1200);
        assert_eq!(motion.carry, 0);
    }

    #[test]
    fn browser_frames_match_the_measured_curves_and_drain_to_idle() {
        let settings = master(ScrollMode::Smooth);
        let mut motion = Motion::default();
        assert_eq!(motion.report(settings, true, 0, true, 8), 0);
        assert_eq!(std::array::from_fn(|_| motion.filter.frame()), [4, 5, 3, 4]);
        // A standard report starts fresh after a resolution switch.
        assert_eq!(motion.report(settings, true, 20, false, 1), 0);
        assert_eq!(std::array::from_fn(|_| motion.filter.frame()), [6, 6, 6, 6]);
        for _ in 0..200 {
            if !motion.filter.pending() {
                break;
            }
            motion.filter.frame();
        }
        assert!(!motion.filter.pending());
        let mut motion = Motion::default();
        let mut report = 0;
        let frames: [i32; 10] = std::array::from_fn(|frame| {
            while report < 8 && report * 8 <= (frame as u64 + 1) * 16 {
                motion.report(settings, true, report * 8, true, 1);
                report += 1;
            }
            motion.filter.frame()
        });
        assert_eq!(frames, [3, 11, 20, 17, 13, 11, 7, 7, 4, 4]);
    }

    #[test]
    fn a_new_window_or_click_generation_cannot_spend_old_carry() {
        let first = state::WheelTarget {
            generation: 1,
            window: 10,
            browser: false,
        };
        let second = state::WheelTarget {
            window: 11,
            ..first
        };
        let third = state::WheelTarget {
            generation: 2,
            ..second
        };
        let (tx, rx) = crossbeam_channel::unbounded();
        let targets = [first, second, third, third];
        for (target, count) in targets.into_iter().zip([7, 1, 7, 1]) {
            tx.send(Some(Movement {
                at: Instant::now(),
                target,
                high: true,
                count,
            }))
            .unwrap();
        }
        drop(tx);
        let index = std::cell::Cell::new(0);
        let output = std::cell::RefCell::new(Vec::new());
        run(
            master(ScrollMode::Smooth),
            rx,
            &AtomicBool::new(false),
            || {
                let i = index.get();
                index.set(i + 1);
                Some(targets[i])
            },
            |delta| output.borrow_mut().push((index.get(), delta)),
        );
        assert_eq!(output.into_inner(), [(4, 120)]);
    }

    #[test]
    fn a_fast_batched_spin_cannot_wrap_the_signed_windows_delta() {
        let target = state::WheelTarget {
            generation: 1,
            window: 10,
            browser: false,
        };
        let (tx, rx) = crossbeam_channel::unbounded();
        for count in [34, -34] {
            tx.send(Some(Movement {
                at: Instant::now(),
                target,
                high: false,
                count,
            }))
            .unwrap();
        }
        drop(tx);
        let mut settings = master(ScrollMode::Standard);
        settings.speed = 100;
        let output = std::cell::RefCell::new(Vec::new());
        run(
            settings,
            rx,
            &AtomicBool::new(false),
            || Some(target),
            |delta| output.borrow_mut().push(delta),
        );
        assert_eq!(output.into_inner(), [32760, 8040, -32760, -8040]);
    }

    #[test]
    fn worker_delivers_a_frame_during_hid_idle_and_cancels_the_tail() {
        let target = state::WheelTarget {
            generation: 1,
            window: 10,
            browser: true,
        };
        let (tx, rx) = crossbeam_channel::unbounded();
        tx.send(Some(Movement {
            at: Instant::now(),
            target,
            high: true,
            count: 8,
        }))
        .unwrap();
        let output = std::cell::RefCell::new(Vec::new());
        let calls = std::cell::Cell::new(0);
        run(
            master(ScrollMode::Smooth),
            rx,
            &AtomicBool::new(false),
            || {
                calls.set(calls.get() + 1);
                if calls.get() < 3 {
                    Some(target)
                } else {
                    tx.send(None).unwrap();
                    None
                }
            },
            |delta| output.borrow_mut().push(delta),
        );
        assert_eq!(output.into_inner(), [4]);
    }

    /// The wheel reports 8 increments per detent on the MX Master 2S.
    const DETENT: i32 = 8;
    const DEADZONE: i32 = 4;

    /// Not yet scrolling.
    const IDLE: i32 = 0;

    #[test]
    fn a_deliberate_detent_scrolls_immediately() {
        let (emit, pending, dir) = deadzone_step(DETENT, DEADZONE, 0, IDLE);
        assert_eq!(emit, Some(DETENT), "a full detent must not be held back");
        assert_eq!(pending, 0);
        assert_eq!(dir, 1, "now scrolling down");
    }

    #[test]
    fn a_nudge_below_the_threshold_is_swallowed() {
        let (emit, pending, dir) = deadzone_step(2, DEADZONE, 0, IDLE);
        assert_eq!(emit, None);
        assert_eq!(pending, 2, "held, not discarded");
        assert_eq!(dir, IDLE, "not scrolling yet");
    }

    #[test]
    fn nudges_that_add_up_release_everything_held() {
        let (emit, pending, _) = deadzone_step(2, DEADZONE, 0, IDLE);
        assert_eq!(emit, None);
        // Second nudge crosses the threshold: both must come out, or slow
        // scrolling would silently lose movement.
        let (emit, pending, dir) = deadzone_step(2, DEADZONE, pending, IDLE);
        assert_eq!(emit, Some(4));
        assert_eq!(pending, 0);
        assert_eq!(dir, 1);
    }

    #[test]
    fn rocking_back_and_forth_never_scrolls() {
        // A finger resting on the wheel: it drifts one way, then back.
        let mut pending = 0;
        for delta in [1, 1, -1, -2, 1, -1, 1] {
            let (emit, p, dir) = deadzone_step(delta, DEADZONE, pending, IDLE);
            assert_eq!(
                emit, None,
                "{delta} from pending {pending} should not scroll"
            );
            assert_eq!(dir, IDLE);
            pending = p;
        }
    }

    #[test]
    fn once_scrolling_the_smallest_forward_movement_passes() {
        let (emit, _, dir) = deadzone_step(1, DEADZONE, 0, 1);
        assert_eq!(emit, Some(1), "a scroll in progress must not be clipped");
        assert_eq!(dir, 1);
    }

    #[test]
    fn negative_movement_crosses_the_threshold_too() {
        let (emit, _, dir) = deadzone_step(-DETENT, DEADZONE, 0, IDLE);
        assert_eq!(
            emit,
            Some(-DETENT),
            "scrolling up must work like scrolling down"
        );
        assert_eq!(dir, -1);
    }

    #[test]
    fn a_zero_deadzone_disables_the_filter() {
        let (emit, _, dir) = deadzone_step(1, 0, 0, IDLE);
        assert_eq!(emit, Some(1));
        assert_eq!(dir, 1);
    }

    /// The bug this guards against: a free-spinning wheel coasting to a stop
    /// emits a small backward increment. While scrolling down it must not reach
    /// Windows as an upward scroll.
    #[test]
    fn a_backward_twitch_while_scrolling_is_swallowed() {
        // Scrolling down (dir = +1); the wheel settles back one increment.
        let (emit, pending, dir) = deadzone_step(-1, DEADZONE, 0, 1);
        assert_eq!(emit, None, "a settling twitch must not scroll backward");
        assert_eq!(pending, -1, "held against the current direction");
        assert_eq!(dir, 1, "still a downward scroll");
    }

    #[test]
    fn several_backward_twitches_still_do_not_reverse() {
        // Even a few increments of coast-back stay under the threshold.
        let mut pending = 0;
        for _ in 0..3 {
            let (emit, p, dir) = deadzone_step(-1, DEADZONE, pending, 1);
            assert_eq!(emit, None);
            assert_eq!(dir, 1);
            pending = p;
        }
        assert_eq!(pending, -3);
    }

    #[test]
    fn a_deliberate_reversal_is_honored() {
        // Genuinely scrolling back up: once the backward movement clears the
        // deadzone it comes through and the direction flips.
        let (emit, _, dir) = deadzone_step(-DEADZONE, DEADZONE, 0, 1);
        assert_eq!(emit, Some(-DEADZONE), "a real reversal must get through");
        assert_eq!(dir, -1, "now scrolling up");
    }

    #[test]
    fn resuming_forward_abandons_a_half_built_reversal() {
        // A couple of backward twitches were held while scrolling down...
        let (_, pending, _) = deadzone_step(-1, DEADZONE, 0, 1);
        let (_, pending, _) = deadzone_step(-1, DEADZONE, pending, 1);
        assert_eq!(pending, -2);
        // ...then the wheel keeps going down. The twitches are dropped, not
        // emitted as a phantom upward scroll.
        let (emit, pending, dir) = deadzone_step(3, DEADZONE, pending, 1);
        assert_eq!(emit, Some(3), "forward movement is never clipped");
        assert_eq!(pending, 0, "the half-built reversal is discarded");
        assert_eq!(dir, 1);
    }

    /// The MX Master 2S multiplier divides 120 evenly, so nothing is ever left
    /// over and the remainder is a non-issue on that hardware.
    #[test]
    fn a_dividing_multiplier_never_leaves_a_remainder() {
        assert_eq!(scale_step(1, 8, 0), (15, 0));
        assert_eq!(scale_step(-1, 8, 0), (-15, 0));
    }

    /// A multiplier that does not divide 120 leaves a fraction that must be
    /// carried, or a slow scroll would be rounded away one increment at a time.
    #[test]
    fn a_fraction_is_carried_across_same_direction_reports() {
        // 120 / 16 = 7 remainder 8.
        assert_eq!(scale_step(1, 16, 0), (7, 8));
        // Next increment the same way spends the carried 8: 128 / 16 = 8.
        assert_eq!(scale_step(1, 16, 8), (8, 0));
    }

    /// The bug: a fraction accumulated scrolling one way must not bleed into the
    /// first step of a scroll back the other way.
    #[test]
    fn the_carry_is_dropped_when_the_wheel_reverses() {
        // Scrolling down left a positive fraction behind.
        let (_, remainder) = scale_step(1, 16, 0);
        assert_eq!(remainder, 8);
        // Now reverse. With the stale +8 carried it would be -112 / 16; dropped,
        // it is a clean -120 / 16, and the leftover now points the new way.
        let (out, remainder) = scale_step(-1, 16, remainder);
        assert_eq!(out, -7);
        assert!(remainder <= 0, "the carry must not still point the old way");
        // Continuing back up spends that fraction: -128 / 16 = -8.
        assert_eq!(scale_step(-1, 16, remainder), (-8, 0));
    }
}

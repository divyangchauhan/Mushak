use super::model::{smartshift, wheel_mode, Wheel};
use std::num::NonZeroU8;

fn master(speed: u8, smooth: bool, exe: &str) -> Wheel {
    Wheel::new(NonZeroU8::new(8).unwrap(), speed, smooth, exe, false)
}

#[test]
fn resolution_tracks_the_ratchet_only_when_smoothing() {
    assert_eq!(wheel_mode(false, true, true, false), 0x01);
    assert_eq!(wheel_mode(false, true, false, false), 0x03);
    assert_eq!(wheel_mode(true, false, false, false), 0x01);
    assert_eq!(wheel_mode(false, false, false, false), 0x00);
}

#[test]
fn invert_once_at_the_owner_of_the_scroll() {
    assert_eq!(wheel_mode(false, false, true, true), 0x04);
    assert_eq!(wheel_mode(false, true, false, true), 0x03);
    let mut wheel = Wheel::new(NonZeroU8::new(8).unwrap(), 50, false, "editor.exe", true);
    assert_eq!(wheel.report(0, 0x11, 8), -120);
    assert_eq!(wheel.report(15, 0x01, -1), 120);
}

#[test]
fn smartshift_rounds_the_drop_before_subtracting_from_fifty() {
    assert_eq!(
        [0, 25, 26, 50, 75, 100].map(|s| smartshift(true, s)),
        [50, 38, 38, 27, 15, 4]
    );
    assert_eq!(smartshift(false, 50), 255);
}

#[test]
fn the_report_flag_decides_the_divisor_even_during_mode_changes() {
    let mut wheel = master(50, true, "notepad.exe");
    // Two standard reports 15 ms apart occurred in the MX Master 2S log.
    assert_eq!(wheel.report(0, 0x01, 1), 120);
    assert_eq!(wheel.report(15, 0x01, 1), 120);
    assert_eq!(wheel.report(30, 0x11, 1), 0);
    assert_eq!(wheel.report(40, 0x12, 7), 120);
    assert_eq!(wheel.report(45, 0x11, 0), 0);
}

#[test]
fn whole_notches_have_a_directional_bias() {
    let mut wheel = master(50, true, "other.exe");
    let mut reverse = master(50, true, "other.exe");
    for i in 0..8 {
        assert_eq!(wheel.report(i, 0x11, 1), if i == 7 { 120 } else { 0 });
        assert_eq!(reverse.report(i, 0x11, -1), if i == 0 { -120 } else { 0 });
    }
    assert_eq!(wheel.report(9, 0x11, -1), -120);
    assert_eq!(wheel.report(10, 0x11, 1), 120);
}

#[test]
fn speed_and_rounding_apply_per_report() {
    for (speed, total) in [(0, 120), (25, 360), (50, 1200), (75, 3720), (100, 12000)] {
        let mut wheel = master(speed, false, "chrome.exe");
        let sum = (0..10).map(|i| wheel.report(i, 0x11, 8)).sum::<i32>();
        assert_eq!(sum, total);
    }
    // At 0% a single increment is 1.5 Windows units and rounds to 2.
    let mut wheel = master(0, false, "chrome.exe");
    assert_eq!((0..60).map(|i| wheel.report(i, 0x11, 1)).sum::<i32>(), 120);
}

#[test]
fn both_the_foreground_name_and_the_setting_gate_smoothing() {
    for exe in ["msedge.exe", "chrome.exe", "iexplore.exe", "firefox.exe"] {
        let mut wheel = master(50, true, exe);
        assert_eq!(wheel.report(0, 0x11, 8), 0);
        assert_eq!(wheel.frame(), 4);
        let mut off = master(50, false, exe);
        assert_eq!(off.report(0, 0x11, 8), 120);
        assert_eq!(off.frame(), 0);
    }
    for exe in ["brave.exe", "chrome.exe.foo", "chrome.EXE", ""] {
        assert_eq!(master(50, true, exe).report(0, 0x11, 8), 120);
    }
}

// Reference outputs from isolated runs of the Windows agent arithmetic.
// For coincident timestamps supply the report before the frame.
fn frames(reports: &[(u64, u8, i16)]) -> [i32; 10] {
    let mut wheel = master(50, true, "chrome.exe");
    let mut input = reports.iter().peekable();
    std::array::from_fn(|i| {
        let now = (i as u64 + 1) * 16;
        while let Some(&(ms, flags, delta)) = input.next_if(|r| r.0 <= now) {
            assert_eq!(wheel.report(ms, flags, delta), 0);
        }
        wheel.frame()
    })
}

#[test]
fn a_notch_in_each_resolution_has_a_different_tail() {
    assert_eq!(frames(&[(0, 0x01, 1)]), [6, 6, 6, 6, 6, 6, 6, 6, 6, 6]);
    assert_eq!(frames(&[(0, 0x11, 8)]), [4, 5, 3, 4, 2, 3, 2, 2, 2, 1]);
}

#[test]
fn eight_fast_increments_differ_from_one_batched_report() {
    let spin: [_; 8] = std::array::from_fn(|i| (i as u64 * 8, 0x11, 1));
    assert_eq!(frames(&spin), [3, 11, 20, 17, 13, 11, 7, 7, 4, 4]);
}

#[test]
fn reports_in_the_same_millisecond_stay_in_capture_order() {
    let burst = [(0, 0x11, 1), (0, 0x11, 1), (8, 0x11, 1)];
    assert_eq!(frames(&burst), [3, 3, 3, 3, 2, 3, 1, 2, 2, 1]);
    assert_eq!(frames(&[(0, 0x11, -1), (8, 0x11, 1)]), [0; 10]);
}

#[test]
fn reversal_and_resolution_change_keep_the_outstanding_distance() {
    assert_eq!(
        frames(&[(0, 0x11, 8), (8, 0x11, 8), (32, 0x11, -4), (44, 0x11, -4)]),
        [76, 12, 0, 0, 0, -1, 0, -1, 0, 0]
    );
    assert_eq!(
        frames(&[(0, 1, 1), (16, 0x11, 8), (32, 0x11, 1), (48, 1, -1)]),
        [19, 16, 3, 3, 3, 2, 3, 3, 3, 2]
    );
}

//! Offline reference for the vertical wheel path in Options+ for Windows.
//! Deliberately reproduces quirks. See docs/vertical-wheel.md before reuse.

use std::num::NonZeroU8;

use crate::wheel_math::{self, Smoother, HIGH_RESOLUTION, NOTCH};
pub use crate::wheel_math::{smartshift, wheel_mode};

pub struct Wheel {
    multiplier: NonZeroU8,
    gain: f64,
    smooth: bool,
    carry: i32,
    filter: Smoother,
}

impl Wheel {
    /// Start a replay with one device and a fixed foreground executable name.
    /// Callers provide the basename, as seen by the foreground comparison.
    pub fn new(multiplier: NonZeroU8, speed: u8, smooth: bool, exe: &str, invert: bool) -> Self {
        let browser = wheel_math::smooth_browser(exe);
        let gain = wheel_math::gain(speed);
        Self {
            multiplier,
            gain: if invert { -gain } else { gain },
            smooth: smooth && browser,
            carry: 0,
            filter: Smoother::default(),
        }
    }

    /// Input is the flags/period byte and signed vertical count from movement
    /// event 0 of feature 0x2121. The output is in Windows wheel units.
    /// Supply nondecreasing millisecond timestamps, in capture order.
    pub fn report(&mut self, ms: u64, flags: u8, count: i16) -> i32 {
        if count == 0 {
            return 0;
        }
        let divisor = if flags & HIGH_RESOLUTION != 0 {
            self.multiplier.get()
        } else {
            1
        };
        let units = wheel_math::units(i32::from(count), self.gain, divisor);
        if self.smooth {
            self.filter.input(ms, units, divisor != 1);
            0
        } else {
            // The agent biases division by a large positive multiple of 120.
            // Euclidean division gives the same nonnegative carry. In particular
            // the very first -15 produces -120 and leaves +105 in the bucket.
            let total = self.carry + units;
            self.carry = total.rem_euclid(NOTCH);
            total - self.carry
        }
    }

    /// Advance one display update. The caller supplies the cadence.
    pub fn frame(&mut self) -> i32 {
        self.filter.frame()
    }
}

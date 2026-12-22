//! Vertical wheel calculations shared with the offline replay.
//! See docs/vertical-wheel.md for input units and replay examples.

pub const NOTCH: i32 = 120;
pub const HIGH_RESOLUTION: u8 = 0x10;

pub fn smooth_browser(exe: &str) -> bool {
    matches!(
        exe,
        "chrome.exe" | "msedge.exe" | "firefox.exe" | "iexplore.exe"
    )
}

pub fn gain(speed: u8) -> f64 {
    10_f64.powf(f64::from(speed.min(100)) / 50.0 - 1.0)
}

pub fn units(count: i32, gain: f64, divisor: u8) -> i32 {
    (f64::from(count) * f64::from(NOTCH) * (gain / f64::from(divisor))).round() as i32
}

/// Compose the three relevant mode bits. Another setting, such as speed,
/// can already require diversion. Device inversion belongs on native reports.
pub fn wheel_mode(divert: bool, smooth: bool, ratcheted: bool, invert: bool) -> u8 {
    let target = divert || smooth;
    u8::from(target) | (u8::from(smooth && !ratcheted) << 1) | (u8::from(invert && !target) << 2)
}

/// Maps a UI percentage to the HID++ auto-disengage byte.
pub fn smartshift(enabled: bool, sensitivity: u8) -> u8 {
    if enabled {
        50 - ((u16::from(sensitivity.min(100)) * 46 + 50) / 100) as u8
    } else {
        255
    }
}

#[derive(Default)]
pub struct Smoother {
    last_high: Option<(u64, i32)>,
    last_input: Option<(u64, i32)>,
    velocity: f64,
    high: bool,
    target: f64,
    position: f64,
    response: f64,
    limit: f64,
    fraction: f64,
}

impl Smoother {
    pub fn input(&mut self, ms: u64, units: i32, high: bool) {
        self.high = high;
        let mut delta = f64::from(units);
        if high {
            if let Some((last, prev)) = self.last_high {
                if prev.signum() == units.signum() && units != 0 {
                    // Reports can share a millisecond. Nonzero motion then
                    // has infinite speed and reaches the maximum boost.
                    let speed = (delta * 1000.0 / (ms - last) as f64).abs();
                    let boost = 1.0 + 2.0 * ((speed - 120.0) / (1000.0 - 120.0)).clamp(0.0, 1.0);
                    delta = (delta * boost).trunc();
                }
            }
            self.last_high = Some((ms, units));
        }

        // Estimate speed in wheel units per millisecond. The standard mode
        // uses a curved response for slow input, including the first report.
        let previous = self.last_input.replace((ms, units));
        let interval = previous
            .and_then(|(t, prev)| (prev.signum() == units.signum()).then_some((ms - t) as f64));
        let mut rate = match interval {
            Some(dt) if delta != 0.0 => delta.abs() / dt,
            _ => 0.0,
        };
        if !high && rate < 0.06 {
            let ratio = 0.06 / rate.max(0.015);
            rate = 0.06 * ratio * ratio;
        }
        self.velocity = if let Some(dt) = interval {
            let weight = 0.3 + dt.max(8.0) / 1000.0;
            (self.velocity.min(1.0) + rate * weight) / (1.0 + weight)
        } else {
            rate
        };

        self.target += delta;
        let pending = self.target - self.position;
        let (slow, fast, span) = if high {
            (0.03, 6.0, 0.09)
        } else {
            (0.06, 12.0, 0.99)
        };
        // Convert velocity to the proportion of the outstanding distance
        // to consume on the next frame. Fast spins can raise this floor.
        let slope = span / (fast - slow);
        self.response = (self.velocity * slope + (0.01 - slow * slope)).clamp(0.01, 1.0);
        if high {
            self.response = self.response.max((pending.abs() / 1000.0).min(1.0));
        }
        self.limit = pending.abs() * self.response * if high { 1.0 } else { 0.6 };
    }

    /// Once the next step falls below the output cutoff, subsequent frames
    /// cannot produce a delta until more input arrives.
    pub fn pending(&self) -> bool {
        ((self.target - self.position) * self.response)
            .abs()
            .min(self.limit)
            >= 0.04
    }

    pub fn frame(&mut self) -> i32 {
        let pending = self.target - self.position;
        let step = (pending * self.response).clamp(-self.limit, self.limit);
        self.response = self.response.min(if self.high { 0.4 } else { 0.2 });
        let old = self.position;
        self.position += step;
        let moved = self.position - old;
        // The cutoff applies before high-resolution gain compensation.
        if moved.abs() >= 0.04 {
            self.fraction += moved / if self.high { 3.0 } else { 1.0 };
        }
        let output = self.fraction.trunc() as i32;
        self.fraction -= f64::from(output);
        output
    }
}

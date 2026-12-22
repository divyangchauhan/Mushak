//! Pipe in one record per line. An input report is "ms flags_hex signed_count".
//! A line with just "ms" represents a display update. Nothing goes to Windows.

pub mod model;
#[path = "../../src/wheel_math.rs"]
pub mod wheel_math;

#[cfg(test)]
mod tests;

use model::Wheel;
use std::io::{self, BufRead};
use std::num::NonZeroU8;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [multiplier, speed, exe, mode, direction] = args.as_slice() else {
        return Err("usage: wheel_replay <multiplier> <speed 0..100> <exe> <smooth|steps> <standard|invert>".into());
    };
    let speed: u8 = speed.parse()?;
    if speed > 100
        || !matches!(mode.as_str(), "smooth" | "steps")
        || !matches!(direction.as_str(), "standard" | "invert")
    {
        return Err("expected 0..100, smooth or steps, and standard or invert".into());
    }
    let smooth = mode == "smooth";
    let invert = direction == "invert";
    let mut wheel = Wheel::new(multiplier.parse::<NonZeroU8>()?, speed, smooth, exe, invert);

    let mut last = 0;
    for line in io::stdin().lock().lines() {
        let line = line?;
        let mut fields = line.split_whitespace();
        let Some(time) = fields.next() else { continue };
        let ms: u64 = time.parse()?;
        if ms < last {
            return Err("timestamps must be nondecreasing".into());
        }
        last = ms;
        let output = match (fields.next(), fields.next(), fields.next()) {
            (None, None, None) => wheel.frame(),
            (Some(flags), Some(count), None) => wheel.report(
                ms,
                u8::from_str_radix(flags.trim_start_matches("0x"), 16)?,
                count.parse()?,
            ),
            _ => return Err("expected ms alone or ms flags_hex signed_count".into()),
        };
        if output != 0 {
            println!("{ms} {output}");
        }
    }
    Ok(())
}

//! Feature 0x2121 HIRES_WHEEL (smooth/high-resolution scrolling + invert).
//!
//! function 0 getWheelCapability -> multiplier, flags
//! function 1 getMode -> mode byte
//! function 2 setMode <- mode byte
//! function 3 getRatchetSwitch -> bit 0 set when ratcheted
//! event 0    wheelMovement: resolution and period, then int16 BE delta
//! event 1    ratchetSwitch: same layout as function 3
//!
//! mode bits: 0x01 target (divert to HID++), 0x02 high-resolution, 0x04 invert.
//!
//! High resolution requires diversion. Otherwise Windows can treat each of
//! the eight increments on an MX Master 2S as a whole notch. While diverted,
//! the mouse sends no native wheel input. Restore it before leaving.

mod output;

use crate::config::{DeviceConfig, ScrollMode};
use crate::hidpp::{device::Device, protocol::Report};
use crate::{state, wheel_math};
use anyhow::{anyhow, Result};
use output::{Output, Settings};
use std::cell::{Cell, RefCell};
use std::num::NonZeroU8;

const MODE_TARGET: u8 = 0x01;
const MODE_HIRES: u8 = 0x02;
const MODE_INVERT: u8 = 0x04;
const MODE_MASK: u8 = MODE_TARGET | MODE_HIRES | MODE_INVERT;

#[derive(Default)]
pub(crate) struct Wheel {
    pub has_ratchet: bool,
    mode: Cell<Option<u8>>,
    pending_ratchet: Cell<Option<bool>>,
    output: RefCell<Option<Output>>,
}

impl Wheel {
    pub fn has_pending_switch(&self) -> bool {
        self.pending_ratchet.get().is_some()
    }

    pub fn stop(&self) {
        self.output.take();
        self.pending_ratchet.set(None);
    }
}

fn requested_mode(settings: Settings, native: bool, ratcheted: bool) -> u8 {
    if native {
        return wheel_math::wheel_mode(false, false, false, settings.invert);
    }
    match settings.mode {
        ScrollMode::HighResolution => MODE_TARGET | MODE_HIRES,
        ScrollMode::Standard | ScrollMode::Smooth => wheel_math::wheel_mode(
            settings.speed != 50,
            settings.mode == ScrollMode::Smooth,
            ratcheted,
            settings.invert,
        ),
    }
}

fn movement(rep: &Report) -> Option<(bool, i16)> {
    if rep.function() != 0 || rep.raw.len() < 7 {
        return None;
    }
    let count = i16::from_be_bytes([rep.param(1), rep.param(2)]);
    (count != 0).then_some((rep.param(0) & wheel_math::HIGH_RESOLUTION != 0, count))
}

impl Device {
    fn hires_index(&self) -> Result<u8> {
        self.features
            .hires_wheel
            .ok_or_else(|| anyhow!("no HIRES_WHEEL feature"))
    }

    pub(crate) fn get_wheel_mode(&self) -> Result<u8> {
        let idx = self.hires_index()?;
        let rep = self.request(idx, 1, &[])?;
        if rep.raw.len() < 5 {
            return Err(anyhow!("truncated wheel mode"));
        }
        Ok(rep.param(0))
    }

    /// function 0 getWheelCapability -> multiplier, flags.
    ///
    /// The multiplier is how many increments the wheel reports per detent once
    /// high-resolution mode is on.
    pub(crate) fn get_wheel_capability(&self) -> Result<(u8, u8)> {
        let idx = self.hires_index()?;
        let rep = self.request(idx, 0, &[])?;
        if rep.raw.len() < 6 {
            return Err(anyhow!("truncated wheel capability"));
        }
        Ok((rep.param(0), rep.param(1)))
    }

    fn set_wheel_mode(&self, mode: u8) -> Result<()> {
        let idx = self.hires_index()?;
        self.request(idx, 2, &[mode])?;
        self.wheel.mode.set(Some(mode));
        state::update_device_status(|s| s.hires_on = Some(mode & MODE_HIRES != 0));
        Ok(())
    }

    fn get_ratchet(&self) -> Result<bool> {
        let rep = self.request(self.hires_index()?, 3, &[])?;
        if rep.raw.len() < 5 {
            return Err(anyhow!("truncated ratchet state"));
        }
        Ok(rep.param(0) & 1 != 0)
    }

    pub(crate) fn apply_wheel_mode(&self) {
        if let Err(e) = self.configure_wheel(
            &state::config().device,
            state::wheel_native_fallback(),
            state::options_owns_wheel(),
        ) {
            tracing::warn!("applying wheel mode failed: {e:#}");
        }
    }

    pub(crate) fn configure_wheel(
        &self,
        config: &DeviceConfig,
        native: bool,
        other_owner: bool,
    ) -> Result<()> {
        if other_owner {
            self.wheel.stop();
            self.wheel.mode.set(None);
            return Ok(());
        }
        let Some(multiplier) = self.capabilities.wheel_multiplier.and_then(NonZeroU8::new) else {
            return Ok(());
        };
        let settings = Settings::new(config, multiplier, self.capabilities.invert_scroll);
        let current = match self.get_wheel_mode() {
            Ok(current) => current,
            // If the mode read failed while SendInput is blocked, still try
            // to release an owned divert using the last acknowledged bits.
            Err(error) if native => self.wheel.mode.get().ok_or(error)?,
            Err(error) => return Err(error),
        };
        self.wheel.pending_ratchet.set(None);
        let ratcheted = !native
            && settings.mode == ScrollMode::Smooth
            && self.wheel.has_ratchet
            && self.get_ratchet().unwrap_or_else(|e| {
                tracing::warn!("ratchet read failed, using standard resolution: {e:#}");
                true
            });
        let mode = (current & !MODE_MASK) | requested_mode(settings, native, ratcheted);
        if mode & MODE_TARGET != 0
            && self.wheel.output.borrow().as_ref().map(|out| out.settings) != Some(settings)
        {
            // Have a consumer ready before a write can divert the first report.
            let output = Output::start(settings)?;
            self.wheel.output.replace(Some(output));
        }
        if current != mode {
            tracing::info!("wheel {:?}: {current:#04x} -> {mode:#04x}", settings.mode);
            self.set_wheel_mode(mode)?;
        } else {
            self.wheel.mode.set(Some(mode));
        }
        if mode & MODE_TARGET == 0 {
            self.wheel.stop();
        }
        Ok(())
    }

    pub(crate) fn on_wheel_event(&self, rep: &Report) {
        if rep.function() == 1 && self.wheel.has_ratchet && rep.raw.len() >= 5 {
            // request_timeout can route events while awaiting an unrelated
            // reply. Only the outer device loop may send the next command.
            self.wheel.pending_ratchet.set(Some(rep.param(0) & 1 != 0));
        } else if let Some((high, count)) = movement(rep) {
            if let Some(output) = self.wheel.output.borrow().as_ref() {
                output.report(high, count);
            }
        }
    }

    pub(crate) fn flush_ratchet(&self) -> Result<()> {
        let Some(ratcheted) = self.wheel.pending_ratchet.take() else {
            return Ok(());
        };
        let Some(mode) = self.wheel.mode.get() else {
            return Ok(());
        };
        let Some(settings) = self.wheel.output.borrow().as_ref().map(|o| o.settings) else {
            return Ok(());
        };
        if settings.mode != ScrollMode::Smooth
            || state::wheel_native_fallback()
            || state::options_owns_wheel()
        {
            return Ok(());
        }
        let next = (mode & !MODE_MASK) | requested_mode(settings, false, ratcheted);
        if next != mode {
            self.set_wheel_mode(next)?;
        }
        Ok(())
    }

    /// A diverted wheel stops reaching Windows once we exit. Restore the
    /// configured direction in hardware when returning it to native input.
    pub(crate) fn restore_wheel(&self) {
        self.wheel.stop();
        if state::options_owns_wheel() || !self.capabilities.hires_scroll {
            return;
        }
        let current = self
            .get_wheel_mode()
            .ok()
            .or(self.wheel.mode.get())
            .unwrap_or(0);
        let invert = state::config().device.invert_scroll && self.capabilities.invert_scroll;
        let mode = (current & !MODE_MASK) | if invert { MODE_INVERT } else { 0 };
        if let Err(e) = self.set_wheel_mode(mode) {
            tracing::warn!("restoring wheel failed: {e:#}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_resolution_and_signed_big_endian_counts_only_from_movement() {
        for (flags, hi, lo, expected) in [
            (0x01, 0, 1, Some((false, 1))),
            (0x12, 0xff, 0xf8, Some((true, -8))),
            (0x1f, 1, 2, Some((true, 258))),
            (0x11, 0x80, 0, Some((true, i16::MIN))),
            (0x11, 0, 0, None),
        ] {
            assert_eq!(
                movement(&Report::new(&[0x11, 0xff, 14, 0, flags, hi, lo])),
                expected
            );
        }
        assert_eq!(movement(&Report::new(&[0x11, 0xff, 14, 0, 1, 2])), None);
        assert_eq!(
            movement(&Report::new(&[0x11, 0xff, 14, 0x10, 1, 0, 1])),
            None
        );
    }
}

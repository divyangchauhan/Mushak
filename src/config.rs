//! Configuration model + TOML persistence.
//!
//! The config is intentionally serialization-friendly: every enum uses either
//! unit variants (serialized as bare strings) or an internally-tagged `kind`
//! field so the resulting `config.toml` stays human-editable.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Keyboard modifier keys that can accompany a remapped action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Modifier {
    Ctrl,
    Alt,
    Shift,
    Win,
}

/// What a button / gesture outcome does when triggered.
///
/// Keyboard actions go to the injector; hardware actions go to the device worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Action {
    /// Let the original OS event through untouched.
    PassThrough,
    /// Swallow the event and do nothing.
    Disabled,
    /// Toggle ratchet/free-spin for the current connection.
    ShiftWheelMode,
    /// Toggle two sensor DPI values for the current connection.
    ChangePointerSpeed { first: u16, second: u16 },
    /// Synthesize a key chord (`mods` held while `vk` is tapped).
    Key {
        #[serde(default)]
        mods: Vec<Modifier>,
        /// Windows virtual-key code (e.g. 0x57 == 'W').
        vk: u16,
    },
}

impl Action {
    pub fn key(mods: &[Modifier], vk: u16) -> Self {
        Action::Key {
            mods: mods.to_vec(),
            vk,
        }
    }

    /// True when this action replaces the native event (so the up-event of a
    /// physical button should also be swallowed).
    pub fn intercepts(&self) -> bool {
        !matches!(self, Action::PassThrough)
    }
}

impl Default for Action {
    fn default() -> Self {
        Action::PassThrough
    }
}

/// The three hook-remappable physical buttons on the MX Master 2S.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseButton {
    /// Side "back" button (XBUTTON1).
    Back,
    /// Side "forward" button (XBUTTON2).
    Forward,
    /// Wheel / middle click.
    Middle,
}

/// Actions for the hook-remappable buttons within a single profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ButtonMap {
    pub back: Action,
    pub forward: Action,
    pub middle: Action,
    /// Extra HID++ control IDs, encoded as four lowercase hex digits.
    pub controls: BTreeMap<String, Action>,
}

impl Default for ButtonMap {
    fn default() -> Self {
        ButtonMap {
            back: Action::PassThrough,
            forward: Action::PassThrough,
            middle: Action::PassThrough,
            controls: BTreeMap::new(),
        }
    }
}

impl ButtonMap {
    pub fn control_action(&self, cid: u16) -> Action {
        self.controls
            .get(&format!("{cid:04x}"))
            .cloned()
            .unwrap_or_default()
    }
    pub fn get(&self, button: MouseButton) -> &Action {
        match button {
            MouseButton::Back => &self.back,
            MouseButton::Forward => &self.forward,
            MouseButton::Middle => &self.middle,
        }
    }
}

/// A named profile. The default profile has an empty `match_processes`; app
/// profiles list one or more executable basenames (case-insensitive, e.g.
/// `"chrome.exe"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    #[serde(default)]
    pub match_processes: Vec<String>,
    #[serde(default)]
    pub buttons: ButtonMap,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gestures: Option<GestureConfig>,
}

impl Profile {
    pub fn matches(&self, process: &str) -> bool {
        let p = process.to_ascii_lowercase();
        self.match_processes
            .iter()
            .any(|m| m.to_ascii_lowercase() == p)
    }
}

/// SmartShift wheel behavior (HID++ feature 0x2110).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmartShiftMode {
    /// Permanent ratchet (`autoDisengage = 255`).
    AlwaysRatchet,
    /// Permanent freespin (`wheelMode = freespin`).
    AlwaysFreespin,
    /// Auto-disengage based on a sensitivity threshold.
    SmartShift,
}

impl Default for SmartShiftMode {
    fn default() -> Self {
        SmartShiftMode::SmartShift
    }
}

/// How the vertical wheel reports movement to Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScrollMode {
    Standard,
    Smooth,
    HighResolution,
}

fn read_scroll_mode<'de, D: serde::Deserializer<'de>>(de: D) -> Result<ScrollMode, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Setting {
        Mode(ScrollMode),
        LegacyHires(bool),
    }
    Ok(match Setting::deserialize(de)? {
        Setting::Mode(mode) => mode,
        Setting::LegacyHires(true) => ScrollMode::HighResolution,
        Setting::LegacyHires(false) => ScrollMode::Standard,
    })
}

/// Device settings applied on launch and reconnect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceConfig {
    pub smartshift: SmartShiftMode,
    /// Auto-disengage threshold, bounded by the SmartShift implementation.
    pub smartshift_threshold: u8,
    #[serde(alias = "hires_scroll", deserialize_with = "read_scroll_mode")]
    pub scroll_mode: ScrollMode,
    /// Logarithmic speed slider. 50 is the physical wheel distance.
    pub scroll_speed: u8,
    /// Invert vertical scroll direction.
    pub invert_scroll: bool,
    /// Resolution in DPI (validated against the device's supported list).
    pub dpi: u16,
    /// How far the wheel must move, in high-resolution increments, before a
    /// scroll counts as deliberate. Resolution depends on the reported wheel
    /// multiplier. Movement below this threshold is held
    /// back until it adds up; once scrolling starts it runs freely until the
    /// wheel goes still, so a real scroll is never clipped.
    ///
    /// 0 disables the deadzone. Only the direct HighResolution mode uses it.
    pub scroll_deadzone: u8,
}

impl Default for DeviceConfig {
    fn default() -> Self {
        DeviceConfig {
            smartshift: SmartShiftMode::SmartShift,
            smartshift_threshold: 10,
            scroll_mode: ScrollMode::Smooth,
            scroll_speed: 50,
            invert_scroll: false,
            dpi: 1000,
            // Preserve the existing default. The UI bounds it by wheel resolution.
            scroll_deadzone: 4,
        }
    }
}

/// Software gesture configuration (thumb button, HID++ 0x1B04 divert).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GestureConfig {
    /// Master enable for the gesture button divert.
    pub enabled: bool,
    /// None uses the mouse default gesture button.
    pub trigger: Option<u16>,
    /// Movement (in accumulated raw units) below which a press counts as a tap.
    pub tap_threshold: i32,
    pub tap: Action,
    pub up: Action,
    pub down: Action,
    pub left: Action,
    pub right: Action,
}

impl Default for GestureConfig {
    fn default() -> Self {
        // Options+-like defaults: tap = task view, left/right = switch desktop,
        // up/down = volume.
        GestureConfig {
            enabled: true,
            trigger: None,
            tap_threshold: 60,
            tap: Action::key(&[Modifier::Win], vk::TAB),
            up: Action::key(&[], vk::VOLUME_UP),
            down: Action::key(&[], vk::VOLUME_DOWN),
            left: Action::key(&[Modifier::Win, Modifier::Ctrl], vk::LEFT),
            right: Action::key(&[Modifier::Win, Modifier::Ctrl], vk::RIGHT),
        }
    }
}

/// Top-level persisted configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub default_profile: Profile,
    pub profiles: Vec<Profile>,
    pub device: DeviceConfig,
    pub gestures: GestureConfig,
    pub start_with_windows: bool,
    /// Send at most one anonymous daily active ping (DAU/WAU/MAU) via PostHog.
    /// Has no effect in builds without a compiled `MUSHAK_POSTHOG_TOKEN`.
    pub analytics_enabled: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            default_profile: Profile {
                name: "Default".to_string(),
                match_processes: Vec::new(),
                buttons: ButtonMap::default(),
                gestures: None,
            },
            profiles: Vec::new(),
            device: DeviceConfig::default(),
            gestures: GestureConfig::default(),
            start_with_windows: false,
            analytics_enabled: true,
        }
    }
}

/// `%APPDATA%\Mushak` (created lazily by callers that write into it).
pub fn app_dir() -> Result<PathBuf> {
    let appdata = std::env::var_os("APPDATA").context("APPDATA env var not set")?;
    Ok(PathBuf::from(appdata).join("Mushak"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_wheel_settings_keep_their_mode_and_device_units() {
        for (old, mode) in [
            (true, ScrollMode::HighResolution),
            (false, ScrollMode::Standard),
        ] {
            let text = format!(
                "[device]\nhires_scroll = {old}\nsmartshift_threshold = 14\nscroll_deadzone = 2\n"
            );
            let mut cfg: Config = toml::from_str(&text).unwrap();
            assert_eq!(cfg.device.scroll_mode, mode);
            assert_eq!(cfg.device.scroll_speed, 50);
            assert_eq!(cfg.device.smartshift_threshold, 14);
            assert_eq!(cfg.device.scroll_deadzone, 2);
            cfg.device.scroll_mode = ScrollMode::Smooth;
            cfg.device.scroll_speed = 72;
            let saved = toml::to_string(&cfg).unwrap();
            assert_eq!(toml::from_str::<Config>(&saved).unwrap(), cfg);
        }
    }

    #[test]
    fn legacy_configs_load_and_extra_button_mappings_round_trip() {
        let legacy = "[default_profile]\nname = 'Default'\nmatch_processes = []\n[default_profile.buttons.back]\nkind = 'Disabled'\n";
        let mut config: Config = toml::from_str(legacy).unwrap();
        assert_eq!(config.default_profile.buttons.back, Action::Disabled);
        assert!(config.analytics_enabled);
        assert!(config.default_profile.buttons.controls.is_empty());
        config.analytics_enabled = false;
        config.default_profile.buttons.controls.insert(
            "00ed".into(),
            Action::key(&[Modifier::Ctrl], vk::letter(b'C')),
        );
        let saved = toml::to_string_pretty(&config).unwrap();
        let loaded: Config = toml::from_str(&saved).unwrap();
        assert_eq!(loaded, config);
        assert_eq!(
            loaded.default_profile.buttons.control_action(0x00ED),
            Action::key(&[Modifier::Ctrl], vk::letter(b'C'))
        );
    }
}

impl Config {
    /// `%APPDATA%\Mushak\config.toml`.
    pub fn path() -> Result<PathBuf> {
        Ok(app_dir()?.join("config.toml"))
    }

    /// Load from disk, falling back to defaults if the file is missing.
    pub fn load() -> Config {
        match Self::try_load() {
            Ok(cfg) => cfg,
            Err(e) => {
                tracing::warn!("using default config ({e:#})");
                Config::default()
            }
        }
    }

    fn try_load() -> Result<Config> {
        let path = Self::path()?;
        if !path.exists() {
            tracing::info!("no config at {}, writing defaults", path.display());
            let cfg = Config::default();
            cfg.save()?;
            return Ok(cfg);
        }
        Self::load_strict()
    }

    /// Parse the config file, erroring (rather than falling back to defaults) on
    /// any problem. Used by the resident's file watcher so a partially-written
    /// file from the settings process is retried, not clobbered.
    pub fn load_strict() -> Result<Config> {
        let path = Self::path()?;
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        let cfg: Config = toml::from_str(&text).context("parsing config.toml")?;
        Ok(cfg)
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        let text = toml::to_string_pretty(self).context("serializing config")?;
        std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
        tracing::info!("saved config to {}", path.display());
        Ok(())
    }
}

/// A tiny set of Windows virtual-key codes used by the default config and GUI
/// presets. Kept here so `config.rs` has no `windows` dependency.
pub mod vk {
    pub const TAB: u16 = 0x09;
    pub const ENTER: u16 = 0x0D;
    pub const ESCAPE: u16 = 0x1B;
    pub const LEFT: u16 = 0x25;
    pub const UP: u16 = 0x26;
    pub const RIGHT: u16 = 0x27;
    pub const DOWN: u16 = 0x28;

    pub const VOLUME_MUTE: u16 = 0xAD;
    pub const VOLUME_DOWN: u16 = 0xAE;
    pub const VOLUME_UP: u16 = 0xAF;
    pub const MEDIA_NEXT: u16 = 0xB0;
    pub const MEDIA_PREV: u16 = 0xB1;
    pub const MEDIA_STOP: u16 = 0xB2;
    pub const MEDIA_PLAY_PAUSE: u16 = 0xB3;

    pub const BROWSER_BACK: u16 = 0xA6;
    pub const BROWSER_FORWARD: u16 = 0xA7;

    /// 'A'..='Z' == 0x41..=0x5A, '0'..='9' == 0x30..=0x39.
    pub const fn letter(c: u8) -> u16 {
        c.to_ascii_uppercase() as u16
    }
}

#[cfg(test)]
mod device_action_tests {
    use super::*;
    #[test]
    fn hardware_actions_round_trip_without_changing_legacy_bindings() {
        let mut cfg = Config::default();
        cfg.default_profile.buttons.back = Action::ShiftWheelMode;
        cfg.default_profile.buttons.forward = Action::ChangePointerSpeed {
            first: 800,
            second: 1600,
        };
        let encoded = toml::to_string(&cfg).unwrap();
        let decoded: Config = toml::from_str(&encoded).unwrap();
        assert_eq!(decoded.default_profile.buttons, cfg.default_profile.buttons);
        let old: Action = toml::from_str("kind = 'PassThrough'").unwrap();
        assert_eq!(old, Action::PassThrough);
    }
}

impl Config {
    pub fn profile_for(&self, process: Option<&str>) -> &Profile {
        process
            .and_then(|name| self.profiles.iter().find(|p| p.matches(name)))
            .unwrap_or(&self.default_profile)
    }

    pub fn gestures_for(&self, process: Option<&str>) -> &GestureConfig {
        let profile = self.profile_for(process);
        profile.gestures.as_ref().unwrap_or(&self.gestures)
    }
}

#[cfg(test)]
mod gesture_profile_tests {
    use super::*;
    #[test]
    fn old_profiles_inherit_and_overrides_round_trip() {
        let mut cfg = Config::default();
        cfg.profiles.push(Profile {
            name: "Editor".into(),
            match_processes: vec!["editor.exe".into()],
            buttons: Default::default(),
            gestures: None,
        });
        assert_eq!(cfg.gestures_for(Some("EDITOR.EXE")), &cfg.gestures);
        let mut custom = cfg.gestures.clone();
        custom.tap = Action::Disabled;
        custom.trigger = Some(0x52);
        cfg.profiles[0].gestures = Some(custom.clone());
        assert_eq!(cfg.gestures_for(Some("editor.exe")), &custom);
        assert_eq!(cfg.gestures_for(Some("other.exe")), &cfg.gestures);
        let decoded: Config = toml::from_str(&toml::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(decoded, cfg);
    }
}

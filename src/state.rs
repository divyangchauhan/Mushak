//! Process-global shared state.
//!
//! The mouse-hook callback runs on a dedicated thread and must read the active
//! mapping and paused flag without blocking, so those live in lock-free
//! primitives (`ArcSwap`, `AtomicBool`). Config edits from the GUI go through
//! [`set_config`], which recomputes the active mapping for the current
//! foreground app.

use crate::config::{Action, ButtonMap, Config};
use crate::hidpp::device::{DeviceCommand, DeviceStatus};
use crate::profiles;
use arc_swap::ArcSwap;
use crossbeam_channel::Sender;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

static CONFIG: OnceLock<ArcSwap<Config>> = OnceLock::new();
static ACTIVE_GESTURES: OnceLock<ArcSwap<crate::config::GestureConfig>> = OnceLock::new();
static ACTIVE_PROFILE_NAME: OnceLock<ArcSwap<String>> = OnceLock::new();
static ACTIVE_MAP: OnceLock<ArcSwap<ButtonMap>> = OnceLock::new();
static PAUSED: AtomicBool = AtomicBool::new(false);
static FOREGROUND_REQUIRES_NATIVE_WHEEL: AtomicBool = AtomicBool::new(false);
static WHEEL_INJECTION_FAILED: AtomicBool = AtomicBool::new(false);
static WHEEL_NATIVE_FALLBACK: AtomicBool = AtomicBool::new(false);
static OPTIONS_WHEEL_OWNER: AtomicBool = AtomicBool::new(false);
static WHEEL_GENERATION: AtomicU64 = AtomicU64::new(0);
static WHEEL_BROWSER: AtomicBool = AtomicBool::new(false);
static INJECT_TX: OnceLock<Sender<Action>> = OnceLock::new();
static DEVICE_STATUS: OnceLock<ArcSwap<DeviceStatus>> = OnceLock::new();
static DEVICE_TX: OnceLock<Sender<DeviceCommand>> = OnceLock::new();

fn config_cell() -> &'static ArcSwap<Config> {
    CONFIG.get_or_init(|| ArcSwap::from_pointee(Config::default()))
}

fn active_cell() -> &'static ArcSwap<ButtonMap> {
    ACTIVE_MAP.get_or_init(|| ArcSwap::from_pointee(ButtonMap::default()))
}

/// Install the initial config and derive the active mapping.
pub fn init(config: Config) {
    config_cell().store(Arc::new(config));
    reevaluate_active_profile();
}

/// Current config snapshot (cheap, lock-free).
pub fn config() -> Arc<Config> {
    config_cell().load_full()
}

/// Replace the whole config (from the GUI), then recompute the active mapping.
/// The caller is responsible for persisting and for notifying the device
/// thread if device settings changed.
pub fn set_config(config: Config) {
    config_cell().store(Arc::new(config));
    reevaluate_active_profile();
}

pub fn active_profile_name() -> Option<String> {
    ACTIVE_PROFILE_NAME
        .get()
        .map(|name| (**name.load()).clone())
}

/// The mapping the hook is currently enforcing.
pub fn active_map() -> Arc<ButtonMap> {
    active_cell().load_full()
}

pub fn set_active_map(map: ButtonMap) {
    active_cell().store(Arc::new(map));
    device_command(DeviceCommand::ApplyControlDiverts);
}

/// Recompute the active mapping from the current config + foreground process.
/// Called on foreground-window changes and on config edits.
pub fn reevaluate_active_profile() {
    cancel_wheel_motion();
    let cfg = config();
    let process = profiles::foreground_process_name();
    WHEEL_BROWSER.store(
        process
            .as_deref()
            .is_some_and(|exe| crate::wheel_math::smooth_browser(&exe.to_ascii_lowercase())),
        Ordering::Release,
    );
    let profile = cfg.profile_for(process.as_deref());
    let map = profile.buttons.clone();
    let name = ACTIVE_PROFILE_NAME.get_or_init(|| ArcSwap::from_pointee(profile.name.clone()));
    if **name.load() != profile.name {
        name.store(Arc::new(profile.name.clone()));
    }
    if process.is_some() {
        tracing::debug!(
            "active profile for {:?}: {:?}",
            process.as_deref().unwrap_or("<unknown>"),
            map
        );
    }
    let gestures = cfg.gestures_for(process.as_deref()).clone();
    let cell = ACTIVE_GESTURES.get_or_init(|| ArcSwap::from_pointee(Default::default()));
    if **cell.load() != gestures {
        crate::gestures::cancel();
    }
    cell.store(Arc::new(gestures));
    set_active_map(map);

    // High-resolution wheel reports are normally diverted to HID++ and then
    // re-injected. UIPI blocks ordinary injection into elevated windows, so
    // switch the device back to native wheel reports while one is active.
    FOREGROUND_REQUIRES_NATIVE_WHEEL.store(
        profiles::foreground_requires_native_wheel(),
        Ordering::Relaxed,
    );
    // A prior SendInput failure is tied to the old foreground window. Let the
    // new window attempt the configured path again.
    WHEEL_INJECTION_FAILED.store(false, Ordering::Relaxed);
    refresh_wheel_fallback();
}

pub fn wheel_native_fallback() -> bool {
    is_paused() || WHEEL_NATIVE_FALLBACK.load(Ordering::Relaxed)
}

/// Generations also distinguish a return to the same window after a click
/// or a brief focus change. No locking or HID requests on the hook thread.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct WheelTarget {
    pub generation: u64,
    pub window: isize,
    pub browser: bool,
}

pub(crate) fn cancel_wheel_motion() {
    WHEEL_GENERATION.fetch_add(1, Ordering::Release);
}

pub(crate) fn wheel_target() -> Option<WheelTarget> {
    let generation = WHEEL_GENERATION.load(Ordering::Acquire);
    if options_owns_wheel() || wheel_native_fallback() || crate::hook::click_blocks_scroll() {
        return None;
    }
    // Check the actual window too. The asynchronous foreground hook can
    // arrive after a timer fires, or skip windows owned by this process.
    let hwnd = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
    Some(WheelTarget {
        generation,
        window: hwnd.0 as isize,
        browser: WHEEL_BROWSER.load(Ordering::Acquire),
    })
}

pub(crate) fn options_owns_wheel() -> bool {
    OPTIONS_WHEEL_OWNER.load(Ordering::Acquire)
}

pub(crate) fn set_options_wheel_owner(running: bool) {
    if OPTIONS_WHEEL_OWNER.swap(running, Ordering::AcqRel) != running {
        cancel_wheel_motion();
        tracing::info!("Options+ agent owns wheel: {running}");
        device_command(DeviceCommand::WheelOwnerChanged);
    }
}

fn refresh_wheel_fallback() {
    let fallback = needs_native_wheel_fallback(
        FOREGROUND_REQUIRES_NATIVE_WHEEL.load(Ordering::Relaxed),
        WHEEL_INJECTION_FAILED.load(Ordering::Relaxed),
    );
    if WHEEL_NATIVE_FALLBACK.swap(fallback, Ordering::Relaxed) != fallback {
        cancel_wheel_motion();
        tracing::info!(
            "wheel input switched to {} for foreground integrity",
            if fallback {
                "native"
            } else {
                "configured mode"
            }
        );
        device_command(DeviceCommand::ApplyWheelMode);
    }
}

fn needs_native_wheel_fallback(protected_foreground: bool, injection_failed: bool) -> bool {
    protected_foreground || injection_failed
}

/// Direct SendInput can be blocked even if querying the foreground token was
/// inconclusive. Fail closed to native reports until focus changes.
pub fn report_wheel_injection_failure() {
    if !WHEEL_INJECTION_FAILED.swap(true, Ordering::Relaxed) {
        tracing::warn!("wheel SendInput was blocked; enabling native fallback");
        refresh_wheel_fallback();
    }
}

pub fn is_paused() -> bool {
    PAUSED.load(Ordering::Relaxed)
}

pub fn set_paused(paused: bool) {
    PAUSED.store(paused, Ordering::Relaxed);
    cancel_wheel_motion();
    device_command(DeviceCommand::ApplyWheelMode);
    device_command(DeviceCommand::ApplyControlDiverts);
    tracing::info!("remapping {}", if paused { "paused" } else { "resumed" });
}

pub fn set_inject_tx(tx: Sender<Action>) {
    let _ = INJECT_TX.set(tx);
}

/// Queue an action for the keyboard injector or device worker without blocking.
pub fn inject(action: Action) {
    if matches!(
        action,
        Action::ShiftWheelMode | Action::ChangePointerSpeed { .. }
    ) {
        if device_status().connected && !is_paused() {
            device_command(DeviceCommand::PerformAction(action));
        }
        return;
    }
    if let Some(tx) = INJECT_TX.get() {
        if tx.try_send(action).is_err() {
            tracing::warn!("injector queue full/closed; dropped action");
        }
    }
}

// ---- Device status / commands --------------------------------------------

fn device_status_cell() -> &'static ArcSwap<DeviceStatus> {
    DEVICE_STATUS.get_or_init(|| ArcSwap::from_pointee(DeviceStatus::default()))
}

pub fn device_status() -> Arc<DeviceStatus> {
    device_status_cell().load_full()
}

pub fn set_device_status(status: DeviceStatus) {
    device_status_cell().store(Arc::new(status));
}

/// Read-modify-write a single field of the published device status.
pub fn update_device_status<F: FnOnce(&mut DeviceStatus)>(f: F) {
    let current = device_status();
    let mut next = (*current).clone();
    f(&mut next);
    set_device_status(next);
}

pub fn set_device_tx(tx: Sender<DeviceCommand>) {
    let _ = DEVICE_TX.set(tx);
}

/// Send a command to the device thread (no-op if it isn't running).
pub fn device_command(cmd: DeviceCommand) {
    if let Some(tx) = DEVICE_TX.get() {
        let _ = tx.try_send(cmd);
    }
}

#[cfg(test)]
mod tests {
    use super::needs_native_wheel_fallback;

    #[test]
    fn protected_foreground_or_failed_injection_uses_native_input() {
        assert!(needs_native_wheel_fallback(true, false));
        assert!(needs_native_wheel_fallback(false, true));
        assert!(!needs_native_wheel_fallback(false, false));
    }
}

pub fn active_gestures() -> Arc<crate::config::GestureConfig> {
    ACTIVE_GESTURES
        .get_or_init(|| ArcSwap::from_pointee(Default::default()))
        .load_full()
}

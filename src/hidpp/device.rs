//! The HID++ device engine: owns the transport, runs synchronous
//! request/response over long reports, routes device-initiated events, and
//! survives sleep/reconnect. Everything runs on one dedicated thread so the
//! non-`Sync` HID handle is never touched concurrently.

use super::features::reprog;
use super::features::reprog::ControlInfo;
use super::protocol::{self, Report, *};
use super::transport::{ConnectionKind, HidppTransport};
use crate::{gestures, state};
use anyhow::{bail, Result};
use crossbeam_channel::{Receiver, Sender};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Resolved feature id -> feature index map (indices vary by firmware).
#[derive(Default, Clone)]
pub struct FeatureMap {
    pub feature_set: Option<u8>,
    pub device_info: Option<u8>,
    pub device_name: Option<u8>,
    pub battery: Option<u8>,
    pub battery_voltage: Option<u8>,
    pub unified_battery: Option<u8>,
    pub reprog: Option<u8>,
    pub smartshift: Option<u8>,
    pub smartshift_enhanced: Option<u8>,
    pub hires_wheel: Option<u8>,
    pub dpi: Option<u8>,
    pub extended_dpi: Option<u8>,
    /// Full (id, index) list for the Device tab / logs.
    pub all: Vec<(u16, u8)>,
}

#[derive(Clone, Default, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DeviceCapabilities {
    pub smartshift: bool,
    pub hires_scroll: bool,
    pub invert_scroll: bool,
    pub gestures: bool,
    pub dpi: bool,
    pub battery: bool,
    pub wheel_multiplier: Option<u8>,
    pub gesture_control: Option<u16>,
    pub gesture_buttons: Vec<super::features::reprog::ButtonInfo>,
    pub smartshift_max_threshold: u8,
    pub buttons: Vec<super::features::reprog::ButtonInfo>,
}

impl DeviceCapabilities {
    pub fn has_scroll_settings(&self) -> bool {
        self.smartshift || self.hires_scroll || self.invert_scroll
    }
}

/// Saved mappings can outlive the mouse for which they were created.
pub(crate) fn action_supported(
    action: &crate::config::Action,
    caps: &DeviceCapabilities,
    dpi: &[u16],
) -> bool {
    match action {
        crate::config::Action::ShiftWheelMode => caps.smartshift && !state::options_owns_wheel(),
        crate::config::Action::ChangePointerSpeed { first, second } => {
            caps.dpi && first != second && dpi.contains(first) && dpi.contains(second)
        }
        _ => true,
    }
}

/// Snapshot of device state published to the GUI/tray (via `state`) and to the
/// settings subprocess (via the status file).
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DeviceStatus {
    pub connected: bool,
    pub name: Option<String>,
    pub connection: Option<String>,
    pub connection_kind: Option<ConnectionKind>,
    pub capabilities: DeviceCapabilities,
    pub settings_unavailable_reason: Option<String>,
    pub battery_percent: Option<u8>,
    pub battery_voltage_mv: Option<u16>,
    pub battery_level: Option<String>,
    pub charging: bool,
    pub firmware: Option<String>,
    pub features: Vec<(u16, u8)>,
    // Populated from phase 3 on.
    pub dpi_current: Option<u16>,
    pub dpi_list: Vec<u16>,
    pub smartshift_freespin: Option<bool>,
    pub smartshift_threshold: Option<u8>,
    pub hires_on: Option<bool>,
}

impl DeviceStatus {
    pub fn battery_label(&self) -> String {
        if let Some(percent) = self.battery_percent {
            format!("{percent}%")
        } else if let Some(level) = &self.battery_level {
            level.clone()
        } else if let Some(voltage) = self.battery_voltage_mv {
            format!("{voltage} mV")
        } else {
            "Unknown".to_owned()
        }
    }
    pub fn display_name(&self) -> &str {
        self.name
            .as_deref()
            .filter(|name| !name.trim().is_empty())
            .unwrap_or(if self.connected {
                "Connected mouse"
            } else {
                "No device"
            })
    }

    pub fn availability_label(&self) -> &str {
        if self.connected {
            "Connected"
        } else if self.name.is_some() {
            "Disconnected"
        } else {
            "No device"
        }
    }
}

/// Commands sent to the device thread.
pub enum DeviceCommand {
    /// Apply the current `config.device` (SmartShift, DPI, hi-res).
    ApplyDeviceConfig,
    /// Re-evaluate only the wheel mode after the foreground integrity changes.
    ApplyWheelMode,
    /// Options+ started or stopped. Only wheel settings need updating.
    WheelOwnerChanged,
    /// Re-assert every control's divert state per `config.gestures`.
    ApplyControlDiverts,
    /// Execute a hardware action on this worker.
    PerformAction(crate::config::Action),
    /// Stop the thread.
    Shutdown,
}

static SHUTDOWN: AtomicBool = AtomicBool::new(false);

pub fn spawn() -> (Sender<DeviceCommand>, std::thread::JoinHandle<()>) {
    let history = super::history::DeviceHistory::load();
    state::set_device_status(history.disconnected());
    let (tx, rx) = crossbeam_channel::unbounded::<DeviceCommand>();
    let thread = std::thread::Builder::new()
        .name("hid-device".into())
        .spawn(move || run(rx, history))
        .expect("spawn hid-device thread");
    (tx, thread)
}

pub fn request_stop() {
    SHUTDOWN.store(true, Ordering::Relaxed);
}

fn run(rx: Receiver<DeviceCommand>, mut history: super::history::DeviceHistory) {
    tracing::debug!("hid-device thread started");
    while !SHUTDOWN.load(Ordering::Relaxed) {
        match Device::connect() {
            Ok(dev) => {
                // Never replay button presses from the previous connection.
                while let Ok(cmd) = rx.try_recv() {
                    if matches!(cmd, DeviceCommand::Shutdown) {
                        return;
                    }
                }
                history.observe((*state::device_status()).clone());
                dev.apply_device_config();
                dev.apply_diverts();
                dev.event_loop(&rx);
                dev.wheel.stop();
                gestures::cancel();
                if SHUTDOWN.load(Ordering::Relaxed) {
                    dev.restore_diverts();
                }
                state::set_device_status(history.disconnected());
            }
            Err(e) => {
                tracing::debug!("device not connected: {e:#}");
                state::set_device_status(
                    history.observe(
                        HidppTransport::other_mouse_status()
                            .ok()
                            .flatten()
                            .unwrap_or_default(),
                    ),
                );
            }
        }
        if SHUTDOWN.load(Ordering::Relaxed) {
            break;
        }
        // Retry every ~3s, staying responsive to shutdown.
        for _ in 0..30 {
            if SHUTDOWN.load(Ordering::Relaxed) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    tracing::info!("hid-device thread stopped");
}

pub struct Device {
    pub(crate) transport: HidppTransport,
    pub(crate) index: u8,
    pub(crate) features: FeatureMap,
    pub(crate) battery_status_has_mileage: Option<bool>,
    /// Reprogrammable controls (0x1B04), read once per connection.
    pub(crate) controls: Vec<ControlInfo>,
    pub(crate) capabilities: DeviceCapabilities,
    pub(crate) wheel: super::features::hires_wheel::Wheel,
    pub(crate) dpi_values: Vec<u16>,
    pub(crate) dpi_sensor: Option<u8>,
    pub(crate) held_controls: std::sync::Mutex<Vec<u16>>,
    runtime_dpi: std::cell::Cell<Option<u16>>,
    runtime_wheel: std::cell::Cell<Option<crate::config::SmartShiftMode>>,
    ready: bool,
    needs_reapply: AtomicBool,
}

impl Device {
    pub(crate) fn from_transport(transport: HidppTransport) -> Self {
        Self {
            transport,
            index: 0xFF,
            features: FeatureMap::default(),
            battery_status_has_mileage: None,
            controls: Vec::new(),
            capabilities: DeviceCapabilities::default(),
            wheel: Default::default(),
            dpi_values: Vec::new(),
            dpi_sensor: None,
            held_controls: std::sync::Mutex::new(Vec::new()),
            runtime_dpi: Default::default(),
            runtime_wheel: Default::default(),
            ready: false,
            needs_reapply: AtomicBool::new(false),
        }
    }
    /// Try each HID++ interface (receiver first, then Bluetooth) and return the
    /// first on which feature discovery succeeds.
    pub fn connect() -> Result<Device> {
        let candidates = HidppTransport::candidates()?;
        let mut last_err = None;
        for c in &candidates {
            match HidppTransport::open_candidate(c) {
                Ok(transport) => {
                    let mut dev = Self::from_transport(transport);
                    match dev.discover() {
                        Ok(()) => return Ok(dev),
                        Err(e) => {
                            tracing::debug!("discovery failed on {:?}: {e:#}", c.kind);
                            last_err = Some(e);
                        }
                    }
                }
                Err(e) => {
                    tracing::debug!("open failed on {:?}: {e:#}", c.kind);
                    last_err = Some(e);
                }
            }
        }
        Err(last_err.unwrap_or_else(|| anyhow::anyhow!("no working HID++ interface")))
    }

    pub(crate) fn discover(&mut self) -> Result<()> {
        let (index, kind) = select_mouse(self.transport.kind, |index| self.is_mouse_on(index))?;
        self.index = index;
        self.transport.kind = kind;

        let (maj, min) = self.ping(self.index)?;
        tracing::info!(
            "device index {} online, HID++ protocol {}.{}",
            self.index,
            maj,
            min
        );

        self.features.feature_set = self.lookup(FEAT_FEATURE_SET);
        self.features.device_info = self.lookup(FEAT_DEVICE_INFO);
        self.features.device_name = self.lookup(FEAT_DEVICE_NAME);
        self.features.battery = self.lookup(FEAT_BATTERY_STATUS);
        self.features.battery_voltage = self.lookup(FEAT_BATTERY_VOLTAGE);
        self.features.unified_battery = self.lookup(FEAT_UNIFIED_BATTERY);
        self.features.reprog = self.lookup(FEAT_REPROG_CONTROLS_V4);
        self.features.smartshift = self.lookup(FEAT_SMART_SHIFT);
        self.features.smartshift_enhanced = self.lookup(FEAT_SMART_SHIFT_ENHANCED);
        self.features.hires_wheel = self.lookup(FEAT_HIRES_WHEEL);
        self.features.dpi = self.lookup(FEAT_ADJUSTABLE_DPI);
        self.features.extended_dpi = self.lookup(FEAT_EXTENDED_ADJUSTABLE_DPI);

        self.enumerate_features();

        if self.features.reprog.is_some() {
            self.controls = self.enumerate_controls();
        }

        let name = self.device_name_on(self.index).ok().or_else(|| {
            if self.transport.kind.is_receiver() {
                None
            } else {
                self.transport
                    .product
                    .clone()
                    .filter(|name| !name.trim().is_empty())
            }
        });
        self.discover_capabilities();
        let firmware = self.firmware_string().ok();
        let battery = self.read_battery().ok();

        state::set_device_status(DeviceStatus {
            connected: true,
            name,
            connection: Some(self.transport.kind.label(self.index)),
            connection_kind: Some(self.transport.kind),
            capabilities: self.capabilities.clone(),
            battery_percent: battery.as_ref().and_then(|b| b.percent),
            battery_voltage_mv: battery.as_ref().and_then(|b| b.voltage_mv),
            battery_level: battery.as_ref().and_then(|b| b.level.clone()),
            charging: battery.as_ref().map(|b| b.charging).unwrap_or(false),
            firmware,
            features: self.features.all.clone(),
            ..Default::default()
        });
        self.read_device_settings();
        self.ready = true;
        Ok(())
    }

    fn is_mouse_on(&self, index: u8) -> Result<bool> {
        let Ok((major, _)) = self.ping(index) else {
            return Ok(false);
        };
        if major < 2 {
            return Ok(false);
        }
        // DEVICE_NAME kind 3 is a mouse. A known non-mouse kind must not fall
        // through to DPI-based inference.
        match self.device_kind_on(index) {
            Ok(Some(kind)) => Ok(kind == 3),
            _ => Ok(self.get_feature_on(index, FEAT_ADJUSTABLE_DPI)?.is_some()
                || self
                    .get_feature_on(index, FEAT_EXTENDED_ADJUSTABLE_DPI)?
                    .is_some()),
        }
    }

    fn discover_capabilities(&mut self) {
        self.capabilities.smartshift = self.get_smartshift().is_ok();
        self.capabilities.smartshift_max_threshold = 50;
        if let Ok((multiplier, flags)) = self.get_wheel_capability() {
            if multiplier > 0 && self.get_wheel_mode().is_ok() {
                self.capabilities.hires_scroll = true;
                self.capabilities.wheel_multiplier = Some(multiplier);
                self.wheel.has_ratchet = flags & 0x04 != 0;
                self.capabilities.invert_scroll = flags & 0x08 != 0;
            }
        }
        self.capabilities.gesture_control = reprog::gesture_control(&self.controls);
        self.capabilities.gesture_buttons = self
            .controls
            .iter()
            .filter(|c| c.supports_gestures() && !matches!(c.cid, 0x0050 | 0x0051))
            .map(|c| reprog::ButtonInfo {
                default_task_id: (c.tid != 0).then_some(c.tid),
                cid: c.cid,
                slot: format!("control_{:04x}", c.cid),
                name: reprog::control_name(c.cid),
            })
            .collect();
        self.capabilities.gestures = !self.capabilities.gesture_buttons.is_empty();
        self.capabilities.buttons =
            reprog::button_choices(&self.controls, self.capabilities.gesture_control);
        self.dpi_sensor = self.find_dpi_sensor().ok();
        self.dpi_values = self.get_dpi_list().unwrap_or_default();
        self.capabilities.dpi = self
            .get_dpi()
            .map(|(current, _)| self.dpi_values.contains(&current))
            .unwrap_or(false);
        self.battery_status_has_mileage = self.read_battery_status_mileage();
        self.capabilities.battery = self.read_battery().is_ok();
    }

    fn lookup(&self, feature_id: u16) -> Option<u8> {
        match self.get_feature(feature_id) {
            Ok(Some((idx, _t, ver))) => {
                tracing::info!("feature {feature_id:#06x} -> index {idx} (v{ver})");
                Some(idx)
            }
            Ok(None) => {
                tracing::warn!("feature {feature_id:#06x} not present on this firmware");
                None
            }
            Err(e) => {
                tracing::warn!("feature {feature_id:#06x} lookup failed: {e:#}");
                None
            }
        }
    }

    // ---- Core request/response ------------------------------------------------

    /// Send a command to `self.index` and await the matching reply.
    pub(crate) fn request(&self, feature_index: u8, function: u8, params: &[u8]) -> Result<Report> {
        self.request_on(self.index, feature_index, function, params)
    }

    /// Send a command to an explicit device index (used for receiver probing).
    pub(crate) fn request_on(
        &self,
        device_index: u8,
        feature_index: u8,
        function: u8,
        params: &[u8],
    ) -> Result<Report> {
        self.request_timeout(
            device_index,
            feature_index,
            function,
            params,
            Duration::from_millis(700),
        )
    }

    /// Core request/response with a caller-specified overall timeout.
    pub(crate) fn request_timeout(
        &self,
        device_index: u8,
        feature_index: u8,
        function: u8,
        params: &[u8],
        timeout: Duration,
    ) -> Result<Report> {
        let req = protocol::long_request(device_index, feature_index, function, params);
        let addr = protocol::address(function);
        self.transport.write(&req)?;

        let deadline = Instant::now() + timeout;
        loop {
            if Instant::now() >= deadline {
                bail!(
                    "HID++ timeout (feat_idx={feature_index:#04x} fn={function} idx={device_index})"
                );
            }
            let Some(rep) = self.transport.read(120)? else {
                continue;
            };

            if rep.device_index() != device_index {
                self.route_event(&rep);
                continue;
            }
            if rep.is_error_20() {
                let (fidx, faddr, code) = rep.error_20();
                if fidx == feature_index && faddr == addr {
                    bail!(
                        "HID++ 2.0 error {code:#04x} ({}) feat_idx={feature_index:#04x} fn={function}",
                        protocol::error_20_name(code)
                    );
                }
                continue;
            }
            if rep.is_error_10() {
                // A 1.0 error not for us (e.g. an empty receiver slot ping).
                continue;
            }
            if rep.feature_index() == feature_index && rep.address_byte() == addr {
                return Ok(rep);
            }
            // Anything else is a device-initiated event.
            self.route_event(&rep);
        }
    }

    // ---- Event routing --------------------------------------------------------

    fn route_event(&self, rep: &Report) {
        if !self.ready || rep.device_index() != self.index {
            return;
        }
        // Unifying receiver device-connection notification (short, sub-id 0x41):
        // the mouse woke / reconnected. Diverts and volatile settings reset on
        // sleep, so re-apply everything.
        if rep.report_id() == REPORT_ID_SHORT && rep.feature_index() == 0x41 {
            self.wheel.stop();
            self.needs_reapply.store(true, Ordering::Relaxed);
            return;
        }

        if rep.is_event() && self.on_battery_event(rep) {
            return;
        }

        if Some(rep.feature_index()) == self.features.reprog && rep.is_event() {
            self.on_reprog_event(rep);
            return;
        }

        // Diverted movement or a ratchet switch notification.
        if Some(rep.feature_index()) == self.features.hires_wheel && rep.is_event() {
            self.on_wheel_event(rep);
            return;
        }

        tracing::debug!("unhandled HID++ event: {}", crate::logging::hex(&rep.raw));
    }

    pub(crate) fn refresh(&self) -> Result<()> {
        let reachable = self.ping(self.index).is_ok();
        state::update_device_status(|s| s.connected = reachable);
        if !reachable {
            // A lost ping need not mean a lost handle. Keep accepting new
            // reports if the mouse wakes before the next periodic refresh.
            state::cancel_wheel_motion();
            bail!("mouse is currently unreachable");
        }
        if let Ok(battery) = self.read_battery() {
            state::update_device_status(|s| {
                s.battery_percent = battery.percent;
                s.battery_voltage_mv = battery.voltage_mv;
                s.battery_level = battery.level;
                s.charging = battery.charging;
            });
        }
        Ok(())
    }

    // ---- Main loop ------------------------------------------------------------

    fn event_loop(&self, rx: &Receiver<DeviceCommand>) {
        tracing::info!("device event loop running");
        let reapply_every = Duration::from_secs(30);
        let mut last_reapply = Instant::now();

        loop {
            if SHUTDOWN.load(Ordering::Relaxed) {
                return;
            }

            while let Ok(cmd) = rx.try_recv() {
                match cmd {
                    DeviceCommand::Shutdown => return,
                    DeviceCommand::ApplyDeviceConfig => {
                        self.runtime_dpi.set(None);
                        self.runtime_wheel.set(None);
                        self.apply_device_config();
                    }
                    DeviceCommand::PerformAction(action) => {
                        if !state::is_paused() {
                            if let Err(e) = self.perform_action(&action) {
                                tracing::warn!("device action failed: {e:#}");
                            }
                        }
                    }
                    DeviceCommand::ApplyWheelMode => self.apply_wheel_mode(),
                    DeviceCommand::WheelOwnerChanged => {
                        self.apply_scroll_config();
                        self.apply_diverts();
                    }
                    DeviceCommand::ApplyControlDiverts => self.apply_diverts(),
                }
            }

            // Periodically re-assert diverts/settings so they survive a sleep we
            // did not otherwise observe (they reset when the 2S powers down), and
            // refresh the battery reading in case no broadcast arrived.
            if self.needs_reapply.swap(false, Ordering::Relaxed)
                || last_reapply.elapsed() >= reapply_every
            {
                self.apply_device_config();
                self.apply_diverts();
                let _ = self.refresh();
                last_reapply = Instant::now();
            }

            if let Err(e) = self.flush_ratchet() {
                tracing::warn!("wheel resolution change failed: {e:#}");
            }
            // A second switch may have arrived during the mode write.
            if self.wheel.has_pending_switch() {
                continue;
            }
            match self.transport.read(200) {
                Ok(Some(rep)) => self.route_event(&rep),
                Ok(None) => {}
                Err(e) => {
                    tracing::warn!("HID read failed, treating as disconnect: {e:#}");
                    return;
                }
            }
        }
    }

    // ---- Orchestration hooks --------------------------------------------------

    /// Actions are temporary and never rewrite the user's saved device defaults.
    pub(crate) fn perform_action(&self, action: &crate::config::Action) -> Result<()> {
        use crate::config::{Action, SmartShiftMode};
        match action {
            Action::ShiftWheelMode
                if self.capabilities.smartshift && !state::options_owns_wheel() =>
            {
                let mode = if self.get_smartshift()?.0 == 1 {
                    SmartShiftMode::AlwaysRatchet
                } else {
                    SmartShiftMode::AlwaysFreespin
                };
                self.apply_smartshift(mode, 1)?;
                self.runtime_wheel.set(Some(mode));
                self.apply_wheel_mode();
            }
            Action::ChangePointerSpeed { first, second } if self.capabilities.dpi => {
                let next = super::features::dpi::toggle_target(
                    &self.dpi_values,
                    self.get_dpi()?.0,
                    *first,
                    *second,
                )?;
                self.apply_dpi(next)?;
                self.runtime_dpi.set(Some(next));
            }
            _ => bail!("action is unavailable on this mouse"),
        }
        self.read_device_settings();
        Ok(())
    }

    /// Apply `config.device` (SmartShift, DPI, hi-res) and refresh the published
    /// settings snapshot.
    pub(crate) fn apply_device_config(&self) {
        self.apply_scroll_config();
        if self.capabilities.dpi {
            let dpi = self.runtime_dpi.get().unwrap_or(state::config().device.dpi);
            if let Err(e) = self.apply_dpi(dpi) {
                tracing::warn!("apply dpi failed: {e:#}");
            }
        }
        self.read_device_settings();
    }

    fn apply_scroll_config(&self) {
        let cfg = state::config();
        let d = &cfg.device;
        if self.capabilities.smartshift && !state::options_owns_wheel() {
            if let Err(e) = self.apply_smartshift(
                self.runtime_wheel.get().unwrap_or(d.smartshift),
                d.smartshift_threshold,
            ) {
                tracing::warn!("apply smartshift failed: {e:#}");
            }
        }
        self.apply_wheel_mode();
    }

    /// Read current device settings (DPI list/current, SmartShift, hi-res) into
    /// the published status so the GUI can show live values.
    pub(crate) fn read_device_settings(&self) {
        let dpi_list = self.dpi_values.clone();
        let dpi_current = if self.capabilities.dpi {
            self.get_dpi().ok().map(|(cur, _)| cur)
        } else {
            None
        };
        let (ss_freespin, ss_threshold) = match self.get_smartshift() {
            Ok((wheel_mode, auto, _)) => (Some(wheel_mode == 1), Some(auto)),
            Err(_) => (None, None),
        };
        let hires_on = self.get_wheel_mode().ok().map(|m| m & 0x02 != 0);

        state::update_device_status(|s| {
            s.dpi_list = dpi_list;
            s.dpi_current = dpi_current;
            s.smartshift_freespin = ss_freespin;
            s.smartshift_threshold = ss_threshold;
            s.hires_on = hires_on;
        });
    }

    pub(crate) fn active_gesture_control(&self) -> Option<u16> {
        reprog::selected_gesture_control(&self.controls, state::active_gestures().trigger)
    }

    /// Re-assert the divert state of every control per config.
    pub(crate) fn apply_diverts(&self) {
        if self.features.reprog.is_none() {
            return;
        }
        let gestures_enabled =
            state::active_gestures().enabled && self.capabilities.gestures && !state::is_paused();
        if !gestures_enabled {
            gestures::cancel();
        }
        self.apply_control_diverts(gestures_enabled, !state::is_paused());
    }

    /// Restore native behavior on every control (called on shutdown).
    ///
    /// The wheel is included: high-resolution scrolling diverts it to HID++, and
    /// a wheel left diverted after we exit reports to nobody — scrolling would
    /// simply stop until the mouse power-cycles.
    pub(crate) fn restore_diverts(&self) {
        if self.features.reprog.is_some() {
            self.apply_control_diverts(false, false);
        }
        self.restore_wheel();
    }

    /// Handle a diverted REPROG_CONTROLS_V4 event (button hold or raw XY).
    pub(crate) fn on_reprog_event(&self, rep: &Report) {
        if rep.function() == 0 {
            if rep.raw.len() < 12 {
                return;
            }
            // divertedButtonsEvent: up to 4 currently-held control ids.
            let mut cids = Vec::new();
            let mut gesture_held = false;
            for i in 0..4 {
                let cid = ((rep.param(i * 2) as u16) << 8) | rep.param(i * 2 + 1) as u16;
                if cid != 0 {
                    cids.push(cid);
                    if Some(cid) == self.active_gesture_control() {
                        gesture_held = true;
                    }
                }
            }
            tracing::debug!("diverted buttons: {:04x?}", cids);
            let pressed = {
                let mut held = self.held_controls.lock().unwrap_or_else(|e| e.into_inner());
                let pressed = newly_pressed(&held, &cids);
                *held = cids;
                pressed
            };
            if !state::is_paused() {
                let map = state::active_map();
                for cid in pressed {
                    if Some(cid) == self.active_gesture_control() {
                        continue;
                    }
                    if self
                        .capabilities
                        .buttons
                        .iter()
                        .any(|button| button.cid == cid && button.slot.starts_with("control_"))
                    {
                        let action = map.control_action(cid);
                        if action.intercepts() {
                            state::inject(action);
                        }
                    }
                }
            }
            if self.capabilities.gestures && state::active_gestures().enabled && !state::is_paused()
            {
                gestures::handle_buttons(gesture_held);
            }
        } else if rep.function() == 1
            && self.capabilities.gestures
            && state::active_gestures().enabled
            && !state::is_paused()
        {
            if rep.raw.len() < 8 {
                return;
            }
            // divertedRawMouseXYEvent: signed big-endian dx, dy.
            let dx = (((rep.param(0) as u16) << 8) | rep.param(1) as u16) as i16 as i32;
            let dy = (((rep.param(2) as u16) << 8) | rep.param(3) as u16) as i16 as i32;
            tracing::debug!("diverted rawXY (event {}): dx={dx} dy={dy}", rep.function());
            gestures::handle_raw_xy(dx, dy);
        }
    }
}

fn newly_pressed(previous: &[u16], current: &[u16]) -> Vec<u16> {
    current
        .iter()
        .copied()
        .filter(|cid| !previous.contains(cid))
        .collect()
}

fn select_mouse(
    kind: ConnectionKind,
    mut probe: impl FnMut(u8) -> Result<bool>,
) -> Result<(u8, ConnectionKind)> {
    if !kind.is_receiver() && probe(0xFF).unwrap_or(false) {
        return Ok((0xFF, kind));
    }
    if kind == ConnectionKind::Bluetooth {
        bail!("no HID++ 2.0 Bluetooth mouse");
    }
    for index in 1..=6 {
        if probe(index).unwrap_or(false) {
            return Ok((
                index,
                if kind.is_receiver() {
                    kind
                } else {
                    ConnectionKind::OtherReceiver
                },
            ));
        }
    }
    bail!("no HID++ 2.0 mouse answered")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extra_buttons_fire_once_per_press() {
        assert_eq!(newly_pressed(&[], &[0x00ED]), [0x00ED]);
        assert!(newly_pressed(&[0x00ED], &[0x00ED]).is_empty());
        assert!(newly_pressed(&[0x00ED], &[]).is_empty());
        assert_eq!(newly_pressed(&[0x00ED], &[0x00ED, 0x01A1]), [0x01A1]);
    }
    #[test]
    fn receiver_selection_skips_keyboards_and_empty_slots() {
        let mut attempts = Vec::new();
        let selected = select_mouse(ConnectionKind::BoltReceiver, |index| {
            attempts.push(index);
            if index == 2 {
                bail!("asleep");
            }
            Ok(index == 3)
        })
        .unwrap();
        assert_eq!(selected, (3, ConnectionKind::BoltReceiver));
        assert_eq!(attempts, [1, 2, 3]);
        assert_eq!(
            select_mouse(ConnectionKind::Usb, |index| Ok(index == 0xFF)).unwrap(),
            (0xFF, ConnectionKind::Usb)
        );
        assert_eq!(
            select_mouse(ConnectionKind::Usb, |index| Ok(index == 4)).unwrap(),
            (4, ConnectionKind::OtherReceiver)
        );
        assert!(select_mouse(ConnectionKind::Bluetooth, |index| Ok(index == 1)).is_err());
    }
    #[test]
    fn status_uses_the_reported_name_and_neutral_fallbacks() {
        let mut status = DeviceStatus::default();
        assert_eq!(status.display_name(), "No device");
        assert_eq!(status.availability_label(), "No device");
        status.connected = true;
        assert_eq!(status.display_name(), "Connected mouse");
        status.name = Some("MX Vertical".into());
        assert_eq!(status.display_name(), "MX Vertical");
        status.connected = false;
        assert_eq!(status.display_name(), "MX Vertical");
        assert_eq!(status.availability_label(), "Disconnected");
        let old = serde_json::json!({ "connected": true, "connection": "Bluetooth" });
        let status: DeviceStatus = serde_json::from_value(old).unwrap();
        assert!(!status.capabilities.has_scroll_settings());
        assert!(!status.capabilities.dpi);
    }
}

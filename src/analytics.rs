//! Privacy-preserving PostHog usage analytics (DAU / WAU / MAU).
//!
//! Design:
//! - Uses Windows' built-in WinHTTP stack (`Win32_Networking_WinHttp`) so we add
//!   zero HTTP/TLS crate bloat to the binary or idle RAM footprint.
//! - Zero persistent user or device identifiers ever leave the machine. Each
//!   event gets a fresh random UUIDv4 as `distinct_id`, sets
//!   `$process_person_profile: false` and `$geoip_disable: true`.
//! - Sends at most one `app_active` event per UTC calendar day, gated by
//!   `%APPDATA%\Mushak\analytics.json` (kept separate from `config.toml` so
//!   updating it never wakes the resident's config file watcher).
//! - Carries `daily: true`, `weekly: bool` (true on the first active day of an
//!   ISO week), and `monthly: bool` (true on the first active day of a calendar
//!   month) so PostHog computes exact DAU, WAU, and MAU without tracking users
//!   across days.
//! - Completely inert when no `phc_*` token is configured at build time or when
//!   `config.analytics_enabled` is false.

use crate::config::app_dir;
use crate::{startup, state};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::core::{w, PCWSTR};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
use windows::Win32::System::Registry::{
    RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};

const DEFAULT_HOST: &str = match option_env!("MUSHAK_POSTHOG_HOST") {
    Some(v) if !v.is_empty() => v,
    _ => "https://t.divyang.dev",
};

const COMPILED_TOKEN: Option<&str> = option_env!("MUSHAK_POSTHOG_TOKEN");

/// Delay after resident launch before the first check, so HID++ mouse discovery
/// finishes first and startup stays completely offline.
const INITIAL_DELAY: Duration = Duration::from_secs(15);

/// How often the resident checks whether a new UTC day has begun (or retries
/// after an offline boot). Cheap local check; no network call unless due.
const RECHECK_INTERVAL: Duration = Duration::from_secs(60 * 60);

const HTTP_TIMEOUT_MS: i32 = 5_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointConfig {
    pub host: String,
    pub token: String,
}

impl EndpointConfig {
    /// Resolve the PostHog proxy host and project token.
    ///
    /// Release builds only use values baked in at compile time via
    /// `MUSHAK_POSTHOG_TOKEN` and `MUSHAK_POSTHOG_HOST`. Debug builds also
    /// accept runtime env vars so local testing does not require a rebuild.
    pub fn resolve() -> Option<Self> {
        let token = resolve_token()?;
        if !is_valid_token(&token) {
            return None;
        }
        let host = resolve_host();
        Some(Self { host, token })
    }
}

fn is_valid_token(token: &str) -> bool {
    token.starts_with("phc_") && token.len() > 4
}

fn resolve_token() -> Option<String> {
    if let Some(token) = COMPILED_TOKEN.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(token.to_string());
    }
    #[cfg(debug_assertions)]
    if let Ok(token) = std::env::var("MUSHAK_POSTHOG_TOKEN") {
        let trimmed = token.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    None
}

fn resolve_host() -> String {
    #[cfg(debug_assertions)]
    if let Ok(host) = std::env::var("MUSHAK_POSTHOG_HOST") {
        let trimmed = host.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    DEFAULT_HOST.trim().trim_end_matches('/').to_string()
}

/// True when this build has a valid PostHog project token configured.
pub fn is_configured() -> bool {
    EndpointConfig::resolve().is_some()
}

/// Persisted local calendar markers (`%APPDATA%\Mushak\analytics.json`).
/// Stores only coarse UTC period strings — never an identifier.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnalyticsState {
    pub last_day: Option<String>,
    pub last_week: Option<String>,
    pub last_month: Option<String>,
}

impl AnalyticsState {
    fn path() -> Option<PathBuf> {
        app_dir().ok().map(|d| d.join("analytics.json"))
    }

    fn load_from(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        let json = serde_json::to_string_pretty(self).context("serializing analytics state")?;
        std::fs::write(path, json).with_context(|| format!("writing {}", path.display()))?;
        Ok(())
    }
}

/// UTC calendar periods derived from a single timestamp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarPeriods {
    /// Whole days since 1970-01-01 UTC.
    pub epoch_days: i64,
    /// `YYYY-MM-DD`
    pub day: String,
    /// ISO 8601 week, `YYYY-Www` (Monday..Sunday).
    pub week: String,
    /// `YYYY-MM`
    pub month: String,
}

impl CalendarPeriods {
    pub fn now_utc() -> Self {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        Self::from_unix_secs(secs)
    }

    pub fn from_unix_secs(unix_secs: i64) -> Self {
        let epoch_days = unix_secs.div_euclid(86_400);
        let (year, month, day) = civil_from_days(epoch_days);
        let (iso_year, iso_week) = iso_week_from_days(epoch_days);
        Self {
            epoch_days,
            day: format!("{year:04}-{month:02}-{day:02}"),
            week: format!("{iso_year:04}-W{iso_week:02}"),
            month: format!("{year:04}-{month:02}"),
        }
    }
}

/// Decision for whether to send an `app_active` event and which DAU/WAU/MAU
/// buckets it should increment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PingPlan {
    pub periods: CalendarPeriods,
    pub daily: bool,
    pub weekly: bool,
    pub monthly: bool,
    pub first_seen: bool,
    pub days_since_last_active: Option<u32>,
}

/// Compute whether a ping is due for `now`, without mutating `state`.
pub fn plan_ping(state: &AnalyticsState, now: CalendarPeriods) -> Option<PingPlan> {
    if state.last_day.as_deref() == Some(now.day.as_str()) {
        return None;
    }
    let first_seen = state.last_day.is_none();
    let days_since_last_active = state
        .last_day
        .as_deref()
        .and_then(parse_iso_day)
        .and_then(|prev| {
            let diff = now.epoch_days - prev;
            (diff > 0).then(|| diff.min(u32::MAX as i64) as u32)
        });
    let weekly = state.last_week.as_deref() != Some(now.week.as_str());
    let monthly = state.last_month.as_deref() != Some(now.month.as_str());

    Some(PingPlan {
        periods: now,
        daily: true,
        weekly,
        monthly,
        first_seen,
        days_since_last_active,
    })
}

/// Advance persisted state after a ping is accepted by the server.
pub fn apply_ping(state: &mut AnalyticsState, plan: &PingPlan) {
    state.last_day = Some(plan.periods.day.clone());
    state.last_week = Some(plan.periods.week.clone());
    state.last_month = Some(plan.periods.month.clone());
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PingMetadata {
    pub app_version: String,
    pub channel: &'static str,
    pub os: &'static str,
    pub device_model: Option<String>,
}

impl PingMetadata {
    fn collect() -> Self {
        let device = state::device_status();
        let device_model = device
            .connected
            .then(|| device.name.as_deref().map(str::trim))
            .flatten()
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        Self {
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            channel: detect_channel(),
            os: detect_os(),
            device_model,
        }
    }
}

/// Build the PostHog `/i/v0/e/` capture payload.
pub fn build_payload(
    token: &str,
    distinct_id: &str,
    plan: &PingPlan,
    meta: &PingMetadata,
) -> Value {
    let mut props = serde_json::Map::new();
    props.insert("app".into(), json!("mushak"));
    props.insert("app_version".into(), json!(meta.app_version));
    props.insert("channel".into(), json!(meta.channel));
    props.insert("os".into(), json!(meta.os));
    props.insert("daily".into(), json!(plan.daily));
    props.insert("weekly".into(), json!(plan.weekly));
    props.insert("monthly".into(), json!(plan.monthly));
    props.insert("first_seen".into(), json!(plan.first_seen));
    if let Some(days) = plan.days_since_last_active {
        props.insert("days_since_last_active".into(), json!(days));
    }
    if let Some(model) = &meta.device_model {
        props.insert("device_model".into(), json!(model));
    }
    props.insert("$process_person_profile".into(), json!(false));
    props.insert("$geoip_disable".into(), json!(true));

    json!({
        "api_key": token,
        "event": "app_active",
        "distinct_id": distinct_id,
        "properties": Value::Object(props),
    })
}

/// Non-blocking scheduler ticked from the resident loop.
pub struct AnalyticsScheduler {
    endpoint: Option<EndpointConfig>,
    next_check: Instant,
    in_flight: Arc<AtomicBool>,
}

impl AnalyticsScheduler {
    pub fn new() -> Self {
        let endpoint = EndpointConfig::resolve();
        if let Some(ep) = &endpoint {
            tracing::debug!("analytics configured (host={})", ep.host);
        } else {
            tracing::debug!("analytics unconfigured (no MUSHAK_POSTHOG_TOKEN)");
        }
        Self {
            endpoint,
            next_check: Instant::now() + INITIAL_DELAY,
            in_flight: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Cheap periodic check called from the resident loop. Spawns a short-lived
    /// worker thread only when analytics are configured, enabled, and due.
    pub fn poll(&mut self, enabled: bool) {
        if !enabled {
            return;
        }
        let Some(endpoint) = &self.endpoint else {
            return;
        };
        if Instant::now() < self.next_check {
            return;
        }
        self.next_check = Instant::now() + RECHECK_INTERVAL;

        let Some(state_path) = AnalyticsState::path() else {
            return;
        };
        let state = AnalyticsState::load_from(&state_path);
        let Some(plan) = plan_ping(&state, CalendarPeriods::now_utc()) else {
            return;
        };
        if self
            .in_flight
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }

        let endpoint = endpoint.clone();
        let meta = PingMetadata::collect();
        let in_flight = Arc::clone(&self.in_flight);
        let spawn = std::thread::Builder::new()
            .name("analytics-ping".into())
            .spawn(move || {
                let result = send_and_persist(&endpoint, &state_path, state, plan, &meta);
                in_flight.store(false, Ordering::Release);
                if let Err(e) = result {
                    tracing::debug!("analytics ping skipped/failed: {e:#}");
                }
            });
        if let Err(e) = spawn {
            self.in_flight.store(false, Ordering::Release);
            tracing::debug!("failed to spawn analytics thread: {e}");
        }
    }
}

fn send_and_persist(
    endpoint: &EndpointConfig,
    state_path: &Path,
    mut state: AnalyticsState,
    plan: PingPlan,
    meta: &PingMetadata,
) -> Result<()> {
    let distinct_id = random_uuid_v4()?;
    let payload = build_payload(&endpoint.token, &distinct_id, &plan, meta);
    let body = serde_json::to_vec(&payload).context("serializing PostHog payload")?;
    let url = format!("{}/i/v0/e/", endpoint.host.trim_end_matches('/'));
    post_json(&url, &body)?;
    apply_ping(&mut state, &plan);
    state.save_to(state_path)?;
    tracing::debug!(
        "sent anonymous usage ping (day={}, weekly={}, monthly={})",
        plan.periods.day,
        plan.weekly,
        plan.monthly
    );
    Ok(())
}

/// Detect the distribution channel without exposing any file path.
fn detect_channel() -> &'static str {
    if startup::is_packaged() {
        return "store";
    }
    let exe_lower = std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if exe_lower.contains("\\scoop\\apps\\") {
        return "scoop";
    }
    if exe_lower.contains("\\microsoft\\winget\\") {
        return "winget";
    }
    let local_msi_dir = std::env::var_os("LOCALAPPDATA")
        .map(|v| format!("{}\\mushak\\", v.to_string_lossy().to_ascii_lowercase()));
    if local_msi_dir
        .as_deref()
        .is_some_and(|dir| exe_lower.starts_with(dir))
        || has_msi_registry_marker()
    {
        return "msi";
    }
    "portable"
}

fn has_msi_registry_marker() -> bool {
    let mut value: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Mushak"),
            w!("InstallFolder"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    rc.is_ok() && value == 1
}

/// Detect coarse Windows release (`win11` vs `win10`) from the registry build
/// number (22000+ is Windows 11).
fn detect_os() -> &'static str {
    let mut buf = [0u16; 32];
    let mut size = (buf.len() * std::mem::size_of::<u16>()) as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
            w!("CurrentBuildNumber"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut c_void),
            Some(&mut size),
        )
    };
    if rc.is_err() {
        return "windows";
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let build = String::from_utf16_lossy(&buf[..len]);
    match build.trim().parse::<u32>() {
        Ok(n) if n >= 22_000 => "win11",
        Ok(_) => "win10",
        Err(_) => "windows",
    }
}

/// Cryptographically random UUIDv4 generated via Windows CNG (`BCryptGenRandom`).
fn random_uuid_v4() -> Result<String> {
    let mut b = [0u8; 16];
    unsafe {
        BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG)
            .ok()
            .context("BCryptGenRandom")?;
    }
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    Ok(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    ))
}

// ---------------------------------------------------------------------------
// Minimal WinHTTP JSON POST client (zero extra Rust crates)
// ---------------------------------------------------------------------------

struct WinHttpHandle(*mut c_void);

impl WinHttpHandle {
    fn new(raw: *mut c_void, what: &str) -> Result<Self> {
        if raw.is_null() {
            bail!("{what}: {}", std::io::Error::last_os_error());
        }
        Ok(Self(raw))
    }
}

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedUrl<'a> {
    https: bool,
    host: &'a str,
    port: u16,
    path: &'a str,
}

fn parse_url(url: &str) -> Result<ParsedUrl<'_>> {
    let (https, rest, default_port) = if let Some(r) = url.strip_prefix("https://") {
        (true, r, 443u16)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r, 80u16)
    } else {
        bail!("unsupported URL scheme: {url}");
    };
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        bail!("empty URL host: {url}");
    }
    let (host, port) = if let Some(colon) = authority.rfind(':') {
        let host_part = &authority[..colon];
        let port_part = &authority[colon + 1..];
        let port = port_part
            .parse::<u16>()
            .with_context(|| format!("invalid port in URL: {url}"))?;
        (host_part, port)
    } else {
        (authority, default_port)
    };
    if host.is_empty() {
        bail!("empty host in URL: {url}");
    }
    Ok(ParsedUrl {
        https,
        host,
        port,
        path,
    })
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// POST a JSON body using Windows' native WinHTTP client and require a 2xx
/// status response.
pub(crate) fn post_json(url: &str, body: &[u8]) -> Result<u32> {
    let parsed = parse_url(url)?;
    let agent = to_wide_null(&format!("Mushak/{}", env!("CARGO_PKG_VERSION")));
    let host = to_wide_null(parsed.host);
    let path = to_wide_null(parsed.path);
    let headers = to_wide_null("Content-Type: application/json\r\n");

    unsafe {
        let session = WinHttpHandle::new(
            WinHttpOpen(
                PCWSTR(agent.as_ptr()),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            ),
            "WinHttpOpen",
        )?;
        WinHttpSetTimeouts(
            session.0,
            HTTP_TIMEOUT_MS,
            HTTP_TIMEOUT_MS,
            HTTP_TIMEOUT_MS,
            HTTP_TIMEOUT_MS,
        )
        .context("WinHttpSetTimeouts")?;

        let connect = WinHttpHandle::new(
            WinHttpConnect(session.0, PCWSTR(host.as_ptr()), parsed.port, 0),
            "WinHttpConnect",
        )?;

        let flags = if parsed.https {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let request = WinHttpHandle::new(
            WinHttpOpenRequest(
                connect.0,
                w!("POST"),
                PCWSTR(path.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                flags,
            ),
            "WinHttpOpenRequest",
        )?;

        // Slice excludes the trailing NUL because WinHttpSendRequest takes
        // header length from the slice.
        let header_slice = &headers[..headers.len() - 1];
        let body_len = u32::try_from(body.len()).context("payload too large")?;
        WinHttpSendRequest(
            request.0,
            Some(header_slice),
            Some(body.as_ptr() as *const c_void),
            body_len,
            body_len,
            0,
        )
        .context("WinHttpSendRequest")?;

        WinHttpReceiveResponse(request.0, std::ptr::null_mut())
            .context("WinHttpReceiveResponse")?;

        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut status_len,
            std::ptr::null_mut(),
        )
        .context("WinHttpQueryHeaders")?;

        if !(200..300).contains(&status) {
            bail!("analytics server returned HTTP {status}");
        }
        Ok(status)
    }
}

// ---------------------------------------------------------------------------
// Zero-dependency UTC civil date & ISO 8601 week math (Howard Hinnant)
// ---------------------------------------------------------------------------

fn civil_from_days(days_since_epoch: i64) -> (i32, u8, u8) {
    let z = days_since_epoch + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let year = (y + if m <= 2 { 1 } else { 0 }) as i32;
    (year, m, d)
}

fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let y = i64::from(year) - if month <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = (y - era * 400) as u64;
    let m = u64::from(month);
    let d = u64::from(day);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

fn iso_week_from_days(days_since_epoch: i64) -> (i32, u8) {
    // 1970-01-01 was Thursday (index 3 in Mon=0..Sun=6).
    let weekday_mon0 = (days_since_epoch + 3).rem_euclid(7);
    let thursday = days_since_epoch + (3 - weekday_mon0);
    let (iso_year, _, _) = civil_from_days(thursday);
    let jan1 = days_from_civil(iso_year, 1, 1);
    let week = ((thursday - jan1) / 7 + 1) as u8;
    (iso_year, week)
}

fn parse_iso_day(s: &str) -> Option<i64> {
    let mut parts = s.split('-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: u8 = parts.next()?.parse().ok()?;
    let day: u8 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(days_from_civil(year, month, day))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn periods_for(year: i32, month: u8, day: u8) -> CalendarPeriods {
        let secs = days_from_civil(year, month, day) * 86_400 + 12 * 3600;
        CalendarPeriods::from_unix_secs(secs)
    }

    #[test]
    fn calendar_and_iso_week_edge_cases() {
        let cases = [
            ((1970, 1, 1), "1970-01-01", "1970-W01", "1970-01"),
            ((2000, 2, 29), "2000-02-29", "2000-W09", "2000-02"),
            ((2020, 12, 31), "2020-12-31", "2020-W53", "2020-12"),
            ((2021, 1, 1), "2021-01-01", "2020-W53", "2021-01"),
            ((2021, 1, 4), "2021-01-04", "2021-W01", "2021-01"),
            ((2024, 2, 29), "2024-02-29", "2024-W09", "2024-02"),
            ((2024, 12, 30), "2024-12-30", "2025-W01", "2024-12"),
            ((2026, 1, 1), "2026-01-01", "2026-W01", "2026-01"),
            ((2026, 12, 14), "2026-12-14", "2026-W51", "2026-12"),
        ];
        for ((y, m, d), exp_day, exp_week, exp_month) in cases {
            let p = periods_for(y, m, d);
            assert_eq!(p.day, exp_day, "{y}-{m}-{d}");
            assert_eq!(p.week, exp_week, "{y}-{m}-{d}");
            assert_eq!(p.month, exp_month, "{y}-{m}-{d}");
            assert_eq!(parse_iso_day(&p.day), Some(p.epoch_days));
        }
    }

    #[test]
    fn dau_wau_mau_rollovers_are_exact() {
        let mut state = AnalyticsState::default();

        // Day 1 (Monday, 2026-12-14): first ever ping -> daily + weekly + monthly + first_seen.
        let p1 = plan_ping(&state, periods_for(2026, 12, 14)).unwrap();
        assert!(p1.daily && p1.weekly && p1.monthly && p1.first_seen);
        assert_eq!(p1.days_since_last_active, None);
        apply_ping(&mut state, &p1);

        // Same day again -> suppressed.
        assert!(plan_ping(&state, periods_for(2026, 12, 14)).is_none());

        // Next day in the same week & month (Tuesday, 2026-12-15) -> daily only.
        let p2 = plan_ping(&state, periods_for(2026, 12, 15)).unwrap();
        assert!(p2.daily && !p2.weekly && !p2.monthly && !p2.first_seen);
        assert_eq!(p2.days_since_last_active, Some(1));
        apply_ping(&mut state, &p2);

        // Next week, still December (Monday, 2026-12-21) -> daily + weekly.
        let p3 = plan_ping(&state, periods_for(2026, 12, 21)).unwrap();
        assert!(p3.daily && p3.weekly && !p3.monthly && !p3.first_seen);
        assert_eq!(p3.days_since_last_active, Some(6));
        apply_ping(&mut state, &p3);

        // New month, same ISO week (Friday, 2027-01-01 is 2026-W53, wait: check 2026-12-28 vs 2027-01-01).
        // 2026-12-28 is Monday of 2026-W53; 2027-01-01 is Friday of 2026-W53.
        let p4 = plan_ping(&state, periods_for(2026, 12, 28)).unwrap();
        assert!(p4.daily && p4.weekly && !p4.monthly);
        apply_ping(&mut state, &p4);

        let p5 = plan_ping(&state, periods_for(2027, 1, 1)).unwrap();
        assert!(p5.daily && !p5.weekly && p5.monthly);
        assert_eq!(p5.days_since_last_active, Some(4));
        apply_ping(&mut state, &p5);
    }

    #[test]
    fn payload_includes_privacy_flags_and_omits_optional_fields_when_none() {
        let plan = plan_ping(&AnalyticsState::default(), periods_for(2026, 12, 14)).unwrap();
        let meta = PingMetadata {
            app_version: "0.0.9".into(),
            channel: "portable",
            os: "win11",
            device_model: Some("MX Master 3S".into()),
        };
        let payload = build_payload("phc_test_token", "00000000-0000-4000-8000-000000000000", &plan, &meta);
        assert_eq!(payload["api_key"], "phc_test_token");
        assert_eq!(payload["event"], "app_active");
        assert_eq!(payload["properties"]["app"], "mushak");
        assert_eq!(payload["properties"]["channel"], "portable");
        assert_eq!(payload["properties"]["device_model"], "MX Master 3S");
        assert_eq!(payload["properties"]["daily"], true);
        assert_eq!(payload["properties"]["weekly"], true);
        assert_eq!(payload["properties"]["monthly"], true);
        assert_eq!(payload["properties"]["first_seen"], true);
        assert_eq!(payload["properties"]["$process_person_profile"], false);
        assert_eq!(payload["properties"]["$geoip_disable"], true);
        assert!(payload["properties"].get("days_since_last_active").is_none());
    }

    #[test]
    fn uuid_v4_is_unique_and_formatted() {
        let a = random_uuid_v4().unwrap();
        let b = random_uuid_v4().unwrap();
        assert_eq!(a.len(), 36);
        assert_ne!(a, b);
        assert_eq!(a.as_bytes()[14], b'4');
        assert!(matches!(a.as_bytes()[19], b'8' | b'9' | b'a' | b'b'));
    }

    #[test]
    fn url_parser_handles_https_and_custom_ports() {
        assert_eq!(
            parse_url("https://t.divyang.dev/i/v0/e/").unwrap(),
            ParsedUrl {
                https: true,
                host: "t.divyang.dev",
                port: 443,
                path: "/i/v0/e/",
            }
        );
        assert_eq!(
            parse_url("http://127.0.0.1:8080/i/v0/e/").unwrap(),
            ParsedUrl {
                https: false,
                host: "127.0.0.1",
                port: 8080,
                path: "/i/v0/e/",
            }
        );
        assert!(parse_url("ftp://example.com/").is_err());
    }

    #[test]
    fn winhttp_posts_json_and_persists_state_only_on_2xx() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = std::thread::spawn(move || {
            // Request 1: 500 error (must NOT advance persisted state).
            let (mut s1, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let _ = s1.read(&mut buf);
            s1.write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .unwrap();

            // Request 2: 200 OK (must persist state and contain valid PostHog JSON).
            let (mut s2, _) = listener.accept().unwrap();
            let mut raw = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let n = s2.read(&mut chunk).unwrap();
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&chunk[..n]);
                if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&raw[..pos]);
                    let cl: usize = headers
                        .lines()
                        .find_map(|l| {
                            let (k, v) = l.split_once(':')?;
                            k.eq_ignore_ascii_case("content-length")
                                .then(|| v.trim().parse().ok())
                                .flatten()
                        })
                        .unwrap_or(0);
                    if raw.len() >= pos + 4 + cl {
                        break;
                    }
                }
            }
            s2.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 12\r\nConnection: close\r\n\r\n{\"status\":1}")
                .unwrap();
            String::from_utf8(raw).unwrap()
        });

        let dir = std::env::temp_dir().join(format!("mushak-analytics-test-{}", random_uuid_v4().unwrap()));
        let state_path = dir.join("analytics.json");
        let endpoint = EndpointConfig {
            host: format!("http://{addr}"),
            token: "phc_local_test".into(),
        };
        let meta = PingMetadata {
            app_version: "0.0.9".into(),
            channel: "portable",
            os: "win11",
            device_model: Some("MX Master 2S".into()),
        };
        let plan = plan_ping(&AnalyticsState::default(), periods_for(2026, 12, 14)).unwrap();

        // First attempt hits 500 -> fails, state file untouched.
        assert!(send_and_persist(&endpoint, &state_path, AnalyticsState::default(), plan.clone(), &meta).is_err());
        assert!(!state_path.exists());

        // Second attempt hits 200 -> succeeds, state file records day/week/month.
        send_and_persist(&endpoint, &state_path, AnalyticsState::default(), plan, &meta).unwrap();
        let saved = AnalyticsState::load_from(&state_path);
        assert_eq!(saved.last_day.as_deref(), Some("2026-12-14"));
        assert_eq!(saved.last_week.as_deref(), Some("2026-W51"));
        assert_eq!(saved.last_month.as_deref(), Some("2026-12"));

        let req = server.join().unwrap();
        assert!(req.starts_with("POST /i/v0/e/ HTTP/1.1"));
        let (_, body) = req.split_once("\r\n\r\n").unwrap();
        let parsed: Value = serde_json::from_str(body).unwrap();
        assert_eq!(parsed["api_key"], "phc_local_test");
        assert_eq!(parsed["event"], "app_active");
        assert_eq!(parsed["properties"]["daily"], true);
        assert_eq!(parsed["properties"]["weekly"], true);
        assert_eq!(parsed["properties"]["monthly"], true);
        assert_eq!(parsed["properties"]["$geoip_disable"], true);

        let _ = std::fs::remove_dir_all(&dir);
    }
}

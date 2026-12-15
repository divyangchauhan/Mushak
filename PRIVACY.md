# Privacy policy

Effective date: December 14, 2026

Mushak does not collect, sell, or share personal data, keystrokes, mouse clicks,
window titles, button mappings, or device serial numbers. The application has no
advertising, account system, or update checker.

## Local data

Mushak communicates locally with a supported Logitech mouse through Windows USB
or Bluetooth APIs. It stores settings in `%APPDATA%\Mushak\config.toml`,
local calendar markers for usage pings in `%APPDATA%\Mushak\analytics.json`, and
diagnostic logs under `%APPDATA%\Mushak\logs`. These files remain on the
computer unless the user chooses to share logs for support.

Uninstalling Mushak does not remove these user files. They can be deleted at any
time after Mushak has exited.

## Anonymous usage statistics

Official builds of Mushak send at most one anonymous `app_active` event per UTC
day to measure daily, weekly, and monthly active usage (DAU / WAU / MAU) across
distribution channels.

Each ping is sent over HTTPS through a Cloudflare Worker proxy at
`t.divyang.dev` to PostHog in the EU (`eu.i.posthog.com`) and contains
only:

- App name (`mushak`), app version, and distribution channel (`store`, `msi`,
  `winget`, `scoop`, or `portable`)
- Coarse Windows release (`win11`, `win10`, or `windows`)
- Connected mouse product model name (when a mouse is connected; omitted
  otherwise)
- Local calendar rollover flags (`daily`, `weekly`, `monthly`, `first_seen`, and
  whole days since the previous active day)
- A fresh random UUID generated only for that single request

Mushak never sends or stores a persistent device or user ID, disables PostHog
person profiles (`$process_person_profile: false`) and GeoIP lookup
(`$geoip_disable: true`), strips client IP headers at the proxy, and enables IP
discarding in PostHog. Failed requests when offline are dropped without storing
a backlog.

### Turning usage statistics off

You can disable usage statistics at any time:

- Open Mushak Settings -> **Device** -> turn off **Anonymous usage statistics**, or
- Set `analytics_enabled = false` in `%APPDATA%\Mushak\config.toml`.

Source builds compiled without `MUSHAK_POSTHOG_TOKEN` never make network
requests regardless of this setting.

Questions about this policy can be filed at
<https://github.com/divyangchauhan/Mushak/issues>.

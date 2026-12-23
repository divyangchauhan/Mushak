# Mushak

A Windows utility for Logitech HID++ mice, written in Rust with a native Ply GUI.
It discovers the connected mouse and shows the settings that mouse can use.

- Binary ~3.5 MB, idle RAM ~1.5 MB (the settings window uses ~170 MB, but only while it is open).
- Button remapping via a low-level mouse hook (works even without HID++).
- HID++ 2.0 settings for SmartShift, scroll speed, smooth scrolling, direction
  and DPI, plus battery status, firmware details and thumb-button gestures.
- Per-application profiles, system tray, start-with-Windows.

See the [Logi Options+ feature checklist](docs/logi-options-plus-parity.md)
for what Mushak supports, current limits and work still to do.

## Requirements

- Windows 10/11 (x64).
- A Logitech HID++ 2.0 mouse connected by Bluetooth, Unifying, Bolt, another
  compatible receiver, or wired USB where the mouse supports it.

Version 0.0.8 includes visual button configuration for the MX Master family.
Device support covers the original MX Master, MX Master 2S, MX Master 3,
MX Master 3S, MX Master 4, their Mac and business variants, and MX Vertical. Detection uses reported device kind and capabilities, with no model-name
whitelist. The added model and connection paths are experimental. Physical
validation across those models is pending. See
[requirements and validation](docs/mx-family-support.md).

SmartShift, wheel inversion, high-resolution scrolling, DPI choices, and extra
button mappings appear only when the mouse reports the required capability.
Software movement gestures require a gesture control that supports raw XY.
An older gesture button without raw XY can still be mapped as a button.

The Buttons page also remaps DPI Change and DPI Switch buttons when the mouse
reports them as configurable. On MX Master models, use the Wheel mode button
marker for the top button behind the scroll wheel. These mappings use the selected
profile. Choose Pass through to restore the button's native action. The Master's
top-button mapping and saved extra-button mappings remain editable offline.

When a mouse disconnects, Mushak remembers its name across app restarts and shows
it as disconnected. Before the first mouse connects, it shows "No device".
Built-in touchpads and receivers without a responding mouse do not count as
connected mice.

For read-only diagnostics, run `mushak.exe --diagnose-device`. It prints the mouse
name, connection, features, capabilities, and DPI choices without applying settings.
The release is a Windows GUI executable. In PowerShell, wait for it and capture
its output with:

```powershell
Start-Process .\mushak.exe -ArgumentList '--diagnose-device' -Wait -WindowStyle Hidden -RedirectStandardOutput .\mushak-device.json -RedirectStandardError .\mushak-device-error.txt
Get-Content .\mushak-device.json
```

## Install

Pick whichever you prefer:

### Microsoft Store

[Get Mushak from the Microsoft Store](https://apps.microsoft.com/detail/9N40MGPD7DGV).

### Scoop

```powershell
scoop bucket add mushak https://github.com/divyangchauhan/scoop-mushak
scoop install mushak
```

### WinGet

```powershell
winget install --id Divyang.Mushak --exact --source winget
```

### Direct download

Download the MSI installer or portable `mushak.exe` from the
[latest release](https://github.com/divyangchauhan/Mushak/releases/latest).

> The executable and MSI from GitHub releases are **not code-signed yet**, so on first run
> Windows SmartScreen shows an "unknown publisher" prompt. Click *More info →
> Run anyway*. Check GitHub downloads against the `SHA256SUMS.txt` published
> with each release. This warning does not apply to Microsoft Store installs.

## Build

The MSI installer enables Start with Windows for the installing user. It adds
Mushak to Windows Startup apps and removes the entry on uninstall. Use the tray
menu's Start with Windows option to turn startup off or on. Portable builds
require enabling that option manually.

Install the Rust toolchain (MSVC) from <https://rustup.rs>, then:

```powershell
cargo build --release
# binary at target\release\mushak.exe
```

The release profile is size-optimized (`opt-level = "z"`, LTO, `strip`,
`panic = "abort"`).

Run it:

```powershell
.\target\release\mushak.exe
```

Mushak runs **in the system tray** with no window. Double-click the tray icon
(or use the tray menu → *Open Settings*) to open the settings window; it launches
as a separate process and closing it just closes that window. Use the tray menu
→ *Quit* to exit Mushak entirely.

### Running as administrator

The low-level mouse hook cannot intercept input directed at windows running at a
**higher integrity level** than Mushak. If you want remapping to work over
elevated/admin apps (Task Manager, elevated terminals, some installers), run
`mushak.exe` **as administrator**. Scrolling does not require elevation: when
an elevated or protected window is active, Mushak temporarily hands the wheel
back to Windows for native hardware scrolling. It restores the configured
high-resolution mode when you switch away. This fallback is part of the main
executable and works the same in portable, WinGet, Scoop, and Store builds; no
code-signing certificate is required.

## Settings

The original MX Master, MX Master 2S, 3, 3S, and 4 have a fixed-angle mouse
illustration in Mouse controls, including their Mac and Business variants.
Click a button marker or its action label to open a configuration popover.
Back, Forward, Middle, and extra button mappings use the selected profile.
Profiles inherit gesture actions until you customize them. The MX Master 4 has a separate
Haptic Sense Panel marker when the device reports a configurable control.
Any reported controls without a marker remain available below the diagram.
Other mice and windows narrower than 840 logical pixels use the button list.
A disconnected mouse still lets you edit saved Back, Forward, Middle, and
gesture actions. Gesture tap is also available in the button list for any
connected mouse that reports gesture support. Saved tap and swipe actions
remain editable while gesture input is turned off. See [preview notes](docs/mx-master-2s-preview.md)
for shared artwork and validation details.

Settings has four sections.

- **Mouse controls** lets you assign a preset, media key or custom shortcut to a button
  in the selected profile. You can also pass the button through or disable it.
  Click the scroll wheel on the diagram or choose it from the list to open its editor.
  **Scrolling** has the settings the connected mouse reports, including wheel mode,
  flick sensitivity, direction, scroll style, speed and the accidental-nudge threshold.
  These apply across profiles. **Middle click** sets what pressing the wheel does for the
  selected profile. Save applies edits from both tabs together.
- **Gestures** — actions for tap / swipe up / down / left / right of the thumb
  button, plus the tap-vs-swipe threshold. Defaults mirror Options+ (tap = Task
  View, left/right = switch virtual desktop, up/down = volume).
- **Profiles** — add per-application profiles matched by executable name (e.g.
  `chrome.exe`). Use *Pick a window* and click the target app within 4 seconds
  to capture its process name. Reorder / delete profiles; first match wins.
- **Device** — connection type, battery, firmware, live DPI (slider bounded by
  the device's own supported list), the discovered HID++ feature table, and the
  toggle for anonymous daily usage statistics (see [PRIVACY.md](PRIVACY.md)).

Config is saved to `%APPDATA%\Mushak\config.toml` (human-editable TOML) and
applied on launch and reconnect.

## Logs

Debug logs, including hex dumps of every HID++ packet, are written to
`%APPDATA%\Mushak\logs\mushak.log.<date>`. These are invaluable for debugging
against a specific firmware — HID++ behavior varies. Override the level with the
`RUST_LOG` environment variable (e.g. `RUST_LOG=mushak=trace`).

## How it works

Mushak runs as **two processes** so the always-on part stays tiny (≈ 1.5 MB
while the settings window is closed). The GUI process is spawned on demand and
uses ≈ 170 MB only while settings is open, then exits — a GPU-backed GUI can't
stay that cheap if it's always loaded:

- **Resident process** (`mushak.exe`) — the tray plus three worker threads,
  driven by a lightweight Win32 message pump (no GUI, no GPU context):
  1. *Mouse-hook thread* — `WH_MOUSE_LL` intercepts and swallows the side/middle
     buttons, plus a `SetWinEventHook` on foreground changes so per-app profiles
     switch automatically. The callback does minimal work.
  2. *Injector thread* — synthesizes keystrokes via `SendInput`, tagged so the
     hook ignores its own injected events.
  3. *HID device thread* — owns the raw HID handle; runs HID++ 2.0 feature
     discovery, applies settings, and reads notifications (battery, diverted
     gesture events). Reconnects automatically.
- **Settings process** (`mushak.exe --settings`) — launched on demand from the
  tray and closed when you're done. Only this short-lived process loads the
  Ply/OpenGL GUI.

The two communicate through files in `%APPDATA%\Mushak`: the settings process
writes `config.toml` (the resident watches it and re-applies within ~1 s), and
the resident publishes live device status to `status.json` (the settings window
reads it for the Device tab).

### Vertical scrolling

Open **Mouse controls**, select the wheel and choose **Scrolling**. The
settings apply to all profiles on mice with HID++ feature `0x2121`.

- **Standard** sends whole notches. At 50% speed the mouse sends them straight
  to Windows. Other speeds use Mushak to scale the distance.
- **Smooth** spreads movement over time in Chrome, Edge, Firefox and Internet
  Explorer. Other apps receive whole notches. On wheels with a ratchet sensor,
  Mushak uses standard reports for clicks and high resolution for free-spin.
- **High-res** sends small increments directly to apps. Use **Ignore accidental
  nudges** to filter small movements at the start of a scroll or on reversal.
  Set it to Off if you want every increment, even after a long pause.

New configurations start in Smooth. Existing `hires_scroll` settings map to
High-res when on and Standard when off. Scroll speed defaults to 50%, or 1x.
The ends of the slider give 0.1x and 10x. Flick sensitivity controls how
easily SmartShift releases the wheel. The saved threshold stays in device units.

Pausing Mushak or focusing a protected window returns the wheel to Windows.
While the Logi Options+ agent runs in your Windows session, Mushak leaves wheel
and SmartShift settings to it. Quit the agent to let Mushak control the wheel.
See the [wheel notes and replay](docs/vertical-wheel.md) for examples.

### Gestures

The 2S has no usable hardware gesture feature for this purpose, so gestures are
done in software: the thumb button (control CID `0x00C3`) is *diverted* via
HID++ feature `0x1B04` (REPROG_CONTROLS_V4), along with its raw XY. While the
button is held, the mouse reports raw motion to Mushak (the cursor stays put);
on release the accumulated vector is classified into a tap or a directional
swipe and the mapped action is injected. As a safety net, if raw XY ever arrives
while the button is *not* held, the motion is re-injected as cursor movement so
the pointer can never freeze.

> Note: this particular firmware (MPM 12.01) also exposes feature `0x6501`
> (GESTURE_2), but Mushak uses the `0x1B04` divert approach for full software
> control of the outcomes.

## Conflicts

When the Options+ agent is running in your Windows session, Mushak leaves
scrolling and SmartShift to it. Otherwise both apps can send the same movement
to Windows. Quit Options+ to use Mushak's wheel settings. Mushak checks for the
agent every three seconds and resumes automatically.

Logitech Options, Options+, LogiOptionsMgr and G HUB can also interfere with
gestures, button mappings and DPI. Mushak shows a warning when it detects them.

### Diverts left behind by other software

Options+ *diverts* the side buttons over HID++ so it can remap them itself: a
diverted button stops sending a normal mouse event and instead reports as an
HID++ control event. That divert lives in the mouse and survives the app — if
you quit Options+, the buttons stay diverted until the mouse power-cycles, which
leaves them dead for everything else (including Mushak's hook, which only sees
real mouse events).

So on every connect Mushak asserts the divert state of *all* reprogrammable
controls, not just the ones it uses: the thumb button is diverted when gestures
are enabled, and every other button is explicitly restored to native reporting.
This is what makes remapping work on a mouse that Options+ has touched.

## Reconnection

The 2S sleeps aggressively. Mushak re-applies diverts and settings on a 30-second
cadence (they reset when the mouse powers down) and re-runs discovery if the HID
handle drops. Over a Unifying receiver, wake is also signalled by the receiver's
HID++ 1.0 `0x41` notification.

## Limitations

- Tested primarily over Bluetooth. Receiver mode is implemented (device-index
  probing 1..6) but the receiver's short-report `0x41` wake notification is only
  seen if the short collection is available; the periodic re-apply is the
  backstop either way.
- Applying the saved config on launch *does* change the mouse (DPI, SmartShift,
  hi-res) — this is intentional.

## License

MIT — see [LICENSE](LICENSE).

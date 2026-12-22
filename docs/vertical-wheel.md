# Vertical scrolling on Windows

The [wheel handler](../src/hidpp/features/hires_wheel.rs) reads the resolution
bit on each HID++ 0x2121 report. For example, an MX Master 2S sends one count
per click at standard resolution and eight at high resolution. At normal speed
these translate to 120 and 15 Windows wheel units per count. A report can
arrive while the mouse is still changing modes, so the requested mode alone
cannot tell us what a count means.

In Smooth, Mushak requests standard resolution when the ratchet engages and
high resolution when it releases. On a mouse without a ratchet sensor, Smooth
uses high resolution throughout. If the sensor read fails, Mushak starts at
standard resolution.

The [output worker](../src/hidpp/features/hires_wheel/output.rs) timestamps
reports on arrival. While a browser scroll is pending it emits frames every
16 ms, independently of the HID reader. Other apps receive whole steps.
Changing focus or resolution, pressing the middle button or disconnecting the
mouse clears pending movement. Only High-res applies the nudge filter.

## Replay wheel reports offline

The [replay](../examples/wheel_replay/model.rs) models the observed Options+
behavior without sending input to Windows. It shares the [speed curve and
smoothing filter](../src/wheel_math.rs) with Mushak. The replay keeps partial
steps differently by direction and lets pending frames continue across a
resolution change. Mushak keeps a signed remainder and clears it when the
resolution changes.

Run this example in PowerShell at the repository root.

```powershell
@('0 11 8', '16', '32', '48', '64') |
    cargo run --quiet --locked --example wheel_replay -- 8 50 chrome.exe smooth standard
```

The arguments are the high-resolution multiplier, speed percentage, executable
name, `smooth` or `steps`, and `standard` or `invert`. Each input line gives
elapsed milliseconds, hexadecimal flags and a signed decimal count. A timestamp
alone requests a frame. The output gives the timestamp and nonzero wheel delta.
This example prints `16 4`, `32 5`, `48 3` and `64 4`. Use `notepad.exe` to
get a single `0 120` instead.

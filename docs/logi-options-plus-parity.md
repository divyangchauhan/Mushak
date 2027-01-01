# Logi Options+ feature checklist for Mushak

This checklist compares [Mushak 0.0.14](releases/0.0.14.md) with Logi Options+
3.10.1050079 on Windows as of 2026-12-23. The MX Master 2S is the reference
mouse. Other models expose different controls.

Start with the **horizontal thumb wheel**. The 0.0.14 scrolling changes cover
the main vertical wheel. A useful first test is to switch tabs with the thumb
wheel in Chrome, then switch to Excel and scroll sideways with the same wheel.

## Implemented

Checked items describe behavior in the release. Track physical checks by
mouse and connection in the [hardware test matrix](mx-family-support.md#physical-validation-status).

- [x] Choose Standard, Smooth or High-res for the [vertical wheel](vertical-wheel.md).
  Smooth spreads movement over time in Chrome, Edge, Firefox and legacy Internet
  Explorer. Other apps get whole steps.
- [x] Set [scroll speed](../src/gui/scroll.rs) from 0.1x to 10x, reverse direction
  and filter accidental nudges in High-res. Normal speed is 50%.
- [x] Select ratchet, free-spin or [SmartShift](../src/hidpp/features/smartshift.rs)
  and adjust flick sensitivity. Smooth follows the ratchet sensor when available.
- [x] Choose a [DPI value](../src/hidpp/features/dpi.rs) the mouse reports.
  The [wheel-mode button](device-button-actions.md) can toggle between two DPI
  values or between ratchet and free-spin without changing saved defaults.
- [x] Remap Back, Forward, middle click and [reported extra buttons](../src/gui/buttons.rs).
  Choose from [24 shortcut presets](../src/gui/actions.rs), including media keys,
  record a custom key combination, disable the button or restore its native action.
- [x] Assign a tap and four directional swipes, select a compatible trigger
  and adjust the [gesture threshold](../src/gui/gestures_tab.rs).
- [x] Switch [profiles](../src/gui/profiles_tab.rs) by foreground executable.
  Each profile has button mappings and can inherit or override default gestures.
- [x] Open the [MX Master diagram](../src/gui/mouse_view.rs) to edit controls.
  Other mice and narrow windows use a list. Saved mappings remain editable offline.
- [x] Show battery level, charging state, firmware and connection details in
  [Device](../src/gui/device_tab.rs) when available. Use the mouse's reported
  battery level if it only gives a range such as "Good".
- [x] [Reconnect and reapply settings](../src/hidpp/device.rs) after a disconnect.
  Remember the last mouse name while offline. Pause remapping from the tray and
  optionally start Mushak with Windows.

## Partial support

| Area | Current limit | Next check or change |
| --- | --- | --- |
| Smooth scrolling | Mushak uses a [16 ms timer](../src/hidpp/features/hires_wheel/output.rs) and Windows input. The observed Options+ handler uses display timing and can send events through Logitech's app broker. | Compare single notches, reversals and fast spins at 60 Hz and a higher refresh rate. Run one app at a time. |
| Button actions | The [action list](../src/config.rs) supports a single key combination, native behavior, disabling a button and two device actions. | Add the click and launch actions below. Verify that one press produces one action and suppresses the original button event. |
| DPI and wheel toggles | The [picker](../src/gui/picker.rs) offers both hardware actions only on the wheel-mode button. | Offer them on other eligible controls. Hide DPI switching if the sensor reports fewer than two speeds. |
| Gestures | One trigger per profile. The [gesture detector](../src/gestures.rs) chooses one action on release and requires raw movement reports. | Try two independent triggers in one profile. Check that a tap still works after a swipe. |
| App profiles | [Wheel settings and DPI](../src/config.rs) apply across profiles. | Explore optional per-app overrides. Leaving an app should restore the saved defaults. |
| Device coverage | Mushak discovers [controls](../src/hidpp/features/reprog.rs) by capability. Some models and receiver paths still lack physical tests. | Record the model, connection, firmware and result for each hardware check. Keep unsupported controls hidden. |

## Still to implement

Priorities suggest a work order. Each item includes a way to check the result.

### High priority

- [ ] Customize the [thumb wheel](https://support.logi.com/hc/en-us/articles/360023459853-MX-MASTER-2S-WIRELESS-MOUSE).
  1. Turn it both ways on a 2S. Check for Windows horizontal wheel events in
     the [mouse hook](../src/hook.rs) and separate reports in the
     [HID++ reader](../src/hidpp/device.rs). Identify which events belong to the 2S.
  2. Give the thumb wheel its own speed and direction. Add [profile](../src/config.rs)
     choices for horizontal scrolling, tabs, zoom, volume and app switching.
  3. Repeat the Chrome and Excel test above. One turn in Chrome should change
     tabs without scrolling sideways. Check that the vertical wheel still works.
- [ ] Add middle, right, double and triple click to the [action picker](../src/gui/picker.rs)
  and [input sender](../src/injector.rs). Test each on a side button. Keep
  physical middle-click behavior intact.
- [ ] Let a button or gesture open an app, file or URL. Test a path with spaces
  and show a useful error if the file moves.
- [ ] Add a local [Smart Actions](https://support.logi.com/hc/en-us/articles/14307858722327-How-do-I-create-configure-and-manage-a-new-Smart-Action-in-Logi-Options)
  editor for launches, recorded keystrokes, text, system actions and delays.
  Save a sequence that opens an editor, waits and types a line. Replay it
  after restarting Mushak.
- [ ] Add an [Actions Ring](https://support.logi.com/hc/en-us/articles/17844647906967-Logi-Options-Actions-Ring)
  near the pointer with shortcuts for the active profile. Test selection,
  dismissal without firing an action and placement near screen edges.

### Medium priority

- [ ] Ship editable [app presets](https://www.logitech.com/en-us/software/logi-options-plus)
  for browsers, Excel, Photoshop and meeting apps. Applying a preset should
  preserve unrelated custom profiles.
- [ ] Add [gesture presets](https://hub.sync.logitech.com/options/post/programming-buttons-and-keys-in-options-ntwM6VsAEKhHACY)
  for media and window navigation, plus continuous controls such as zoom.
  Check that zoom follows movement while held and stops on release.
- [ ] Add dedicated microphone mute, display brightness and window controls.
  Verify that microphone mute leaves speaker volume unchanged.
- [ ] Manage multiple mice independently. [Discovery](../src/hidpp/device.rs)
  currently stops at the first successful connection. Connect two mice with
  different mappings and check that each keeps its own settings after reconnecting.
- [ ] Add [Easy-Switch](https://support.logi.com/hc/en-us/articles/1500006416522-What-is-Logi-Options-what-features-does-it-include-and-how-do-I-set-up-configure-and-troubleshoot-it)
  channel status and coordinated switching on supported devices. Check that
  the displayed host follows a physical channel change.
- [ ] Add receiver pairing and unpairing, plus [firmware updates](https://hub.sync.logitech.com/options/post/device-setup-in-options-ESnKTSDRb8xy7mL)
  where supported. Check that unpairing one mouse leaves other devices on
  the receiver connected. Verify the reported firmware version after an update.
- [ ] Add [Flow](https://www.logitech.com/en-us/software/logi-options-plus)
  for switching computers at a screen edge and transferring clipboard content
  and files. Test with two computers and check recovery when one disconnects.

### Low priority

- [ ] Add [settings backup and restore](https://support.logi.com/hc/en-001/articles/360023205374-Backup-device-settings-to-the-cloud-in-Logitech-Options).
  Start with local export and import. Restore profiles and gestures on another
  PC and flag incompatible device settings. Cloud backup is a separate decision.
- [ ] Add Spotlight highlighting, magnification and a digital laser pointer.
  Verify that dismissing the effect returns the button to its usual behavior.
- [ ] Add haptic intensity and feedback on supported hardware such as the MX
  Master 4. Test actual feedback separately from remapping the Haptic Sense Panel.
- [ ] Support downloadable plugins and application-specific commands. Check that
  disabling a plugin leaves ordinary button mappings usable.

## How to update this checklist

When a change ships, move the completed behavior to **Implemented** and link
the code or release notes. Keep any remaining limits in **Partial support**.
Run `cargo test --locked --all-targets` for the Rust tests and wheel replay.
For physical tests, record what the mouse and app did separately from replay
results. Quit the Options+ agent before testing Mushak's wheel settings.
Mushak leaves the wheel and SmartShift to that agent while it runs.

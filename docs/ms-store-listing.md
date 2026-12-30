# Microsoft Store listing content

Use this copy for the English Partner Center listing.

## Product settings

- Product name: Mushak
- Category: Utilities and tools
- Price: Free
- Audience: Public
- Device family: Windows Desktop

## Short description

Native Windows settings for Logitech HID++ mice. Remap buttons, set supported
DPI and wheel options, and switch mappings by app.

## Description

Mushak is a Windows utility for Logitech HID++ mice. It runs
in the system tray and opens its settings window only when needed.

Use Mushak to:

- Click controls on an MX Master mouse diagram to open an action popover.
- Remap the back, forward, middle, and supported extra buttons to keyboard
  shortcuts, media keys, or custom key combinations.
- Choose ratchet, free-spin, or SmartShift wheel mode and adjust flick
  sensitivity.
- Choose Standard, Smooth or High-res scrolling. Adjust the speed and direction
  or filter small accidental movements in High-res.
- Map the thumb button to a tap or four swipe directions.
- Choose a DPI value reported by the mouse and read available battery,
  firmware, and connection information.
- Create per-application profiles that switch with the active program.

Mushak discovers mice over Bluetooth, Unifying, Bolt, compatible HID++ receivers,
and wired USB where the mouse supports it. It shows only settings supported by
the connected mouse. Movement gestures require a gesture control with raw XY.
It restores configured settings when the mouse reconnects or wakes from sleep.

The app includes experimental support for the original MX Master, MX Master 2S,
MX Master 3, MX Master 3S, MX Master 4, their Mac and business variants, and MX
Vertical. Protocol tests cover these families. Physical validation across all
models and connections is pending. MX Vertical does not have the Master family's
wheel and gesture features.

The app remembers the last mouse name after disconnection and restart, while
showing it as disconnected. It shows "No device" until a mouse has connected.
Internal touchpads and empty receivers do not count as connected mice.

Mushak stores your settings locally. It sends anonymous usage statistics at
most once a day. You can turn them off under Device > Privacy.

Do not run Logitech Options, Options+, or G HUB at the same time because they
may compete for the same device controls. Mushak does not implement Flow,
Actions Ring, or haptic intensity controls.

## Product features

- Button remapping and reported extra mouse controls
- Ratchet, free-spin, and SmartShift on compatible mice
- Smooth browser scrolling, adjustable speed and direction on compatible mice
- Thumb-button tap and swipe gestures where raw XY is available
- Mouse-reported DPI choices and available live device information
- Profiles that switch with the active application
- Bluetooth, Unifying, Bolt, compatible receivers, and supported wired USB
- Last mouse name retained with disconnected status
- Local settings and a switch for anonymous usage statistics

## Search terms

1. mx master
2. logitech
3. mouse remap
4. smartshift
5. options plus alternative
6. mouse dpi
7. mx vertical

## Screenshots

Upload these 1936 by 1336 PNG files in order. The app shows a simulated MX Master 2S and sample profiles.

1. `screenshot-1-mouse-controls.png`
   Caption: Select a control on the mouse to see what it does in the current profile.
2. `screenshot-2-scroll-wheel.png`
   Caption: Select the scroll wheel to adjust SmartShift, scrolling direction, or its middle click.
3. `screenshot-3-button-actions.png`
   Caption: Select the Back button to search for an action or assign a keyboard shortcut.
4. `screenshot-4-gestures.png`
   Caption: Assign actions to the gesture button tap and each of its four swipe directions.
5. `screenshot-5-profiles.png`
   Caption: Choose which apps use a profile and edit their mouse controls.
6. `screenshot-6-device.png`
   Caption: Check the mouse connection, firmware, and battery. Choose a supported pointer speed.

The files are in `docs/store-assets/`. Use `StoreLogo-300x300.png` as the 1:1
app tile icon.

## Links and legal fields

- Website: <https://github.com/divyangchauhan/Mushak>
- Support URL: <https://github.com/divyangchauhan/Mushak/issues>
- Privacy URL: <https://github.com/divyangchauhan/Mushak/blob/main/PRIVACY.md>
- Copyright: Copyright 2026 Divyang Chauhan
- License: MIT, <https://github.com/divyangchauhan/Mushak/blob/main/LICENSE>
- What's new: Refined the Mushak Settings interface across Dark and Light themes, desktop and compact windows, and connected, offline, and paused states. Improved diagram-to-list readability, action picker and keyboard shortcut editing, DPI before/after summaries, scroll wheel global-scope and disabled-state explanations, gesture off-state clarity, profile management, and harmonized iconography. Fixed an accessibility error when resuming from the Settings titlebar.

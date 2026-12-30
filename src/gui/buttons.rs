//! Buttons section: per-profile remapping of standard and HID++ buttons.

use super::widgets::{self, Ui2};
use super::{actions, fonts, icons, App, PickerTarget};
use crate::config::Config;
use crate::hidpp::{
    device::DeviceStatus,
    features::reprog::{control_name, ButtonInfo},
};
use ply_engine::prelude::*;

/// The three physical buttons, as the design names them.
const ROWS: [(&str, &str); 3] = [
    ("back", "Back button"),
    ("forward", "Forward button"),
    ("middle", "Middle click"),
];

/// Offline rows edit saved actions only. Connected rows always use the mouse's
/// reported controls, so saved mappings cannot invent hardware support.
pub(super) fn editable_buttons(device: &DeviceStatus, saved: &Config) -> Vec<ButtonInfo> {
    if device.connected {
        return device.capabilities.buttons.clone();
    }
    let mut buttons: Vec<_> = ROWS
        .iter()
        .map(|(slot, name)| ButtonInfo {
            default_task_id: None,
            cid: match *slot {
                "middle" => 0x0052,
                "back" => 0x0053,
                _ => 0x0056,
            },
            slot: (*slot).into(),
            name: (*name).into(),
        })
        .collect();
    // Every known Master body has the top wheel-mode button. Keep its saved
    // mapping available even before the first assignment.
    let mut controls = std::collections::BTreeSet::new();
    if super::mouse_view::matches_device(device) {
        controls.insert(0x00c4);
    }
    // A saved control remains available when switching to a profile where it
    // has no assignment yet.
    for profile in std::iter::once(&saved.default_profile).chain(saved.profiles.iter()) {
        controls.extend(
            profile
                .buttons
                .controls
                .keys()
                .filter_map(|key| control_id(key)),
        );
    }
    buttons.extend(controls.into_iter().map(|cid| ButtonInfo {
        default_task_id: None,
        cid,
        slot: format!("control_{cid:04x}"),
        name: control_name(cid),
    }));
    buttons
}

pub(super) fn control_id(key: &str) -> Option<u16> {
    (key.len() == 4
        && key
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)))
    .then(|| u16::from_str_radix(key, 16).ok())
    .flatten()
    .filter(|cid| !matches!(cid, 0 | 0x0050..=0x0056))
}

pub(super) fn wheel_summary(device: &crate::hidpp::device::DeviceStatus, click: String) -> String {
    if super::scroll::available(device) {
        format!("Scrolling · {click}")
    } else {
        click
    }
}

fn row_icon(slot: &str) -> &'static GraphicAsset {
    match slot {
        "back" => &icons::G_LEFT,
        "forward" => &icons::G_RIGHT,
        "middle" => &icons::BTN_MIDDLE,
        "control_00c4" => &icons::WHEEL_MODE,
        _ => &icons::NAV_BUTTONS,
    }
}

/// Ply's `Id` is built from (&'static str, u32), so slots need a stable index.
pub(super) fn slot_index(slot: &str) -> u32 {
    match slot {
        "back" => 0,
        "forward" => 1,
        "middle" => 2,
        _ => slot
            .strip_prefix("control_")
            .and_then(|key| u32::from_str_radix(key, 16).ok())
            .map(|cid| cid + 3)
            .unwrap_or(3),
    }
}

pub(super) fn profile_heading(ui: &mut Ui2, app: &mut App, title: &str, subtitle: &str) {
    let pal = app.pal;
    let mut toggle_menu = false;
    let mut pick_profile: Option<usize> = None;

    if app.profile_menu_open
        && (is_key_pressed(KeyCode::Escape)
            || (is_mouse_button_pressed(MouseButton::Left)
                && !ui.pointer_over("profile_menu")
                && !ui.pointer_over("profile_btn")))
    {
        app.profile_menu_open = false;
    }
    let notice = app
        .saved_notice
        .as_ref()
        .filter(|_| app.inline_mapping_notice() && app.picker.is_none() && !app.profile_menu_open)
        .map(|(message, _, _, _)| {
            if message.chars().count() <= 48 {
                message.as_str()
            } else {
                "Mapping saved"
            }
        });
    let compact = screen_width() < 840.0;
    let offer_diagram = app.section == super::Section::Buttons
        && compact
        && super::mouse_view::matches_device(&app.device_view.device);
    let offline = app.section == super::Section::Buttons && !app.device_view.device.connected;
    let paused_note = app.section == super::Section::Buttons
        && app.device_view.device.connected
        && app.device_view.paused
        && app.picker.is_none();
    let status_pill = offline && notice.is_none();
    let editor_open = app.section == super::Section::Buttons && app.picker.is_some() && !compact;
    let global_scroll_open = editor_open && app.wheel_draft.is_some() && app.scrolling_tab;
    let names = app.profile_names();
    let current = names
        .get(app.selected_profile)
        .cloned()
        .unwrap_or_else(|| "Default".into());
    let active_differs = app
        .device_view
        .active_profile
        .as_ref()
        .filter(|active| {
            app.device_view.device.connected
                && !app.device_view.paused
                && !editor_open
                && !active.eq_ignore_ascii_case(&current)
        })
        .cloned();

    ui.element()
        .width(grow!())
        .height(fit!())
        .layout(|l| l.direction(LeftToRight).align(Left, Top).gap(16))
        .children(|ui| {
            // Keep exact 5px H1-to-subtitle baseline matching Profiles and Device.
            ui.element()
                .width(grow!(0.0))
                .height(fit!())
                .layout(|l| l.direction(TopToBottom).gap(5))
                .children(|ui| {
                    ui.text(title, |t| {
                        t.font(&fonts::DISPLAY_BOLD).font_size(30).color(pal.text)
                    });
                    ui.element()
                        .id("profile_caption")
                        .width(fit!())
                        .height(fit!())
                        .corner_radius(if status_pill { 7.0 } else { 0.0 })
                        .background_color(if status_pill {
                            super::theme::Palette::mix(pal.warn, 10.0, pal.surface)
                        } else {
                            super::theme::TRANSPARENT
                        })
                        .border(|b| {
                            b.all(if status_pill { 1 } else { 0 })
                                .color(super::theme::Palette::mix(pal.warn, 32.0, pal.surface))
                        })
                        .layout(|l| {
                            l.direction(LeftToRight)
                                .align(Left, CenterY)
                                .gap(7)
                                .padding(if status_pill {
                                    (4, 10, 4, 9)
                                } else {
                                    (0, 0, 0, 0)
                                })
                        })
                        .children(|ui| {
                            if offline && notice.is_none() {
                                widgets::icon(ui, &icons::ASLEEP, 15.0, pal.warn);
                            } else if paused_note && !compact && notice.is_none() {
                                widgets::icon(ui, &icons::PAUSE, 11.0, pal.warn);
                            }
                            ui.text(subtitle, |t| {
                                t.font(if status_pill {
                                    &fonts::SANS_MEDIUM
                                } else {
                                    &fonts::SANS
                                })
                                .font_size(if status_pill { 13 } else { widgets::px(13.5) })
                                .color(if notice.is_some() {
                                    super::theme::TRANSPARENT
                                } else if status_pill {
                                    pal.text
                                } else {
                                    pal.muted
                                })
                            });
                            if let Some(message) = notice {
                                ui.element()
                                    .width(fit!())
                                    .height(fit!())
                                    .floating(|f| {
                                        f.attach_id("profile_caption")
                                            .anchor((Left, CenterY), (Left, CenterY))
                                            .passthrough()
                                    })
                                    .layout(|l| {
                                        l.direction(LeftToRight).align(Left, CenterY).gap(6)
                                    })
                                    .children(|ui| {
                                        widgets::icon(ui, &icons::CHECK, 14.0, pal.good);
                                        ui.text(message, |t| {
                                            t.font(&fonts::SANS_SEMIBOLD)
                                                .font_size(14)
                                                .color(pal.text)
                                        });
                                    });
                            }
                        });
                });
            // Profile picker — or a calm global-scope pill while editing global scrolling settings.
            ui.element()
                .width(fit!())
                .height(fit!())
                .layout(|l| l.direction(TopToBottom).align(Right, Top).gap(4))
                .children(|ui| {
                    if global_scroll_open {
                        // Reserve exact trigger height while hiding the profile selector so
                        // global scrolling never conflicts with or duplicates profile scope.
                        ui.element()
                            .id("profile_btn")
                            .width(fixed!(226.0))
                            .height(fixed!(38.0))
                            .empty();
                        return;
                    }
                    let hovered = ui.pointer_over("profile_btn");
                    ui.element()
                        .id("profile_btn")
                        .width(fixed!(if app.section == super::Section::Buttons && compact {
                            204.0
                        } else {
                            226.0
                        }))
                        .height(fixed!(38.0))
                        .corner_radius(10.0)
                        .background_color(if editor_open {
                            pal.win
                        } else {
                            pal.surface
                        })
                        .border(|b| {
                            b.all(1).color(if hovered || app.profile_menu_open {
                                pal.accent
                            } else if editor_open {
                                pal.line
                            } else {
                                pal.line_strong
                            })
                        })
                        .layout(|l| {
                            l.direction(LeftToRight)
                                .align(Left, CenterY)
                                .gap(10)
                                .padding((0, 12, 0, 12))
                        })
                        .children(|ui| {
                            if ui.just_pressed() {
                                toggle_menu = true;
                            }
                            ui.text("Editing", |t| {
                                t.font(&fonts::SANS_MEDIUM)
                                    .font_size(13)
                                    .color(if editor_open {
                                        pal.faint
                                    } else {
                                        pal.muted
                                    })
                            });
                            ui.element().width(grow!()).height(fit!()).children(|ui| {
                                ui.text(&current, |t| {
                                    t.font(&fonts::SANS_SEMIBOLD)
                                        .font_size(widgets::px(13.5))
                                        .color(if editor_open {
                                            pal.muted
                                        } else {
                                            pal.text
                                        })
                                });
                            });
                            widgets::icon(
                                ui,
                                &icons::CHEVRON_DOWN,
                                13.0,
                                if app.profile_menu_open {
                                    pal.accent
                                } else {
                                    pal.muted
                                },
                            );
                        });

                    // Reserve exact vertical space when the menu opens so the diagram and list stay stationary.
                    if !compact {
                        if let Some(ref active) = active_differs {
                            let hidden = app.profile_menu_open;
                            ui.element()
                                .width(fit!())
                                .height(fixed!(16.0))
                                .layout(|l| l.direction(LeftToRight).align(Right, CenterY).gap(5))
                                .children(|ui| {
                                    ui.element()
                                        .width(fixed!(6.0))
                                        .height(fixed!(6.0))
                                        .corner_radius(3.0)
                                        .background_color(if hidden {
                                            super::theme::TRANSPARENT
                                        } else {
                                            pal.good
                                        })
                                        .empty();
                                    ui.text("Active now:", |t| {
                                        t.font(&fonts::SANS_MEDIUM).font_size(12).color(if hidden {
                                            super::theme::TRANSPARENT
                                        } else {
                                            pal.muted
                                        })
                                    });
                                    ui.text(active, |t| {
                                        t.font(&fonts::SANS_SEMIBOLD)
                                            .font_size(12)
                                            .color(if hidden {
                                                super::theme::TRANSPARENT
                                            } else {
                                                pal.text
                                            })
                                    });
                                });
                        }
                    }

                    if app.profile_menu_open {
                        profile_menu(ui, app, &names, &mut pick_profile);
                    }
                });
        });

    if offer_diagram {
        let light = app.prefs.theme == super::Theme::Light;
        let hovered = ui.pointer_over("compact_diagram_toggle");
        let toggle_label = if app.compact_diagram {
            "Switch to list view"
        } else {
            "Switch to diagram view"
        };
        ui.element().height(fixed!(8.0)).empty();
        ui.element()
            .width(grow!())
            .height(fit!())
            .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(12))
            .children(|ui| {
                // Unified recessed segmented control on its own balanced toolbar row.
                ui.element()
                    .id("compact_diagram_toggle")
                    .height(fixed!(30.0))
                    .width(fixed!(146.0))
                    .corner_radius(9.0)
                    .background_color(if light { pal.s2 } else { pal.win })
                    .border(|b| {
                        b.all(1)
                            .color(if hovered { pal.accent } else { pal.line_strong })
                    })
                    .accessibility(|a| a.button(toggle_label))
                    .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(3).padding(3))
                    .children(|ui| {
                        if ui.just_pressed() {
                            app.compact_diagram = !app.compact_diagram;
                        }
                        for (is_diagram, label) in [(false, "List"), (true, "Diagram")] {
                            let active = app.compact_diagram == is_diagram;
                            let sel_border = super::theme::Palette::mix(
                                pal.accent,
                                if light { 50.0 } else { 42.0 },
                                pal.line_strong,
                            );
                            ui.element()
                                .width(grow!())
                                .height(grow!())
                                .corner_radius(6.0)
                                .background_color(if active {
                                    if light {
                                        pal.surface
                                    } else {
                                        super::theme::Palette::mix(pal.text, 10.0, pal.s2)
                                    }
                                } else {
                                    super::theme::TRANSPARENT
                                })
                                .border(|b| {
                                    b.all(1).color(if active {
                                        sel_border
                                    } else {
                                        super::theme::TRANSPARENT
                                    })
                                })
                                .layout(|l| l.align(CenterX, CenterY))
                                .children(|ui| {
                                    ui.text(label, |t| {
                                        t.font(if active {
                                            &fonts::SANS_SEMIBOLD
                                        } else {
                                            &fonts::SANS_MEDIUM
                                        })
                                        .font_size(12)
                                        .color(if active { pal.text } else { pal.muted })
                                    });
                                });
                        }
                    });
                ui.element().width(grow!()).height(fixed!(1.0)).empty();
                // Preserve active-profile mismatch cue in compact mode without adding vertical height.
                if let Some(ref active) = active_differs {
                    ui.element()
                        .width(fit!())
                        .height(fit!())
                        .layout(|l| l.direction(LeftToRight).align(Right, CenterY).gap(5))
                        .children(|ui| {
                            ui.element()
                                .width(fixed!(6.0))
                                .height(fixed!(6.0))
                                .corner_radius(3.0)
                                .background_color(pal.good)
                                .empty();
                            ui.text("Active now:", |t| {
                                t.font(&fonts::SANS_MEDIUM).font_size(12).color(pal.muted)
                            });
                            ui.text(active, |t| {
                                t.font(&fonts::SANS_SEMIBOLD).font_size(12).color(pal.text)
                            });
                        });
                }
            });
    }

    if toggle_menu {
        app.profile_menu_open = !app.profile_menu_open;
    }
    if let Some(i) = pick_profile {
        app.selected_profile = i;
        app.profile_menu_open = false;
    }
}

pub fn section(ui: &mut Ui2, app: &mut App) {
    let pal = app.pal;
    let mut open_picker = None;
    let editing_subtitle = app
        .picker
        .as_ref()
        .filter(|_| app.picker_anchor.is_some() && screen_width() >= 840.0)
        .map(|target| {
            if app.failed_assignment.is_some() {
                format!(
                    "Could not save changes for {}.",
                    target.label(&app.device_view.device)
                )
            } else if app.wheel_draft.is_some() && app.scrolling_tab {
                "Adjust wheel behavior, sensitivity, and scrolling speed.".to_owned()
            } else if super::picker::has_mouse_actions(app, target) {
                "Choose a mouse action, preset, or keyboard shortcut.".to_owned()
            } else {
                "Choose a preset action or record a keyboard shortcut.".to_owned()
            }
        });
    let subtitle = if let Some(ref s) = editing_subtitle {
        s.as_str()
    } else if !app.mouse_awake() {
        "Offline edits apply when your mouse reconnects."
    } else if app.device_view.paused {
        "Remapping is paused. Edits save now and apply after you resume."
    } else if super::mouse_view::matches_device(&app.device_view.device)
        && screen_width() >= 840.0
    {
        "Select a control or numbered pin to edit its action."
    } else {
        "Select a control to edit its action."
    };
    profile_heading(ui, app, "Mouse controls", subtitle);
    ui.element()
        .width(grow!())
        .height(fixed!(if screen_width() < 840.0 { 10.0 } else { 14.0 }))
        .empty();

    if super::mouse_view::matches_device(&app.device_view.device)
        && (screen_width() >= 840.0 || app.compact_diagram)
    {
        super::mouse_view::section(ui, app);
        return;
    }

    // Standard buttons and any extra controls reported by the mouse.
    let mut buttons = editable_buttons(&app.device_view.device, &app.draft);
    buttons.sort_by_key(|b| match b.slot.as_str() {
        "middle" => (0, 0),
        "back" => (1, 0),
        "forward" => (2, 0),
        _ => (3, b.cid),
    });
    let device = &app.device_view.device;
    let mut rows = Vec::new();
    for button in buttons {
        let slot = button.slot;
        let mut name = app
            .prefs
            .button_names
            .get(&format!("{}/{}", device.display_name(), slot))
            .cloned()
            .unwrap_or(button.name);
        let id = ("btn_chip", slot_index(&slot)).into();
        let glyph = row_icon(&slot);
        let target = PickerTarget::Button(slot.clone());
        let mut action = actions::assignment(app, &target);
        if slot == "middle" && (target.opens_scroll(device) || !device.connected) {
            name = "Scroll wheel".into();
            let binding = if action.label.is_empty() {
                action.keys.join(" + ")
            } else {
                action.label
            };
            action.label = if matches!(action.kind, actions::Kind::PassThrough) {
                "Standard middle click".into()
            } else {
                format!("Middle click: {binding}")
            };
            action.label = if device.connected {
                wheel_summary(device, action.label)
            } else {
                format!("Scrolling offline · {}", action.label)
            };
            action.keys.clear();
        }
        rows.push(MappingRow {
            number: super::mouse_view::target_number(device, &target),
            target,
            id,
            glyph,
            name,
            action,
            note: None,
        });
    }
    let middle = PickerTarget::Button("middle".into());
    if middle.opens_scroll(device) && !middle.available(device) {
        rows.insert(
            0,
            MappingRow {
                number: super::mouse_view::target_number(device, &middle),
                target: middle,
                id: ("btn_chip", slot_index("middle")).into(),
                glyph: &icons::NAV_SCROLL,
                name: "Scroll wheel".into(),
                action: actions::Display {
                    label: "Scrolling settings".into(),
                    ..actions::display(&crate::config::Action::PassThrough)
                },
                note: None,
            },
        );
    }
    let target = PickerTarget::Gesture("tap".into());
    if target.available(device) {
        let name = if device.capabilities.gesture_control == Some(0x01a0) {
            "Haptic Sense Panel tap"
        } else {
            "Gesture button tap"
        };
        rows.push(MappingRow {
            number: super::mouse_view::target_number(device, &target),
            action: actions::display(&app.action_for(&target)),
            id: "gesture_chip".into(),
            glyph: &icons::G_TAP,
            name: name.into(),
            note: (!app.selected_gestures().enabled).then_some("Saved for when gestures are on."),
            target,
        });
    }
    let compact = screen_width() < 840.0;
    rows.sort_by_key(|row| row.number.unwrap_or(usize::MAX));
    ui.element()
        .width(grow!())
        .height(fit!())
        .layout(|l| l.direction(TopToBottom).gap(if compact { 6 } else { 8 }))
        .children(|ui| {
            for row in &rows {
                if mapping_row(ui, &pal, row, compact) {
                    open_picker = Some(row.target.clone());
                }
            }
        });

    if super::Section::Gestures.available(&app.device_view.device) {
        ui.element()
            .width(grow!())
            .height(fixed!(if compact { 10.0 } else { 16.0 }))
            .empty();
        let hint = "Gesture actions follow the profile you're editing.";
        ui.element().width(grow!()).height(fit!()).children(|ui| {
            super::mouse_view::gesture_footer(ui, app, hint, "Configure gestures");
        });
    } else if app.mouse_awake() && !super::scroll::available(&app.device_view.device) {
        ui.element().width(grow!()).height(fixed!(16.0)).empty();
        ui.text("Windows handles left click and scrolling.", |t| {
            t.font(&fonts::SANS)
                .font_size(widgets::px(12.5))
                .color(pal.faint)
        });
    }

    if let Some(t) = open_picker {
        app.open_picker(t);
    }
}

struct MappingRow {
    target: PickerTarget,
    number: Option<usize>,
    id: Id,
    glyph: &'static GraphicAsset,
    name: String,
    action: actions::Display,
    note: Option<&'static str>,
}

fn mapping_row(
    ui: &mut Ui2,
    pal: &super::theme::Palette,
    row: &MappingRow,
    compact: bool,
) -> bool {
    let MappingRow {
        id,
        name,
        action,
        note,
        ..
    } = row;
    let hovered = ui.pointer_over(id.clone());
    let mut clicked = false;
    let customized = !matches!(
        action.kind,
        actions::Kind::PassThrough | actions::Kind::Disabled
    );
    widgets::card(ui, pal)
        .id(id.clone())
        .border(|b| b.all(1).color(if hovered { pal.accent } else { pal.line }))
        .accessibility(|a| a.button(name))
        .layout(|l| {
            l.direction(LeftToRight)
                .align(Left, CenterY)
                .gap(14)
                .padding(if compact {
                    (6, 14, 6, 14)
                } else {
                    (7, 14, 7, 14)
                })
        })
        .children(|ui| {
            clicked = ui.just_pressed();
            // In list mode (no diagram shown), show clear control icons instead of arbitrary numbers.
            ui.element()
                .width(fixed!(30.0))
                .height(fixed!(30.0))
                .corner_radius(8.0)
                .background_color(pal.win)
                .border(|b| b.all(1).color(pal.line))
                .layout(|l| l.align(CenterX, CenterY))
                .children(|ui| {
                    widgets::icon(ui, row.glyph, 17.0, pal.muted);
                });
            ui.element()
                .width(grow!(0.0))
                .height(fit!())
                .layout(|l| l.direction(TopToBottom).gap(3))
                .children(|ui| {
                    ui.element()
                        .width(grow!())
                        .height(fit!())
                        .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(10).wrap())
                        .children(|ui| {
                            ui.text(name, |t| {
                                t.font(&fonts::SANS_SEMIBOLD).font_size(15).color(pal.text)
                            });
                            if let Some(note) = note {
                                ui.text(note, |t| {
                                    t.font(&fonts::SANS).font_size(12).color(pal.muted)
                                });
                            }
                        });
                    ui.element()
                        .height(fixed!(22.0))
                        .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(5))
                        .children(|ui| {
                            for key in &action.keys {
                                widgets::keycap(ui, pal, key);
                            }
                            if !action.label.is_empty() {
                                ui.text(&action.label, |t| {
                                    t.font(&fonts::SANS_MEDIUM).font_size(13).color(
                                        if customized { pal.accent } else { pal.muted },
                                    )
                                });
                            }
                        });
                });
            widgets::icon(
                ui,
                &icons::CHEVRON_RIGHT,
                15.0,
                if hovered { pal.accent } else { pal.muted },
            );
        });
    clicked
}

/// Anchor to the trigger so opening the menu does not shift the mappings.
fn profile_menu(ui: &mut Ui2, app: &App, names: &[String], pick: &mut Option<usize>) {
    let pal = app.pal;
    let selected = app.selected_profile;
    let compact_other_screen = screen_width() < 840.0 && app.section != super::Section::Buttons;
    let menu_w = if app.section == super::Section::Buttons && screen_width() < 840.0 {
        204.0
    } else {
        226.0
    };
    let shadow = match app.prefs.theme {
        super::Theme::Dark => Color::rgba(0.0, 0.0, 0.0, 128.0),
        super::Theme::Light => Color::rgba(34.0, 30.0, 22.0, 42.0),
    };
    let menu_bg = match app.prefs.theme {
        super::Theme::Dark => super::theme::Palette::mix(pal.s2, 65.0, pal.pop),
        super::Theme::Light => pal.pop,
    };
    let menu_border = match app.prefs.theme {
        super::Theme::Dark => Color::rgba(238.0, 241.0, 245.0, 68.0),
        super::Theme::Light => pal.line_strong,
    };
    // Subtle elevation drop-shadow separates the open dropdown from cards beneath.
    ui.element()
        .width(fixed!(menu_w + 10.0))
        .height(fit!(0.0, (screen_height() - 160.0).clamp(60.0, 310.0)))
        .floating(|f| {
            f.attach_id("profile_btn")
                .anchor((Right, Top), (Right, Top))
                .offset((5.0, if compact_other_screen { 65.0 } else { 42.0 }))
                .z_index(50)
        })
        .corner_radius(14.0)
        .background_color(shadow)
        .layout(|l| l.direction(TopToBottom).padding((0, 5, 6, 5)))
        .children(|ui| {
            ui.element()
                .id("profile_menu")
                .width(fixed!(menu_w))
                .height(fit!(0.0, (screen_height() - 170.0).clamp(52.0, 298.0)))
                .overflow(|o| {
                    o.scroll_y()
                        .scrollbar(|s| s.width(6.0).thumb_color(pal.track))
                })
                .corner_radius(11.0)
                .background_color(menu_bg)
                .border(|b| b.all(1).color(menu_border))
                .layout(|l| l.direction(TopToBottom).gap(2).padding(4))
                .children(|ui| {
                    let live_active = app
                        .device_view
                        .active_profile
                        .as_deref()
                        .filter(|_| app.device_view.device.connected && !app.device_view.paused);
                    for (i, name) in names.iter().enumerate() {
                        let id: Id = ("profile_opt", i as u32).into();
                        let hovered = ui.pointer_over(id.clone());
                        let active = i == selected;
                        let is_live = live_active.is_some_and(|a| a.eq_ignore_ascii_case(name));
                        ui.element()
                            .id(id)
                            .width(grow!())
                            .height(fit!(32.0))
                            .corner_radius(7.0)
                            .background_color(if active || hovered {
                                super::theme::Palette::mix(pal.accent, 14.0, pal.pop)
                            } else {
                                super::theme::TRANSPARENT
                            })
                            .layout(|l| {
                                l.direction(LeftToRight)
                                    .align(Left, CenterY)
                                    .gap(6)
                                    .padding((0, 10, 0, 10))
                            })
                            .children(|ui| {
                                if ui.just_pressed() {
                                    *pick = Some(i);
                                }
                                ui.element().width(grow!(0.0)).height(fit!()).children(|ui| {
                                    ui.text(name, |t| {
                                        t.font(if active {
                                            &fonts::SANS_SEMIBOLD
                                        } else {
                                            &fonts::SANS_MEDIUM
                                        })
                                        .font_size(13)
                                        .color(pal.text)
                                    });
                                });
                                if is_live {
                                    ui.element()
                                        .height(fixed!(19.0))
                                        .corner_radius(5.0)
                                        .background_color(super::theme::Palette::mix(
                                            pal.good,
                                            14.0,
                                            pal.pop,
                                        ))
                                        .border(|b| {
                                            b.all(1).color(super::theme::Palette::mix(
                                                pal.good,
                                                36.0,
                                                pal.pop,
                                            ))
                                        })
                                        .layout(|l| {
                                            l.direction(LeftToRight)
                                                .align(CenterX, CenterY)
                                                .gap(4)
                                                .padding((0, 6, 0, 6))
                                        })
                                        .children(|ui| {
                                            ui.element()
                                                .width(fixed!(5.0))
                                                .height(fixed!(5.0))
                                                .corner_radius(2.5)
                                                .background_color(pal.good)
                                                .empty();
                                            ui.text("Active now", |t| {
                                                t.font(&fonts::SANS_SEMIBOLD)
                                                    .font_size(10)
                                                    .color(pal.text)
                                            });
                                        });
                                }
                                if active {
                                    widgets::icon(ui, &icons::CHECK, 14.0, pal.accent);
                                }
                            });
                    }
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Action;

    #[test]
    fn offline_controls_include_master_top_button_and_saved_dpi_mappings() {
        let device = DeviceStatus {
            name: Some("MX Master 2S".into()),
            ..Default::default()
        };
        let mut saved = Config::default();
        for key in ["00c4", "00ed", "00fd", "0050", "not-a-control"] {
            saved
                .default_profile
                .buttons
                .controls
                .insert(key.into(), Action::Disabled);
        }
        saved.profiles.push(crate::config::Profile {
            name: "Mapped app".into(),
            match_processes: vec!["mapped.exe".into()],
            buttons: std::mem::take(&mut saved.default_profile.buttons),
            gestures: None,
        });
        let buttons = editable_buttons(&device, &saved);
        let slots: Vec<_> = buttons.iter().map(|b| b.slot.as_str()).collect();
        assert_eq!(
            slots,
            [
                "back",
                "forward",
                "middle",
                "control_00c4",
                "control_00ed",
                "control_00fd"
            ]
        );
        assert_eq!(buttons[4].name, "DPI change button");
        assert_eq!(buttons[5].name, "DPI switch button");
        let mut connected = device.clone();
        connected.connected = true;
        assert!(
            editable_buttons(&connected, &saved).is_empty(),
            "Saved mappings cannot create connected capabilities"
        );
        connected.capabilities.buttons.push(buttons[4].clone());
        assert_eq!(editable_buttons(&connected, &saved).len(), 1);
        assert_eq!(editable_buttons(&connected, &saved)[0].cid, 0x00ed);
    }
}

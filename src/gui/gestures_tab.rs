//! Gestures section: thumb-button gesture actions + tap/swipe threshold.

use super::widgets::{self, Ui2};
use super::{actions, fonts, icons, App, PickerTarget};
use ply_engine::prelude::*;

const ROWS: [(&str, &str); 5] = [
    ("tap", "Tap"),
    ("up", "Swipe up"),
    ("down", "Swipe down"),
    ("left", "Swipe left"),
    ("right", "Swipe right"),
];

fn row_icon(slot: &str) -> &'static GraphicAsset {
    match slot {
        "tap" => &icons::G_TAP,
        "up" => &icons::G_UP,
        "down" => &icons::G_DOWN,
        "left" => &icons::G_LEFT,
        _ => &icons::G_RIGHT,
    }
}

/// Ply's `Id` is built from (&'static str, u32), so slots need a stable index.
fn slot_index(slot: &str) -> u32 {
    match slot {
        "tap" => 0,
        "up" => 1,
        "down" => 2,
        "left" => 3,
        _ => 4,
    }
}

fn swipe_distance_hint(device: &crate::hidpp::device::DeviceStatus, threshold: i64) -> String {
    if let Some(dpi) = device
        .dpi_current
        .filter(|dpi| device.connected && device.capabilities.dpi && *dpi > 0)
    {
        let millimetres = threshold as f64 * 25.4 / f64::from(dpi);
        format!("About {millimetres:.1} mm of movement at your current {dpi} DPI. Shorter moves count as a tap.")
    } else {
        "Shorter moves count as a tap. Mouse DPI is not currently reported.".to_owned()
    }
}

fn swipe_distance_headline(device: &crate::hidpp::device::DeviceStatus, threshold: i64) -> String {
    if let Some(dpi) = device
        .dpi_current
        .filter(|dpi| device.connected && device.capabilities.dpi && *dpi > 0)
    {
        let millimetres = threshold as f64 * 25.4 / f64::from(dpi);
        format!("~{millimetres:.1} mm")
    } else {
        format!("{threshold} counts")
    }
}

pub fn section(ui: &mut Ui2, app: &mut App) {
    let pal = app.pal;
    let compact = screen_width() < 840.0 && screen_height() <= 560.0;
    let fixed_trigger = app
        .device_view
        .device
        .capabilities
        .gesture_buttons
        .is_empty()
        && app.selected_gestures().trigger.is_none();
    let trigger_number = super::mouse_view::target_number(
        &app.device_view.device,
        &PickerTarget::Gesture("tap".into()),
    );
    let gestures_on = app.selected_gestures().enabled;
    let hint = if !gestures_on {
        "The gesture button uses its built-in mouse action. Saves automatically.".to_owned()
    } else if compact && fixed_trigger {
        trigger_number.map_or_else(
            || "Tap the gesture button, or hold it and move to swipe.".to_owned(),
            |n| format!("Tap gesture button {n}, or hold it and move to swipe."),
        )
    } else {
        "Tap the gesture button, or hold and move to swipe. Saves automatically.".to_owned()
    };
    super::buttons::profile_heading(ui, app, "Gestures", &hint);
    ui.element()
        .width(grow!())
        .height(fixed!(if compact { 6.0 } else { 8.0 }))
        .empty();

    if !app.mouse_awake() {
        ui.text(
            "Mouse disconnected. These saved actions will apply when a supported mouse connects.",
            |t| {
                t.font(&fonts::SANS)
                    .font_size(13)
                    .line_height(19)
                    .color(pal.muted)
            },
        );
        ui.element().height(fixed!(12.0)).empty();
    }

    if app.selected_profile > 0
        && app.draft.profiles[app.selected_profile - 1]
            .gestures
            .is_some()
    {
        ui.element()
            .id("gesture_inherit")
            .width(grow!())
            .height(fixed!(30.0))
            .children(|ui| {
                ui.text("Use default profile gestures", |t| {
                    t.font(&fonts::SANS).font_size(12).color(pal.accent)
                });
                if ui.just_pressed() {
                    app.draft.profiles[app.selected_profile - 1].gestures = None;
                    app.commit_config();
                }
            });
    }
    if fixed_trigger {
        if !compact {
            let mut goto_diagram = false;
            let hov = ui.pointer_over("gesture_trigger_link");
            ui.element()
                .id("gesture_trigger_link")
                .width(fit!())
                .height(fixed!(28.0))
                .corner_radius(7.0)
                .background_color(if hov { pal.s2 } else { pal.surface })
                .border(|b| {
                    b.all(1)
                        .color(if hov { pal.accent } else { pal.line })
                })
                .accessibility(|a| a.button("Show trigger button on Mouse controls diagram"))
                .layout(|l| {
                    l.direction(LeftToRight)
                        .align(Left, CenterY)
                        .gap(7)
                        .padding((0, 10, 0, 8))
                })
                .children(|ui| {
                    goto_diagram = ui.just_pressed();
                    if let Some(n) = trigger_number {
                        ui.element()
                            .width(fixed!(19.0))
                            .height(fixed!(19.0))
                            .corner_radius(10.0)
                            .background_color(pal.s2)
                            .border(|b| b.all(1).color(pal.line_strong))
                            .layout(|l| l.align(CenterX, CenterY))
                            .children(|ui| {
                                ui.text(&n.to_string(), |t| {
                                    t.font(&fonts::MONO_BOLD).font_size(11).color(pal.text)
                                });
                            });
                        ui.text("Trigger: Gesture button", |t| {
                            t.font(&fonts::SANS_MEDIUM).font_size(13).color(pal.muted)
                        });
                        ui.element()
                            .width(fixed!(1.0))
                            .height(fixed!(14.0))
                            .background_color(pal.line_strong)
                            .empty();
                        ui.element()
                            .width(fit!())
                            .height(fit!())
                            .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(3))
                            .children(|ui| {
                                ui.text("View on diagram", |t| {
                                    t.font(&fonts::SANS_SEMIBOLD)
                                        .font_size(12)
                                        .color(pal.accent)
                                });
                                widgets::icon(ui, &icons::CHEVRON_RIGHT, 12.0, pal.accent);
                            });
                    } else {
                        ui.text("Trigger: Default gesture button", |t| {
                            t.font(&fonts::SANS_MEDIUM).font_size(13).color(pal.muted)
                        });
                    }
                });
            if goto_diagram && trigger_number.is_some() {
                app.section = super::Section::Buttons;
            }
        }
    } else {
        widgets::eyebrow(ui, &pal, "Gesture trigger");
        ui.element().height(fixed!(5.0)).empty();
        let mut triggers = vec![(None, "Default gesture button".to_string())];
        triggers.extend(
            app.device_view
                .device
                .capabilities
                .gesture_buttons
                .iter()
                .map(|b| (Some(b.cid), b.name.clone())),
        );
        for (index, (cid, name)) in triggers.iter().enumerate() {
            ui.element()
                .id(("gesture_trigger", index as u32))
                .corner_radius(7.0)
                .width(grow!())
                .height(fixed!(30.0))
                .background_color(if app.selected_gestures().trigger == *cid {
                    pal.s2
                } else {
                    pal.win
                })
                .layout(|l| l.align(Left, CenterY).gap(8).padding((0, 10, 0, 10)))
                .children(|ui| {
                    if app.selected_gestures().trigger == *cid {
                        widgets::icon(ui, &icons::CHECK, 14.0, pal.accent);
                    }
                    ui.text(name, |t| {
                        t.font(&fonts::SANS_MEDIUM).font_size(13).color(pal.text)
                    });
                    if ui.just_pressed() {
                        app.selected_gestures_mut().trigger = *cid;
                        app.commit_config();
                    }
                });
        }
    }
    ui.element()
        .height(fixed!(if compact { 4.0 } else { 14.0 }))
        .empty();
    let enabled = app.selected_gestures().enabled;
    let threshold = app.selected_gestures().tap_threshold as i64;
    let mut toggle_enabled = false;
    let mut new_threshold: Option<i64> = None;
    let mut open_picker: Option<PickerTarget> = None;

    if super::scroll::switch_row(
        ui,
        app,
        "sw_gestures",
        if enabled {
            "Button gestures on"
        } else {
            "Button gestures off"
        },
        if !enabled {
            "Edit the saved actions below. Turn gestures on to use them."
        } else if compact {
            "Use the tap and swipe actions below."
        } else {
            "Use tap and swipe actions in place of the trigger button's normal action."
        },
        enabled,
    ) {
        toggle_enabled = true;
    }

    ui.element().width(grow!()).height(fixed!(8.0)).empty();
    let g = app.selected_gestures();
    let row_height = if compact { 40.0 } else { 45.0 };
    let label_col = if compact { 126.0 } else { 156.0 };
    let rows: Vec<(String, String, actions::Display)> = ROWS
        .iter()
        .map(|(slot, name)| {
            let a = match *slot {
                "tap" => &g.tap,
                "up" => &g.up,
                "down" => &g.down,
                "left" => &g.left,
                _ => &g.right,
            };
            (slot.to_string(), name.to_string(), actions::display(a))
        })
        .collect();

    ui.element()
        .width(grow!())
        .height(fit!())
        .layout(|l| l.direction(TopToBottom).gap(5))
        .children(|ui| {
            for (slot, name, disp) in &rows {
                let id: Id = ("g_chip", slot_index(slot)).into();
                let hovered = ui.pointer_over(id.clone());
                let is_passive = matches!(
                    disp.kind,
                    actions::Kind::PassThrough | actions::Kind::Disabled
                );
                widgets::card(ui, &pal)
                    .id(id)
                    .height(fixed!(row_height))
                    .background_color(if hovered { pal.s2 } else { pal.surface })
                    .border(|b| {
                        b.all(1)
                            .color(if hovered { pal.accent } else { pal.line })
                    })
                    .accessibility(|a| {
                        let summary = if disp.label.is_empty() {
                            disp.keys.join(" ")
                        } else {
                            disp.label.clone()
                        };
                        a.button(&format!("Edit {name}, {summary}"))
                    })
                    .layout(|l| {
                        l.direction(LeftToRight)
                            .align(Left, CenterY)
                            .gap(12)
                            .padding((0, if compact { 12 } else { 16 }, 0, if compact { 12 } else { 16 }))
                    })
                    .children(|ui| {
                        if ui.just_pressed() {
                            open_picker = Some(PickerTarget::Gesture(slot.clone()));
                        }
                        // Fixed left column aligns every assigned action on a single vertical axis.
                        ui.element()
                            .width(fixed!(label_col))
                            .height(fit!())
                            .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(11))
                            .children(|ui| {
                                ui.element()
                                    .width(fixed!(if compact { 26.0 } else { 29.0 }))
                                    .height(fixed!(if compact { 26.0 } else { 29.0 }))
                                    .corner_radius(8.0)
                                    .background_color(pal.win)
                                    .border(|b| b.all(1).color(pal.line))
                                    .layout(|l| l.align(CenterX, CenterY))
                                    .children(|ui| {
                                        widgets::icon(
                                            ui,
                                            row_icon(slot),
                                            if compact { 15.0 } else { 16.0 },
                                            pal.text,
                                        );
                                    });
                                // Keep row titles, keycaps, and saved action labels at readable contrast
                                // when gestures are off so editable rows look distinct from the disabled slider.
                                ui.text(name, |t| {
                                    t.font(&fonts::SANS_SEMIBOLD)
                                        .font_size(14)
                                        .color(pal.text)
                                });
                            });
                        ui.element()
                            .width(grow!(0.0))
                            .height(fit!())
                            .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(6))
                            .children(|ui| {
                                for cap in &disp.keys {
                                    ui.element()
                                        .height(fixed!(22.0))
                                        .corner_radius(6.0)
                                        .background_color(pal.keycap)
                                        .border(|b| b.all(1).color(pal.line_strong))
                                        .layout(|l| l.align(CenterX, CenterY).padding((0, 6, 0, 6)))
                                        .children(|ui| {
                                            ui.text(cap, |t| {
                                                t.font(&fonts::MONO_SEMIBOLD)
                                                    .font_size(widgets::px(11.5))
                                                    .color(pal.text)
                                            });
                                        });
                                }
                                if !disp.label.is_empty() {
                                    ui.text(&disp.label, |t| {
                                        t.font(&fonts::SANS_MEDIUM)
                                            .font_size(13)
                                            .color(if is_passive {
                                                pal.muted
                                            } else if enabled {
                                                pal.accent
                                            } else {
                                                pal.text
                                            })
                                    });
                                }
                            });
                        if !enabled && !compact {
                            ui.element()
                                .height(fixed!(20.0))
                                .corner_radius(5.0)
                                .background_color(pal.s2)
                                .border(|b| b.all(1).color(pal.line))
                                .layout(|l| l.align(CenterX, CenterY).padding((0, 7, 0, 7)))
                                .children(|ui| {
                                    ui.text("Off", |t| {
                                        t.font(&fonts::SANS_MEDIUM)
                                            .font_size(11)
                                            .color(super::theme::Palette::mix(
                                                pal.text,
                                                78.0,
                                                pal.muted,
                                            ))
                                    });
                                });
                        }
                        widgets::icon(
                            ui,
                            &icons::CHEVRON_RIGHT,
                            if compact { 14.0 } else { 16.0 },
                            if hovered { pal.accent } else { pal.muted },
                        );
                    });
            }
        });

    // Put the five assignments before the optional tuning control at every width.
    ui.element()
        .height(fixed!(if compact { 7.0 } else { 9.0 }))
        .empty();
    {
        let inset = if compact { 8 } else { 13 };
        widgets::card(ui, &pal)
            .background_color(if enabled {
                pal.surface
            } else {
                super::theme::Palette::mix(pal.surface, 45.0, pal.win)
            })
            .layout(|l| {
                l.direction(TopToBottom)
                    .gap(4)
                    .padding((inset, 17, inset, 17))
            })
            .children(|ui| {
                ui.element()
                    .width(grow!())
                    .height(fit!())
                    .layout(|l| l.direction(LeftToRight).align(Left, CenterY))
                    .children(|ui| {
                        ui.element()
                            .width(grow!())
                            .height(fit!())
                            .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(8))
                            .children(|ui| {
                                ui.text("Minimum swipe distance", |t| {
                                    t.font(&fonts::SANS_SEMIBOLD)
                                        .font_size(14)
                                        .color(if enabled { pal.text } else { pal.faint })
                                });
                            });
                        ui.text(
                            &swipe_distance_headline(&app.device_view.device, threshold),
                            |t| {
                                t.font(&fonts::MONO_BOLD)
                                    .font_size(13)
                                    .color(if enabled { pal.accent } else { pal.faint })
                            },
                        );
                    });
                let dist_hint = if enabled {
                    swipe_distance_hint(&app.device_view.device, threshold)
                } else {
                    "Turn on gestures above to adjust.".to_owned()
                };
                ui.text(&dist_hint, |t| {
                    t.font(&fonts::SANS)
                        .font_size(widgets::px(12.5))
                        .line_height(18)
                        .color(if enabled { pal.muted } else { pal.faint })
                });
                ui.element()
                    .width(grow!())
                    .height(fixed!(if compact { 6.0 } else { 10.0 }))
                    .empty();
                ui.element()
                    .width(grow!())
                    .height(fit!())
                    .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(12))
                    .children(|ui| {
                        ui.text("Shorter", |t| {
                            t.font(&fonts::SANS_MEDIUM)
                                .font_size(12)
                                .color(if enabled { pal.muted } else { pal.faint })
                        });
                        if let Some(v) = widgets::slider_enabled(
                            ui,
                            &pal,
                            "threshold",
                            threshold,
                            10..=400,
                            5,
                            enabled,
                        ) {
                            new_threshold = Some(v);
                        }
                        ui.text("Longer", |t| {
                            t.font(&fonts::SANS_MEDIUM)
                                .font_size(12)
                                .color(if enabled { pal.muted } else { pal.faint })
                        });
                    });
            });
    }
    if toggle_enabled {
        app.selected_gestures_mut().enabled = !enabled;
        app.commit_config();
    }
    if let Some(v) = new_threshold {
        app.selected_gestures_mut().tap_threshold = v as i32;
        app.commit_config();
    }
    if let Some(t) = open_picker {
        app.open_picker(t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hidpp::device::{DeviceCapabilities, DeviceStatus};

    #[test]
    fn physical_swipe_estimate_requires_a_live_reported_resolution() {
        let mut device = DeviceStatus {
            connected: true,
            capabilities: DeviceCapabilities {
                dpi: true,
                ..Default::default()
            },
            dpi_current: Some(1000),
            ..Default::default()
        };
        assert!(swipe_distance_hint(&device, 60).contains("1.5 mm"));
        device.capabilities.dpi = false;
        assert!(!swipe_distance_hint(&device, 60).contains("mm"));
        device.capabilities.dpi = true;
        device.connected = false;
        assert!(!swipe_distance_hint(&device, 60).contains("mm"));
        device.connected = true;
        device.dpi_current = Some(0);
        assert!(!swipe_distance_hint(&device, 60).contains("mm"));
    }
}

//! Device section: connection status, battery, firmware, DPI, HID++ features.
//! Live values come from the status file the resident process publishes.

use super::widgets::{self, Ui2};
use super::{fonts, icons, App};
use ply_engine::prelude::*;

/// Names for the HID++ features Mushak knows about. `status.json` only carries
/// (id, index), so the design's readable names live here.
fn feature_name(id: u16) -> &'static str {
    match id {
        0x0000 => "Root",
        0x0001 => "Feature set",
        0x0003 => "Device information",
        0x0005 => "Device name",
        0x1000 => "Battery status",
        0x1001 => "Battery voltage",
        0x1004 => "Unified battery",
        0x1814 => "Change host",
        0x1b04 => "Reprogrammable controls v4",
        0x1982 => "Backlight",
        0x2100 => "Vertical scrolling",
        0x2110 => "SmartShift",
        0x2111 => "Enhanced SmartShift",
        0x2121 => "Hi-res wheel",
        0x2201 => "Adjustable DPI",
        0x2202 => "Extended adjustable DPI",
        0x2205 => "Pointer motion",
        _ => "Unidentified feature",
    }
}

pub fn section(ui: &mut Ui2, app: &mut App) {
    let pal = app.pal;
    if app.hidpp_expanded && app.mouse_awake() && !app.device_view.device.features.is_empty() {
        feature_details(ui, app);
        return;
    }
    let mut refresh = false;

    ui.element()
        .width(grow!())
        .height(fit!())
        .layout(|l| l.direction(LeftToRight).align(Left, Top).gap(16))
        .children(|ui| {
            ui.element().width(grow!()).height(fit!()).children(|ui| {
                let short_model = app
                    .device_view
                    .device
                    .display_name()
                    .strip_prefix("Wireless Mouse ")
                    .filter(|s| !s.is_empty())
                    .unwrap_or(app.device_view.device.display_name());
                widgets::heading(
                    ui,
                    &pal,
                    "Device",
                    if app.mouse_awake() {
                        short_model
                    } else if app.device_view.device.name.is_some() {
                        "Mouse disconnected"
                    } else {
                        "Connect a supported mouse"
                    },
                );
            });
            if !app.mouse_awake() || app.device_view.device.settings_unavailable_reason.is_some() {
                return;
            }
            let hovered = ui.pointer_over("btn_reapply");
            ui.element()
                .id("btn_reapply")
                .width(fit!())
                .height(fixed!(38.0))
                .corner_radius(10.0)
                .background_color(pal.surface)
                .border(|b| {
                    b.all(1)
                        .color(if hovered { pal.accent } else { pal.line_strong })
                })
                .layout(|l| {
                    l.direction(LeftToRight)
                        .align(Left, CenterY)
                        .gap(7)
                        .padding((0, 13, 0, 13))
                })
                .children(|ui| {
                    if ui.just_pressed() {
                        refresh = true;
                    }
                    widgets::icon(ui, &icons::REFRESH, 15.0, pal.text);
                    ui.text("Reapply mouse settings", |t| {
                        t.font(&fonts::SANS_SEMIBOLD).font_size(13).color(pal.text)
                    });
                });
        });

    ui.element().width(grow!()).height(fixed!(22.0)).empty();

    if !app.mouse_awake() {
        let mut open_controls = false;
        widgets::asleep_card(ui, &pal, &app.device_view.device, &mut open_controls);
        if open_controls {
            app.section = super::Section::Buttons;
        }
        ui.element().width(grow!()).height(fixed!(20.0)).empty();
        privacy_section(ui, app);
        return;
    }

    let d = app.device_view.device.clone();
    if !super::Section::Buttons.available(&d) {
        widgets::card(ui, &pal)
            .width(grow!())
            .height(fit!())
            .layout(|l| l.direction(TopToBottom).gap(5).padding((10, 14, 10, 14)))
            .children(|ui| {
                if let Some(reason) = &d.settings_unavailable_reason {
                    ui.text(reason, |t| {
                        t.font(&fonts::SANS_SEMIBOLD).font_size(15).color(pal.text)
                    });
                }
                ui.text(
                    "Connect a mouse with remappable buttons to edit its mappings.",
                    |t| t.font(&fonts::SANS_MEDIUM).font_size(14).color(pal.text),
                );
            });
        ui.element().height(fixed!(10.0)).empty();
    } else if let Some(reason) = &d.settings_unavailable_reason {
        ui.text(reason, |text| {
            text.font(&fonts::SANS).font_size(13).color(pal.muted)
        });
        ui.element().width(grow!()).height(fixed!(10.0)).empty();
    }
    let battery = d.battery_percent;
    let batt_color = match battery {
        Some(p) if p <= 20 => pal.danger,
        Some(p) if p <= 45 => pal.warn,
        _ => pal.good,
    };

    let show_reported_dpi = d.capabilities.dpi
        && (d.dpi_list.is_empty() || d.dpi_current.is_some_and(|v| v != app.draft.device.dpi));
    let wide_stats = screen_width() >= 840.0 && !show_reported_dpi;

    // Compact 3-column stat row at desktop widths keeps Pointer speed in primary focus.
    ui.element()
        .width(grow!())
        .height(fit!())
        .layout(|l| l.direction(LeftToRight).gap(10))
        .children(|ui| {
            stat_tile(ui, app, "Connection", |ui| {
                let icon = if d.connection_kind
                    == Some(crate::hidpp::transport::ConnectionKind::Bluetooth)
                {
                    &icons::BLUETOOTH
                } else {
                    &icons::NAV_DEVICE
                };
                widgets::icon(ui, icon, 16.0, pal.muted);
                ui.text(d.connection.as_deref().unwrap_or("—"), |t| {
                    t.font(&fonts::SANS_SEMIBOLD).font_size(15).color(pal.text)
                });
            });
            if d.firmware.is_some() {
                stat_tile(ui, app, "Firmware", |ui| {
                    ui.text(d.firmware.as_deref().unwrap_or("—"), |t| {
                        t.font(&fonts::MONO_SEMIBOLD).font_size(15).color(pal.text)
                    });
                });
            }
            if wide_stats && d.capabilities.battery {
                stat_tile(ui, app, "Battery", |ui| {
                    if let Some(percent) = battery {
                        let fill = f32::from(percent) / 100.0;
                        ui.element()
                            .width(grow!())
                            .height(fixed!(8.0))
                            .corner_radius(99.0)
                            .background_color(pal.s2)
                            .layout(|l| l.direction(LeftToRight).align(Left, CenterY))
                            .children(|ui| {
                                ui.element()
                                    .width(ply_engine::layout::Sizing::Percent(fill.max(0.01)))
                                    .height(fixed!(8.0))
                                    .corner_radius(99.0)
                                    .background_color(batt_color)
                                    .empty();
                            });
                    }
                    ui.text(&d.battery_label(), |t| {
                        t.font(&fonts::MONO_BOLD).font_size(15).color(pal.text)
                    });
                    if d.charging {
                        ui.text("charging", |t| {
                            t.font(&fonts::SANS_SEMIBOLD).font_size(11).color(pal.good)
                        });
                    }
                });
            }
        });
    if !wide_stats && (d.capabilities.battery || show_reported_dpi) {
        ui.element().width(grow!()).height(fixed!(10.0)).empty();
        ui.element()
            .width(grow!())
            .height(fit!())
            .layout(|l| l.direction(LeftToRight).gap(10))
            .children(|ui| {
                if d.capabilities.battery {
                    stat_tile(ui, app, "Battery", |ui| {
                        if let Some(percent) = battery {
                            let fill = f32::from(percent) / 100.0;
                            ui.element()
                                .width(grow!())
                                .height(fixed!(8.0))
                                .corner_radius(99.0)
                                .background_color(pal.s2)
                                .layout(|l| l.direction(LeftToRight).align(Left, CenterY))
                                .children(|ui| {
                                    ui.element()
                                        .width(ply_engine::layout::Sizing::Percent(fill.max(0.01)))
                                        .height(fixed!(8.0))
                                        .corner_radius(99.0)
                                        .background_color(batt_color)
                                        .empty();
                                });
                        }
                        ui.text(&d.battery_label(), |t| {
                            t.font(&fonts::MONO_BOLD).font_size(15).color(pal.text)
                        });
                        if d.charging {
                            ui.text("charging", |t| {
                                t.font(&fonts::SANS_SEMIBOLD).font_size(11).color(pal.good)
                            });
                        }
                    });
                }
                if show_reported_dpi {
                    stat_tile(ui, app, "Reported DPI", |ui| {
                        ui.text(
                            &d.dpi_current.map(|v| v.to_string()).unwrap_or("—".into()),
                            |t| t.font(&fonts::MONO_BOLD).font_size(15).color(pal.accent),
                        );
                    });
                }
            });
    }

    ui.element().width(grow!()).height(fixed!(10.0)).empty();

    let mut new_dpi: Option<u16> = None;
    if d.capabilities.dpi && !d.dpi_list.is_empty() {
        let choices = &d.dpi_list;
        let min = choices[0];
        let max = choices[choices.len() - 1];
        let selected = choices
            .iter()
            .enumerate()
            .min_by_key(|(_, value)| {
                (i32::from(**value) - i32::from(app.draft.device.dpi)).unsigned_abs()
            })
            .map(|(index, _)| index)
            .unwrap_or(0);
        let dpi = choices[selected];

        let dpi_field = "device_dpi_input";
        let dpi_focused = ui.focused_element() == Some(dpi_field.into());
        if !dpi_focused {
            ui.set_text_value(dpi_field, &dpi.to_string());
        }
        let uniform_step = (choices.len() > 6)
            .then(|| choices[1].saturating_sub(choices[0]))
            .filter(|step| {
                *step > 0
                    && choices
                        .windows(2)
                        .all(|w| w[1].saturating_sub(w[0]) == *step)
            });
        let speed_meta = match uniform_step {
            Some(step) => format!("{step} DPI steps · Saves automatically"),
            None => "Saves automatically".to_owned(),
        };
        widgets::card(ui, &pal)
            .layout(|l| l.direction(TopToBottom).gap(12).padding((16, 17, 16, 17)))
            .children(|ui| {
                ui.element()
                    .width(grow!())
                    .height(fit!())
                    .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(8))
                    .children(|ui| {
                        ui.element()
                            .width(grow!())
                            .height(fit!())
                            .layout(|l| l.direction(TopToBottom).gap(2))
                            .children(|ui| {
                                ui.text("Pointer speed", |t| {
                                    t.font(&fonts::SANS_SEMIBOLD).font_size(14).color(pal.text)
                                });
                                ui.text(&speed_meta, |t| {
                                    t.font(&fonts::SANS).font_size(12).color(pal.muted)
                                });
                            });
                        if choices.len() > 1 {
                            ui.element()
                                .width(fixed!(52.0))
                                .height(fixed!(28.0))
                                .corner_radius(6.0)
                                .background_color(pal.win)
                                .border(|b| {
                                    b.all(1).color(if dpi_focused {
                                        pal.accent
                                    } else {
                                        pal.line_strong
                                    })
                                })
                                .layout(|l| l.align(Left, CenterY).padding((0, 7, 0, 7)))
                                .children(|ui| {
                                    ui.element()
                                        .id(dpi_field)
                                        .width(grow!())
                                        .height(fixed!(22.0))
                                        .text_input(|t| {
                                            t.font(&fonts::MONO_SEMIBOLD)
                                                .font_size(13)
                                                .text_color(pal.text)
                                                .cursor_color(pal.accent)
                                        })
                                        .empty();
                                });
                            ui.text("DPI", |t| {
                                t.font(&fonts::SANS_MEDIUM).font_size(12).color(pal.muted)
                            });
                        } else {
                            ui.text(&format!("{dpi} DPI"), |t| {
                                t.font(&fonts::MONO_BOLD).font_size(14).color(pal.accent)
                            });
                        }
                    });
                ui.element()
                    .width(grow!())
                    .height(fit!())
                    .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(12))
                    .children(|ui| {
                        ui.text(&min.to_string(), |t| {
                            t.font(&fonts::MONO_MEDIUM).font_size(12).color(pal.muted)
                        });
                        if choices.len() > 1 {
                            if let Some(v) = widgets::slider(
                                ui,
                                &pal,
                                "dpi",
                                selected as i64,
                                0,
                                (choices.len() - 1) as i64,
                                1,
                            ) {
                                new_dpi = choices.get(v as usize).copied();
                                if let Some(val) = new_dpi {
                                    ui.set_text_value(dpi_field, &val.to_string());
                                }
                            }
                        }
                        ui.text(&max.to_string(), |t| {
                            t.font(&fonts::MONO_MEDIUM).font_size(12).color(pal.muted)
                        });
                    });
            });
        if new_dpi.is_none() && dpi_focused {
            if let Some(typed) = ui
                .get_text_value(dpi_field)
                .trim()
                .parse::<u16>()
                .ok()
                .filter(|v| *v != dpi && choices.contains(v))
            {
                new_dpi = Some(typed);
            }
        }

        ui.element().width(grow!()).height(fixed!(10.0)).empty();
    }

    // HID++ feature list (diagnostic).
    let features = d.features.clone();
    let mut toggle = false;
    if !features.is_empty() {
        let hovered = ui.pointer_over("hidpp_head");
        widgets::card(ui, &pal)
            .border(|b| b.all(1).color(if hovered { pal.accent } else { pal.line }))
            .layout(|l| l.direction(TopToBottom).padding(0))
            .children(|ui| {
                ui.element()
                    .id("hidpp_head")
                    .width(grow!())
                    .height(fixed!(48.0))
                    .layout(|l| {
                        l.direction(LeftToRight)
                            .align(Left, CenterY)
                            .gap(10)
                            .padding((0, 17, 0, 17))
                    })
                    .children(|ui| {
                        if ui.just_pressed() {
                            toggle = true;
                        }
                        ui.element().width(grow!()).height(fit!()).children(|ui| {
                            ui.text("Hardware diagnostics", |t| {
                                t.font(&fonts::SANS_SEMIBOLD)
                                    .font_size(widgets::px(14.0))
                                    .color(pal.text)
                            });
                        });
                        ui.element()
                            .width(fit!())
                            .height(fit!())
                            .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(4))
                            .children(|ui| {
                                ui.text(&features.len().to_string(), |t| {
                                    t.font(&fonts::MONO_SEMIBOLD)
                                        .font_size(12)
                                        .color(pal.muted)
                                });
                                ui.text("HID++ features", |t| {
                                    t.font(&fonts::SANS).font_size(12).color(pal.muted)
                                });
                            });
                        widgets::icon(
                            ui,
                            &icons::CHEVRON_RIGHT,
                            15.0,
                            if hovered { pal.accent } else { pal.muted },
                        );
                    });
            });
    }
    ui.element().width(grow!()).height(fixed!(18.0)).empty();
    privacy_section(ui, app);
    if toggle {
        app.hidpp_expanded = true;
    }
    if let Some(v) = new_dpi {
        app.draft.device.dpi = v;
        app.commit_config();
    }
    if refresh {
        app.device_view = crate::statusfile::read();
        app.commit_config();
    }
}

fn feature_details(ui: &mut Ui2, app: &mut App) {
    let pal = app.pal;
    let d = &app.device_view.device;
    if widgets::back_button(ui, &pal, "diagnostics_back", "Device") {
        app.hidpp_expanded = false;
    }
    let mut named = Vec::new();
    let mut other = Vec::new();
    for (id, _) in &d.features {
        let name = feature_name(*id);
        if name == "Unidentified feature" {
            other.push(format!("0x{id:04X}"));
        } else {
            named.push((*id, name));
        }
    }
    other.sort();
    ui.element().height(fixed!(10.0)).empty();
    let short_model = d
        .display_name()
        .strip_prefix("Wireless Mouse ")
        .filter(|s| !s.is_empty())
        .unwrap_or(d.display_name());
    widgets::heading(
        ui,
        &pal,
        "Hardware diagnostics",
        &format!(
            "{} HID++ feature IDs reported by {}.",
            d.features.len(),
            short_model
        ),
    );
    let unnamed_copy_label = format!("Copy {} unnamed IDs", other.len());
    ui.element()
        .width(grow!())
        .height(fit!())
        .layout(|l| l.direction(LeftToRight).gap(8).padding((8, 0, 12, 0)))
        .children(|ui| {
            for (id, label, primary_style) in [
                ("copy_device_report", "Copy device report", true),
                ("copy_feature_ids", unnamed_copy_label.as_str(), false),
            ] {
                if id == "copy_feature_ids" && other.is_empty() {
                    continue;
                }
                let hov = ui.pointer_over(id);
                ui.element()
                    .id(id)
                    .height(fixed!(34.0))
                    .corner_radius(7.0)
                    .background_color(if hov {
                        pal.s2
                    } else if primary_style {
                        pal.s2
                    } else {
                        super::theme::TRANSPARENT
                    })
                    .border(|b| {
                        b.all(1)
                            .color(if hov { pal.accent } else { pal.line_strong })
                    })
                    .accessibility(|a| a.button(label))
                    .layout(|l| {
                        l.direction(LeftToRight)
                            .align(Left, CenterY)
                            .gap(6)
                            .padding((0, 12, 0, 12))
                    })
                    .children(|ui| {
                        widgets::icon(
                            ui,
                            if id == "copy_device_report" {
                                &icons::REPORT
                            } else {
                                &icons::EDIT_COPY
                            },
                            15.0,
                            if primary_style || hov {
                                pal.text
                            } else {
                                pal.muted
                            },
                        );
                        ui.text(label, |t| {
                            t.font(&fonts::SANS_SEMIBOLD).font_size(13).color(pal.text)
                        });
                        if ui.just_pressed() {
                            let text = if id == "copy_device_report" {
                                device_report(d)
                            } else {
                                other.join(", ")
                            };
                            miniquad::window::clipboard_set(&text);
                        }
                    });
            }
        });
    if !named.is_empty() {
        let available = screen_width() - super::rail_width() - 56.0;
        let columns = if available >= 464.0 { 2 } else { 1 };
        widgets::card(ui, &pal)
            .layout(|l| l.direction(TopToBottom).padding((9, 17, 4, 17)))
            .children(|ui| {
                ui.text(&format!("{} recognized features", named.len()), |t| {
                    t.font(&fonts::SANS_SEMIBOLD).font_size(15).color(pal.text)
                });
                ui.element().height(fixed!(3.0)).empty();
                for (index, row) in named.chunks(columns).enumerate() {
                    ui.element()
                        .width(grow!())
                        .height(fit!())
                        .border(|b| b.top(if index == 0 { 0 } else { 1 }).color(pal.line))
                        .layout(|l| l.direction(LeftToRight).gap(18).padding((6, 0, 5, 0)))
                        .children(|ui| {
                            for (id, name) in row {
                                ui.element()
                                    .width(grow!(0.0))
                                    .height(fit!())
                                    .layout(|l| l.direction(TopToBottom).gap(3))
                                    .children(|ui| {
                                        ui.text(name, |t| {
                                            t.font(&fonts::SANS_SEMIBOLD)
                                                .font_size(14)
                                                .color(pal.text)
                                        });
                                        ui.text(&format!("0x{id:04X}"), |t| {
                                            t.font(&fonts::MONO_MEDIUM)
                                                .font_size(12)
                                                .color(pal.muted)
                                        });
                                    });
                            }
                            if row.len() < columns {
                                ui.element().width(grow!(0.0)).height(fixed!(1.0)).empty();
                            }
                        });
                }
            });
    }
    if !other.is_empty() {
        ui.element().height(fixed!(8.0)).empty();
        widgets::card(ui, &pal)
            .layout(|l| l.direction(TopToBottom).gap(5).padding((9, 17, 10, 17)))
            .children(|ui| {
                ui.element()
                    .width(grow!())
                    .height(fit!())
                    .layout(|l| l.direction(TopToBottom).gap(3))
                    .children(|ui| {
                        ui.text(&format!("{} unnamed features", other.len()), |t| {
                            t.font(&fonts::SANS_SEMIBOLD).font_size(15).color(pal.text)
                        });
                        ui.text(
                            "Include these IDs when reporting a device compatibility issue.",
                            |t| {
                                t.font(&fonts::SANS)
                                    .font_size(13)
                                    .line_height(18)
                                    .color(pal.muted)
                            },
                        );
                    });
                let card_inner = (screen_width() - super::rail_width() - 56.0).min(768.0) - 64.0;
                let per_line = ((card_inner + 10.0) / 76.0).floor().max(1.0) as usize;
                // Display raw diagnostic IDs in a single quiet code well rather than button-like tiles.
                ui.element()
                    .width(grow!(0.0))
                    .height(fit!())
                    .corner_radius(8.0)
                    .background_color(pal.win)
                    .border(|b| b.all(1).color(pal.line))
                    .layout(|l| l.direction(TopToBottom).gap(6).padding((10, 12, 10, 12)))
                    .children(|ui| {
                        for row in other.chunks(per_line) {
                            ui.element()
                                .width(grow!(0.0))
                                .height(fit!())
                                .layout(|l| l.direction(LeftToRight).gap(10))
                                .children(|ui| {
                                    for code in row {
                                        ui.element()
                                            .width(fixed!(66.0))
                                            .height(fixed!(20.0))
                                            .layout(|l| l.align(Left, CenterY))
                                            .children(|ui| {
                                                ui.text(code, |t| {
                                                    t.font(&fonts::MONO_MEDIUM)
                                                        .font_size(13)
                                                        .color(pal.text)
                                                });
                                            });
                                    }
                                });
                        }
                    });
            });
    }
}

/// Anonymous usage analytics toggle (shown even when the mouse is disconnected).
fn privacy_section(ui: &mut Ui2, app: &mut App) {
    let pal = app.pal;
    let configured = crate::analytics::is_configured();
    let enabled = app.draft.analytics_enabled;

    widgets::eyebrow(ui, &pal, "Privacy");
    ui.element().width(grow!()).height(fixed!(10.0)).empty();
    if configured {
        let desc = "Send one anonymous daily usage count (version, Windows release, and mouse model). No personal data or persistent IDs.";
        if super::scroll::switch_row_enabled(
            ui,
            app,
            "sw_analytics",
            "Anonymous usage statistics",
            desc,
            enabled,
            true,
        ) {
            app.draft.analytics_enabled = !enabled;
            app.commit_config();
        }
    } else {
        // Visually quiet static notice so it never reads as an interactive card.
        ui.element()
            .width(grow!())
            .height(fit!())
            .corner_radius(10.0)
            .background_color(pal.win)
            .border(|b| b.all(1).color(pal.line))
            .layout(|l| {
                l.direction(LeftToRight)
                    .align(Left, CenterY)
                    .gap(12)
                    .padding((11, 16, 11, 16))
            })
            .children(|ui| {
                ui.element()
                    .width(grow!(0.0))
                    .height(fit!())
                    .layout(|l| l.direction(TopToBottom).gap(3))
                    .children(|ui| {
                        ui.text("Anonymous usage statistics", |t| {
                            t.font(&fonts::SANS_SEMIBOLD)
                                .font_size(13)
                                .color(super::theme::Palette::mix(pal.text, 82.0, pal.muted))
                        });
                        ui.text("This build does not send usage reports.", |t| {
                            t.font(&fonts::SANS).font_size(12).color(pal.muted)
                        });
                    });
                ui.text("Unavailable", |t| {
                    t.font(&fonts::SANS_MEDIUM).font_size(12).color(pal.muted)
                });
            });
    }
}

/// One labelled stat tile.
fn stat_tile(ui: &mut Ui2, app: &App, label: &str, body: impl FnOnce(&mut Ui2)) {
    let pal = app.pal;
    ui.element()
        .width(grow!(0.0))
        .height(fit!())
        .corner_radius(13.0)
        .background_color(pal.surface)
        .border(|b| b.all(1).color(pal.line))
        .layout(|l| l.direction(TopToBottom).gap(7).padding((15, 17, 15, 17)))
        .children(|ui| {
            ui.text(label, |t| {
                t.font(&fonts::SANS_SEMIBOLD)
                    .font_size(widgets::px(12.0))
                    .color(pal.muted)
            });
            ui.element()
                .width(grow!())
                .height(fit!())
                .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(8))
                .children(body);
        });
}

fn device_report(d: &crate::hidpp::device::DeviceStatus) -> String {
    use std::fmt::Write;
    let mut report = format!(
        "{}\nHID++ features ({})\n",
        d.display_name(),
        d.features.len()
    );
    for &(id, _) in &d.features {
        writeln!(report, "{id:#06x}  {}", feature_name(id)).unwrap();
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn report_contains_the_model_and_all_reported_features() {
        let device = crate::hidpp::device::DeviceStatus {
            name: Some("Test mouse".into()),
            features: vec![(0x2201, 1), (0x9abc, 5)],
            ..Default::default()
        };
        assert_eq!(device_report(&device), "Test mouse\nHID++ features (2)\n0x2201  Adjustable DPI\n0x9abc  Unidentified feature\n");
    }
}

//! The action picker, centered for lists or anchored to a mouse marker.
//!
//! Search filters the presets. The keyboard shortcut tab records a modifier and key
//! combination. Ply has no modal primitive, so this is a floating element pinned over
//! the window with a dimmed backdrop behind it.

use super::widgets::{self, Ui2};
use super::{actions, fonts, icons, App, PickerTarget};
use crate::config::{Action, Modifier};
use ply_engine::layout::Sizing;
use ply_engine::prelude::*;

const SELECTION_FEEDBACK_SECONDS: f32 = 0.12;

pub(super) fn has_mouse_actions(app: &App, target: &PickerTarget) -> bool {
    let device = &app.device_view.device;
    matches!(target, PickerTarget::Button(slot) if slot == "control_00c4")
        && device.connected
        && (device.capabilities.smartshift
            || (device.capabilities.dpi && device.dpi_list.len() > 1))
}

impl PickerTarget {
    pub fn label<'a>(&self, device: &'a crate::hidpp::device::DeviceStatus) -> &'a str {
        match self {
            PickerTarget::Button(s) => match s.as_str() {
                "back" => "Back button",
                "forward" => "Forward button",
                "middle" => "Middle click",
                "control_00c4" => "Wheel mode button",
                "control_00ed" => "DPI change button",
                "control_00fd" => "DPI switch button",
                _ => device
                    .capabilities
                    .buttons
                    .iter()
                    .find(|button| button.slot == *s)
                    .map(|button| button.name.as_str())
                    .unwrap_or("Mouse button"),
            },
            PickerTarget::Gesture(s) => match s.as_str() {
                "tap" => "Tap",
                "up" => "Swipe up",
                "down" => "Swipe down",
                "left" => "Swipe left",
                _ => "Swipe right",
            },
        }
    }
}

fn wheel_changed(app: &App, current: &Action) -> bool {
    app.wheel_draft.as_ref().is_some_and(|w| {
        w != &app.draft.device
            || if app.shortcut_editor {
                pending_shortcut(app, current).is_some()
            } else {
                app.pending_action.is_some()
            }
    })
}

/// Draw the palette. Called last so it floats over the sections.
pub fn overlay(ui: &mut Ui2, app: &mut App) {
    let Some(target) = app.picker.clone() else {
        return;
    };
    let pal = app.pal;
    let return_focus = app.picker_anchor;
    let current = app.action_for(&target);
    if !wheel_changed(app, &current) {
        if let Some((next, anchor)) = app.wheel_switch.take() {
            app.open_button_popover(next, anchor);
            return;
        }
    }
    let mut chosen: Option<Action> = None;
    let mut close = false;
    let anchored = app
        .picker_anchor
        .filter(|_| {
            app.section == super::Section::Buttons
                && screen_width() >= 840.0
                && super::mouse_view::matches_device(&app.device_view.device)
        })
        .and_then(|id| ui.bounding_box(id));
    let stage_top = ui.bounding_box("mouse_stage").map(|r| r.y);
    let (mut x, mut y, mut width, height) = panel_rect(anchored, screen_width(), screen_height());
    let right_gutter = if screen_width() >= 840.0 && screen_height() >= 430.0 {
        28.0
    } else {
        16.0
    };

    if anchored.is_some() {
        if app.wheel_draft.is_some() {
            width = (screen_width() * 0.49).clamp(392.0, 472.0);
            x = screen_width() - width - right_gutter;
        } else if matches!(&target, PickerTarget::Button(s) if s == "control_00c4")
            || super::mouse_view::Model::for_device(&app.device_view.device)
                .is_some_and(|model| model.has_detail(app.picker_anchor))
        {
            width = (screen_width() * 0.45).clamp(350.0, 468.0);
            x = screen_width() - width - right_gutter;
        }
    }

    let has_mouse_actions = has_mouse_actions(app, &target);
    // Keep picker viewport stationary across browsing, search, shortcut, error, and wheel tabs.
    let height = if app.naming_button {
        height.min(256.0)
    } else if app.wheel_draft.is_some() {
        height.min(512.0)
    } else {
        height.min(478.0)
    };
    if anchored.is_some() {
        if let Some(top) = stage_top {
            y = top.min((screen_height() - height - 16.0).max(16.0));
        }
    } else if app.naming_button {
        y = ((screen_height() - height) / 2.0).max(16.0);
    }

    // Backdrop. Clicking it dismisses.
    //
    // Attached to the *root*, not the parent: a parent-attached float is placed
    // relative to wherever it sits in the tree, which pins it below the content
    // row instead of covering the window.
    let light = app.prefs.theme == super::Theme::Light;
    let scrim = if anchored.is_some() {
        super::theme::TRANSPARENT
    } else if light {
        Color::rgba(22.0, 20.0, 18.0, 138.0)
    } else {
        Color::rgba(10.0, 14.0, 19.0, 192.0)
    };
    ui.element()
        .id("picker_backdrop")
        .width(Sizing::Fixed(screen_width()))
        .height(Sizing::Fixed(screen_height()))
        .floating(|f| f.attach_root().offset((0.0, 0.0)).z_index(100))
        .background_color(scrim)
        .children(|ui| {
            // A press on any descendant also marks its ancestors pressed, so the
            // backdrop sees every click inside the panel too. Only a press that
            // misses the panel is a dismissal.
            if ui.just_pressed()
                && !ui.pointer_over("picker_panel")
                && !wheel_changed(app, &current)
            {
                close = true;
            }
            if anchored.is_some() && app.wheel_draft.is_some() {
                if let Some(next) = super::mouse_view::wheel_marker_input(ui, app) {
                    app.wheel_switch = Some(next);
                    close = false;
                }
            }
            // Subtle elevation shadow: lighter on anchored inline editors, richer on modals.
            let (sh_pad, sh_y, sh_alpha) = if anchored.is_some() {
                (2.0, 3.0, if light { 16.0 } else { 42.0 })
            } else {
                (6.0, 5.0, if light { 28.0 } else { 74.0 })
            };
            ui.element()
                .width(fixed!(width + sh_pad))
                .height(fixed!(height + sh_pad))
                .floating(|f| {
                    f.attach_root()
                        .offset((x - sh_pad / 2.0, y + sh_y))
                        .z_index(100)
                        .passthrough()
                })
                .corner_radius(18.0)
                .background_color(if light {
                    Color::rgba(24.0, 22.0, 18.0, sh_alpha)
                } else {
                    Color::rgba(4.0, 6.0, 10.0, sh_alpha)
                })
                .empty();
            ui.element()
                .id("picker_panel")
                .width(fixed!(width))
                .height(fixed!(height))
                .floating(|f| f.attach_root().offset((x, y)).z_index(101))
                .corner_radius(16.0)
                .background_color(pal.pop)
                .border(|b| b.all(1).color(pal.line_strong))
                .layout(|l| l.direction(TopToBottom).padding((0, 0, 9, 0)))
                .children(|ui| {
                    header(ui, app, &target, &mut close);
                    if app.naming_button {
                        name_button(ui, app, &target);
                        return;
                    }
                    if let Some((pending, recovery)) = app.failed_assignment.clone() {
                        if retry_assignment(ui, app, &target, &pending, recovery) {
                            chosen = Some(pending);
                        }
                        return;
                    }
                    if app.scrolling_tab {
                        if app.picker_fresh {
                            ui.set_scroll_position("wheel_form", (0.0, 0.0));
                            app.picker_fresh = false;
                        }
                        super::scroll::form(ui, app);
                        let action = if app.shortcut_editor {
                            pending_shortcut(app, &current)
                        } else {
                            app.pending_action.clone()
                        };
                        let state = if action.is_some() {
                            SaveState::Ready
                        } else {
                            SaveState::Empty
                        };
                        if assignment_footer(ui, app, EditorTab::Scrolling, state, &mut close) {
                            chosen = Some(action.unwrap_or_else(|| current.clone()));
                        }
                        return;
                    }
                    if app.shortcut_editor {
                        shortcut_editor(ui, app, &target, &current, &mut chosen, &mut close);
                        return;
                    }
                    if app.picker_fresh {
                        ui.set_text_value("picker_search", &app.picker_query);
                        // Avoid focusing the search bar on the 3-item Mouse actions view.
                        let on_mouse_actions = has_mouse_actions
                            && app.picker_query.is_empty()
                            && !app.wheel_presets
                            && !app.picker_speed_editor;
                        if !on_mouse_actions {
                            ui.set_focus("picker_search");
                        }
                        app.picker_fresh = false;
                    }
                    let query = app.picker_query.to_lowercase();
                    let browse = has_mouse_actions && query.is_empty();

                    let mut selection = None;
                    if browse && !app.wheel_presets {
                        ui.element()
                            .width(grow!())
                            .height(grow!(0.0))
                            .overflow(|o| {
                                o.scroll_y()
                                    .scrollbar(|s| s.width(4.0).thumb_color(pal.track))
                            })
                            .children(|ui| device_actions(ui, app, &query, &mut selection));
                    } else {
                        if !query.is_empty() || !has_mouse_actions {
                            device_actions(ui, app, &query, &mut selection);
                        }
                        results(ui, app, &query, &current, &mut selection);
                    }
                    if app.picker_speed_editor && selection.is_none() {
                        app.pending_action = None;
                    }
                    if let Some(action) = selection {
                        app.pending_action = (action != current).then_some(action);
                    }
                    let device = &app.device_view.device;
                    let available = match &app.pending_action {
                        Some(Action::ShiftWheelMode) => {
                            device.connected && device.capabilities.smartshift
                        }
                        Some(Action::ChangePointerSpeed { first, second }) => {
                            device.connected
                                && device.capabilities.dpi
                                && first != second
                                && device.dpi_list.contains(first)
                                && device.dpi_list.contains(second)
                        }
                        _ => true,
                    };
                    if !available {
                        app.pending_action = None;
                    }
                    let state = if app.picker_feedback.is_some() {
                        SaveState::Saved
                    } else if app.pending_action.is_some() {
                        SaveState::Ready
                    } else {
                        SaveState::Empty
                    };
                    if assignment_footer(ui, app, EditorTab::Actions, state, &mut close) {
                        chosen = Some(
                            app.pending_action
                                .clone()
                                .unwrap_or_else(|| current.clone()),
                        );
                    }
                });
        });

    if let Some(started) = app.picker_feedback {
        if started.elapsed().as_secs_f32() >= SELECTION_FEEDBACK_SECONDS {
            app.picker_feedback = None;
            app.close_picker();
            miniquad::window::schedule_update();
        }
    } else if let Some(a) = chosen {
        let display = actions::display_for(app, &target, &a);
        app.assign_action(&target, a);
        if app.failed_assignment.is_none() {
            let assignment = if display.label.is_empty() {
                display.keys.join(" + ")
            } else {
                display.label
            };
            let profile_suffix = if app.selected_profile > 0 {
                app.profile_at(app.selected_profile)
                    .map(|p| format!(" ({})", p.name))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            app.saved_notice = Some((
                if app.wheel_draft.is_some() {
                    "Saved: Scroll wheel settings".to_owned()
                } else {
                    format!(
                        "Saved: {} \u{2192} {}{}",
                        target.label(&app.device_view.device),
                        assignment,
                        profile_suffix
                    )
                },
                app.section,
                app.selected_profile,
                std::time::Instant::now(),
            ));
            app.picker_feedback = Some(std::time::Instant::now());
        }
    } else if is_key_pressed(KeyCode::Escape) {
        // While capturing, Escape backs out of the capture rather than
        // discarding the whole palette.
        if app.capturing_key {
            app.capturing_key = false;
        } else {
            app.close_picker();
        }
    } else if close {
        app.close_picker();
    }
    if app.picker.is_none() {
        ui.clear_focus();
        if let Some(id) = return_focus {
            ui.set_focus(id);
        }
    }
}

/// Keep the picker within the window, including on small displays and at high DPI.
fn panel_rect(
    anchor: Option<ply_engine::math::BoundingBox>,
    window_w: f32,
    window_h: f32,
) -> (f32, f32, f32, f32) {
    let margin = if window_h < 430.0 || window_w < 840.0 {
        16.0
    } else {
        28.0
    };
    let width = if anchor.is_some() {
        (window_w * 0.385).clamp(310.0, 408.0)
    } else if window_h < 430.0 && window_w >= 640.0 {
        680.0
    } else {
        464.0_f32
    }
    .min((window_w - 2.0 * margin).max(1.0));
    // Reserve the title bar and leave balanced top/bottom clearance on compact windows.
    let top = if anchor.is_some() && window_h >= 600.0 {
        136.0
    } else if window_h >= 460.0 {
        50.0
    } else {
        margin
    };
    let bottom = if anchor.is_none() && window_h >= 460.0 {
        22.0
    } else {
        16.0
    };
    let available = (window_h - top - bottom).max(1.0);
    // Switching tabs, filtering and recording must leave the pointer over
    // the same controls. Only the viewport and presentation set the bounds.
    let preferred_height: f32 = if anchor.is_some() {
        516.0
    } else if window_h < 600.0 {
        448.0
    } else {
        516.0
    };
    let height = preferred_height.min(available);
    let x = if anchor.is_some() {
        window_w - width - margin
    } else {
        (window_w - width) / 2.0
    };
    let y = if anchor.is_some() {
        top
    } else {
        top + (available - height) / 2.0
    };
    (x.max(0.0), y, width, height)
}

fn name_button(ui: &mut Ui2, app: &mut App, target: &PickerTarget) {
    let PickerTarget::Button(slot) = target else {
        return;
    };
    let pal = app.pal;
    let key = format!("{}/{}", app.device_view.device.display_name(), slot);
    let name_len = ui.get_text_value("button_name_input").trim().chars().count();
    let mut name_out = String::new();
    let mut valid_out = true;
    ui.element()
        .width(grow!())
        .height(grow!(0.0))
        .layout(|l| l.direction(TopToBottom).gap(10).padding((14, 16, 12, 16)))
        .children(|ui| {
            ui.element()
                .width(grow!())
                .height(fit!())
                .layout(|l| l.direction(LeftToRight).align(Left, CenterY))
                .children(|ui| {
                    ui.element().width(grow!()).height(fit!()).children(|ui| {
                        ui.text("Button name for this mouse model", |t| {
                            t.font(&fonts::SANS_SEMIBOLD).font_size(14).color(pal.text)
                        });
                    });
                    ui.text(&format!("{name_len} / 24"), |t| {
                        t.font(&fonts::MONO_MEDIUM)
                            .font_size(11)
                            .color(if name_len > 24 {
                                pal.danger
                            } else {
                                pal.muted
                            })
                    });
                });
            ui.element()
                .width(grow!())
                .height(fixed!(36.0))
                .corner_radius(8.0)
                .background_color(pal.win)
                .border(|b| b.all(1).color(pal.accent))
                .layout(|l| l.align(Left, CenterY).padding((0, 10, 0, 10)))
                .children(|ui| {
                    ui.element()
                        .id("button_name_input")
                        .width(grow!())
                        .height(fixed!(24.0))
                        .text_input(|t| {
                            t.font(&fonts::SANS)
                                .font_size(14)
                                .text_color(pal.text)
                                .cursor_color(pal.accent)
                                .placeholder(" Custom button name")
                                .placeholder_color(pal.muted)
                        })
                        .empty();
                });
            name_out = ui.get_text_value("button_name_input").trim().to_owned();
            valid_out = name_out.chars().count() <= 24 && !name_out.chars().any(char::is_control);
            let hint = if app.name_save_failed {
                "Could not save the name. Try again."
            } else if !valid_out {
                "Use up to 24 printable characters."
            } else {
                "Up to 24 characters. Clear to use the mouse's default label."
            };
            ui.text(hint, |t| {
                t.font(&fonts::SANS)
                    .font_size(13)
                    .line_height(18)
                    .color(if app.name_save_failed || !valid_out {
                        pal.danger
                    } else {
                        pal.muted
                    })
            });
        });
    // Standard dialog footer: Cancel left, primary Save right, below a hairline divider.
    ui.element()
        .width(grow!())
        .height(fit!())
        .border(|b| b.top(1).color(pal.line))
        .layout(|l| {
            l.direction(LeftToRight)
                .align(Left, CenterY)
                .gap(8)
                .padding((10, 16, 2, 16))
        })
        .children(|ui| {
            let cancel_hov = ui.pointer_over("cancel_button_name");
            ui.element()
                .id("cancel_button_name")
                .width(fit!())
                .height(fixed!(32.0))
                .corner_radius(8.0)
                .background_color(if cancel_hov {
                    pal.s2
                } else {
                    super::theme::TRANSPARENT
                })
                .border(|b| b.all(1).color(pal.line_strong))
                .accessibility(|a| a.button("Cancel"))
                .layout(|l| l.align(CenterX, CenterY).padding((0, 16, 0, 16)))
                .children(|ui| {
                    ui.text("Cancel", |t| {
                        t.font(&fonts::SANS_MEDIUM).font_size(13).color(pal.text)
                    });
                    if ui.just_pressed() {
                        app.naming_button = false;
                        app.name_save_failed = false;
                        ui.clear_focus();
                    }
                });
            ui.element().width(grow!()).height(fixed!(1.0)).empty();
            ui.element()
                .id("save_button_name")
                .width(fit!())
                .height(fixed!(32.0))
                .corner_radius(8.0)
                .accessibility(|a| a.button("Save name"))
                .background_color(if valid_out { pal.accent } else { pal.win })
                .border(|b| {
                    b.all(1).color(if valid_out {
                        super::theme::TRANSPARENT
                    } else {
                        pal.line
                    })
                })
                .layout(|l| l.align(CenterX, CenterY).padding((0, 16, 0, 16)))
                .children(|ui| {
                    ui.text("Save name", |t| {
                        t.font(&fonts::SANS_BOLD).font_size(13).color(if valid_out {
                            pal.accent_ink
                        } else {
                            pal.faint
                        })
                    });
                    if ui.just_pressed() && valid_out {
                        let mut prefs = app.prefs.clone();
                        if name_out.is_empty() {
                            prefs.button_names.remove(&key);
                        } else {
                            prefs.button_names.insert(key.clone(), name_out.clone());
                        }
                        if prefs.try_save().is_err() {
                            app.name_save_failed = true;
                            return;
                        }
                        app.prefs = prefs;
                        app.naming_button = false;
                        app.name_save_failed = false;
                        ui.clear_focus();
                    }
                });
        });
}

fn pending_shortcut(app: &App, current: &Action) -> Option<Action> {
    let draft = Action::key(&app.custom_mods, app.custom_key?);
    (draft != *current).then_some(draft)
}

fn draft_replacement_hint(app: &App, current: &Action) -> Option<String> {
    let keys = actions::display(&pending_shortcut(app, current)?)
        .keys
        .join(" + ");
    Some(if keys.chars().count() <= 8 {
        format!("Saving an action replaces draft {keys}")
    } else {
        "Saving an action replaces the draft".into()
    })
}

fn wheel_header(ui: &mut Ui2, app: &mut App, target: &PickerTarget, close: &mut bool) {
    let pal = app.pal;
    let light = app.prefs.theme == super::Theme::Light;
    let number = super::mouse_view::target_number(&app.device_view.device, target);
    ui.element()
        .width(grow!())
        .height(fit!())
        .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(9))
        .children(|ui| {
            if let Some(n) = number {
                ui.element()
                    .width(fixed!(23.0))
                    .height(fixed!(23.0))
                    .corner_radius(12.0)
                    .background_color(pal.accent)
                    .layout(|l| l.align(CenterX, CenterY))
                    .children(|ui| {
                        ui.text(&n.to_string(), |t| {
                            t.font(&fonts::MONO_BOLD)
                                .font_size(13)
                                .color(pal.accent_ink)
                        });
                    });
            } else {
                widgets::icon(ui, &icons::WHEEL_MODE, 19.0, pal.accent);
            }
            ui.element().width(grow!()).height(fit!()).children(|ui| {
                ui.text("Scroll wheel", |t| {
                    t.font(&fonts::SANS_BOLD).font_size(18).color(pal.text)
                });
            });
            ui.element()
                .id("picker_close")
                .width(fixed!(28.0))
                .height(fixed!(28.0))
                .corner_radius(8.0)
                .background_color(pal.s2)
                .accessibility(|a| a.button("Close wheel editor"))
                .layout(|l| l.align(CenterX, CenterY))
                .children(|ui| {
                    if ui.just_pressed() {
                        *close = true
                    }
                    widgets::icon(ui, &icons::CLOSE, 12.0, pal.muted);
                });
        });
    if app.failed_assignment.is_some() {
        return;
    }
    if target.available(&app.device_view.device) {
        ui.element()
            .width(grow!())
            .height(fit!())
            .corner_radius(9.0)
            .background_color(if light { pal.s2 } else { pal.win })
            .border(|b| b.all(1).color(pal.line))
            .layout(|l| l.direction(LeftToRight).gap(3).padding(3))
            .children(|ui| {
                for (scroll, id, label) in [
                    (true, "scrolling_tab", "Scrolling"),
                    (false, "middle_click_tab", "Middle click"),
                ] {
                    let selected = app.scrolling_tab == scroll;
                    let hovered = ui.pointer_over(id);
                    let sel_border = super::theme::Palette::mix(
                        pal.accent,
                        if light { 50.0 } else { 42.0 },
                        pal.line_strong,
                    );
                    ui.element()
                        .id(id)
                        .width(grow!())
                        .height(fixed!(30.0))
                        .corner_radius(6.0)
                        .accessibility(|a| a.button(label))
                        .background_color(if selected {
                            if light {
                                pal.surface
                            } else {
                                super::theme::Palette::mix(pal.text, 10.0, pal.s2)
                            }
                        } else if hovered {
                            super::theme::Palette::mix(
                                pal.surface,
                                40.0,
                                if light { pal.s2 } else { pal.win },
                            )
                        } else {
                            super::theme::TRANSPARENT
                        })
                        .border(|b| {
                            b.all(1).color(if selected {
                                sel_border
                            } else {
                                super::theme::TRANSPARENT
                            })
                        })
                        .layout(|l| l.align(CenterX, CenterY))
                        .children(|ui| {
                            if ui.just_pressed() && !selected {
                                app.scrolling_tab = scroll;
                                app.capturing_key = false;
                                app.picker_fresh = true;
                                ui.clear_focus();
                            }
                            ui.text(label, |t| {
                                t.font(&fonts::SANS_SEMIBOLD)
                                    .font_size(13)
                                    .color(if selected { pal.text } else { pal.muted })
                            });
                        });
                }
            });
    }
    let scope = if app.scrolling_tab {
        "Scrolling applies to all profiles".to_owned()
    } else {
        format!(
            "Profile setting · Middle click for {}",
            app.profile_at(app.selected_profile)
                .map_or("Default", |p| p.name.as_str())
        )
    };
    ui.element()
        .width(grow!())
        .height(fit!())
        .corner_radius(6.0)
        .background_color(if app.scrolling_tab {
            super::theme::Palette::mix(pal.accent, 9.0, pal.pop)
        } else {
            pal.win
        })
        .border(|b| {
            b.all(1).color(if app.scrolling_tab {
                super::theme::Palette::mix(pal.accent, 25.0, pal.pop)
            } else {
                pal.line
            })
        })
        .layout(|l| {
            l.direction(LeftToRight)
                .align(Left, CenterY)
                .gap(7)
                .padding((5, 10, 5, 10))
        })
        .children(|ui| {
            widgets::icon(
                ui,
                if app.scrolling_tab {
                    &icons::GLOBE
                } else {
                    &icons::NAV_PROFILES
                },
                14.0,
                if app.scrolling_tab {
                    pal.accent
                } else {
                    pal.muted
                },
            );
            ui.text(&scope, |t| {
                t.font(&fonts::SANS_MEDIUM)
                    .font_size(12)
                    .color(if app.scrolling_tab {
                        pal.text
                    } else {
                        pal.muted
                    })
            });
        });
}

fn assignment_heading(ui: &mut Ui2, app: &mut App, target: &PickerTarget, close: &mut bool) {
    let pal = app.pal;
    ui.element()
        .width(grow!())
        .height(fit!())
        .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(8))
        .children(|ui| {
            ui.element()
                .width(grow!())
                .height(fit!())
                .layout(|l| l.direction(TopToBottom).gap(3))
                .children(|ui| {
                    let label = if app.picker_anchor.is_some()
                        && matches!(target, PickerTarget::Gesture(_))
                    {
                        if app.picker_anchor == Some("mouse_haptic") {
                            "Haptic Sense Panel tap"
                        } else {
                            "Gesture button tap"
                        }
                    } else {
                        app.picker_row_label
                            .as_deref()
                            .unwrap_or_else(|| target.label(&app.device_view.device))
                    };
                    let alias_key = match target {
                        PickerTarget::Button(slot) => {
                            format!("{}/{}", app.device_view.device.display_name(), slot)
                        }
                        _ => String::new(),
                    };
                    let has_alias = app.prefs.button_names.contains_key(&alias_key);
                    let label = if app.naming_button {
                        if has_alias {
                            "Rename button"
                        } else {
                            "Name button"
                        }
                    } else {
                        app.prefs
                            .button_names
                            .get(&alias_key)
                            .map(String::as_str)
                            .unwrap_or(label)
                    };
                    let show_diagram_number =
                        app.picker_anchor.is_some() || screen_width() >= 840.0 || app.compact_diagram;
                    let number = app.picker_anchor.and_then(|id| {
                        super::mouse_view::control_number(&app.device_view.device, id)
                    });
                    let number = number.or_else(|| {
                        if show_diagram_number && app.section == super::Section::Buttons {
                            super::mouse_view::target_number(&app.device_view.device, target)
                        } else {
                            None
                        }
                    });
                    let list_badge_icon: Option<&'static GraphicAsset> =
                        if !app.naming_button && number.is_none() && app.section == super::Section::Buttons {
                            Some(match target {
                                PickerTarget::Button(slot) => match slot.as_str() {
                                    "middle" => &icons::BTN_MIDDLE,
                                    "control_00c4" => &icons::WHEEL_MODE,
                                    _ => &icons::NAV_BUTTONS,
                                },
                                PickerTarget::Gesture(_) => &icons::NAV_GESTURES,
                            })
                        } else {
                            None
                        };
                    if let Some(n) = number {
                        ui.element()
                            .width(grow!())
                            .height(fit!())
                            .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(9))
                            .children(|ui| {
                                ui.element()
                                    .width(fixed!(23.0))
                                    .height(fixed!(23.0))
                                    .corner_radius(12.0)
                                    .background_color(pal.accent)
                                    .layout(|l| l.align(CenterX, CenterY))
                                    .children(|ui| {
                                        ui.text(&n.to_string(), |t| {
                                            t.font(&fonts::MONO_BOLD)
                                                .font_size(14)
                                                .color(pal.accent_ink)
                                        });
                                    });
                                ui.text(label, |t| {
                                    t.font(&fonts::SANS_SEMIBOLD).font_size(19).color(pal.text)
                                });
                            });
                    } else if let Some(glyph) = list_badge_icon {
                        ui.element()
                            .width(grow!())
                            .height(fit!())
                            .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(8))
                            .children(|ui| {
                                widgets::icon(ui, glyph, 18.0, pal.accent);
                                ui.text(label, |t| {
                                    t.font(&fonts::SANS_SEMIBOLD).font_size(19).color(pal.text)
                                });
                            });
                    } else {
                        ui.text(label, |t| {
                            t.font(&fonts::SANS_SEMIBOLD).font_size(19).color(pal.text)
                        });
                    }
                    let profile = if app.picker_anchor == Some("mouse_haptic") {
                        if matches!(target, PickerTarget::Gesture(_)) {
                            "Tap the thumb panel"
                        } else {
                            "Press the thumb panel"
                        }
                    } else {
                        app.profile_at(app.selected_profile)
                            .map(|p| p.name.as_str())
                            .unwrap_or("Default")
                    };
                    let control_id = match target {
                        PickerTarget::Button(slot) if app.picker_anchor.is_none() => {
                            slot.strip_prefix("control_")
                        }
                        _ => None,
                    };
                    let recording_now = app.shortcut_editor && app.capturing_key;
                    let pending = if recording_now {
                        None
                    } else if app.shortcut_editor {
                        pending_shortcut(app, &app.action_for(target))
                    } else {
                        app.pending_action.clone()
                    };
                    let meta_size = if screen_height() < 430.0 { 12 } else { 13 };
                    if app.naming_button {
                        let model = app
                            .device_view
                            .device
                            .display_name()
                            .strip_prefix("Wireless Mouse ")
                            .filter(|s| !s.is_empty())
                            .unwrap_or(app.device_view.device.display_name());
                        let unplaced_note = match target {
                            PickerTarget::Button(slot) => {
                                let device = &app.device_view.device;
                                let unplaced = slot.starts_with("control_")
                                    && super::mouse_view::matches_device(device)
                                    && super::mouse_view::target_number(device, target).is_none();
                                unplaced.then(|| {
                                    device
                                        .capabilities
                                        .buttons
                                        .iter()
                                        .find(|b| &b.slot == slot)
                                        .and_then(|b| b.default_task())
                                        .map_or_else(
                                            || "Button location unknown".to_owned(),
                                            |task| format!("Factory: {task}"),
                                        )
                                })
                            }
                            _ => None,
                        };
                        ui.element()
                            .width(grow!(0.0))
                            .height(fit!())
                            .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(5).wrap())
                            .children(|ui| {
                                ui.text(model, |t| {
                                    t.font(&fonts::SANS_MEDIUM)
                                        .font_size(meta_size)
                                        .color(pal.muted)
                                });
                                if let Some(id) = control_id {
                                    ui.text("·", |t| {
                                        t.font(&fonts::SANS)
                                            .font_size(meta_size)
                                            .color(pal.faint)
                                    });
                                    ui.text(&format!("Control 0x{}", id.to_uppercase()), |t| {
                                        t.font(&fonts::MONO_MEDIUM)
                                            .font_size(meta_size.saturating_sub(1))
                                            .color(pal.muted)
                                    });
                                }
                                if let Some(note) = unplaced_note {
                                    ui.text("·", |t| {
                                        t.font(&fonts::SANS)
                                            .font_size(meta_size)
                                            .color(pal.faint)
                                    });
                                    ui.text(&note, |t| {
                                        t.font(&fonts::SANS)
                                            .font_size(meta_size)
                                            .color(pal.muted)
                                    });
                                }
                            });
                    } else {
                        let (status_prefix, status_value) = if recording_now {
                            (format!("{profile} · "), "Recording shortcut\u{2026}".to_owned())
                        } else if let Some(ref action) = pending {
                            let value = match action {
                                Action::ChangePointerSpeed { first, second } => {
                                    format!("{first} / {second} DPI")
                                }
                                _ => {
                                    let display = actions::display_for(app, target, action);
                                    if display.label.is_empty() {
                                        display.keys.join("+")
                                    } else {
                                        display.label
                                    }
                                }
                            };
                            (format!("{profile} · Unsaved: "), value)
                        } else if let Some(id) = control_id {
                            (
                                format!("{profile} · Control "),
                                format!("0x{}", id.to_uppercase()),
                            )
                        } else {
                            let display = actions::assignment(app, target);
                            let assigned = if display.label.is_empty() {
                                display.keys.join("+")
                            } else {
                                display.label
                            };
                            (format!("{profile} · Assigned: "), assigned)
                        };
                        ui.element()
                            .width(grow!(0.0))
                            .height(fit!())
                            .layout(|l| l.direction(LeftToRight).align(Left, CenterY).wrap())
                            .children(|ui| {
                                ui.text(&status_prefix, |t| {
                                    t.font(&fonts::SANS)
                                        .font_size(meta_size)
                                        .color(pal.muted)
                                });
                                ui.text(&status_value, |t| {
                                    t.font(&fonts::SANS_SEMIBOLD)
                                        .font_size(meta_size)
                                        .color(if pending.is_some() || recording_now {
                                            pal.accent
                                        } else {
                                            pal.text
                                        })
                                });
                                if app.device_view.paused {
                                    ui.text(" · Remapping paused", |t| {
                                        t.font(&fonts::SANS_MEDIUM)
                                            .font_size(meta_size)
                                            .color(pal.danger)
                                    });
                                }
                            });
                    }
                    if let PickerTarget::Button(slot) = target {
                        let device = &app.device_view.device;
                        let unplaced = slot.starts_with("control_")
                            && app.picker_anchor.is_none()
                            && super::mouse_view::matches_device(device)
                            && super::mouse_view::target_number(device, target).is_none();
                        if unplaced && !app.naming_button {
                            let task = device
                                .capabilities
                                .buttons
                                .iter()
                                .find(|button| &button.slot == slot)
                                .and_then(|button| button.default_task());
                            let detail = task.map_or_else(
                                || {
                                    "The device report has no location or factory action."
                                        .to_owned()
                                },
                                |task| format!("Factory action: {task}. Position not reported."),
                            );
                            ui.text(&detail, |t| {
                                t.font(&fonts::SANS).font_size(13).color(pal.muted)
                            });
                            ui.element()
                                .id("name_button")
                                .height(fixed!(26.0))
                                .corner_radius(5.0)
                                .background_color(pal.s2)
                                .accessibility(|a| a.button("Name this button"))
                                .layout(|l| l.align(Left, CenterY).padding((0, 8, 0, 8)))
                                .children(|ui| {
                                    ui.text("Name this button", |t| {
                                        t.font(&fonts::SANS_SEMIBOLD)
                                            .font_size(13)
                                            .color(pal.accent)
                                    });
                                    if ui.just_pressed() {
                                        app.naming_button = true;
                                        let name = app
                                            .prefs
                                            .button_names
                                            .get(&alias_key)
                                            .map(String::as_str)
                                            .unwrap_or("");
                                        ui.set_text_value("button_name_input", name);
                                        ui.set_focus("button_name_input");
                                    }
                                });
                        }
                    }
                });
            ui.element()
                .id("picker_close")
                .width(fixed!(28.0))
                .height(fixed!(28.0))
                .corner_radius(8.0)
                .background_color(pal.s2)
                .accessibility(|a| a.button("Close action picker"))
                .layout(|l| l.align(CenterX, CenterY))
                .children(|ui| {
                    if ui.just_pressed() {
                        *close = true;
                    }
                    widgets::icon(ui, &icons::CLOSE, 12.0, pal.muted);
                });
        });
}

fn header(ui: &mut Ui2, app: &mut App, target: &PickerTarget, close: &mut bool) {
    let pal = app.pal;
    ui.element()
        .width(grow!())
        .height(fit!())
        .border(|b| b.bottom(1).color(pal.line))
        .layout(|l| {
            if screen_height() < 430.0 {
                l.direction(TopToBottom).gap(4).padding((6, 16, 5, 16))
            } else if app.wheel_draft.is_some() {
                l.direction(TopToBottom).gap(6).padding((9, 16, 7, 16))
            } else {
                l.direction(TopToBottom).gap(9).padding((13, 16, 11, 16))
            }
        })
        .children(|ui| {
            if app.wheel_draft.is_some() {
                wheel_header(ui, app, target, close);
            } else {
                assignment_heading(ui, app, target, close);
            }
            if app.failed_assignment.is_some() || app.naming_button || app.scrolling_tab {
                return;
            }
            let light = app.prefs.theme == super::Theme::Light;
            ui.element()
                .width(grow!())
                .height(fit!())
                .background_color(if light { pal.s2 } else { pal.win })
                .border(|b| b.all(1).color(pal.line))
                .corner_radius(9.0)
                .layout(|l| l.direction(LeftToRight).gap(3).padding(3))
                .children(|ui| {
                    let draft = !app.shortcut_editor
                        && pending_shortcut(app, &app.action_for(target)).is_some();
                    for (keyboard, id, label) in [
                        (false, "preset_tab", "Actions"),
                        (
                            true,
                            "shortcut_tab",
                            if draft {
                                "Keyboard shortcut · Draft"
                            } else {
                                "Keyboard shortcut"
                            },
                        ),
                    ] {
                        let selected = keyboard == app.shortcut_editor;
                        let sel_border = super::theme::Palette::mix(
                            pal.accent,
                            if light { 50.0 } else { 42.0 },
                            pal.line_strong,
                        );
                        ui.element()
                            .id(id)
                            .width(grow!())
                            .height(fixed!(30.0))
                            .corner_radius(6.0)
                            .background_color(if selected {
                                if light {
                                    pal.surface
                                } else {
                                    super::theme::Palette::mix(pal.text, 10.0, pal.s2)
                                }
                            } else {
                                super::theme::TRANSPARENT
                            })
                            .border(|b| {
                                b.all(1).color(if selected {
                                    sel_border
                                } else {
                                    super::theme::TRANSPARENT
                                })
                            })
                            .accessibility(|a| a.button(label))
                            .layout(|l| l.align(CenterX, CenterY))
                            .children(|ui| {
                                if ui.just_pressed() && !selected {
                                    app.failed_assignment = None;
                                    app.shortcut_editor = keyboard;
                                    app.capturing_key = false;
                                    app.picker_fresh = !keyboard;
                                    ui.clear_focus();
                                }
                                ui.text(label, |t| {
                                    t.font(&fonts::SANS_SEMIBOLD)
                                        .font_size(13)
                                        .color(if selected { pal.text } else { pal.muted })
                                });
                            });
                    }
                });
            if app.shortcut_editor || app.failed_assignment.is_some() {
                return;
            }
            if has_mouse_actions(app, target) && app.picker_query.is_empty() {
                wheel_action_tabs(ui, app);
                if app.picker_speed_editor {
                    return;
                }
            }
            let focused = ui.focused_element() == Some("picker_search".into());
            let search_placeholder = if has_mouse_actions(app, target) {
                " Search mouse and preset actions\u{2026}"
            } else {
                " Search actions\u{2026}"
            };
            ui.element()
                .width(grow!())
                .height(fixed!(38.0))
                .corner_radius(10.0)
                .background_color(pal.win)
                .border(|b| {
                    b.all(1)
                        .color(if focused { pal.accent } else { pal.line_strong })
                })
                .layout(|l| {
                    l.direction(LeftToRight)
                        .align(Left, CenterY)
                        .gap(10)
                        .padding((0, 8, 0, 12))
                })
                .children(|ui| {
                    widgets::icon(ui, &icons::SEARCH, 15.0, pal.muted);
                    ui.element()
                        .id("picker_search")
                        .width(grow!())
                        .height(fixed!(24.0))
                        .text_input(|t| {
                            t.font(&fonts::SANS)
                                .font_size(14)
                                .text_color(pal.text)
                                .cursor_color(pal.accent)
                                .placeholder_color(pal.muted)
                                // Leading space keeps the x=0 caret clear of the first placeholder glyph.
                                .placeholder(search_placeholder)
                        })
                        .empty();
                    if !app.picker_query.is_empty() {
                        let clear_hov = ui.pointer_over("clear_search");
                        ui.element()
                            .id("clear_search")
                            .width(fixed!(22.0))
                            .height(fixed!(22.0))
                            .corner_radius(11.0)
                            .background_color(if clear_hov {
                                pal.line_strong
                            } else {
                                pal.s2
                            })
                            .accessibility(|a| a.button("Clear search"))
                            .layout(|l| l.align(CenterX, CenterY))
                            .children(|ui| {
                                widgets::icon(
                                    ui,
                                    &icons::CLOSE_SMALL,
                                    11.0,
                                    if clear_hov { pal.text } else { pal.muted },
                                );
                                if ui.just_pressed() {
                                    ui.set_text_value("picker_search", "");
                                    ui.set_focus("picker_search");
                                }
                            });
                    }
                });
        });
    if app.shortcut_editor
        || app.scrolling_tab
        || app.failed_assignment.is_some()
        || app.naming_button
        || app.picker_speed_editor
        || app.picker_fresh
    {
        return;
    }
    let live = ui.get_text_value("picker_search").to_string();
    if live != app.picker_query {
        app.picker_query = live;
        app.picker_speed_editor = false;
    }
}

fn wheel_action_tabs(ui: &mut Ui2, app: &mut App) {
    let pal = app.pal;
    let is_speed = app.picker_speed_editor;
    // Visually subordinate sub-filter bar beneath the top Actions | Keyboard shortcut tabs.
    // Keep outer geometry identical across subpages so mouse_actions_back never shifts.
    ui.element()
        .width(grow!())
        .height(fixed!(26.0))
        .border(|b| {
            b.bottom(1).color(if is_speed {
                super::theme::TRANSPARENT
            } else {
                pal.line
            })
        })
        .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(12))
        .children(|ui| {
            for (id, label, presets) in [
                (
                    "mouse_actions_back",
                    "Mouse actions",
                    false,
                ),
                ("browse_wheel_actions", "All presets", true),
            ] {
                if presets && is_speed {
                    continue;
                }
                let active = presets == app.wheel_presets && !is_speed;
                let hovered = ui.pointer_over(id);
                let is_back = !presets && is_speed;
                if is_back {
                    ui.element()
                        .id(id)
                        .height(fixed!(26.0))
                        .width(fixed!(126.0))
                        .corner_radius(7.0)
                        .background_color(if hovered { pal.s2 } else { pal.surface })
                        .border(|b| {
                            b.all(1).color(if hovered {
                                pal.accent
                            } else {
                                pal.line_strong
                            })
                        })
                        .accessibility(|a| a.button("Back to mouse actions"))
                        .layout(|l| {
                            l.direction(LeftToRight)
                                .align(CenterX, CenterY)
                                .gap(5)
                        })
                        .children(|ui| {
                            widgets::icon(ui, &icons::BTN_BACK, 13.0, pal.accent);
                            ui.text(label, |t| {
                                t.font(&fonts::SANS_SEMIBOLD)
                                    .font_size(13)
                                    .color(pal.text)
                            });
                            if ui.just_pressed() {
                                app.wheel_presets = false;
                                app.picker_speed_editor = false;
                            }
                        });
                } else {
                    ui.element()
                        .id(id)
                        .height(fixed!(26.0))
                        .width(if presets { fit!() } else { fixed!(126.0) })
                        .accessibility(|a| a.button(label))
                        .layout(|l| l.direction(LeftToRight).align(Left, CenterY))
                        .children(|ui| {
                            // Hug the active underline to the label text while keeping the outer 126px slot stable.
                            ui.element()
                                .width(fit!())
                                .height(grow!())
                                .layout(|l| {
                                    l.direction(TopToBottom)
                                        .align(Left, CenterY)
                                        .padding((0, 4, 0, 2))
                                })
                                .children(|ui| {
                                    ui.element()
                                        .width(fit!())
                                        .height(grow!())
                                        .layout(|l| l.align(Left, CenterY))
                                        .children(|ui| {
                                            ui.text(label, |t| {
                                                t.font(if active {
                                                    &fonts::SANS_SEMIBOLD
                                                } else {
                                                    &fonts::SANS_MEDIUM
                                                })
                                                .font_size(13)
                                                .color(if active || hovered {
                                                    pal.text
                                                } else {
                                                    pal.muted
                                                })
                                            });
                                        });
                                    ui.element()
                                        .width(grow!())
                                        .height(fixed!(2.0))
                                        .corner_radius(1.0)
                                        .background_color(if active {
                                            pal.accent
                                        } else {
                                            super::theme::TRANSPARENT
                                        })
                                        .empty();
                                });
                            if ui.just_pressed() {
                                app.wheel_presets = presets;
                                app.picker_speed_editor = false;
                            }
                        });
                }
            }
        });
}

fn device_actions(ui: &mut Ui2, app: &mut App, query: &str, chosen: &mut Option<Action>) {
    if !matches!(&app.picker, Some(PickerTarget::Button(slot)) if slot == "control_00c4") {
        return;
    }
    let d = &app.device_view.device;
    if !d.connected {
        app.picker_speed_editor = false;
        let pal = app.pal;
        ui.element()
            .width(grow!())
            .height(fit!())
            .layout(|l| l.direction(TopToBottom).gap(5).padding((6, 16, 4, 16)))
            .children(|ui| {
                for (label, search) in [
                    (
                        "Toggle ratchet and free-spin",
                        "switch shift wheel mode ratchet free spin",
                    ),
                    ("Switch pointer speed", "switch change pointer speed dpi"),
                ] {
                    if !query.is_empty() && !search.contains(query) {
                        continue;
                    }
                    ui.element()
                        .width(grow!())
                        .height(fit!())
                        .corner_radius(6.0)
                        .background_color(pal.s2)
                        .layout(|l| l.direction(TopToBottom).gap(2).padding((6, 10, 6, 10)))
                        .children(|ui| {
                            ui.text(label, |t| {
                                t.font(&fonts::SANS_MEDIUM).font_size(12).color(pal.muted)
                            });
                            ui.text(
                                "Reconnect the mouse to check availability and configure.",
                                |t| t.font(&fonts::SANS).font_size(11).color(pal.muted),
                            );
                        });
                }
            });
        return;
    }
    let assigned = app.picker.as_ref().map(|target| app.action_for(target));
    let wheel_selected =
        app.pending_action.as_ref().or(assigned.as_ref()) == Some(&Action::ShiftWheelMode);
    let editing = app.picker_speed_editor;
    let side_by_side = screen_height() < 430.0 && screen_width() >= 640.0;
    let wheel = !editing
        && d.capabilities.smartshift
        && (query.is_empty() || "shift wheel mode ratchet free spin".contains(query));
    let dpi = d.capabilities.dpi
        && d.dpi_list.len() > 1
        && (editing || query.is_empty() || "change pointer speed dpi".contains(query));
    if !wheel && !dpi {
        return;
    }
    let pal = app.pal;
    let current_dpi = d.dpi_current;
    let choices = d.dpi_list.clone();
    ui.element()
        .width(grow!())
        .height(fit!())
        .layout(|l| l.direction(TopToBottom).gap(6).padding((8, 16, 8, 16)))
        .children(|ui| {
            if editing {
                let min_dpi = *choices.iter().min().unwrap();
                let max_dpi = *choices.iter().max().unwrap();
                let uniform_step = choices.windows(2).map(|w| w[1].saturating_sub(w[0])).all(|d| d > 0 && d == choices[1].saturating_sub(choices[0])).then(|| choices[1].saturating_sub(choices[0]));
                let steps = if let Some(step) = uniform_step.filter(|_| choices.len() > 6) {
                    format!("{step} DPI steps · {min_dpi}\u{2013}{max_dpi} DPI")
                } else if choices.len() <= 6 {
                    format!("{} supported DPI values", choices.len())
                } else {
                    format!("{min_dpi}\u{2013}{max_dpi} DPI ({} presets)", choices.len())
                };
                if !side_by_side {
                    ui.text("Switch between two pointer speeds", |t| {
                        t.font(&fonts::SANS_SEMIBOLD).font_size(15).color(pal.text)
                    });
                }
                ui.text(&steps, |t| {
                    t.font(&fonts::SANS_MEDIUM).font_size(13).color(pal.muted)
                });
            }
            ui.element()
                .width(grow!())
                .height(fit!())
                .layout(|l| l.direction(TopToBottom).gap(6))
                .children(|ui| {
                    let native_selected =
                        app.pending_action.as_ref().or(assigned.as_ref()) == Some(&Action::PassThrough);
                    if !editing && query.is_empty()
                        && hardware_row(
                            ui,
                            &pal,
                            "picker_native_wheel",
                            "Mouse sets wheel mode",
                            "Built-in hardware button (keeps SmartShift)",
                            &icons::NAV_BUTTONS,
                            native_selected,
                            if native_selected {
                                app.picker_feedback
                            } else {
                                None
                            },
                        )
                    {
                        *chosen = Some(Action::PassThrough);
                    }
                    if wheel
                        && hardware_row(
                            ui,
                            &pal,
                            "picker_wheel_action",
                            "Toggle ratchet and free-spin",
                            "Locks ratchet or free-spin directly on each press",
                            &icons::WHEEL_MODE,
                            wheel_selected,
                            if wheel_selected {
                                app.picker_feedback
                            } else {
                                None
                            },
                        )
                    {
                        *chosen = Some(Action::ShiftWheelMode);
                    }
                    if dpi
                        && !editing
                        && hardware_row(
                            ui,
                            &pal,
                            "picker_speed_setup",
                            "Switch pointer speed",
                            "Alternate between two DPI values",
                            &icons::POINTER_SPEED,
                            matches!(
                                app.pending_action.as_ref().or(assigned.as_ref()),
                                Some(Action::ChangePointerSpeed { .. })
                            ),
                            None,
                        )
                    {
                        app.picker_speed_editor = true;
                        for (i, value) in app.picker_dpi.iter().enumerate() {
                            let nearest = choices
                                .iter()
                                .min_by_key(|choice| choice.abs_diff(*value))
                                .unwrap();
                            ui.set_text_value(("dpi_value", i as u32), &nearest.to_string());
                        }
                    }
                });
            if dpi && editing {
                let mut valid = true;
                ui.element()
                    .width(grow!())
                    .height(fit!())
                    .layout(|l| {
                        l.direction(if side_by_side {
                            LeftToRight
                        } else {
                            TopToBottom
                        })
                        .gap(if side_by_side { 18 } else { 12 })
                    })
                    .children(|ui| {
                        for (i, slider_id) in
                            ["picker_dpi_first", "picker_dpi_second"].iter().enumerate()
                        {
                            let field: Id = ("dpi_value", i as u32).into();
                            let selected = choices
                                .iter()
                                .position(|v| *v == app.picker_dpi[i])
                                .unwrap_or(0);
                            ui.element()
                                .width(grow!())
                                .height(fit!())
                                .layout(|l| l.direction(TopToBottom).gap(3))
                                .children(|ui| {
                                    ui.element()
                                        .width(grow!())
                                        .height(fixed!(32.0))
                                        .layout(|l| {
                                            l.direction(LeftToRight).align(Left, CenterY).gap(8)
                                        })
                                        .children(|ui| {
                                            ui.element()
                                                .width(fixed!(56.0))
                                                .height(fit!())
                                                .children(|ui| {
                                                    ui.text(&format!("Speed {}", i + 1), |t| {
                                                        t.font(&fonts::SANS_SEMIBOLD)
                                                            .font_size(14)
                                                            .color(pal.text)
                                                    });
                                                });
                                            let focused =
                                                ui.focused_element() == Some(field.clone());
                                            ui.element()
                                                .width(fixed!(48.0))
                                                .height(fixed!(30.0))
                                                .corner_radius(5.0)
                                                .background_color(pal.win)
                                                .border(|b| {
                                                    b.all(1).color(if focused {
                                                        pal.accent
                                                    } else {
                                                        pal.line_strong
                                                    })
                                                })
                                                .layout(|l| {
                                                    l.align(Left, CenterY).padding((0, 6, 0, 6))
                                                })
                                                .children(|ui| {
                                                    ui.element()
                                                        .id(field.clone())
                                                        .width(grow!())
                                                        .height(fixed!(24.0))
                                                        .text_input(|t| {
                                                            t.font(&fonts::MONO_MEDIUM)
                                                                .font_size(14)
                                                                .text_color(pal.text)
                                                                .cursor_color(pal.accent)
                                                        })
                                                        .empty();
                                                });
                                            ui.text("DPI", |t| {
                                                t.font(&fonts::SANS).font_size(13).color(pal.muted)
                                            });
                                        });
                                    if choices.len() <= 6 {
                                        ui.element()
                                            .width(grow!())
                                            .height(fit!())
                                            .layout(|l| l.direction(LeftToRight).gap(3))
                                            .children(|ui| {
                                                for (j, step) in choices.iter().enumerate() {
                                                    if super::scroll::choice(
                                                        ui,
                                                        &pal,
                                                        (*slider_id, j as u32).into(),
                                                        &step.to_string(),
                                                        selected == j,
                                                    ) {
                                                        ui.set_text_value(
                                                            field.clone(),
                                                            &step.to_string(),
                                                        );
                                                    }
                                                }
                                            });
                                    } else {
                                        let min_s = choices[0].to_string();
                                        let max_s = choices[choices.len() - 1].to_string();
                                        ui.element()
                                            .width(grow!())
                                            .height(fit!())
                                            .layout(|l| {
                                                l.direction(LeftToRight)
                                                    .align(Left, CenterY)
                                                    .gap(8)
                                            })
                                            .children(|ui| {
                                                ui.text(&min_s, |t| {
                                                    t.font(&fonts::MONO_MEDIUM)
                                                        .font_size(11)
                                                        .color(pal.muted)
                                                });
                                                if let Some(v) = widgets::slider(
                                                    ui,
                                                    &pal,
                                                    *slider_id,
                                                    selected as i64,
                                                    0,
                                                    (choices.len() - 1) as i64,
                                                    1,
                                                ) {
                                                    ui.set_text_value(
                                                        field.clone(),
                                                        &choices[v as usize].to_string(),
                                                    );
                                                }
                                                ui.text(&max_s, |t| {
                                                    t.font(&fonts::MONO_MEDIUM)
                                                        .font_size(11)
                                                        .color(pal.muted)
                                                });
                                            });
                                    }
                                    let value = ui
                                        .get_text_value(field)
                                        .trim()
                                        .parse::<u16>()
                                        .ok()
                                        .filter(|v| choices.contains(v));
                                    if let Some(v) = value {
                                        app.picker_dpi[i] = v;
                                    } else {
                                        valid = false;
                                    }
                                });
                        }
                    });
                let distinct = valid && app.picker_dpi[0] != app.picker_dpi[1];
                ui.element()
                    .id("dpi_outlook")
                    .width(grow!())
                    .height(fixed!(34.0))
                    .corner_radius(8.0)
                    .background_color(pal.win)
                    .border(|b| b.all(1).color(pal.line_strong))
                    .layout(|l| {
                        l.direction(LeftToRight)
                            .align(Left, CenterY)
                            .gap(7)
                            .padding((0, 10, 0, 10))
                    })
                    .children(|ui| {
                        if let Some(current) = current_dpi.filter(|_| distinct) {
                            let Ok(next) = crate::hidpp::features::dpi::toggle_target(
                                &choices,
                                current,
                                app.picker_dpi[0],
                                app.picker_dpi[1],
                            ) else {
                                return;
                            };
                            ui.text("Current:", |t| {
                                t.font(&fonts::SANS_MEDIUM).font_size(13).color(pal.muted)
                            });
                            ui.text(&format!("{current} DPI"), |t| {
                                t.font(&fonts::MONO_BOLD).font_size(13).color(pal.text)
                            });
                            ui.text("\u{2192}", |t| {
                                t.font(&fonts::SANS_BOLD).font_size(13).color(pal.accent)
                            });
                            ui.text("After saving:", |t| {
                                t.font(&fonts::SANS_MEDIUM).font_size(13).color(pal.muted)
                            });
                            let speed_tag = if next == app.picker_dpi[0] {
                                "(Speed 1)"
                            } else {
                                "(Speed 2)"
                            };
                            ui.text(&format!("{next} DPI"), |t| {
                                t.font(&fonts::MONO_BOLD).font_size(13).color(pal.accent)
                            });
                            ui.text(speed_tag, |t| {
                                t.font(&fonts::SANS).font_size(12).color(pal.muted)
                            });
                        } else if !distinct {
                            ui.text(
                                if valid {
                                    "Choose two different speeds"
                                } else {
                                    "Enter a DPI value reported by this mouse"
                                },
                                |t| {
                                    t.font(&fonts::SANS_SEMIBOLD)
                                        .font_size(13)
                                        .color(pal.danger)
                                },
                            );
                        } else {
                            ui.text("Each press switches between these speeds", |t| {
                                t.font(&fonts::SANS_MEDIUM).font_size(13).color(pal.muted)
                            });
                        }
                    });
                if distinct {
                    *chosen = Some(Action::ChangePointerSpeed {
                        first: app.picker_dpi[0],
                        second: app.picker_dpi[1],
                    });
                }
            }
        });
}

/// Match the preset rows, including their icon tile, hover fill and selected check.
fn hardware_row(
    ui: &mut Ui2,
    pal: &super::theme::Palette,
    id: &'static str,
    label: &str,
    description: &str,
    glyph: &'static GraphicAsset,
    selected: bool,
    feedback: Option<std::time::Instant>,
) -> bool {
    let hover = ui.pointer_over(id);
    let pressed = ui.is_pressed(id);
    let progress =
        feedback.map(|t| (t.elapsed().as_secs_f32() / SELECTION_FEEDBACK_SECONDS).clamp(0.0, 1.0));
    let pulse = progress.map(|t| (1.0 - t) * (1.0 - t)).unwrap_or(0.0);
    let mut clicked = false;
    ui.element()
        .id(id)
        .accessibility(|a| a.button(label))
        .width(grow!())
        .height(fixed!(58.0))
        .corner_radius(9.0)
        .background_color(if selected || feedback.is_some() {
            super::theme::Palette::mix(pal.accent, 12.0 + 24.0 * pulse, pal.pop)
        } else if hover || pressed {
            pal.s2
        } else {
            pal.win
        })
        .border(|b| {
            b.all(1).color(if hover || selected {
                pal.accent
            } else {
                pal.line_strong
            })
        })
        .layout(|l| {
            l.direction(LeftToRight)
                .align(Left, CenterY)
                .gap(12)
                .padding((0, 12, 0, 12))
        })
        .children(|ui| {
            clicked = ui.just_pressed();
            ui.element()
                .width(fixed!(34.0))
                .height(fixed!(34.0))
                .corner_radius(8.0)
                .background_color(pal.s2)
                .layout(|l| l.align(CenterX, CenterY))
                .children(|ui| {
                    widgets::icon(
                        ui,
                        glyph,
                        if pressed { 16.0 } else { 18.0 - 2.0 * pulse },
                        if selected { pal.accent } else { pal.text },
                    );
                });
            ui.element()
                .width(grow!(0.0))
                .height(fit!())
                .layout(|l| l.direction(TopToBottom).gap(3))
                .children(|ui| {
                    ui.text(label, |t| {
                        t.font(&fonts::SANS_SEMIBOLD).font_size(14).color(pal.text)
                    });
                    ui.text(description, |t| {
                        t.font(&fonts::SANS)
                            .font_size(13)
                            .line_height(18)
                            .color(pal.muted)
                    });
                });
            if id == "picker_speed_setup" {
                ui.element()
                    .width(fit!())
                    .height(fixed!(28.0))
                    .corner_radius(6.0)
                    .background_color(pal.s2)
                    .border(|b| b.all(1).color(pal.line_strong))
                    .layout(|l| {
                        l.direction(LeftToRight)
                            .gap(4)
                            .align(CenterX, CenterY)
                            .padding((0, 10, 0, 10))
                    })
                    .children(|ui| {
                        ui.text("Set speeds", |t| {
                            t.font(&fonts::SANS_SEMIBOLD).font_size(12).color(pal.text)
                        });
                        widgets::icon(ui, &icons::CHEVRON_RIGHT, 12.0, pal.muted);
                    });
            }
            if selected || feedback.is_some() {
                widgets::icon(ui, &icons::CHECK, 15.0 - 3.0 * pulse, pal.accent);
            }
        });
    clicked
}

type ActionChoice = (
    String,
    Option<String>,
    Vec<String>,
    Action,
    &'static GraphicAsset,
);
type ActionGroup = (String, Vec<ActionChoice>);

fn shortcut_hint(ui: &mut Ui2, pal: &super::theme::Palette, keys: &[String]) {
    if keys.is_empty() {
        return;
    }
    ui.element()
        .width(fit!())
        .height(fit!())
        .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(4))
        .children(|ui| {
            for key in keys {
                ui.element()
                    .height(fixed!(20.0))
                    .corner_radius(5.0)
                    .background_color(pal.keycap)
                    .border(|b| b.all(1).color(pal.line_strong))
                    .layout(|l| l.align(CenterX, CenterY).padding((0, 5, 0, 5)))
                    .children(|ui| {
                        ui.text(key, |t| {
                            t.font(&fonts::MONO_SEMIBOLD).font_size(10).color(pal.text)
                        });
                    });
            }
        });
}

fn browse_categories(
    ui: &mut Ui2,
    app: &mut App,
    groups: &[ActionGroup],
    current: &Action,
    chosen: &mut Option<Action>,
) {
    let pal = app.pal;
    let wide_short = screen_height() < 430.0
        && ui
            .bounding_box("picker_panel")
            .is_some_and(|r| r.width >= 600.0);
    let columns = if wide_short { 2 } else { 1 };
    let wheel = app.wheel_draft.is_some();
    let rail_width = if wheel { 126.0 } else { 138.0 };
    ui.element()
        .width(grow!())
        .height(grow!(0.0))
        .layout(|l| l.direction(LeftToRight).padding((8, 12, 0, 12)).gap(10))
        .children(|ui| {
            ui.element()
                .width(fixed!(rail_width))
                .height(grow!(0.0))
                .overflow(|o| {
                    o.scroll_y()
                        .scrollbar(|bar| bar.width(4.0).thumb_color(pal.track))
                })
                .border(|b| b.right(1).color(pal.line))
                .layout(|l| {
                    l.direction(TopToBottom)
                        .gap(if wide_short { 1 } else { 3 })
                        .padding((2, 8, 4, 0))
                })
                .children(|ui| {
                    for (i, (name, _)) in groups.iter().enumerate() {
                        let active = i == app.picker_category;
                        let id: Id = ("action_category", i as u32).into();
                        let hover = ui.pointer_over(id.clone());
                        ui.element()
                            .id(id)
                            .width(grow!())
                            .height(fixed!(if wide_short {
                                22.0
                            } else if wheel {
                                26.0
                            } else {
                                32.0
                            }))
                            .corner_radius(6.0)
                            .accessibility(|a| a.button(name))
                            .background_color(if active {
                                super::theme::Palette::mix(pal.accent, 14.0, pal.pop)
                            } else if hover {
                                pal.s2
                            } else {
                                super::theme::TRANSPARENT
                            })
                            .layout(|l| {
                                l.direction(LeftToRight)
                                    .gap(7)
                                    .align(Left, CenterY)
                                    .padding((0, 6, 0, 4))
                            })
                            .children(|ui| {
                                ui.element()
                                    .width(fixed!(3.0))
                                    .height(fixed!(if wide_short { 12.0 } else { 15.0 }))
                                    .corner_radius(1.5)
                                    .background_color(if active {
                                        pal.accent
                                    } else {
                                        super::theme::TRANSPARENT
                                    })
                                    .empty();
                                ui.text(name, |t| {
                                    t.font(if active {
                                        &fonts::SANS_SEMIBOLD
                                    } else {
                                        &fonts::SANS_MEDIUM
                                    })
                                    .font_size(13)
                                    .color(if active {
                                        pal.text
                                    } else {
                                        pal.muted
                                    })
                                });
                                if ui.just_pressed() {
                                    app.picker_category = i;
                                }
                            });
                    }
                });
            let choices = &groups[app.picker_category].1;
            ui.element()
                .id(("category_results", app.picker_category as u32))
                .width(grow!())
                .height(grow!(0.0))
                .overflow(|o| {
                    o.scroll_y()
                        .scrollbar(|bar| bar.width(5.0).thumb_color(pal.track))
                })
                .layout(|l| l.direction(TopToBottom).gap(3).padding((2, 4, 4, 0)))
                .children(|ui| {
                    if let Some(hint) = draft_replacement_hint(app, current) {
                        ui.element()
                            .height(fixed!(24.0))
                            .layout(|l| l.align(Left, CenterY).padding((0, 0, 0, 6)))
                            .children(|ui| {
                                ui.text(&hint, |t| {
                                    t.font(&fonts::SANS_MEDIUM).font_size(12).color(pal.muted)
                                });
                            });
                    }
                    let rows_vec: Vec<_> = choices.chunks(columns).collect();
                    let total_lines = rows_vec.len();
                    let selected_action = app.pending_action.as_ref().unwrap_or(current);
                    for (line, pair) in rows_vec.iter().enumerate() {
                        let mut line_bordered = false;
                        ui.element()
                            .width(grow!())
                            .height(fit!())
                            .layout(|l| l.direction(LeftToRight).gap(6))
                            .children(|ui| {
                                for (column, (label, _, keys, action, _)) in pair.iter().enumerate()
                                {
                                    let i = line * columns + column;
                                    let factory = app
                                        .picker
                                        .as_ref()
                                        .filter(|_| *action == Action::PassThrough)
                                        .map(|target| {
                                            actions::display_for(app, target, action).label
                                        });
                                    let label = factory.as_deref().unwrap_or(label);
                                    let id: Id =
                                        ("pk", (100 * app.picker_category + i) as u32).into();
                                    let active = action == selected_action;
                                    let hover = ui.pointer_over(id.clone());
                                    if active || hover {
                                        line_bordered = true;
                                    }
                                    ui.element()
                                        .id(id)
                                        .width(grow!())
                                        .height(fixed!(if wide_short {
                                            32.0
                                        } else if wheel {
                                            29.0
                                        } else if screen_width() < 840.0 {
                                            36.0
                                        } else {
                                            34.0
                                        }))
                                        .corner_radius(7.0)
                                        .background_color(if active {
                                            super::theme::Palette::mix(pal.accent, 14.0, pal.pop)
                                        } else if hover {
                                            pal.s2
                                        } else {
                                            super::theme::TRANSPARENT
                                        })
                                        .border(|b| {
                                            b.all(1).color(if hover {
                                                pal.accent
                                            } else if active {
                                                super::theme::Palette::mix(
                                                    pal.accent,
                                                    35.0,
                                                    pal.pop,
                                                )
                                            } else {
                                                super::theme::TRANSPARENT
                                            })
                                        })
                                        .accessibility(|a| a.button(label))
                                        .layout(|l| {
                                            l.direction(LeftToRight)
                                                .align(Left, CenterY)
                                                .gap(6)
                                                .padding((0, 8, 0, 10))
                                        })
                                        .children(|ui| {
                                            ui.element().width(grow!(0.0)).height(fit!()).children(
                                                |ui| {
                                                    ui.text(label, |t| {
                                                        t.font(&fonts::SANS_SEMIBOLD)
                                                            .font_size(13)
                                                            .color(pal.text)
                                                    });
                                                },
                                            );
                                            shortcut_hint(ui, &pal, keys);
                                            // Fixed trailing status column keeps shortcuts vertically aligned across all rows.
                                            ui.element()
                                                .width(fixed!(if active && app.pending_action.is_some() {
                                                    36.0
                                                } else {
                                                    18.0
                                                }))
                                                .height(fixed!(18.0))
                                                .layout(|l| l.align(Right, CenterY))
                                                .children(|ui| {
                                                    if active && app.pending_action.is_some() {
                                                        ui.text("Draft", |t| {
                                                            t.font(&fonts::SANS_SEMIBOLD)
                                                                .font_size(11)
                                                                .color(pal.accent)
                                                        });
                                                    } else if active {
                                                        widgets::icon(
                                                            ui,
                                                            &icons::CHECK,
                                                            14.0,
                                                            pal.accent,
                                                        );
                                                    }
                                                });
                                            if ui.just_pressed() {
                                                *chosen = Some(action.clone());
                                            }
                                        });
                                }
                                if columns == 2 && pair.len() == 1 {
                                    ui.element().width(grow!()).height(fixed!(1.0)).empty();
                                }
                            });
                        if line + 1 < total_lines {
                            let next_bordered = rows_vec[line + 1]
                                .iter()
                                .any(|(_, _, _, a, _)| a == selected_action);
                            ui.element()
                                .width(grow!())
                                .height(fixed!(1.0))
                                .layout(|l| l.padding((0, 8, 0, 10)))
                                .children(|ui| {
                                    ui.element()
                                        .width(grow!())
                                        .height(fixed!(1.0))
                                        .background_color(if line_bordered || next_bordered {
                                            super::theme::TRANSPARENT
                                        } else {
                                            pal.line
                                        })
                                        .empty();
                                });
                        }
                    }
                });
        });
}

fn action_groups(query: &str) -> Vec<ActionGroup> {
    let presets = actions::presets();

    // "Quick" group: pass-through and disabled.
    let quick: Vec<(&str, &str, Action, &'static GraphicAsset, &str)> = vec![
        (
            "Mouse default",
            "Keep the button's normal behavior",
            Action::PassThrough,
            &icons::PASSTHROUGH,
            "native action mouse default pass through leave normal",
        ),
        (
            "Disable this button",
            "Ignore this button press",
            Action::Disabled,
            &icons::DISABLED,
            "disabled disable off nothing block",
        ),
    ];
    let quick: Vec<_> = quick
        .into_iter()
        .filter(|(l, _, _, _, s)| {
            query.is_empty() || l.to_lowercase().contains(query) || s.contains(query)
        })
        .collect();

    let mut groups: Vec<ActionGroup> = Vec::new();
    if !quick.is_empty() {
        groups.push((
            "Quick".into(),
            quick
                .into_iter()
                .map(|(l, d, a, i, _)| (l.to_string(), Some(d.to_string()), vec![], a, i))
                .collect(),
        ));
    }
    for cat in actions::Category::ORDER {
        let hits: Vec<_> = presets
            .iter()
            .filter(|p| p.cat == cat)
            .filter(|p| {
                query.is_empty()
                    || p.label.to_lowercase().contains(query)
                    || p.keys.join(" ").to_lowercase().contains(query)
                    || cat.label().to_lowercase().contains(query)
            })
            .map(|p| {
                (
                    p.display_label().to_string(),
                    None,
                    p.keys.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                    (p.action)(),
                    cat.icon(),
                )
            })
            .collect();
        if !hits.is_empty() {
            groups.push((cat.label().to_string(), hits));
        }
    }

    groups
}

fn results(
    ui: &mut Ui2,
    app: &mut App,
    query: &str,
    current: &Action,
    chosen: &mut Option<Action>,
) {
    let pal = app.pal;
    let mut groups = action_groups(query);
    let empty = groups.is_empty();
    let categories = query.is_empty();
    if categories {
        // Common assignments are shortcuts into the same preset collection used by search.
        let quick = &mut groups[0];
        quick.0 = "Common".into();
        for preset in actions::presets() {
            if matches!(preset.label, "Copy" | "Paste" | "Back" | "Forward") {
                quick.1.push((
                    preset.display_label().into(),
                    None,
                    preset.keys.iter().map(|s| s.to_string()).collect(),
                    (preset.action)(),
                    preset.cat.icon(),
                ));
            }
        }
        browse_categories(ui, app, &groups, current, chosen);
        return;
    }
    let body = ui.element().width(grow!()).height(grow!(0.0));
    let body = if empty {
        body
    } else {
        body.overflow(|o| {
            o.scroll_y().scrollbar(|s| {
                s.width(5.0)
                    .corner_radius(6.0)
                    .thumb_color(pal.line_strong)
                    .track_color(pal.pop)
            })
        })
    };
    body.layout(|l| l.direction(TopToBottom).gap(4).padding((7, 16, 7, 16)))
        .children(|ui| {
            if empty {
                ui.element()
                    .width(grow!())
                    .height(grow!(0.0))
                    .layout(|l| {
                        l.direction(TopToBottom)
                            .align(CenterX, CenterY)
                            .gap(10)
                            .padding(20)
                    })
                    .children(|ui| {
                        widgets::icon(ui, &icons::SEARCH, 26.0, pal.muted);
                        ui.text("No matching actions", |t| {
                            t.font(&fonts::SANS_BOLD).font_size(16).color(pal.text)
                        });
                        ui.text(
                            &format!(
                                "No presets match \u{201c}{}\u{201d}. Try a shorter word or record a shortcut.",
                                app.picker_query
                            ),
                            |t| {
                                t.font(&fonts::SANS)
                                    .font_size(13)
                                    .line_height(19)
                                    .color(pal.muted)
                            },
                        );
                        ui.element().height(fixed!(4.0)).empty();
                        ui.element()
                            .width(fit!())
                            .height(fit!())
                            .layout(|l| l.direction(LeftToRight).align(CenterX, CenterY).gap(8))
                            .children(|ui| {
                                ui.element()
                                    .id("empty_clear")
                                    .height(fixed!(34.0))
                                    .corner_radius(7.0)
                                    .background_color(pal.surface)
                                    .border(|b| b.all(1).color(pal.line_strong))
                                    .accessibility(|a| a.button("Clear search"))
                                    .layout(|l| l.align(CenterX, CenterY).padding((0, 14, 0, 14)))
                                    .children(|ui| {
                                        ui.text("Clear search", |t| {
                                            t.font(&fonts::SANS_SEMIBOLD)
                                                .font_size(13)
                                                .color(pal.text)
                                        });
                                        if ui.just_pressed() {
                                            app.picker_query.clear();
                                            ui.set_text_value("picker_search", "");
                                            ui.set_focus("picker_search");
                                        }
                                    });
                                ui.element()
                                    .id("empty_record")
                                    .height(fixed!(34.0))
                                    .corner_radius(7.0)
                                    .background_color(pal.accent)
                                    .accessibility(|a| a.button("Record a keyboard shortcut"))
                                    .layout(|l| l.align(CenterX, CenterY).padding((0, 14, 0, 14)))
                                    .children(|ui| {
                                        ui.text("Record shortcut", |t| {
                                            t.font(&fonts::SANS_BOLD)
                                                .font_size(13)
                                                .color(pal.accent_ink)
                                        });
                                        if ui.just_pressed() {
                                            app.shortcut_editor = true;
                                            app.capturing_key = true;
                                            ui.clear_focus();
                                        }
                                    });
                            });
                    });
                return;
            }
            for (gi, (header, items)) in groups.iter().enumerate() {
                ui.element()
                    .width(grow!())
                    .height(fit!())
                    .layout(|l| {
                        l.direction(LeftToRight)
                            .align(Left, CenterY)
                            .gap(6)
                            .padding((6, 4, 2, 4))
                    })
                    .children(|ui| {
                        let count = items.len();
                        let result_count = if count == 1 {
                            "1 match".to_owned()
                        } else {
                            format!("{count} matches")
                        };
                        if let Some(hint) = (gi == 0)
                            .then(|| draft_replacement_hint(app, current))
                            .flatten()
                        {
                            ui.text(&hint, |t| {
                                t.font(&fonts::SANS_MEDIUM).font_size(13).color(pal.muted)
                            });
                        } else {
                            ui.text(header, |t| {
                                t.font(&fonts::SANS_SEMIBOLD).font_size(14).color(pal.text)
                            });
                            ui.text(&format!("· {result_count}"), |t| {
                                t.font(&fonts::SANS_MEDIUM).font_size(12).color(pal.muted)
                            });
                            if gi == 0 && app.pending_action.is_none() {
                                ui.element().width(grow!()).height(fixed!(1.0)).empty();
                                ui.text("Click an action to select", |t| {
                                    t.font(&fonts::SANS).font_size(12).color(pal.muted)
                                });
                            }
                        }
                    });

                for (n, (label, desc, keys, action, glyph)) in items.iter().enumerate() {
                    let factory = app
                        .picker
                        .as_ref()
                        .filter(|_| *action == Action::PassThrough)
                        .map(|target| actions::display_for(app, target, action).label);
                    let label = factory.as_deref().unwrap_or(label);
                    let id: Id = ("pk", (gi * 100 + n) as u32).into();
                    let hov = ui.pointer_over(id.clone());
                    let is_current = action == app.pending_action.as_ref().unwrap_or(current);
                    ui.element()
                        .id(id)
                        .accessibility(|a| a.button(label))
                        .width(grow!())
                        .height(fit!())
                        .corner_radius(8.0)
                        .background_color(if is_current {
                            super::theme::Palette::mix(pal.accent, 14.0, pal.pop)
                        } else if hov {
                            pal.s2
                        } else {
                            super::theme::Palette::mix(pal.surface, 55.0, pal.pop)
                        })
                        .border(|b| {
                            b.all(1).color(if hov {
                                pal.accent
                            } else if is_current {
                                super::theme::Palette::mix(pal.accent, 38.0, pal.pop)
                            } else {
                                pal.line
                            })
                        })
                        .layout(|l| {
                            l.direction(LeftToRight)
                                .align(Left, CenterY)
                                .gap(11)
                                .padding((9, 10, 9, 10))
                        })
                        .children(|ui| {
                            if ui.just_pressed() {
                                *chosen = Some(action.clone());
                            }
                            if desc.is_some() {
                                ui.element()
                                    .width(fixed!(30.0))
                                    .height(fixed!(30.0))
                                    .corner_radius(8.0)
                                    .background_color(pal.s2)
                                    .layout(|l| l.align(CenterX, CenterY))
                                    .children(|ui| {
                                        widgets::icon(
                                            ui,
                                            glyph,
                                            16.0,
                                            if *action == Action::Disabled {
                                                pal.danger
                                            } else {
                                                pal.muted
                                            },
                                        );
                                    });
                            }
                            ui.element()
                                .width(grow!())
                                .height(fit!())
                                .layout(|l| l.direction(TopToBottom).gap(1))
                                .children(|ui| {
                                    ui.text(label, |t| {
                                        t.font(&fonts::SANS_SEMIBOLD)
                                            .font_size(widgets::px(13.5))
                                            .color(pal.text)
                                    });
                                    if let Some(d) = desc {
                                        ui.text(d, |t| {
                                            t.font(&fonts::SANS).font_size(12).color(pal.muted)
                                        });
                                    }
                                });
                            shortcut_hint(ui, &pal, keys);
                            ui.element()
                                .width(fixed!(if is_current && app.pending_action.is_some() {
                                    48.0
                                } else {
                                    20.0
                                }))
                                .height(fixed!(20.0))
                                .layout(|l| l.direction(LeftToRight).align(Right, CenterY).gap(4))
                                .children(|ui| {
                                    if is_current && app.pending_action.is_some() {
                                        widgets::icon(ui, &icons::CHECK, 13.0, pal.accent);
                                        ui.text("Draft", |t| {
                                            t.font(&fonts::SANS_SEMIBOLD)
                                                .font_size(12)
                                                .color(pal.accent)
                                        });
                                    } else if is_current {
                                        widgets::icon(ui, &icons::CHECK, 15.0, pal.accent);
                                    }
                                });
                        });
                }
            }
        });
}

/// Modifier chips + key capture + Assign.
fn shortcut_editor(
    ui: &mut Ui2,
    app: &mut App,
    _target: &PickerTarget,
    current: &Action,
    chosen: &mut Option<Action>,
    close: &mut bool,
) {
    let pal = app.pal;
    let mods = app.custom_mods.clone();
    let key = app.custom_key;
    let capturing = app.capturing_key;
    let unchanged = key.is_some_and(|vk| Action::key(&mods, vk) == *current);
    let mut toggle_mod: Option<Modifier> = None;
    let mut start_capture = false;

    let short = ui
        .bounding_box("picker_panel")
        .is_some_and(|r| r.height < 380.0);
    ui.element()
        .width(grow!())
        .height(grow!(0.0))
        .overflow(|o| {
            o.scroll_y()
                .scrollbar(|s| s.width(6.0).thumb_color(pal.track))
        })
        .layout(|l| {
            l.direction(TopToBottom)
                .gap(if short { 6 } else { 14 })
                .padding((if short { 8 } else { 14 }, 16, 8, 16))
        })
        .children(|ui| {
            ui.text(
                "Hold modifiers while recording, or toggle them below.",
                |t| t.font(&fonts::SANS).font_size(13).color(pal.muted),
            );
            ui.element()
                .width(grow!())
                .height(fit!())
                .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(7))
                .children(|ui| {
                    for (mi, m, label) in [
                        (0u32, Modifier::Ctrl, "Ctrl"),
                        (3u32, Modifier::Shift, "Shift"),
                        (2u32, Modifier::Alt, "Alt"),
                        (1u32, Modifier::Win, "Win"),
                    ] {
                        let on = mods.contains(&m);
                        let state_label =
                            format!("{label}, {}", if on { "selected" } else { "off" });
                        let id: Id = ("mod", mi).into();
                        ui.element()
                            .id(id)
                            .accessibility(|a| a.button(&state_label))
                            .width(grow!())
                            .height(fixed!(34.0))
                            .corner_radius(8.0)
                            .background_color(if on {
                                super::theme::Palette::mix(
                                    pal.accent,
                                    if capturing { 12.0 } else { 20.0 },
                                    pal.surface,
                                )
                            } else {
                                super::theme::TRANSPARENT
                            })
                            .border(|b| {
                                b.all(1).color(if on {
                                    if capturing {
                                        super::theme::Palette::mix(pal.accent, 55.0, pal.line_strong)
                                    } else {
                                        pal.accent
                                    }
                                } else {
                                    pal.line_strong
                                })
                            })
                            .layout(|l| {
                                l.direction(LeftToRight)
                                    .gap(6)
                                    .align(CenterX, CenterY)
                                    .padding((0, 8, 0, 8))
                            })
                            .children(|ui| {
                                if ui.just_pressed() {
                                    toggle_mod = Some(m);
                                }
                                if on {
                                    widgets::icon(ui, &icons::CHECK, 12.0, pal.accent);
                                }
                                ui.text(label, |t| {
                                    t.font(&fonts::SANS_SEMIBOLD).font_size(13).color(if on {
                                        pal.text
                                    } else {
                                        pal.muted
                                    })
                                });
                            });
                    }
                });
            ui.element()
                .width(grow!())
                .height(fixed!(if short { 58.0 } else { 98.0 }))
                .corner_radius(10.0)
                .background_color(if capturing {
                    super::theme::Palette::mix(pal.accent, 9.0, pal.win)
                } else {
                    pal.win
                })
                .border(|b| {
                    b.all(1)
                        .color(if capturing { pal.accent } else { pal.line_strong })
                })
                .layout(|l| {
                    l.direction(LeftToRight)
                        .gap(12)
                        .align(Left, CenterY)
                        .padding((0, 14, 0, 14))
                })
                .children(|ui| {
                    ui.element()
                        .width(grow!(0.0))
                        .height(fit!())
                        .layout(|l| l.direction(TopToBottom).gap(6))
                        .children(|ui| {
                            if capturing {
                                ui.element()
                                    .width(grow!())
                                    .height(fit!())
                                    .layout(|l| {
                                        l.direction(LeftToRight).align(Left, CenterY).gap(7)
                                    })
                                    .children(|ui| {
                                        ui.element()
                                            .width(fixed!(10.0))
                                            .height(fixed!(10.0))
                                            .corner_radius(5.0)
                                            .background_color(pal.danger)
                                            .empty();
                                        ui.text("Press a key", |t| {
                                            t.font(&fonts::SANS_BOLD)
                                                .font_size(15)
                                                .color(pal.text)
                                        });
                                    });
                                let esc_hint_color =
                                    super::theme::Palette::mix(pal.text, 78.0, pal.muted);
                                let mod_names: Vec<&str> = [
                                    (Modifier::Ctrl, "Ctrl"),
                                    (Modifier::Shift, "Shift"),
                                    (Modifier::Alt, "Alt"),
                                    (Modifier::Win, "Win"),
                                ]
                                .into_iter()
                                .filter(|(m, _)| mods.contains(m))
                                .map(|(_, l)| l)
                                .collect();
                                if mod_names.is_empty() {
                                    ui.text("Hold modifiers or press any key. Press Esc to cancel.", |t| {
                                        t.font(&fonts::SANS).font_size(13).color(esc_hint_color)
                                    });
                                } else {
                                    ui.element()
                                        .width(grow!())
                                        .height(fit!())
                                        .layout(|l| {
                                            l.direction(LeftToRight).align(Left, CenterY).gap(5)
                                        })
                                        .children(|ui| {
                                            for name in &mod_names {
                                                widgets::keycap(ui, &pal, name);
                                            }
                                            ui.text("selected", |t| {
                                                t.font(&fonts::SANS_MEDIUM)
                                                    .font_size(12)
                                                    .color(esc_hint_color)
                                            });
                                        });
                                    ui.text("Press Esc or click Stop recording.", |t| {
                                        t.font(&fonts::SANS).font_size(13).color(esc_hint_color)
                                    });
                                }
                            } else {
                                let status = if unchanged {
                                    "Saved shortcut"
                                } else if key.is_some() {
                                    "Recorded shortcut"
                                } else {
                                    "Shortcut preview"
                                };
                                ui.text(status, |t| {
                                    t.font(&fonts::SANS_MEDIUM)
                                        .font_size(12)
                                        .color(pal.muted)
                                });
                                if let Some(vk) = key {
                                    let disp = actions::display(&Action::key(&mods, vk));
                                    ui.element()
                                        .width(grow!(0.0))
                                        .height(fit!())
                                        .layout(|l| {
                                            l.direction(LeftToRight)
                                                .align(Left, CenterY)
                                                .gap(5)
                                                .wrap()
                                        })
                                        .children(|ui| {
                                            for cap in &disp.keys {
                                                widgets::keycap(ui, &pal, cap);
                                            }
                                        });
                                } else {
                                    ui.text("No key recorded yet", |t| {
                                        t.font(&fonts::SANS).font_size(13).color(pal.muted)
                                    });
                                }
                            }
                        });
                    // Key capture button: neutral secondary when idle or stopping so Stop recording
                    // stands apart from the active amber modifier toggle chips above.
                    let cap_hov = ui.pointer_over("capture");
                    ui.element()
                        .id("capture")
                        .accessibility(|a| {
                            a.button(if capturing {
                                "Cancel key capture"
                            } else {
                                "Capture shortcut key"
                            })
                        })
                        .width(fixed!(if short { 122.0 } else { 132.0 }))
                        .height(fixed!(34.0))
                        .corner_radius(8.0)
                        .background_color(if cap_hov { pal.s2 } else { pal.surface })
                        .border(|b| {
                            b.all(1)
                                .color(if cap_hov { pal.accent } else { pal.line_strong })
                        })
                        .layout(|l| {
                            l.direction(LeftToRight)
                                .align(CenterX, CenterY)
                                .gap(7)
                                .padding((0, 10, 0, 10))
                        })
                        .children(|ui| {
                            if ui.just_pressed() {
                                if capturing {
                                    app.capturing_key = false;
                                } else {
                                    start_capture = true;
                                }
                            }
                            if capturing {
                                ui.element()
                                    .width(fixed!(8.0))
                                    .height(fixed!(8.0))
                                    .corner_radius(2.0)
                                    .background_color(pal.danger)
                                    .empty();
                            }
                            let label = if capturing {
                                "Stop recording".to_string()
                            } else {
                                key.map(|_| "Record again".to_owned())
                                    .unwrap_or_else(|| "Record key".into())
                            };
                            ui.text(&label, |t| {
                                t.font(&fonts::SANS_SEMIBOLD)
                                    .font_size(13)
                                    .color(pal.text)
                            });
                        });
                });
        });
    let save_state = if capturing || key.is_none() {
        SaveState::Empty
    } else if unchanged {
        SaveState::Saved
    } else {
        SaveState::Ready
    };
    let assign = assignment_footer(ui, app, EditorTab::Shortcut, save_state, close);
    if let Some(m) = toggle_mod {
        if app.custom_mods.contains(&m) {
            app.custom_mods.retain(|x| x != &m);
        } else {
            app.custom_mods.push(m);
        }
    }
    if start_capture {
        app.capturing_key = true;
    }
    if assign {
        *chosen = Some(key.map_or_else(|| current.clone(), |k| Action::key(&app.custom_mods, k)));
    }
}

#[derive(Clone, Copy, PartialEq)]
enum SaveState {
    Empty,
    Ready,
    Saved,
}
enum EditorTab {
    Scrolling,
    Actions,
    Shortcut,
}

fn assignment_footer(
    ui: &mut Ui2,
    app: &mut App,
    tab: EditorTab,
    state: SaveState,
    close: &mut bool,
) -> bool {
    let pal = app.pal;
    if app.wheel_switch.is_some() {
        ui.element()
            .width(grow!())
            .height(fit!())
            .border(|b| b.top(1).color(pal.line))
            .layout(|l| {
                l.direction(TopToBottom)
                    .align(Left, CenterY)
                    .gap(6)
                    .padding((6, 12, 0, 12))
            })
            .children(|ui| {
                ui.text("Discard wheel changes and switch controls?", |t| {
                    t.font(&fonts::SANS_MEDIUM).font_size(13).color(pal.text)
                });
                ui.element()
                    .width(grow!())
                    .height(fit!())
                    .layout(|l| l.direction(LeftToRight).gap(7))
                    .children(|ui| {
                        for (id, label, keep) in [
                            ("keep_wheel", "Keep editing", true),
                            ("discard_wheel", "Discard and switch", false),
                        ] {
                            ui.element()
                                .id(id)
                                .width(grow!())
                                .height(fixed!(30.0))
                                .corner_radius(6.0)
                                .background_color(if keep { pal.s2 } else { pal.win })
                                .border(|b| {
                                    b.all(1)
                                        .color(if keep { pal.accent } else { pal.line_strong })
                                })
                                .layout(|l| l.align(CenterX, CenterY))
                                .accessibility(|a| a.button(label))
                                .children(|ui| {
                                    ui.text(label, |t| {
                                        t.font(&fonts::SANS_SEMIBOLD).font_size(13).color(pal.text)
                                    });
                                    if ui.just_pressed() {
                                        if let Some((target, anchor)) = app.wheel_switch.take() {
                                            if !keep {
                                                app.open_button_popover(target, anchor);
                                            }
                                        }
                                    }
                                });
                        }
                    });
            });
        return false;
    }
    let (cancel_id, save_id, save_label) = match tab {
        EditorTab::Scrolling => ("cancel_wheel", "save_wheel", "Save"),
        EditorTab::Actions => ("cancel_action", "save_action", "Save action"),
        EditorTab::Shortcut => ("cancel_shortcut", "assign", "Save shortcut"),
    };
    let save_label = if app.wheel_draft.is_some() {
        if app.scrolling_tab && state == SaveState::Ready {
            "Save for all profiles"
        } else {
            "Save"
        }
    } else {
        save_label
    };
    let state = if app
        .wheel_draft
        .as_ref()
        .is_some_and(|d| d != &app.draft.device)
        && !app.capturing_key
    {
        SaveState::Ready
    } else {
        state
    };
    let mut assign = false;
    ui.element()
        .width(grow!())
        .height(fit!())
        .border(|b| b.top(1).color(pal.line))
        .layout(|l| {
            l.direction(LeftToRight)
                .align(Left, CenterY)
                .gap(7)
                .padding((if screen_height() < 430.0 { 4 } else { 8 }, 16, 0, 16))
        })
        .children(|ui| {
            let cancel_hov = ui.pointer_over(cancel_id);
            ui.element()
                .id(cancel_id)
                .accessibility(|a| {
                    a.button(if state == SaveState::Saved {
                        "Done"
                    } else {
                        "Cancel changes"
                    })
                })
                .height(fixed!(32.0))
                .corner_radius(8.0)
                .background_color(if cancel_hov {
                    pal.s2
                } else {
                    super::theme::TRANSPARENT
                })
                .border(|b| b.all(1).color(pal.line_strong))
                .layout(|l| l.align(CenterX, CenterY).padding((0, 16, 0, 16)))
                .children(|ui| {
                    if ui.just_pressed() {
                        *close = true;
                    }
                    ui.text(
                        if state == SaveState::Saved {
                            "Done"
                        } else {
                            "Cancel"
                        },
                        |t| t.font(&fonts::SANS_MEDIUM).font_size(13).color(pal.text),
                    );
                });
            ui.element().width(grow!()).height(fixed!(1.0)).empty();

            if app.device_view.paused {
                ui.text("Applies after resume", |t| {
                    t.font(&fonts::SANS_MEDIUM).font_size(12).color(pal.muted)
                });
            } else if app.wheel_draft.is_some() && state == SaveState::Ready {
                ui.text("Unsaved changes", |t| {
                    t.font(&fonts::SANS_MEDIUM).font_size(12).color(pal.muted)
                });
            } else if state == SaveState::Empty
                && !app.capturing_key
                && matches!(tab, EditorTab::Actions | EditorTab::Scrolling)
            {
                ui.text("No changes", |t| {
                    t.font(&fonts::SANS).font_size(12).color(pal.muted)
                });
            }
            let light = app.prefs.theme == super::Theme::Light;
            if state != SaveState::Ready {
                ui.element()
                    .id(save_id)
                    .width(fixed!(127.0))
                    .height(fixed!(32.0))
                    .corner_radius(8.0)
                    .background_color(if state == SaveState::Saved {
                        super::theme::TRANSPARENT
                    } else if light {
                        super::theme::Palette::mix(pal.s2, 32.0, pal.pop)
                    } else {
                        super::theme::Palette::mix(pal.s2, 42.0, pal.pop)
                    })
                    .border(|b| b.all(0).color(super::theme::TRANSPARENT))
                    .layout(|l| l.direction(LeftToRight).align(CenterX, CenterY).gap(5))
                    .children(|ui| {
                        if state == SaveState::Saved {
                            widgets::icon(ui, &icons::CHECK, 14.0, pal.good);
                            ui.text("Saved", |t| {
                                t.font(&fonts::SANS_SEMIBOLD).font_size(14).color(pal.good)
                            });
                        } else {
                            ui.text(save_label, |t| {
                                t.font(&fonts::SANS_MEDIUM).font_size(13).color(if light {
                                    pal.faint
                                } else {
                                    super::theme::Palette::mix(pal.muted, 84.0, pal.pop)
                                })
                            });
                        }
                    });
                return;
            }
            ui.element()
                .id(save_id)
                .accessibility(|a| a.button(save_label))
                .width(if save_label.len() > 14 {
                    fit!()
                } else {
                    fixed!(127.0)
                })
                .height(fixed!(32.0))
                .corner_radius(8.0)
                .background_color(super::theme::Palette::mix(
                    pal.pop,
                    30.0 * feedback_pulse(app),
                    pal.accent,
                ))
                .layout(|l| {
                    l.direction(LeftToRight)
                        .align(CenterX, CenterY)
                        .gap(6)
                        .padding((0, 14, 0, 14))
                })
                .children(|ui| {
                    if ui.just_pressed() {
                        assign = true;
                    }
                    ui.text(save_label, |t| {
                        t.font(&fonts::SANS_BOLD)
                            .font_size(widgets::px(12.5))
                            .color(pal.accent_ink)
                    });
                });
        });

    assign
}

#[cfg(test)]
mod tests {
    use super::*;
    use ply_engine::math::BoundingBox;

    #[test]
    fn anchored_picker_stays_inside_resized_windows() {
        for (w, h) in [
            (968.0, 668.0),
            (700.0, 520.0),
            (500.0, 400.0),
            (1440.0, 900.0),
        ] {
            for (ax, ay) in [(0.0, 0.0), (w - 24.0, h - 24.0), (w / 2.0, h / 2.0)] {
                let (x, y, width, height) =
                    panel_rect(Some(BoundingBox::new(ax, ay, 24.0, 24.0)), w, h);
                assert!(x >= 16.0 && y >= 16.0);
                assert!(x + width <= w - 16.0 && y + height <= h - 16.0);
            }
        }
    }
}

/// Keep the attempted action and the saved binding separate until the write succeeds.
fn retry_assignment(
    ui: &mut Ui2,
    app: &mut App,
    target: &PickerTarget,
    action: &Action,
    recovery: &str,
) -> bool {
    let pal = app.pal;
    let display = actions::display(action);
    let name = if display.label.is_empty() {
        display.keys.join(" ")
    } else {
        display.label
    };
    let active_disp = actions::assignment(app, target);
    let active_name = if active_disp.label.is_empty() {
        active_disp.keys.join(" ")
    } else {
        active_disp.label
    };
    let mut retry = false;
    ui.element()
        .width(grow!())
        .height(grow!(0.0))
        .layout(|l| {
            l.direction(TopToBottom)
                .align(Left, Top)
                .gap(12)
                .padding((20, 16, 16, 16))
        })
        .children(|ui| {
            ui.element()
                .width(grow!())
                .height(fit!())
                .corner_radius(10.0)
                .background_color(super::theme::Palette::mix(pal.danger, 14.0, pal.pop))
                .border(|b| b.all(1).color(super::theme::Palette::mix(pal.danger, 72.0, pal.pop)))
                .layout(|l| l.direction(TopToBottom).gap(10).padding((16, 16, 16, 16)))
                .children(|ui| {
                    ui.element()
                        .width(grow!())
                        .height(fit!())
                        .layout(|l| l.direction(LeftToRight).gap(10).align(Left, CenterY))
                        .children(|ui| {
                            ui.element()
                                .width(fixed!(30.0))
                                .height(fixed!(30.0))
                                .corner_radius(8.0)
                                .background_color(super::theme::Palette::mix(
                                    pal.danger,
                                    24.0,
                                    pal.pop,
                                ))
                                .layout(|l| l.align(CenterX, CenterY))
                                .children(|ui| {
                                    let warn_tint = if app.prefs.theme == super::Theme::Dark {
                                        super::theme::Palette::mix(super::theme::WHITE, 30.0, pal.danger)
                                    } else {
                                        pal.danger
                                    };
                                    widgets::icon(ui, &icons::WARN, 17.0, warn_tint);
                                });
                            ui.text(&format!("Could not save \u{201c}{name}\u{201d}"), |t| {
                                t.font(&fonts::SANS_BOLD).font_size(15).color(pal.text)
                            });
                        });
                    ui.text(recovery, |t| {
                        t.font(&fonts::SANS)
                            .font_size(13)
                            .line_height(20)
                            .color(pal.text)
                    });
                    ui.element()
                        .width(grow!())
                        .height(fit!())
                        .corner_radius(7.0)
                        .background_color(pal.win)
                        .border(|b| b.all(1).color(pal.line))
                        .layout(|l| {
                            l.direction(LeftToRight)
                                .align(Left, CenterY)
                                .gap(6)
                                .padding((7, 10, 7, 10))
                        })
                        .children(|ui| {
                            ui.text("Still active:", |t| {
                                t.font(&fonts::SANS_MEDIUM).font_size(12).color(pal.muted)
                            });
                            ui.text(&active_name, |t| {
                                t.font(&fonts::SANS_SEMIBOLD).font_size(12).color(pal.text)
                            });
                        });
                });
        });
    // Standard footer: Back to editing left, primary Try again right.
    ui.element()
        .width(grow!())
        .height(fit!())
        .border(|b| b.top(1).color(pal.line))
        .layout(|l| {
            l.direction(LeftToRight)
                .align(Left, CenterY)
                .gap(8)
                .padding((10, 16, 2, 16))
        })
        .children(|ui| {
            let back_hov = ui.pointer_over("edit_assignment");
            ui.element()
                .id("edit_assignment")
                .height(fixed!(32.0))
                .corner_radius(8.0)
                .background_color(if back_hov {
                    pal.s2
                } else {
                    super::theme::TRANSPARENT
                })
                .border(|b| b.all(1).color(pal.line_strong))
                .accessibility(|a| a.button("Back to editing"))
                .layout(|l| l.padding((0, 14, 0, 14)).align(CenterX, CenterY))
                .children(|ui| {
                    ui.text("Back to editing", |t| {
                        t.font(&fonts::SANS_MEDIUM).font_size(13).color(pal.text)
                    });
                    if ui.just_pressed() {
                        app.failed_assignment = None;
                    }
                });
            ui.element().width(grow!()).height(fixed!(1.0)).empty();
            ui.element()
                .id("retry_assignment")
                .height(fixed!(32.0))
                .corner_radius(8.0)
                .background_color(pal.accent)
                .accessibility(|a| a.button("Try again"))
                .layout(|l| l.padding((0, 16, 0, 16)).align(CenterX, CenterY))
                .children(|ui| {
                    ui.text("Try again", |t| {
                        t.font(&fonts::SANS_BOLD)
                            .font_size(13)
                            .color(pal.accent_ink)
                    });
                    if ui.just_pressed() {
                        retry = true;
                    }
                });
        });
    retry
}

fn feedback_pulse(app: &App) -> f32 {
    app.picker_feedback
        .map(|t| {
            let progress = (t.elapsed().as_secs_f32() / SELECTION_FEEDBACK_SECONDS).clamp(0.0, 1.0);
            (1.0 - progress).powi(2)
        })
        .unwrap_or(0.0)
}

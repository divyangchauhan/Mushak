//! Wheel editor: SmartShift (0x2110) + hi-res wheel (0x2121) settings.

use super::widgets::{self, Ui2};
use super::{fonts, App};
use crate::config::{ScrollMode, SmartShiftMode};
use crate::wheel_math;
use ply_engine::prelude::*;

pub(super) fn available(device: &crate::hidpp::device::DeviceStatus) -> bool {
    device.connected && device.capabilities.has_scroll_settings()
}

/// Only the form scrolls; the wheel tabs and its shared Save button stay fixed.
pub(super) fn form(ui: &mut Ui2, app: &mut App) {
    let pal = app.pal;
    let light = app.prefs.theme == super::Theme::Light;
    let caps = &app.device_view.device.capabilities;
    let Some(draft) = app.wheel_draft.as_mut() else {
        return;
    };
    let side_by_side = screen_height() < 430.0
        && ui
            .bounding_box("picker_panel")
            .is_some_and(|r| r.width >= 590.0);
    let compact_h = screen_height() < 430.0;
    ui.element()
        .id("wheel_form")
        .width(grow!())
        .height(grow!(0.0))
        .overflow(|o| {
            o.scroll_y()
                .scrollbar(|s| s.width(5.0).thumb_color(pal.track))
        })
        .layout(|l| {
            l.direction(if side_by_side {
                LeftToRight
            } else {
                TopToBottom
            })
            .gap(if side_by_side {
                16
            } else if compact_h {
                5
            } else {
                7
            })
            .padding((
                if compact_h { 4 } else { 5 },
                16,
                if compact_h { 3 } else { 3 },
                16,
            ))
        })
        .children(|ui| {
            if caps.smartshift {
                ui.element()
                    .width(grow!())
                    .height(fit!())
                    .layout(|l| {
                        l.direction(TopToBottom)
                            .gap(if compact_h { 5 } else { 7 })
                    })
                    .children(|ui| {
                        ui.element()
                            .width(grow!())
                            .height(fit!())
                            .layout(|l| l.direction(TopToBottom).gap(3))
                            .children(|ui| {
                                choices(
                                    ui,
                                    &pal,
                                    light,
                                    "mode",
                                    "Wheel mode",
                                    &mut draft.smartshift,
                                    [
                                        (SmartShiftMode::AlwaysRatchet, "Ratchet"),
                                        (SmartShiftMode::AlwaysFreespin, "Free-spin"),
                                        (SmartShiftMode::SmartShift, "SmartShift"),
                                    ],
                                );
                                let mode_hint = match draft.smartshift {
                                    SmartShiftMode::AlwaysRatchet => {
                                        "Click-by-click notched scrolling."
                                    }
                                    SmartShiftMode::AlwaysFreespin => {
                                        "Low-friction free-spinning wheel."
                                    }
                                    SmartShiftMode::SmartShift => {
                                        "Shifts to free-spin automatically on fast flicks."
                                    }
                                };
                                ui.text(mode_hint, |t| {
                                    t.font(&fonts::SANS)
                                        .font_size(13)
                                        .line_height(17)
                                        .color(pal.muted)
                                });
                            });
                        let enabled = draft.smartshift == SmartShiftMode::SmartShift;
                        let max = caps.smartshift_max_threshold.max(1);
                        // Keep the saved value in firmware units. Merely opening
                        // this editor must preserve even legacy thresholds 1..3.
                        let threshold = draft.smartshift_threshold.clamp(1, max);
                        let sensitivity = sensitivity_percent(threshold);
                        let label = if threshold < 4 {
                            format!("Custom, threshold {threshold}")
                        } else {
                            format!("{sensitivity}%")
                        };
                        ui.element()
                            .width(grow!())
                            .height(fit!())
                            .layout(|l| l.direction(TopToBottom).gap(2))
                            .children(|ui| {
                                if let Some(v) = range(
                                    ui,
                                    &pal,
                                    "flick",
                                    ("Flick sensitivity", &label, None, None),
                                    ("0%", "100%"),
                                    0..=100,
                                    sensitivity,
                                    enabled,
                                    None,
                                    None,
                                ) {
                                    draft.smartshift_threshold =
                                        wheel_math::smartshift(true, v).min(max);
                                }
                                let hint = if enabled {
                                    "Higher sensitivity releases the wheel sooner."
                                } else {
                                    "Select SmartShift above to adjust flick sensitivity."
                                };
                                // Keep the instructional explanation clearly legible above the muted value.
                                ui.text(hint, |t| {
                                    t.font(&fonts::SANS)
                                        .font_size(13)
                                        .line_height(17)
                                        .color(if enabled {
                                            pal.muted
                                        } else {
                                            super::theme::Palette::mix(pal.text, 78.0, pal.muted)
                                        })
                                });
                            });
                    });
                if (caps.hires_scroll || caps.invert_scroll) && !side_by_side {
                    ui.element()
                        .width(grow!())
                        .height(fixed!(1.0))
                        .background_color(pal.line_strong)
                        .empty();
                }
            }
            if caps.hires_scroll || caps.invert_scroll {
                ui.element()
                    .width(grow!())
                    .height(fit!())
                    .layout(|l| {
                        l.direction(TopToBottom)
                            .gap(if compact_h { 5 } else { 7 })
                    })
                    .children(|ui| {
                        if caps.invert_scroll {
                            let id = "sw_invert";
                            let title = "Invert scroll direction";
                            let value = &mut draft.invert_scroll;
                            let hit: Id = (id, 1u32).into();
                            let hovered = ui.pointer_over(hit.clone()) || ui.pointer_over(id);
                            ui.element()
                                .corner_radius(8.0)
                                .background_color(if hovered {
                                    pal.s2
                                } else {
                                    super::theme::TRANSPARENT
                                })
                                .width(grow!())
                                .height(fixed!(26.0))
                                .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(8))
                                .children(|ui| {
                                    let mut label_pressed = false;
                                    ui.element()
                                        .id(hit)
                                        .width(grow!())
                                        .height(grow!())
                                        .layout(|l| l.align(Left, CenterY))
                                        .accessibility(|a| a.button(title))
                                        .children(|ui| {
                                            label_pressed = ui.just_pressed();
                                            ui.text(title, |t| {
                                                t.font(&fonts::SANS_SEMIBOLD)
                                                    .font_size(14)
                                                    .color(pal.text)
                                            });
                                        });
                                    if widgets::toggle(ui, &pal, id, *value) || label_pressed {
                                        *value = !*value
                                    }
                                });
                        }
                        if caps.hires_scroll {
                            ui.element()
                                .width(grow!())
                                .height(fit!())
                                .layout(|l| l.direction(TopToBottom).gap(3))
                                .children(|ui| {
                                    choices(
                                        ui,
                                        &pal,
                                        light,
                                        "scroll_mode",
                                        "Scroll style",
                                        &mut draft.scroll_mode,
                                        [
                                            (ScrollMode::Standard, "Standard"),
                                            (ScrollMode::Smooth, "Smooth"),
                                            (ScrollMode::HighResolution, "High-res"),
                                        ],
                                    );
                                    let hint = match draft.scroll_mode {
                                        ScrollMode::Standard => {
                                            "Whole notches. 1.00\u{00d7} uses Windows speed; drag to scale."
                                        }
                                        ScrollMode::Smooth => {
                                            "Smooth in Chrome, Edge and Firefox; standard elsewhere."
                                        }
                                        ScrollMode::HighResolution => {
                                            "Send small increments directly to apps."
                                        }
                                    };
                                    ui.text(hint, |t| {
                                        t.font(&fonts::SANS)
                                            .font_size(13)
                                            .line_height(17)
                                            .color(pal.muted)
                                    });
                                });
                            let speed = draft.scroll_speed.min(100);
                            let label = format!("{:.2}\u{00d7}", wheel_math::gain(speed));
                            let note = (speed == 50).then_some("Windows default");
                            let reset_id = (speed != 50).then_some("reset_scroll_speed");
                            let mut reset_speed = false;
                            ui.element()
                                .width(grow!())
                                .height(fit!())
                                .layout(|l| l.direction(TopToBottom).gap(2))
                                .children(|ui| {
                                    if let Some(v) = range(
                                        ui,
                                        &pal,
                                        "scroll_speed",
                                        ("Scroll speed", &label, note, reset_id.map(|id| (id, &mut reset_speed))),
                                        ("0.1\u{00d7}", "10\u{00d7}"),
                                        0..=100,
                                        speed,
                                        true,
                                        Some(0.5),
                                        Some("1\u{00d7}"),
                                    ) {
                                        draft.scroll_speed = v;
                                    }
                                });
                            if reset_speed {
                                draft.scroll_speed = 50;
                            }
                        }
                        if caps.hires_scroll && draft.scroll_mode == ScrollMode::HighResolution {
                            let max = caps.wheel_multiplier.unwrap_or(1).max(1);
                            let value = draft.scroll_deadzone.min(max);
                            let label = if value == 0 {
                                "Off".into()
                            } else if caps.wheel_multiplier.is_some_and(|m| m > 0) {
                                format!(
                                    "{:.0}% of a notch",
                                    f32::from(value) * 100.0 / f32::from(max)
                                )
                            } else {
                                format!("{value} step")
                            };
                            ui.element()
                                .width(grow!())
                                .height(fit!())
                                .layout(|l| l.direction(TopToBottom).gap(4))
                                .children(|ui| {
                                    if let Some(v) = range(
                                        ui,
                                        &pal,
                                        "deadzone",
                                        ("Ignore accidental nudges", &label, None, None),
                                        ("Off", "Max"),
                                        0..=i64::from(max),
                                        value,
                                        true,
                                        None,
                                        None,
                                    ) {
                                        draft.scroll_deadzone = v;
                                    }
                                    let hint = "Ignore wheel movement below this threshold.";
                                    ui.text(hint, |t| {
                                        t.font(&fonts::SANS)
                                            .font_size(12)
                                            .line_height(17)
                                            .color(pal.muted)
                                    });
                                });
                        }
                    });
            }
        });
}

fn sensitivity_percent(threshold: u8) -> u8 {
    ((u16::from(50 - threshold.clamp(4, 50)) * 100 + 23) / 46) as u8
}

fn choices<T: Copy + PartialEq>(
    ui: &mut Ui2,
    pal: &super::theme::Palette,
    light: bool,
    id: &'static str,
    title: &str,
    selected: &mut T,
    options: [(T, &str); 3],
) {
    ui.element()
        .width(grow!())
        .height(fit!())
        .layout(|l| l.direction(TopToBottom).gap(4))
        .children(|ui| {
            ui.text(title, |t| {
                t.font(&fonts::SANS_SEMIBOLD).font_size(13).color(pal.text)
            });
            ui.element()
                .width(grow!())
                .height(fit!())
                .corner_radius(9.0)
                .background_color(if light { pal.s2 } else { pal.win })
                .border(|b| b.all(1).color(pal.line))
                .layout(|l| l.direction(LeftToRight).gap(3).padding(3))
                .children(|ui| {
                    for (i, (mode, label)) in options.into_iter().enumerate() {
                        if segmented_choice(
                            ui,
                            pal,
                            light,
                            (id, i as u32).into(),
                            label,
                            *selected == mode,
                        ) {
                            *selected = mode;
                        }
                    }
                });
        });
}

pub(super) fn segmented_choice(
    ui: &mut Ui2,
    pal: &super::theme::Palette,
    light: bool,
    id: Id,
    label: &str,
    selected: bool,
) -> bool {
    let mut pressed = false;
    let hovered = ui.pointer_over(id.clone());
    let bg = if selected {
        if light {
            pal.surface
        } else {
            super::theme::Palette::mix(pal.text, 10.0, pal.s2)
        }
    } else if hovered {
        super::theme::Palette::mix(pal.surface, 50.0, if light { pal.s2 } else { pal.win })
    } else {
        super::theme::TRANSPARENT
    };
    let sel_border = super::theme::Palette::mix(pal.accent, if light { 50.0 } else { 42.0 }, pal.line_strong);
    ui.element()
        .id(id)
        .width(grow!())
        .height(fixed!(26.0))
        .corner_radius(6.0)
        .accessibility(|a| a.button(label))
        .background_color(bg)
        .border(|b| {
            b.all(1).color(if selected {
                sel_border
            } else {
                super::theme::TRANSPARENT
            })
        })
        .layout(|l| l.align(CenterX, CenterY))
        .children(|ui| {
            pressed = ui.just_pressed();
            ui.text(label, |t| {
                t.font(if selected {
                    &fonts::SANS_SEMIBOLD
                } else {
                    &fonts::SANS_MEDIUM
                })
                .font_size(13)
                .color(if selected { pal.text } else { pal.muted })
            });
        });
    pressed
}

pub(super) fn choice(
    ui: &mut Ui2,
    pal: &super::theme::Palette,
    id: Id,
    label: &str,
    selected: bool,
) -> bool {
    let mut pressed = false;
    let hovered = ui.pointer_over(id.clone());
    ui.element()
        .id(id)
        .width(grow!())
        .height(fixed!(30.0))
        .corner_radius(7.0)
        .accessibility(|a| a.button(label))
        .background_color(if selected {
            pal.s2
        } else if hovered {
            super::theme::Palette::mix(pal.s2, 50.0, pal.win)
        } else {
            pal.win
        })
        .border(|b| {
            b.all(1).color(if selected {
                pal.accent
            } else {
                pal.line_strong
            })
        })
        .layout(|l| l.align(CenterX, CenterY))
        .children(|ui| {
            pressed = ui.just_pressed();
            ui.text(label, |t| {
                t.font(&fonts::SANS_SEMIBOLD)
                    .font_size(13)
                    .color(if selected { pal.text } else { pal.muted })
            });
        });
    pressed
}

#[allow(clippy::too_many_arguments)]
fn range(
    ui: &mut Ui2,
    pal: &super::theme::Palette,
    id: &'static str,
    (title, value_label, note, reset): (&str, &str, Option<&str>, Option<(&'static str, &mut bool)>),
    (min_label, max_label): (&str, &str),
    bounds: std::ops::RangeInclusive<i64>,
    value: u8,
    enabled: bool,
    default_tick: Option<f32>,
    center_label: Option<&str>,
) -> Option<u8> {
    ui.element()
        .width(grow!())
        .height(fit!())
        .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(6))
        .children(|ui| {
            ui.element().width(grow!()).height(fit!()).children(|ui| {
                ui.text(title, |t| {
                    t.font(&fonts::SANS_SEMIBOLD)
                        .font_size(14)
                        .color(if enabled { pal.text } else { pal.faint })
                });
            });
            if let Some((reset_id, clicked)) = reset {
                let hov = ui.pointer_over(reset_id);
                ui.element()
                    .id(reset_id)
                    .height(fixed!(20.0))
                    .corner_radius(5.0)
                    .background_color(if hov { pal.s2 } else { pal.win })
                    .border(|b| {
                        b.all(1)
                            .color(if hov { pal.accent } else { pal.line_strong })
                    })
                    .accessibility(|a| a.button("Reset to 1.00× Windows default"))
                    .layout(|l| l.align(CenterX, CenterY).padding((0, 6, 0, 6)))
                    .children(|ui| {
                        ui.text("Reset", |t| {
                            t.font(&fonts::SANS_MEDIUM)
                                .font_size(11)
                                .color(if hov { pal.text } else { pal.muted })
                        });
                        if ui.just_pressed() {
                            *clicked = true;
                        }
                    });
            } else if let Some(note) = note {
                ui.text(note, |t| {
                    t.font(&fonts::SANS).font_size(11).color(pal.muted)
                });
            }
            ui.text(value_label, |t| {
                t.font(if enabled {
                    &fonts::MONO_BOLD
                } else {
                    &fonts::MONO_MEDIUM
                })
                .font_size(12)
                .color(if enabled {
                    pal.accent
                } else {
                    super::theme::Palette::mix(pal.faint, 65.0, pal.pop)
                })
            });
        });
    let value = i64::from(value).clamp(*bounds.start(), *bounds.end());
    let mut out = None;
    ui.element()
        .width(grow!())
        .height(fit!())
        .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(8))
        .children(|ui| {
            ui.text(min_label, |t| {
                t.font(&fonts::MONO_MEDIUM)
                    .font_size(11)
                    .color(if enabled { pal.muted } else { pal.faint })
            });
            if let Some(v) =
                widgets::slider_with_tick(ui, pal, id, value, bounds, 1, enabled, default_tick)
            {
                out = Some(v as u8);
            }
            ui.text(max_label, |t| {
                t.font(&fonts::MONO_MEDIUM)
                    .font_size(11)
                    .color(if enabled { pal.muted } else { pal.faint })
            });
        });
    if let Some(mid) = center_label {
        ui.element()
            .width(grow!())
            .height(fixed!(13.0))
            .layout(|l| l.align(CenterX, CenterY))
            .children(|ui| {
                ui.text(mid, |t| {
                    t.font(&fonts::MONO_MEDIUM)
                        .font_size(10)
                        .color(if enabled { pal.muted } else { pal.faint })
                });
            });
    }
    out
}

/// A card with a title, description and a toggle on the right.
pub fn switch_row(
    ui: &mut Ui2,
    app: &App,
    id: &'static str,
    title: &str,
    desc: &str,
    on: bool,
) -> bool {
    switch_row_enabled(ui, app, id, title, desc, on, true)
}

pub fn switch_row_enabled(
    ui: &mut Ui2,
    app: &App,
    id: &'static str,
    title: &str,
    desc: &str,
    on: bool,
    enabled: bool,
) -> bool {
    let pal = app.pal;
    let mut clicked = false;
    widgets::card(ui, &pal)
        .layout(|l| {
            l.direction(LeftToRight)
                .align(Left, CenterY)
                .gap(16)
                .padding(if screen_width() < 840.0 {
                    (10, 14, 10, 14)
                } else {
                    (15, 17, 15, 17)
                })
        })
        .children(|ui| {
            ui.element()
                .width(grow!(0.0))
                .height(fit!())
                .layout(|l| l.direction(TopToBottom).gap(4))
                .children(|ui| {
                    ui.text(title, |t| {
                        t.font(&fonts::SANS_SEMIBOLD)
                            .font_size(14)
                            .color(if enabled { pal.text } else { pal.muted })
                    });
                    ui.text(desc, |t| {
                        t.font(&fonts::SANS)
                            .font_size(widgets::px(13.0))
                            .line_height(19)
                            .color(pal.muted)
                    });
                });
            if widgets::toggle_enabled(ui, &pal, id, on, enabled) {
                clicked = true;
            }
        });
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensitivity_preserves_every_supported_threshold() {
        assert_eq!(sensitivity_percent(38), 26);
        for threshold in 4..=50 {
            assert_eq!(
                wheel_math::smartshift(true, sensitivity_percent(threshold)),
                threshold
            );
        }
    }
}

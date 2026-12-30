//! Shared components. The design has no stock widgets — every card, pill,
//! toggle and keycap here is built from Ply elements to match the handoff.

use super::theme::{Palette, TRANSPARENT, WHITE};
use super::{chrome, fonts, icons, App, Section};
use ply_engine::layout::Sizing;
use ply_engine::prelude::GraphicAsset;
use ply_engine::prelude::*;
use ply_engine::ElementBuilder;

/// Ply's `Ui` with the default (unused) custom-element payload.
pub type Ui2<'a> = ply_engine::Ui<'a, ()>;

/// The design uses fractional type sizes (12.5px, 13.5px); Ply's `font_size`
/// is a `u16`, so they round to the nearest pixel here.
pub fn px(size: f32) -> u16 {
    size.round().max(1.0) as u16
}

/// "Remapping paused" pill in the title bar.
pub fn paused_status(ui: &mut Ui2, app: &mut App) {
    let pal = app.pal;
    let pid = app.device_view.resume_pid;
    let failed = matches!(app.resume, super::ResumeState::Failed);
    let expanded = app.resume_steps_visible();
    // Keep the titlebar pill status-only when either the full recovery page OR the
    // bottom conflict banner already hosts the Resume button beside its instructions.
    let inline_recovery = expanded && failed && pid.is_some();
    let banner_owns_resume = app.show_conflict() && pid.is_some() && !failed;
    let status_only = inline_recovery || banner_owns_resume;
    let has_tray_toggle = pid.is_none() || (failed && !expanded);
    // Reserve red for actual resume failure; use amber for an ordinary paused state.
    let tone = if failed { pal.danger } else { pal.warn };
    let bg = Palette::mix(tone, 15.0, pal.win);
    let border = Palette::mix(tone, 36.0, pal.win);
    ui.element()
        .id("pause_state")
        .height(fixed!(28.0))
        .corner_radius(8.0)
        .background_color(bg)
        .border(|b| b.all(1).color(border))
        .layout(|l| {
            l.direction(LeftToRight)
                .align(Left, CenterY)
                .gap(8)
                .padding((2, if status_only { 10 } else { 4 }, 2, 10))
        })
        .children(|ui| {
            icon(ui, &icons::PAUSE, 11.0, tone);
            ui.text("Remapping paused", |t| {
                t.font(&fonts::SANS_SEMIBOLD).font_size(13).color(pal.text)
            });
            if !status_only {
                resume_button(ui, app);
            }
            if has_tray_toggle {
                let (id, label) = if expanded {
                    ("hide_resume_steps", "Close help")
                } else {
                    ("show_resume_steps", "Tray help")
                };
                if pause_command(ui, &pal, id, label, false) {
                    app.show_resume_steps = Some(!expanded);
                }
            }
        });
}

pub(super) fn trigger_resume(app: &mut App, pid: u32) {
    if crate::single_instance::ResumeEvent::request(pid).is_ok() {
        app.resume = super::ResumeState::Requested {
            pid,
            at: std::time::Instant::now(),
        };
    } else {
        app.resume = super::ResumeState::Failed;
        app.show_resume_steps = Some(true);
    }
}

fn resume_button(ui: &mut Ui2, app: &mut App) {
    if let Some(pid) = app.device_view.resume_pid {
        let label = if matches!(app.resume, super::ResumeState::Failed) {
            "Retry"
        } else {
            "Resume"
        };
        // Promote title-bar Resume to primary accent when no bottom conflict banner owns it.
        let banner_visible = !app.conflict_names.is_empty() && !app.conflict_dismissed;
        let primary = !banner_visible;
        if pause_command(ui, &app.pal, "resume_remapping", label, primary) {
            // Defer state mutation until the end of the frame so titlebar and resume_help
            // never emit duplicate "resume_remapping" AccessKit nodes in the same frame.
            app.pending_resume = Some(pid);
        }
    }
}

/// Shared back navigation button used across subpages and recovery views.
pub fn back_button(ui: &mut Ui2, pal: &Palette, id: &'static str, label: &str) -> bool {
    let hovered = ui.pointer_over(id);
    let mut clicked = false;
    ui.element()
        .id(id)
        .width(fit!())
        .height(fixed!(32.0))
        .corner_radius(8.0)
        .background_color(if hovered { pal.s2 } else { pal.surface })
        .border(|b| {
            b.all(1)
                .color(if hovered { pal.accent } else { pal.line_strong })
        })
        .accessibility(|a| a.button(label))
        .layout(|l| {
            l.direction(LeftToRight)
                .gap(6)
                .align(Left, CenterY)
                .padding((0, 12, 0, 9))
        })
        .children(|ui| {
            clicked = ui.just_pressed();
            icon(ui, &icons::BTN_BACK, 14.0, pal.accent);
            ui.text(label, |t| {
                t.font(&fonts::SANS_SEMIBOLD).font_size(13).color(pal.text)
            });
        });
    clicked
}

pub(super) fn resume_help(ui: &mut Ui2, app: &mut App) {
    let pal = app.pal;
    let failed = matches!(app.resume, super::ResumeState::Failed);
    let pid = app.device_view.resume_pid;
    let short = screen_height() < 430.0;
    let mut retry = false;
    ui.element()
        .id("resume_help")
        .width(grow!())
        .height(fit!())
        .layout(|l| l.direction(TopToBottom).gap(if short { 8 } else { 14 }))
        .children(|ui| {
            let back = format!("Back to {}", app.section.label());
            if back_button(ui, &pal, "return_from_tray_help", &back) {
                app.show_resume_steps = Some(false);
            }
            if failed {
                card(ui, &pal)
                    .background_color(Palette::mix(pal.danger, 10.0, pal.surface))
                    .border(|b| b.all(1).color(Palette::mix(pal.danger, 40.0, pal.surface)))
                    .layout(|l| {
                        l.direction(LeftToRight)
                            .align(Left, CenterY)
                            .gap(16)
                            .padding(if short {
                                (10, 14, 10, 14)
                            } else {
                                (16, 18, 16, 18)
                            })
                    })
                    .children(|ui| {
                        ui.element()
                            .width(fixed!(38.0))
                            .height(fixed!(38.0))
                            .corner_radius(10.0)
                            .background_color(Palette::mix(pal.danger, 22.0, pal.surface))
                            .layout(|l| l.align(CenterX, CenterY))
                            .children(|ui| {
                                let icon_tint = if app.prefs.theme == super::Theme::Dark {
                                    Palette::mix(WHITE, 30.0, pal.danger)
                                } else {
                                    pal.danger
                                };
                                icon(ui, &icons::WARN, 20.0, icon_tint);
                            });
                        ui.element()
                            .width(grow!(0.0))
                            .height(fit!())
                            .layout(|l| l.direction(TopToBottom).gap(4))
                            .children(|ui| {
                                ui.text("Could not resume remapping", |t| {
                                    t.font(&fonts::DISPLAY_BOLD).font_size(20).color(pal.text)
                                });
                                ui.text(
                                    "Could not reach the background service. Try again, or use the steps below.",
                                    |t| {
                                        t.font(&fonts::SANS)
                                            .font_size(14)
                                            .line_height(20)
                                            .color(pal.muted)
                                    },
                                );
                            });
                        if pid.is_some() {
                            let hovered = ui.pointer_over("resume_remapping");
                            ui.element()
                                .id("resume_remapping")
                                .width(fit!())
                                .height(fixed!(36.0))
                                .corner_radius(8.0)
                                .background_color(if hovered {
                                    Palette::mix(WHITE, 8.0, pal.accent)
                                } else {
                                    pal.accent
                                })
                                .accessibility(|a| a.button("Retry resume"))
                                .layout(|l| l.align(CenterX, CenterY).padding((0, 16, 0, 16)))
                                .children(|ui| {
                                    retry = ui.just_pressed();
                                    ui.text("Retry resume", |t| {
                                        t.font(&fonts::SANS_BOLD)
                                            .font_size(13)
                                            .color(pal.accent_ink)
                                    });
                                });
                        }
                    });
            } else {
                heading(
                    ui,
                    &pal,
                    "Resume from the tray",
                    "Your saved button assignments will apply when remapping resumes.",
                );
            }
            card(ui, &pal)
                .layout(|l| {
                    l.direction(TopToBottom)
                        .gap(if short { 9 } else { 16 })
                        .padding(if short {
                            (10, 14, 10, 14)
                        } else {
                            (18, 20, 18, 20)
                        })
                })
                .children(|ui| {
                    if failed {
                        eyebrow(ui, &pal, "Manual tray recovery");
                    }
                    // Step 1
                    ui.element()
                        .width(grow!())
                        .height(fit!())
                        .layout(|l| l.direction(LeftToRight).gap(12).align(Left, Top))
                        .children(|ui| {
                            ui.element()
                                .width(fixed!(26.0))
                                .height(fixed!(26.0))
                                .corner_radius(13.0)
                                .background_color(pal.s2)
                                .layout(|l| l.align(CenterX, CenterY))
                                .children(|ui| {
                                    ui.text("1", |t| {
                                        t.font(&fonts::SANS_BOLD)
                                            .font_size(13)
                                            .color(pal.accent)
                                    });
                                });
                            ui.element()
                                .width(grow!(0.0))
                                .height(fit!())
                                .layout(|l| {
                                    l.direction(TopToBottom)
                                        .gap(if short { 4 } else { 8 })
                                        .padding((3, 0, 0, 0))
                                })
                                .children(|ui| {
                                    ui.text(
                                        "Right-click the paused Mushak icon by the Windows clock.",
                                        |t| {
                                            t.font(&fonts::SANS_MEDIUM)
                                                .font_size(14)
                                                .line_height(20)
                                                .color(pal.text)
                                        },
                                    );
                                    if short {
                                        ui.element()
                                            .width(fit!())
                                            .height(fit!())
                                            .layout(|l| {
                                                l.direction(LeftToRight)
                                                    .align(Left, CenterY)
                                                    .gap(7)
                                            })
                                            .children(|ui| {
                                                icon(ui, &icons::MODAK_PAUSED, 18.0, WHITE);
                                                ui.text(
                                                    "Look for this paused tray icon (check ^ hidden icons)",
                                                    |t| {
                                                        t.font(&fonts::SANS)
                                                            .font_size(12)
                                                            .color(pal.muted)
                                                    },
                                                );
                                            });
                                    } else {
                                        // Quiet borderless callout reads as a visual legend rather than a button.
                                        ui.element()
                                            .width(fit!())
                                            .height(fit!())
                                            .corner_radius(7.0)
                                            .background_color(Palette::mix(pal.s2, 48.0, pal.surface))
                                            .layout(|l| {
                                                l.direction(LeftToRight)
                                                    .align(Left, CenterY)
                                                    .gap(9)
                                                    .padding((6, 12, 6, 10))
                                            })
                                            .children(|ui| {
                                                icon(ui, &icons::MODAK_PAUSED, 22.0, WHITE);
                                                ui.text(
                                                    "Look for this outlined paused tray icon",
                                                    |t| {
                                                        t.font(&fonts::SANS_MEDIUM)
                                                            .font_size(13)
                                                            .color(pal.text)
                                                    },
                                                );
                                            });
                                    }
                                });
                        });
                    // Step 2
                    ui.element()
                        .width(grow!())
                        .height(fit!())
                        .layout(|l| l.direction(LeftToRight).gap(12).align(Left, CenterY))
                        .children(|ui| {
                            ui.element()
                                .width(fixed!(26.0))
                                .height(fixed!(26.0))
                                .corner_radius(13.0)
                                .background_color(pal.s2)
                                .layout(|l| l.align(CenterX, CenterY))
                                .children(|ui| {
                                    ui.text("2", |t| {
                                        t.font(&fonts::SANS_BOLD)
                                            .font_size(13)
                                            .color(pal.accent)
                                    });
                                });
                            ui.element()
                                .width(grow!(0.0))
                                .height(fit!())
                                .layout(|l| l.direction(LeftToRight).align(Left, CenterY).wrap())
                                .children(|ui| {
                                    ui.text("Choose ", |t| {
                                        t.font(&fonts::SANS_MEDIUM)
                                            .font_size(14)
                                            .color(pal.text)
                                    });
                                    ui.text("Resume remapping", |t| {
                                        t.font(&fonts::SANS_BOLD)
                                            .font_size(14)
                                            .color(pal.text)
                                    });
                                    ui.text(" from the menu.", |t| {
                                        t.font(&fonts::SANS_MEDIUM)
                                            .font_size(14)
                                            .color(pal.text)
                                    });
                                });
                        });
                    if !short {
                        ui.element()
                            .width(grow!())
                            .height(fixed!(1.0))
                            .background_color(pal.line)
                            .empty();
                        ui.element()
                            .width(grow!())
                            .height(fit!())
                            .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(6).wrap())
                            .children(|ui| {
                                ui.text("Icon missing? Open the", |t| {
                                    t.font(&fonts::SANS).font_size(13).color(pal.muted)
                                });
                                ui.element()
                                    .width(fixed!(20.0))
                                    .height(fixed!(20.0))
                                    .corner_radius(4.0)
                                    .background_color(pal.win)
                                    .border(|b| b.all(1).color(pal.line_strong))
                                    .layout(|l| l.align(CenterX, CenterY))
                                    .children(|ui| {
                                        icon(ui, &icons::CHEVRON_UP, 11.0, pal.text);
                                    });
                                ui.text(
                                    "hidden icons tray menu, or relaunch Mushak from the Start menu.",
                                    |t| t.font(&fonts::SANS).font_size(13).color(pal.muted),
                                );
                            });
                    }
                });
        });
    if retry {
        if let Some(pid) = pid {
            trigger_resume(app, pid);
        }
    }
}

fn pause_command(
    ui: &mut Ui2,
    pal: &Palette,
    id: &'static str,
    label: &str,
    primary: bool,
) -> bool {
    let hovered = ui.pointer_over(id);
    let mut clicked = false;
    let light = pal.win.r > 128.0;
    let bg = if primary {
        if hovered {
            Palette::mix(WHITE, 8.0, pal.accent)
        } else {
            pal.accent
        }
    } else if hovered {
        pal.s2
    } else if light {
        pal.surface
    } else {
        Color::rgba(255.0, 255.0, 255.0, 22.0)
    };
    let border = if primary {
        TRANSPARENT
    } else if light {
        pal.line_strong
    } else {
        Color::rgba(255.0, 255.0, 255.0, 56.0)
    };
    ui.element()
        .id(id)
        .width(if matches!(id, "hide_resume_steps" | "show_resume_steps") {
            fixed!(81.0)
        } else {
            fit!()
        })
        .height(fixed!(22.0))
        .corner_radius(5.0)
        .background_color(bg)
        .border(|b| b.all(1).color(border))
        .accessibility(|a| a.button(label))
        .layout(|l| l.align(CenterX, CenterY).padding((0, 10, 0, 10)))
        .children(|ui| {
            ui.text(label, |t| {
                t.font(&fonts::SANS_BOLD)
                    .font_size(12)
                    .color(if primary { pal.accent_ink } else { pal.text })
            });
            clicked = ui.just_pressed();
        });
    clicked
}

/// A tinted icon. Ply multiplies the texture by the element's background
/// colour, which is how the design's `currentColor` icons are reproduced.
pub fn icon(ui: &mut Ui2, asset: &'static GraphicAsset, size: f32, tint: Color) {
    ui.element()
        .width(fixed!(size))
        .height(fixed!(size))
        .background_color(tint)
        .image(asset)
        .empty();
}

/// Theme toggle, minimise, close-to-tray.
pub fn titlebar_buttons(ui: &mut Ui2, app: &mut App) {
    let pal = app.pal;
    let mut toggle = false;
    let mut minimize = false;
    let mut close = false;

    let theme_icon: &'static GraphicAsset = match app.prefs.theme {
        super::Theme::Dark => &icons::MOON,
        super::Theme::Light => &icons::SUN,
    };

    for (id, glyph, hot) in [
        ("tb_theme", theme_icon, false),
        ("tb_min", &icons::MINIMIZE, false),
        ("tb_close", &icons::CLOSE, true),
    ] {
        let hovered = ui.pointer_over(id);
        let bg = if hovered && hot {
            pal.danger
        } else if hovered {
            pal.surface
        } else {
            TRANSPARENT
        };
        let fg = if hovered && hot { WHITE } else { pal.muted };
        ui.element()
            .id(id)
            .width(fixed!(34.0))
            .height(fixed!(30.0))
            .corner_radius(8.0)
            .background_color(bg)
            .layout(|l| l.align(CenterX, CenterY))
            .children(|ui| {
                if ui.just_pressed() {
                    match id {
                        "tb_theme" => toggle = true,
                        "tb_min" => minimize = true,
                        _ => close = true,
                    }
                }
                icon(ui, glyph, 13.0, fg);
            });
    }

    if toggle {
        app.toggle_theme();
    }
    if minimize {
        chrome::minimize();
    }
    if close {
        // This process *is* the settings window; the resident owns the tray and
        // keeps running.
        std::process::exit(0);
    }
}

/// Warning strip shown while Logitech Options+ / G HUB is running.
pub fn conflict_banner(ui: &mut Ui2, app: &mut App) {
    let pal = app.pal;
    let names = app.conflict_names.join(", ");
    let failure = app.kill_outcome.as_ref().and_then(|o| o.failed.first());
    let tone = if failure.is_some() {
        pal.danger
    } else {
        pal.warn
    };
    let bg = Palette::mix(tone, 14.0, pal.win);
    let border = Palette::mix(tone, 40.0, pal.win);
    let mut quit = false;
    let mut resume_pid_click: Option<u32> = None;
    let mut ignore = false;
    let show_inline_resume = app.device_view.paused
        && !matches!(app.resume, super::ResumeState::Failed)
        && app.device_view.resume_pid.is_some();

    ui.element()
        .width(grow!())
        .height(fit!())
        .background_color(bg)
        .border(|b| b.top(2).color(border))
        .layout(|l| {
            l.direction(LeftToRight)
                .align(Left, CenterY)
                .gap(8)
                .padding((13, 20, 13, 20))
        })
        .children(|ui| {
            let warn_icon_tint = if failure.is_some() && app.prefs.theme == super::Theme::Dark {
                Palette::mix(WHITE, 30.0, pal.danger)
            } else {
                tone
            };
            icon(ui, &icons::WARN, 20.0, warn_icon_tint);
            ui.element()
                .width(grow!(0.0))
                .height(fit!())
                .layout(|l| l.direction(TopToBottom).gap(3))
                .children(|ui| {
                    let paused = app.device_view.paused;
                    let (title, sub) = match failure {
                        Some((name, why)) => (
                            format!("Could not quit {name}"),
                            if paused {
                                format!("{why}. Quit {name} from its tray, then click Resume.")
                            } else {
                                format!("{why}. Quit {name} from its tray menu, then try again.")
                            },
                        ),
                        None if app.conflict_names.iter().any(|name| crate::conflicts::is_options_agent(name)) => (
                            "Options+ controls the wheel".into(),
                            if paused {
                                "Quit Options+ first, then click Resume. Hiding keeps remapping paused.".into()
                            } else {
                                "Quit Options+ to use Mushak scrolling and SmartShift.".into()
                            },
                        ),
                        None => (
                            format!("{names} is running"),
                            if paused {
                                format!("Quit {names} first, then click Resume. Hiding keeps remapping paused.")
                            } else {
                                "The other app can intercept button presses. Quit it so Mushak can handle your mouse.".into()
                            },
                        ),
                    };
                    ui.text(&title, |t| {
                        t.font(&fonts::SANS_BOLD).font_size(14).color(pal.text)
                    });
                    ui.text(&sub, |t| {
                        t.font(&fonts::SANS)
                            .font_size(13)
                            .line_height(19)
                            .color(pal.muted)
                    });
                });

            let hovered = ui.pointer_over("banner_quit");
            let is_err = failure.is_some();
            // On conflict warning, Quit is step 1 (primary). After a quit failure, keep BOTH
            // Retry quit and Resume after quitting unmistakably interactive secondary buttons.
            let quit_is_primary = !is_err;
            ui.element()
                .id("banner_quit")
                .height(fixed!(32.0))
                .corner_radius(8.0)
                .background_color(if quit_is_primary {
                    if hovered {
                        Palette::mix(WHITE, 8.0, pal.accent)
                    } else {
                        pal.accent
                    }
                } else if hovered {
                    pal.s2
                } else {
                    pal.surface
                })
                .border(|b| {
                    b.all(1).color(if quit_is_primary {
                        TRANSPARENT
                    } else if hovered {
                        pal.accent
                    } else {
                        pal.line_strong
                    })
                })
                .layout(|l| l.align(CenterX, CenterY).padding((0, 12, 0, 12)))
                .children(|ui| {
                    if ui.just_pressed() {
                        quit = true;
                    }
                    let command = if is_err {
                        "Retry quit".to_owned()
                    } else if app.conflict_names.len() > 1 {
                        "Quit drivers".to_owned()
                    } else if crate::conflicts::is_options_agent(&names) {
                        "Quit Options+".to_owned()
                    } else {
                        format!("Quit {names}")
                    };
                    ui.text(&command, |t| {
                        t.font(if quit_is_primary {
                            &fonts::SANS_BOLD
                        } else {
                            &fonts::SANS_SEMIBOLD
                        })
                        .font_size(13)
                        .color(if quit_is_primary {
                            pal.accent_ink
                        } else {
                            pal.text
                        })
                    });
                });

            if show_inline_resume {
                if let Some(pid) = app.device_view.resume_pid {
                    let res_hov = ui.pointer_over("resume_remapping");
                    let resume_label = "Resume";
                    // Keep Resume secondary while a conflicting app is still running.
                    ui.element()
                        .id("resume_remapping")
                        .height(fixed!(32.0))
                        .corner_radius(8.0)
                        .background_color(if res_hov { pal.s2 } else { pal.surface })
                        .border(|b| {
                            b.all(1)
                                .color(if res_hov { pal.accent } else { pal.line_strong })
                        })
                        .accessibility(|a| a.button("Resume remapping"))
                        .layout(|l| l.align(CenterX, CenterY).padding((0, 13, 0, 13)))
                        .children(|ui| {
                            if ui.just_pressed() {
                                resume_pid_click = Some(pid);
                            }
                            ui.text(resume_label, |t| {
                                t.font(&fonts::SANS_SEMIBOLD)
                                    .font_size(13)
                                    .color(pal.text)
                            });
                        });
                }
            }

            // Tertiary ghost action with comfortable contrast over amber/crimson banner tints.
            let ig_hover = ui.pointer_over("banner_ignore");
            let ig_idle = if app.prefs.theme == super::Theme::Dark {
                Palette::mix(pal.text, 78.0, pal.muted)
            } else {
                pal.muted
            };
            ui.element()
                .id("banner_ignore")
                .corner_radius(8.0)
                .background_color(if ig_hover { pal.surface } else { TRANSPARENT })
                .border(|b| {
                    b.all(1)
                        .color(if ig_hover { pal.line_strong } else { TRANSPARENT })
                })
                .height(fixed!(32.0))
                .accessibility(|a| a.button("Hide warning"))
                .layout(|l| l.align(CenterX, CenterY).padding((0, 8, 0, 8)))
                .children(|ui| {
                    if ui.just_pressed() {
                        ignore = true;
                    }
                    ui.text("Hide warning", |t| {
                        t.font(&fonts::SANS_MEDIUM)
                            .font_size(13)
                            .color(if ig_hover { pal.text } else { ig_idle })
                    });
                });
        });

    if quit {
        app.quit_options_plus();
    }
    if let Some(pid) = resume_pid_click {
        trigger_resume(app, pid);
    }
    if ignore {
        app.conflict_dismissed = true;
    }
}

/// One entry in the left rail. Returns true when clicked.
pub fn nav_item(ui: &mut Ui2, pal: &Palette, section: Section, active: bool, short: bool) -> bool {
    let padding_y = if short { 5 } else { 12 };
    let mut clicked = false;
    let hovered = ui.pointer_over(section.id());
    let bg = if active {
        Palette::mix(pal.accent, 14.0, pal.rail)
    } else if hovered {
        Palette::mix(pal.surface, 50.0, pal.win)
    } else {
        TRANSPARENT
    };
    let fg = if active { pal.text } else { pal.muted };
    let font = if active {
        &fonts::SANS_SEMIBOLD
    } else {
        &fonts::SANS_MEDIUM
    };
    ui.element()
        .id(section.id())
        .width(grow!())
        .height(fixed!(if short { 30.0 } else { 38.0 }))
        .corner_radius(9.0)
        .background_color(bg)
        .layout(|l| {
            l.direction(LeftToRight)
                .align(Left, CenterY)
                .gap(if screen_width() < 840.0 { 7 } else { 10 })
                .padding((
                    padding_y,
                    if screen_width() < 840.0 { 6 } else { 12 },
                    padding_y,
                    5,
                ))
        })
        .children(|ui| {
            if ui.just_pressed() {
                clicked = true;
            }
            // Inset vertical pill avoids Ply's rounded-corner crescent border artifact.
            ui.element()
                .width(fixed!(3.0))
                .height(fixed!(if short { 14.0 } else { 18.0 }))
                .corner_radius(1.5)
                .background_color(if active { pal.accent } else { TRANSPARENT })
                .empty();
            icon(
                ui,
                section.icon(),
                18.0,
                if active { pal.accent } else { fg },
            );
            ui.text(section.label(), |t| {
                t.font(font)
                    .font_size(if screen_width() < 840.0 { 14 } else { 15 })
                    .color(fg)
            });
        });
    clicked
}

/// Connection + battery card pinned to the bottom of the rail.
pub fn status_card(ui: &mut Ui2, app: &mut App, short: bool) {
    let pal = app.pal;
    let d = &app.device_view.device;
    let awake = d.connected;

    let (dot, label) = if !awake {
        (pal.faint, d.availability_label())
    } else {
        (pal.good, "Connected")
    };

    let pct = d.battery_percent;
    let batt_color = match pct {
        Some(p) if p <= 20 => pal.danger,
        Some(p) if p <= 45 => pal.warn,
        _ => pal.good,
    };
    let charging = d.charging;

    ui.element()
        .id("rail_device_status")
        .width(grow!())
        .height(fit!())
        .corner_radius(12.0)
        .background_color(pal.surface)
        .border(|b| b.all(1).color(pal.line))
        .layout(|l| {
            l.direction(TopToBottom)
                .gap(if short { 3 } else { 7 })
                .padding(if short { 8 } else { 13 })
        })
        .children(|ui| {
            if d.name.is_some() {
                let model = d
                    .display_name()
                    .strip_prefix("Wireless Mouse ")
                    .filter(|s| !s.is_empty())
                    .unwrap_or(d.display_name());
                ui.text(model, |t| {
                    t.font(&fonts::SANS_BOLD).font_size(15).color(pal.text)
                });
            }
            ui.element()
                .width(grow!())
                .height(fit!())
                .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(8))
                .children(|ui| {
                    ui.element()
                        .width(fixed!(8.0))
                        .height(fixed!(8.0))
                        .corner_radius(4.0)
                        .background_color(if awake { dot } else { TRANSPARENT })
                        .border(|b| {
                            b.all(if awake { 0 } else { 1 }).color(pal.muted)
                        })
                        .empty();
                    ui.text(label, |t| {
                        t.font(&fonts::SANS_SEMIBOLD)
                            .font_size(12)
                            .color(if awake { pal.text } else { pal.muted })
                    });
                });
            if !awake || !d.capabilities.battery {
                return;
            }
            let batt_text = if pct.is_some() {
                d.battery_label()
            } else {
                format!("Battery: {}", d.battery_label())
            };
            ui.element()
                .width(grow!())
                .height(fit!())
                .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(9))
                .children(|ui| {
                    if let Some(percent) = pct {
                        let fill = f32::from(percent) / 100.0;
                        ui.element()
                            .width(fit!())
                            .height(fit!())
                            .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(1))
                            .children(|ui| {
                                ui.element()
                                    .width(fixed!(32.0))
                                    .height(fixed!(16.0))
                                    .corner_radius(4.0)
                                    .border(|b| b.all(1).color(pal.muted))
                                    .layout(|l| {
                                        l.direction(LeftToRight).align(Left, CenterY).padding(2)
                                    })
                                    .children(|ui| {
                                        ui.element()
                                            .width(Sizing::Percent(fill.max(0.02)))
                                            .height(grow!())
                                            .corner_radius(2.0)
                                            .background_color(batt_color)
                                            .empty();
                                    });
                                // Terminal nub distinguishes the battery from a checkbox or toggle.
                                ui.element()
                                    .width(fixed!(2.0))
                                    .height(fixed!(6.0))
                                    .corner_radius(1.0)
                                    .background_color(pal.muted)
                                    .empty();
                            });
                    }
                    ui.text(&batt_text, |t| {
                        t.font(&fonts::MONO_SEMIBOLD).font_size(13).color(pal.text)
                    });
                    if charging {
                        icon(ui, &icons::BOLT, 12.0, pal.good);
                    }
                });
        });
}

/// Section heading + one line of explanation.
pub fn heading(ui: &mut Ui2, pal: &Palette, title: &str, sub: &str) {
    ui.element()
        .width(grow!())
        .height(fit!())
        .layout(|l| l.direction(TopToBottom).gap(5))
        .children(|ui| {
            ui.text(title, |t| {
                t.font(&fonts::DISPLAY_BOLD).font_size(30).color(pal.text)
            });
            if !sub.is_empty() {
                ui.text(sub, |t| {
                    t.font(&fonts::SANS).font_size(px(13.5)).color(pal.muted)
                });
            }
        });
}

/// Small uppercase label the design uses above groups of controls.
pub fn eyebrow(ui: &mut Ui2, pal: &Palette, text: &str) {
    ui.text(text, |t| {
        t.font(&fonts::SANS_SEMIBOLD).font_size(13).color(pal.muted)
    });
}

/// The standard 13px-radius card the whole design is built from.
pub fn card<'a>(ui: &'a mut Ui2, pal: &Palette) -> ElementBuilder<'a, ()> {
    ui.element()
        .width(grow!())
        .height(fit!())
        .corner_radius(13.0)
        .background_color(pal.surface)
        .border(|b| b.all(1).color(pal.line))
}

/// A toggle switch. Returns true when clicked.
pub fn toggle(ui: &mut Ui2, pal: &Palette, id: &'static str, on: bool) -> bool {
    toggle_enabled(ui, pal, id, on, true)
}

/// A toggle switch that can also render in an inactive, non-interactive state.
pub fn toggle_enabled(
    ui: &mut Ui2,
    pal: &Palette,
    id: &'static str,
    on: bool,
    enabled: bool,
) -> bool {
    let mut clicked = false;
    let track_bg = if !enabled {
        Palette::mix(pal.track, 40.0, pal.surface)
    } else if on {
        pal.accent
    } else {
        pal.track
    };
    let knob_bg = if !enabled {
        Palette::mix(pal.muted, 45.0, pal.surface)
    } else if on {
        if pal.win.r > 128.0 {
            WHITE
        } else {
            pal.win
        }
    } else if pal.win.r > 128.0 {
        WHITE
    } else {
        Color::rgb(174.0, 182.0, 192.0)
    };
    ui.element()
        .id(id)
        .width(fixed!(46.0))
        .height(fixed!(27.0))
        .corner_radius(99.0)
        .background_color(track_bg)
        .border(|b| {
            b.all(1).color(if !enabled {
                pal.line
            } else if on {
                TRANSPARENT
            } else {
                pal.line_strong
            })
        })
        .layout(|l| {
            l.direction(LeftToRight)
                .align(if on && enabled { Right } else { Left }, CenterY)
                .padding(2)
        })
        .children(|ui| {
            if enabled && ui.just_pressed() {
                clicked = true;
            }
            ui.element()
                .width(fixed!(21.0))
                .height(fixed!(21.0))
                .corner_radius(99.0)
                .background_color(knob_bg)
                .empty();
        });
    clicked
}

/// A horizontal slider. Returns Some(new value) while dragging.
///
/// Ply has no range widget, so this is a track the pointer is projected onto:
/// on press or drag, the x offset within the track maps back to the value.
pub fn slider(
    ui: &mut Ui2,
    pal: &Palette,
    id: &'static str,
    value: i64,
    min: i64,
    max: i64,
    step: i64,
) -> Option<i64> {
    slider_enabled(ui, pal, id, value, min..=max, step, true)
}

pub fn slider_enabled(
    ui: &mut Ui2,
    pal: &Palette,
    id: &'static str,
    value: i64,
    range: std::ops::RangeInclusive<i64>,
    step: i64,
    enabled: bool,
) -> Option<i64> {
    slider_with_tick(ui, pal, id, value, range, step, enabled, None)
}

pub fn slider_with_tick(
    ui: &mut Ui2,
    pal: &Palette,
    id: &'static str,
    value: i64,
    range: std::ops::RangeInclusive<i64>,
    step: i64,
    enabled: bool,
    default_tick: Option<f32>,
) -> Option<i64> {
    let (min, max) = range.into_inner();
    let track_fill = if enabled {
        pal.accent
    } else {
        Palette::mix(pal.muted, 40.0, pal.surface)
    };
    let knob_fill = if enabled {
        pal.accent
    } else {
        Palette::mix(pal.muted, 65.0, pal.surface)
    };
    let mut out = None;
    let frac = ((value - min) as f32 / (max - min).max(1) as f32).clamp(0.0, 1.0);
    let active = enabled && ui.is_pressed(id);

    // Pointer x within the track, resolved from last frame's geometry.
    if active {
        if let Some(bb) = ui.bounding_box(id) {
            // mouse_position() is in the same logical space as screen_width(),
            // which is what Ply lays out in — no DPI conversion needed.
            let t = ((mouse_position().0 - bb.x) / bb.width.max(1.0)).clamp(0.0, 1.0);
            let raw = min as f32 + t * (max - min) as f32;
            let snapped = (raw / step as f32).round() as i64 * step;
            let snapped = snapped.clamp(min, max);
            if snapped != value {
                out = Some(snapped);
            }
        }
    }

    let tick_x = default_tick.and_then(|t| {
        ui.bounding_box(id)
            .map(|bb| ((bb.width * t.clamp(0.0, 1.0) - 7.0).max(6.0) - 1.0).round())
    });

    ui.element()
        .id(id)
        .width(grow!())
        .height(fixed!(22.0))
        .layout(|l| l.direction(LeftToRight).align(Left, CenterY))
        .children(|ui| {
            // Track.
            ui.element()
                .width(grow!())
                .height(fixed!(4.0))
                .corner_radius(2.0)
                .background_color(if enabled {
                    pal.track
                } else {
                    Palette::mix(pal.track, 55.0, pal.surface)
                })
                .layout(|l| l.direction(LeftToRight).align(Left, CenterY))
                .children(|ui| {
                    if let Some(tx) = tick_x {
                        // Crisp top/bottom reference ticks above picker_panel (z_index 101)
                        // so the 1.00x default mark stays visible even beneath the 14px knob.
                        for y_off in [0.0_f32, 18.0_f32] {
                            ui.element()
                                .width(fixed!(2.0))
                                .height(fixed!(4.0))
                                .corner_radius(1.0)
                                .floating(|f| {
                                    f.attach_id(id)
                                        .offset((tx, y_off))
                                        .z_index(102)
                                        .passthrough()
                                })
                                .background_color(if enabled {
                                    pal.muted
                                } else {
                                    pal.line
                                })
                                .empty();
                        }
                    }
                    // Filled portion.
                    ui.element()
                        .width(Sizing::Percent(frac.max(0.001)))
                        .height(fixed!(4.0))
                        .corner_radius(2.0)
                        .background_color(track_fill)
                        .layout(|l| l.direction(LeftToRight).align(Right, CenterY))
                        .children(|ui| {
                            // Knob rides the end of the fill; keep a circular thumb when disabled.
                            ui.element()
                                .width(fixed!(14.0))
                                .height(fixed!(14.0))
                                .corner_radius(7.0)
                                .background_color(knob_fill)
                                .border(|b| {
                                    b.all(1).color(if enabled {
                                        TRANSPARENT
                                    } else {
                                        pal.line_strong
                                    })
                                })
                                .empty();
                        });
                });
        });
    out
}

/// One key of a shortcut, e.g. `Ctrl` or `C`.
pub fn keycap(ui: &mut Ui2, pal: &Palette, label: &str) {
    ui.element()
        .height(fixed!(22.0))
        .corner_radius(6.0)
        .background_color(pal.keycap)
        .border(|b| b.all(1).color(pal.line_strong))
        .layout(|l| l.align(CenterX, CenterY).padding((0, 6, 0, 6)))
        .children(|ui| {
            ui.text(label, |t| {
                t.font(&fonts::MONO_SEMIBOLD)
                    .font_size(px(11.5))
                    .color(pal.text)
            });
        });
}

/// The "Mouse is disconnected / No device" card on the Device tab.
pub fn asleep_card(
    ui: &mut Ui2,
    pal: &Palette,
    device: &crate::hidpp::device::DeviceStatus,
    open_controls: &mut bool,
) {
    let heading_text = if let Some(name) = device.name.as_deref() {
        let short = name
            .strip_prefix("Wireless Mouse ")
            .filter(|s| !s.is_empty())
            .unwrap_or(name);
        format!("{short} is disconnected")
    } else {
        "No supported Logitech mouse detected".to_owned()
    };
    let instruction = if device.name.is_some() {
        "Wake or reconnect your mouse over Bluetooth or its receiver — Mushak reconnects automatically. Saved mappings stay editable."
    } else {
        "Turn on a supported Logitech HID++ mouse (such as MX Master) or plug in its receiver — Mushak connects automatically. Standard mappings stay editable offline."
    };
    let hovered = ui.pointer_over("offline_mappings");
    card(ui, pal)
        .layout(|l| {
            l.direction(LeftToRight)
                .align(Left, CenterY)
                .gap(18)
                .padding((20, 22, 20, 22))
        })
        .children(|ui| {
            ui.element()
                .width(fixed!(50.0))
                .height(fixed!(50.0))
                .corner_radius(12.0)
                .background_color(pal.s2)
                .layout(|l| l.align(CenterX, CenterY))
                .children(|ui| icon(ui, &icons::ASLEEP, 26.0, pal.muted));
            ui.element()
                .width(grow!(0.0))
                .height(fit!())
                .layout(|l| l.direction(TopToBottom).gap(5))
                .children(|ui| {
                    ui.text(&heading_text, |t| {
                        t.font(&fonts::DISPLAY_BOLD).font_size(20).color(pal.text)
                    });
                    ui.text(instruction, |t| {
                        t.font(&fonts::SANS)
                            .font_size(14)
                            .line_height(20)
                            .color(pal.muted)
                    });
                });
            ui.element()
                .id("offline_mappings")
                .width(fit!())
                .height(fixed!(36.0))
                .corner_radius(8.0)
                .background_color(if hovered { pal.s2 } else { pal.win })
                .border(|b| {
                    b.all(1)
                        .color(if hovered { pal.accent } else { pal.line_strong })
                })
                .accessibility(|a| a.button("Edit controls"))
                .layout(|l| {
                    l.direction(LeftToRight)
                        .align(Left, CenterY)
                        .gap(8)
                        .padding((0, 14, 0, 14))
                })
                .children(|ui| {
                    icon(
                        ui,
                        &icons::NAV_BUTTONS,
                        15.0,
                        if hovered { pal.accent } else { pal.muted },
                    );
                    ui.text("Edit controls", |t| {
                        t.font(&fonts::SANS_SEMIBOLD).font_size(13).color(pal.text)
                    });
                    if ui.just_pressed() {
                        *open_controls = true;
                    }
                });
        });
}

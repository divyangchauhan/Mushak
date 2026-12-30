//! Profiles section: manage per-application profiles.
//!
//! Config keeps the default profile separate from the list; the design shows it
//! after application profiles because it is the fallback.

use super::widgets::{self, Ui2};
use super::{fonts, icons, App};
use crate::config::Profile;
use ply_engine::prelude::*;
use std::time::{Duration, Instant};

pub fn section(ui: &mut Ui2, app: &mut App) {
    let pal = app.pal;
    let mut add = false;
    let mut extend_pick = false;
    let mut delete: Option<usize> = None;
    let mut move_up: Option<usize> = None;
    let mut move_down: Option<usize> = None;
    let mut remove_match: Option<(usize, usize)> = None;
    let mut pick_for: Option<usize> = None;

    let picking = app.pick_target_index();
    let secs_left = app.pick_seconds_left();
    let mut cancel_pick = false;
    ui.element()
        .width(grow!())
        .height(fit!())
        .layout(|l| l.direction(LeftToRight).align(Left, Top).gap(16))
        .children(|ui| {
            ui.element().width(grow!()).height(fit!()).children(|ui| {
                widgets::heading(
                    ui,
                    &pal,
                    "Profiles",
                    if app.draft.profiles.is_empty() {
                        "Add a profile to customize buttons and gestures for an app."
                    } else {
                        "Mushak uses the first profile that matches the active app."
                    },
                );
            });
            // Keep Add profile visually secondary during inline rename (so Save name owns
            // primary Marigold emphasis) and disabled only during an active window pick,
            // matching sibling card actions consistently.
            let add_enabled = picking.is_none();
            let add_primary = add_enabled && app.renaming_profile.is_none();
            let hovered = add_enabled && ui.pointer_over("btn_addprofile");
            ui.element()
                .id("btn_addprofile")
                .width(fit!())
                .height(fixed!(38.0))
                .corner_radius(10.0)
                .background_color(if !add_enabled {
                    pal.surface
                } else if add_primary {
                    if hovered {
                        super::theme::Palette::mix(super::theme::WHITE, 6.0, pal.accent)
                    } else {
                        pal.accent
                    }
                } else if hovered {
                    pal.s2
                } else {
                    pal.surface
                })
                .border(|b| {
                    b.all(1).color(if add_primary {
                        super::theme::TRANSPARENT
                    } else if !add_enabled {
                        pal.line
                    } else if hovered {
                        pal.accent
                    } else {
                        pal.line_strong
                    })
                })
                .layout(|l| {
                    l.direction(LeftToRight)
                        .align(Left, CenterY)
                        .gap(7)
                        .padding((0, 14, 0, 14))
                })
                .children(|ui| {
                    if add_enabled && ui.just_pressed() {
                        add = true;
                    }
                    widgets::icon(
                        ui,
                        &icons::PLUS,
                        15.0,
                        if add_primary {
                            pal.accent_ink
                        } else if add_enabled {
                            pal.text
                        } else {
                            pal.faint
                        },
                    );
                    ui.text("Add profile", |t| {
                        t.font(if add_primary {
                            &fonts::SANS_BOLD
                        } else if add_enabled {
                            &fonts::SANS_SEMIBOLD
                        } else {
                            &fonts::SANS_MEDIUM
                        })
                        .font_size(13)
                        .color(if add_primary {
                            pal.accent_ink
                        } else if add_enabled {
                            pal.text
                        } else {
                            pal.faint
                        })
                    });
                });
        });

    ui.element().width(grow!()).height(fixed!(22.0)).empty();

    // Row 0 is the default profile; 1.. are the app profiles.
    let names = app.profile_names();
    let count = names.len();
    let matches: Vec<Vec<String>> = (0..count)
        .map(|i| {
            app.profile_at(i)
                .map(|p| p.match_processes.clone())
                .unwrap_or_default()
        })
        .collect();
    ui.element()
        .width(grow!())
        .height(fit!())
        .layout(|l| l.direction(TopToBottom).gap(10))
        .children(|ui| {
            for i in (1..count).chain(std::iter::once(0)) {
                let locked = i == 0;
                widgets::card(ui, &pal)
                    .layout(|l| l.direction(TopToBottom).padding((15, 17, 15, 17)))
                    .children(|ui| {
                        // Header: consistent letter avatar, name + priority badge, Edit controls & management actions.
                        ui.element()
                            .width(grow!())
                            .height(fit!())
                            .layout(|l| l.direction(LeftToRight).align(Left, CenterY).gap(10))
                            .children(|ui| {
                                // Live-update the avatar letter while renaming this profile.
                                let initial_source = if app.renaming_profile == Some(i) {
                                    let live = ui.get_text_value("profile_name_input").trim().to_owned();
                                    if live.is_empty() {
                                        names[i].clone()
                                    } else {
                                        live
                                    }
                                } else {
                                    names[i].clone()
                                };
                                let initial = initial_source
                                    .chars()
                                    .next()
                                    .unwrap_or('?')
                                    .to_uppercase()
                                    .to_string();
                                let is_active_live = app.device_view.device.connected
                                    && !app.device_view.paused
                                    && app
                                        .device_view
                                        .active_profile
                                        .as_deref()
                                        .is_some_and(|a| a.eq_ignore_ascii_case(&names[i]));
                                ui.element()
                                    .width(fixed!(30.0))
                                    .height(fixed!(30.0))
                                    .corner_radius(8.0)
                                    .background_color(if locked {
                                        pal.s2
                                    } else {
                                        super::theme::Palette::mix(pal.accent, 18.0, pal.surface)
                                    })
                                    .layout(|l| l.align(CenterX, CenterY))
                                    .children(|ui| {
                                        if locked {
                                            widgets::icon(ui, &icons::GLOBE, 15.0, pal.muted);
                                        } else {
                                            ui.text(&initial, |t| {
                                                t.font(&fonts::DISPLAY_BOLD)
                                                    .font_size(14)
                                                    .color(pal.accent)
                                            });
                                        }
                                    });
                                if app.renaming_profile == Some(i) {
                                    profile_name_editor(ui, app, i, count);
                                    return;
                                }
                                let actions_enabled = picking.is_none();
                                let name_id: Id = ("rename_profile", i as u32).into();
                                let name_hov =
                                    !locked && actions_enabled && ui.pointer_over(name_id.clone());
                                ui.element()
                                    .id(name_id)
                                    .width(grow!(0.0))
                                    .height(fit!(34.0))
                                    .layout(|l| {
                                        if locked {
                                            l.direction(TopToBottom).gap(2).align(Left, CenterY)
                                        } else {
                                            l.direction(LeftToRight).gap(8).align(Left, CenterY)
                                        }
                                    })
                                    .accessibility(|a| {
                                        if locked {
                                            a.static_text(&names[i])
                                        } else {
                                            a.button(&format!("Rename {}", names[i]))
                                        }
                                    })
                                    .children(|ui| {
                                        if locked {
                                            ui.element()
                                                .width(fit!())
                                                .height(fit!())
                                                .layout(|l| {
                                                    l.direction(LeftToRight)
                                                        .align(Left, CenterY)
                                                        .gap(8)
                                                })
                                                .children(|ui| {
                                                    ui.text(&names[i], |t| {
                                                        t.font(&fonts::DISPLAY_BOLD)
                                                            .font_size(widgets::px(15.0))
                                                            .color(pal.text)
                                                    });
                                                    if is_active_live && screen_width() >= 840.0 {
                                                        active_now_pill(ui, &pal);
                                                    }
                                                });
                                            ui.text("Fallback for all other apps", |t| {
                                                t.font(&fonts::SANS)
                                                    .font_size(12)
                                                    .color(pal.muted)
                                            });
                                        } else {
                                            ui.text(&names[i], |t| {
                                                t.font(&fonts::DISPLAY_BOLD)
                                                    .font_size(widgets::px(15.0))
                                                    .color(pal.text)
                                            });
                                            if is_active_live && screen_width() >= 840.0 {
                                                active_now_pill(ui, &pal);
                                            }
                                            if screen_width() >= 840.0 {
                                                let disabled_ink = pal.faint;
                                                let idle_ink = super::theme::Palette::mix(
                                                    pal.text,
                                                    78.0,
                                                    pal.muted,
                                                );
                                                ui.element()
                                                    .height(fixed!(24.0))
                                                    .corner_radius(6.0)
                                                    .background_color(if name_hov {
                                                        pal.s2
                                                    } else {
                                                        super::theme::TRANSPARENT
                                                    })
                                                    .border(|b| {
                                                        b.all(1).color(if name_hov {
                                                            pal.accent
                                                        } else {
                                                            super::theme::TRANSPARENT
                                                        })
                                                    })
                                                    .layout(|l| {
                                                        l.direction(LeftToRight)
                                                            .align(CenterX, CenterY)
                                                            .gap(5)
                                                            .padding((0, 7, 0, 6))
                                                    })
                                                    .children(|ui| {
                                                        widgets::icon(
                                                            ui,
                                                            &icons::CAT_EDIT,
                                                            12.0,
                                                            if !actions_enabled {
                                                                disabled_ink
                                                            } else if name_hov {
                                                                pal.accent
                                                            } else {
                                                                idle_ink
                                                            },
                                                        );
                                                        ui.text("Rename", |t| {
                                                            t.font(&fonts::SANS_MEDIUM)
                                                                .font_size(12)
                                                                .color(if !actions_enabled {
                                                                    disabled_ink
                                                                } else if name_hov {
                                                                    pal.text
                                                                } else {
                                                                    idle_ink
                                                                })
                                                        });
                                                    });
                                            } else {
                                                widgets::icon(
                                                    ui,
                                                    &icons::CAT_EDIT,
                                                    14.0,
                                                    if !actions_enabled {
                                                        pal.faint
                                                    } else if name_hov {
                                                        pal.accent
                                                    } else {
                                                        pal.muted
                                                    },
                                                );
                                            }
                                            if actions_enabled && ui.just_pressed() {
                                                app.renaming_profile = Some(i);
                                                app.profile_name_error = None;
                                                ui.set_text_value("profile_name_input", &names[i]);
                                                ui.set_focus("profile_name_input");
                                                ui.set_selection(
                                                    "profile_name_input",
                                                    0,
                                                    names[i].chars().count(),
                                                );
                                            }
                                        }
                                    });
                                // Consistent top-right card action row: priority badge attached to
                                // ordering controls, then Edit controls, then a separated quiet Delete.
                                if !locked {
                                    if count > 2 {
                                        ui.element()
                                            .height(fixed!(22.0))
                                            .corner_radius(5.0)
                                            .background_color(super::theme::Palette::mix(
                                                pal.s2,
                                                55.0,
                                                pal.surface,
                                            ))
                                            .layout(|l| {
                                                l.align(CenterX, CenterY)
                                                    .padding((0, 7, 0, 7))
                                            })
                                            .children(|ui| {
                                                let rank_label = if screen_width() >= 840.0 {
                                                    format!("Priority {i}")
                                                } else {
                                                    format!("#{i}")
                                                };
                                                ui.text(&rank_label, |t| {
                                                    t.font(&fonts::MONO_SEMIBOLD)
                                                        .font_size(11)
                                                        .color(pal.muted)
                                                });
                                            });
                                    }
                                    if i > 1
                                        && profile_action(
                                            ui,
                                            app,
                                            ("p_up", i as u32),
                                            &icons::ARROW_UP,
                                            actions_enabled,
                                        )
                                    {
                                        move_up = Some(i);
                                    }
                                    if i + 1 < count
                                        && profile_action(
                                            ui,
                                            app,
                                            ("p_down", i as u32),
                                            &icons::ARROW_DOWN,
                                            actions_enabled,
                                        )
                                    {
                                        move_down = Some(i);
                                    }
                                }
                                edit_buttons_link(ui, app, i, actions_enabled);
                                if !locked {
                                    ui.element()
                                        .width(fixed!(1.0))
                                        .height(fixed!(18.0))
                                        .background_color(pal.line)
                                        .empty();
                                    if profile_action(
                                        ui,
                                        app,
                                        ("p_del", i as u32),
                                        &icons::TRASH,
                                        actions_enabled,
                                    ) {
                                        delete = Some(i);
                                    }
                                }
                            });

                        if app.renaming_profile == Some(i) {
                            if let Some(message) = app.profile_name_error {
                                ui.element().height(fixed!(6.0)).empty();
                                ui.text(message, |t| {
                                    t.font(&fonts::SANS_MEDIUM)
                                        .font_size(13)
                                        .color(pal.danger)
                                });
                            }
                        }
                        // The default profile matches nothing by definition.
                        if locked {
                            return;
                        }

                        ui.element().width(grow!()).height(fixed!(12.0)).empty();
                        ui.element()
                            .width(grow!())
                            .height(fixed!(1.0))
                            .background_color(pal.line)
                            .empty();
                        ui.element().width(grow!()).height(fixed!(11.0)).empty();
                        let waiting = picking == Some(i);
                        widgets::eyebrow(ui, &pal, "Apps using this profile");
                        ui.element().width(grow!()).height(fixed!(8.0)).empty();

                        ui.element()
                            .width(grow!())
                            .height(fit!())
                            .layout(|l| l.direction(LeftToRight).gap(7).wrap())
                            .children(|ui| {
                                for (j, m) in matches[i].iter().enumerate() {
                                    ui.element()
                                        .height(fixed!(28.0))
                                        .corner_radius(8.0)
                                        .background_color(pal.s2)
                                        .border(|b| b.all(1).color(pal.line))
                                        .layout(|l| {
                                            l.direction(LeftToRight)
                                                .align(Left, CenterY)
                                                .gap(6)
                                                .padding((0, 6, 0, 10))
                                        })
                                        .children(|ui| {
                                            ui.text(m, |t| {
                                                t.font(&fonts::MONO_MEDIUM)
                                                    .font_size(12)
                                                    .color(pal.text)
                                            });
                                            let can_remove = picking.is_none();
                                            let id: Id = ("m_del", (i * 100 + j) as u32).into();
                                            let hov = can_remove && ui.pointer_over(id.clone());
                                            ui.element()
                                                .id(id)
                                                .width(fixed!(18.0))
                                                .height(fixed!(18.0))
                                                .corner_radius(4.0)
                                                .accessibility(|a| {
                                                    a.button(&format!("Remove {m} from profile"))
                                                })
                                                .background_color(if hov {
                                                    pal.danger
                                                } else if can_remove {
                                                    super::theme::Palette::mix(
                                                        pal.win,
                                                        60.0,
                                                        pal.s2,
                                                    )
                                                } else {
                                                    super::theme::TRANSPARENT
                                                })
                                                .layout(|l| l.align(CenterX, CenterY))
                                                .children(|ui| {
                                                    if can_remove && ui.just_pressed() {
                                                        remove_match = Some((i, j));
                                                    }
                                                    widgets::icon(
                                                        ui,
                                                        &icons::CLOSE_SMALL,
                                                        11.0,
                                                        if !can_remove {
                                                            pal.faint
                                                        } else if hov {
                                                            super::theme::WHITE
                                                        } else {
                                                            pal.muted
                                                        },
                                                    );
                                                });
                                        });
                                }

                                if !waiting {
                                    let id: Id = ("p_pick", i as u32).into();
                                    let hov = ui.pointer_over(id.clone());
                                    ui.element()
                                        .id(id)
                                        .height(fixed!(28.0))
                                        .corner_radius(8.0)
                                        .background_color(if hov {
                                            pal.s2
                                        } else {
                                            super::theme::TRANSPARENT
                                        })
                                        .border(|b| {
                                            b.all(1).color(if hov {
                                                pal.accent
                                            } else {
                                                pal.line_strong
                                            })
                                        })
                                        .layout(|l| {
                                            l.direction(LeftToRight)
                                                .align(Left, CenterY)
                                                .gap(6)
                                                .padding((0, 11, 0, 11))
                                        })
                                        .children(|ui| {
                                            if ui.just_pressed() {
                                                pick_for = Some(i);
                                            }
                                            widgets::icon(
                                                ui,
                                                &icons::TARGET,
                                                13.0,
                                                if hov { pal.accent } else { pal.muted },
                                            );
                                            ui.text("Pick a window", |t| {
                                                t.font(&fonts::SANS_SEMIBOLD)
                                                    .font_size(12)
                                                    .color(if hov { pal.accent } else { pal.text })
                                            });
                                        });
                                    if i == 1 && screen_width() >= 840.0 {
                                        ui.element()
                                            .height(fixed!(28.0))
                                            .layout(|l| {
                                                l.align(Left, CenterY).padding((0, 0, 0, 4))
                                            })
                                            .children(|ui| {
                                                ui.text(
                                                    "Starts a 6s timer \u{2014} switch to the app to link it.",
                                                    |t| {
                                                        t.font(&fonts::SANS)
                                                            .font_size(12)
                                                            .color(pal.muted)
                                                    },
                                                );
                                            });
                                    }
                                }
                            });

                        // Active window-capture strip separated cleanly from matched apps.
                        if waiting {
                            ui.element().width(grow!()).height(fixed!(10.0)).empty();
                            ui.element()
                                .width(grow!())
                                .height(fit!())
                                .corner_radius(9.0)
                                .background_color(super::theme::Palette::mix(
                                    pal.accent,
                                    10.0,
                                    pal.win,
                                ))
                                .border(|b| {
                                    b.all(1).color(super::theme::Palette::mix(
                                        pal.accent,
                                        38.0,
                                        pal.win,
                                    ))
                                })
                                .layout(|l| {
                                    l.direction(LeftToRight)
                                        .align(Left, CenterY)
                                        .gap(10)
                                        .padding((8, 12, 8, 10))
                                })
                                .children(|ui| {
                                    ui.element()
                                        .width(fixed!(42.0))
                                        .height(fixed!(26.0))
                                        .corner_radius(6.0)
                                        .background_color(pal.accent)
                                        .layout(|l| l.align(CenterX, CenterY))
                                        .children(|ui| {
                                            ui.text(&format!("{secs_left}s"), |t| {
                                                t.font(&fonts::MONO_BOLD)
                                                    .font_size(14)
                                                    .color(pal.accent_ink)
                                            });
                                        });
                                    ui.element().width(grow!(0.0)).height(fit!()).children(|ui| {
                                        ui.text(
                                            "Switch to the app and keep it focused until the timer ends.",
                                            |t| {
                                                t.font(&fonts::SANS_MEDIUM)
                                                    .font_size(13)
                                                    .line_height(18)
                                                    .color(pal.text)
                                            },
                                        );
                                    });
                                    let ext_hov = ui.pointer_over("extend_window_pick");
                                    ui.element()
                                        .id("extend_window_pick")
                                        .height(fixed!(28.0))
                                        .corner_radius(7.0)
                                        .background_color(if ext_hov { pal.s2 } else { pal.surface })
                                        .border(|b| {
                                            b.all(1).color(if ext_hov {
                                                pal.accent
                                            } else {
                                                pal.line_strong
                                            })
                                        })
                                        .accessibility(|a| a.button("Extend timer by 6 seconds"))
                                        .layout(|l| {
                                            l.align(CenterX, CenterY).padding((0, 10, 0, 10))
                                        })
                                        .children(|ui| {
                                            ui.text("Add 6s", |t| {
                                                t.font(&fonts::SANS_SEMIBOLD)
                                                    .font_size(12)
                                                    .color(pal.text)
                                            });
                                            if ui.just_pressed() {
                                                extend_pick = true;
                                            }
                                        });
                                    let can_hov = ui.pointer_over("cancel_window_pick");
                                    ui.element()
                                        .id("cancel_window_pick")
                                        .height(fixed!(28.0))
                                        .corner_radius(7.0)
                                        .background_color(if can_hov {
                                            pal.s2
                                        } else {
                                            super::theme::TRANSPARENT
                                        })
                                        .border(|b| b.all(1).color(pal.line_strong))
                                        .accessibility(|a| a.button("Cancel window pick"))
                                        .layout(|l| {
                                            l.align(CenterX, CenterY).padding((0, 12, 0, 12))
                                        })
                                        .children(|ui| {
                                            ui.text("Cancel", |t| {
                                                t.font(&fonts::SANS_MEDIUM)
                                                    .font_size(12)
                                                    .color(pal.text)
                                            });
                                            if ui.just_pressed() {
                                                cancel_pick = true;
                                            }
                                        });
                                });
                        }
                    });
            }
        });

    if extend_pick {
        if let Some(deadline) = &mut app.pick_deadline {
            *deadline += Duration::from_secs(6);
        }
    }
    if cancel_pick {
        app.pick_deadline = None;
    }
    if add {
        app.draft.profiles.push(Profile {
            name: "New profile".to_string(),
            match_processes: Vec::new(),
            buttons: Default::default(),
            gestures: None,
        });
        app.commit_config();
    }
    if let Some(i) = delete {
        if i > 0 {
            if app.renaming_profile == Some(i) {
                app.renaming_profile = None;
            }
            app.draft.profiles.remove(i - 1);
            if app.pick_target == i {
                app.pick_deadline = None;
            }
            for index in [&mut app.selected_profile, &mut app.pick_target]
                .into_iter()
                .chain(app.renaming_profile.iter_mut())
            {
                if *index == i {
                    *index = 0;
                } else if *index > i {
                    *index -= 1;
                }
            }
            app.commit_config();
        }
    }
    let reorder = move_up
        .map(|i| (i, i - 1))
        .or_else(|| move_down.map(|i| (i, i + 1)));
    if let Some((from, to)) = reorder {
        app.draft.profiles.swap(from - 1, to - 1);
        for index in [&mut app.selected_profile, &mut app.pick_target]
            .into_iter()
            .chain(app.renaming_profile.iter_mut())
        {
            if *index == from {
                *index = to;
            } else if *index == to {
                *index = from;
            }
        }
        app.commit_config();
    }
    if let Some((i, j)) = remove_match {
        if let Some(p) = app.profile_at_mut(i) {
            if j < p.match_processes.len() {
                p.match_processes.remove(j);
                app.commit_config();
            }
        }
    }
    if let Some(i) = pick_for {
        app.pick_target = i;
        app.pick_deadline = Some(Instant::now() + Duration::from_secs(6));
    }
}

fn edit_buttons_link(ui: &mut Ui2, app: &mut App, index: usize, enabled: bool) {
    if !super::Section::Buttons.available(&app.device_view.device) {
        return;
    }
    let pal = app.pal;
    let id: Id = ("profile_buttons", index as u32).into();
    let hov = enabled && ui.pointer_over(id.clone());
    let compact = screen_width() < 840.0;
    ui.element()
        .id(id)
        .height(fixed!(32.0))
        .corner_radius(7.0)
        .background_color(if !enabled {
            pal.surface
        } else if hov {
            pal.s2
        } else {
            pal.win
        })
        .border(|b| {
            b.all(1).color(if hov {
                pal.accent
            } else if enabled {
                pal.line_strong
            } else {
                pal.line
            })
        })
        .accessibility(|a| a.button("Edit controls"))
        .layout(|l| {
            l.direction(LeftToRight)
                .align(Left, CenterY)
                .gap(6)
                .padding((0, 10, 0, 10))
        })
        .children(|ui| {
            widgets::icon(
                ui,
                &icons::NAV_BUTTONS,
                14.0,
                if !enabled {
                    pal.faint
                } else if hov {
                    pal.accent
                } else {
                    pal.muted
                },
            );
            ui.text(if compact { "Controls" } else { "Edit controls" }, |t| {
                t.font(&fonts::SANS_SEMIBOLD)
                    .font_size(12)
                    .color(if enabled { pal.text } else { pal.faint })
            });
            if enabled && ui.just_pressed() {
                app.selected_profile = index;
                app.section = super::Section::Buttons;
                app.profile_menu_open = false;
                ui.set_scroll_position("settings_content", (0.0, 0.0));
            }
        });
}

fn active_now_pill(ui: &mut Ui2, pal: &super::theme::Palette) {
    ui.element()
        .height(fixed!(20.0))
        .corner_radius(5.0)
        .background_color(super::theme::Palette::mix(pal.good, 12.0, pal.surface))
        .border(|b| {
            b.all(1)
                .color(super::theme::Palette::mix(pal.good, 34.0, pal.surface))
        })
        .layout(|l| {
            l.direction(LeftToRight)
                .align(CenterX, CenterY)
                .gap(5)
                .padding((0, 7, 0, 7))
        })
        .children(|ui| {
            ui.element()
                .width(fixed!(6.0))
                .height(fixed!(6.0))
                .corner_radius(3.0)
                .background_color(pal.good)
                .empty();
            ui.text("Active now", |t| {
                t.font(&fonts::SANS_SEMIBOLD).font_size(11).color(pal.text)
            });
        });
}

fn profile_name_editor(ui: &mut Ui2, app: &mut App, index: usize, count: usize) {
    let pal = app.pal;
    ui.element()
        .width(grow!())
        .height(fixed!(34.0))
        .corner_radius(6.0)
        .background_color(pal.win)
        .border(|b| b.all(1).color(pal.accent))
        .layout(|l| l.align(Left, CenterY).padding((0, 8, 0, 8)))
        .children(|ui| {
            ui.element()
                .id("profile_name_input")
                .width(grow!())
                .height(fixed!(26.0))
                .text_input(|t| {
                    t.font(&fonts::SANS_SEMIBOLD)
                        .font_size(14)
                        .placeholder("Profile name")
                        .text_color(pal.text)
                        .cursor_color(pal.accent)
                })
                .empty();
        });
    if count > 2 {
        ui.element()
            .height(fixed!(22.0))
            .corner_radius(5.0)
            .background_color(super::theme::Palette::mix(pal.s2, 55.0, pal.surface))
            .layout(|l| l.align(CenterX, CenterY).padding((0, 7, 0, 7)))
            .children(|ui| {
                let rank_label = if screen_width() >= 840.0 {
                    format!("Priority {index}")
                } else {
                    format!("#{index}")
                };
                ui.text(&rank_label, |t| {
                    t.font(&fonts::MONO_SEMIBOLD).font_size(11).color(pal.muted)
                });
            });
    }
    let cancel = profile_action(
        ui,
        app,
        ("cancel_profile_name", index as u32),
        &icons::CLOSE_SMALL,
        true,
    );
    let save = profile_action(
        ui,
        app,
        ("save_profile_name", index as u32),
        &icons::CHECK,
        true,
    );
    if cancel || is_key_pressed(KeyCode::Escape) {
        app.renaming_profile = None;
        app.profile_name_error = None;
        ui.clear_focus();
    } else if save || is_key_pressed(KeyCode::Enter) {
        let value = ui.get_text_value("profile_name_input").trim().to_owned();
        if value.is_empty() || value.chars().any(char::is_control) {
            app.profile_name_error = Some("Enter a profile name on one line.");
            return;
        }
        let previous = std::mem::replace(&mut app.draft.profiles[index - 1].name, value);
        if app.commit_config() {
            app.renaming_profile = None;
            app.profile_name_error = None;
            ui.clear_focus();
        } else {
            app.draft.profiles[index - 1].name = previous;
            app.profile_name_error = Some("Could not save the name. Try again.");
        }
    }
}

/// A labeled profile command.
fn profile_action(
    ui: &mut Ui2,
    app: &App,
    id: (&'static str, u32),
    glyph: &'static GraphicAsset,
    enabled: bool,
) -> bool {
    let pal = app.pal;
    let label = match id.0 {
        "save_profile_name" => "Save name",
        "cancel_profile_name" => "Cancel",
        "p_up" => "Move up",
        "p_down" => "Move down",
        _ => "Delete profile",
    };
    let visible_label = if screen_width() < 840.0 {
        match id.0 {
            "p_up" => "Up",
            "p_down" => "Down",
            "p_del" => "Delete",
            _ => label,
        }
    } else {
        match id.0 {
            "p_del" => "Delete",
            _ => label,
        }
    };
    let destructive = id.0 == "p_del";
    let primary = id.0 == "save_profile_name";
    let cancel = id.0 == "cancel_profile_name";
    let show_icon = !(primary || cancel);
    let ink = if !enabled {
        if destructive {
            super::theme::Palette::mix(pal.danger, 48.0, pal.muted)
        } else {
            pal.faint
        }
    } else if destructive {
        match app.prefs.theme {
            super::Theme::Dark => Color::rgb(250.0, 162.0, 148.0),
            super::Theme::Light => super::theme::Palette::mix(pal.danger, 82.0, pal.muted),
        }
    } else if primary {
        pal.accent_ink
    } else {
        pal.text
    };
    let id: Id = id.into();
    let mut clicked = false;
    let hov = enabled && ui.pointer_over(id.clone());
    ui.element()
        .id(id)
        .width(fit!())
        .accessibility(|a| a.button(label))
        .height(fixed!(32.0))
        .corner_radius(7.0)
        .background_color(if !enabled {
            if destructive {
                super::theme::TRANSPARENT
            } else {
                pal.win
            }
        } else if destructive {
            if hov {
                super::theme::Palette::mix(pal.danger, 16.0, pal.surface)
            } else {
                super::theme::TRANSPARENT
            }
        } else if primary {
            pal.accent
        } else if cancel {
            if hov {
                pal.s2
            } else {
                super::theme::TRANSPARENT
            }
        } else if hov {
            pal.s2
        } else {
            pal.win
        })
        .border(|b| {
            b.all(1).color(if !enabled {
                if destructive {
                    super::theme::TRANSPARENT
                } else {
                    pal.line
                }
            } else if destructive {
                if hov {
                    pal.danger
                } else {
                    super::theme::TRANSPARENT
                }
            } else if primary {
                super::theme::TRANSPARENT
            } else {
                pal.line_strong
            })
        })
        .layout(|l| {
            l.direction(LeftToRight)
                .align(CenterX, CenterY)
                .gap(5)
                .padding((0, if show_icon { 9 } else { 13 }, 0, if show_icon { 9 } else { 13 }))
        })
        .children(|ui| {
            if enabled && ui.just_pressed() {
                clicked = true;
            }
            if show_icon {
                widgets::icon(ui, glyph, 13.0, ink);
            }
            ui.text(visible_label, |t| {
                t.font(if primary {
                    &fonts::SANS_BOLD
                } else if destructive && enabled {
                    &fonts::SANS_SEMIBOLD
                } else {
                    &fonts::SANS_MEDIUM
                })
                .font_size(12)
                .color(ink)
            });
        });
    clicked
}

use crate::{
    app::{Command, Controller},
    palette::Mode,
    preferences::{
        DateFormat, Density, Perspective, Preferences, Provider, Theme, ThinkingLevel, Tone,
    },
    style::*,
};
use chrono::NaiveDate;
use nsh_core::{AccessibilityState, Checked, geometry::Axis, prelude::*};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsTab {
    Appearance,
    Dates,
    Summaries,
}

fn caption(title: &str) -> Text {
    label(title.to_owned(), 14., colors().text).font_weight(FontWeight::SEMIBOLD)
}

fn option(title: &str, active: bool, action: impl Fn() + 'static) -> View {
    let ui = colors();
    button(title.to_owned(), action)
        .accessibility_state(AccessibilityState {
            selected: active,
            ..Default::default()
        })
        .flex_1()
        .min_w(px(0.))
        .h(px(33.))
        .when(active, |s| {
            s.bg(rgb(ui.highlight)).hover(|s| s.bg(rgb(ui.highlight)))
        })
        .child(
            label(
                title.to_owned(),
                13.,
                if active { ui.accent } else { ui.secondary },
            )
            .font_weight(if active {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            }),
        )
}

fn setting_switch(title: &'static str, enabled: bool, action: impl Fn() + 'static) -> View {
    let ui = colors();
    button(title, action)
        .role(AccessibilityRole::Switch)
        .accessibility_state(AccessibilityState {
            checked: Some(if enabled {
                Checked::True
            } else {
                Checked::False
            }),
            ..Default::default()
        })
        .h(px(40.))
        .px(px(10.))
        .child(label(title, 13.5, ui.text))
        .child(spacer())
        .child(
            row()
                .w(px(36.))
                .h(px(21.))
                .p(px(3.))
                .rounded_full()
                .bg(rgb(if enabled { ui.accent } else { ui.quiet }))
                .when(enabled, |s| s.justify_end())
                .child(view().size(px(15.)).rounded_full().bg(rgb(ui.paper))),
        )
}

fn group() -> View {
    row()
        .bg(rgb(colors().panel))
        .p(px(3.))
        .gap(px(2.))
        .rounded(px(10.))
}

fn summary_picker<T: Copy + PartialEq + 'static>(
    id: &'static str,
    title: &'static str,
    choices: Vec<(T, &'static str)>,
    selected: T,
    change: impl Fn(T) + 'static,
) -> impl IntoElement {
    let ui = colors();
    let current = choices
        .iter()
        .find(|(value, _)| *value == selected)
        .map_or("", |(_, name)| *name);
    nsh_base::select()
        .test_id(id)
        .accessibility_label(title)
        .items(
            choices
                .iter()
                .map(|(_, name)| nsh_base::SelectItem::new(*name, *name))
                .collect::<Vec<_>>(),
        )
        .value(current)
        .on_change(move |value: &Option<SharedString>| {
            if let Some((choice, _)) = choices
                .iter()
                .find(|(_, name)| value.as_deref() == Some(*name))
            {
                change(*choice);
            }
        })
        .trigger(
            row()
                .h(px(40.))
                .px(px(12.))
                .gap(px(10.))
                .rounded(px(8.))
                .bg(rgb(ui.panel))
                .hover(|s| s.bg(rgb(ui.highlight)))
                .focus_visible(|s| s.outline(px(1.)).outline_color(rgb(ui.accent)))
                .cursor_pointer()
                .child(label(title, 13., ui.secondary))
                .child(
                    label(current, 13., ui.accent)
                        .flex_1()
                        .text_right()
                        .truncate(),
                )
                .child(Icon::Down.draw(14., ui.muted)),
        )
        .cover(false)
        .offset(px(4.))
        .margin(px(10.))
        .popup_style(|s| {
            s.bg(rgb(ui.surface))
                .rounded(px(10.))
                .border_1()
                .border_color(rgb(ui.line))
                .shadow_lg()
        })
        .list_style(|s| s.p(px(5.)).max_h(px(320.)))
        .item_class(format!("focus:bg-[#{:06x}]", ui.highlight))
        .item_style(|s| s.rounded(px(6.)))
        .render_item(move |item: &nsh_base::SelectEntry| {
            let chosen = item.title.as_ref() == current;
            row()
                .cursor_pointer()
                .h(px(36.))
                .px(px(10.))
                .child(label(
                    item.title.clone(),
                    13.,
                    if chosen { ui.accent } else { ui.text },
                ))
                .child(spacer())
                .when(chosen, |s| s.child(Icon::Check.draw(15., ui.accent)))
        })
}

impl Controller {
    pub fn settings(self) -> View {
        let renamed = signal(None::<usize>);
        let palette = move || self.theme.get().colors();
        let small = window().width.0 < 520.;
        let padding = px(if small { 14. } else { 22. });
        let close = element_ref();
        let panel = element_ref();
        if is_desktop() {
            spawn(async move {
                next_frame().await;
                close.focus();
            });
        }
        let tabs = nsh_base::tabs()
            .orientation(Axis::Horizontal)
            .accessibility_label("Settings sections")
            .flex_row()
            .flex_shrink_0()
            .mx(padding)
            .p(px(3.))
            .gap(px(2.))
            .rounded(px(10.))
            .bg(move || rgb(palette().panel))
            .when(!reduce_motion(), fade_colors)
            .children(
                [
                    (SettingsTab::Appearance, "Appearance"),
                    (SettingsTab::Dates, "Dates"),
                    (SettingsTab::Summaries, "Summaries"),
                ]
                .into_iter()
                .filter(|(tab, _)| is_desktop() || *tab != SettingsTab::Summaries)
                .map(|(tab, title)| {
                    let selected = move || self.settings_tab.get() == tab;
                    nsh_base::tab()
                        .test_id(&format!("settings-{title}"))
                        .selected(selected)
                        .on_press(move || {
                            if !selected() {
                                self.settings_tab.set(tab);
                                panel.scroll_to_offset(px(0.), false);
                            }
                        })
                        .flex_1()
                        .min_w(px(0.))
                        .h(px(36.))
                        .items_center()
                        .justify_center()
                        .rounded(px(7.))
                        .cursor_pointer()
                        .when(!reduce_motion(), fade_colors)
                        .hover(|s| s.bg(move || rgba(palette().hover)))
                        .selected_style(|s| s.bg(move || rgb(palette().highlight)))
                        .focus_visible(|s| {
                            s.outline(px(1.))
                                .outline_color(move || rgb(palette().accent))
                        })
                        .child(
                            text(title)
                                .text_size(px(13.))
                                .font_weight(FontWeight::MEDIUM)
                                .when(!reduce_motion(), fade_colors)
                                .text_color(move || {
                                    let ui = palette();
                                    rgb(if selected() { ui.accent } else { ui.secondary })
                                }),
                        )
                }),
            );
        view()
            .test_id("preferences")
            .bg(move || rgb(palette().surface))
            .when(!reduce_motion(), fade_colors)
            .flex_shrink_1()
            .child(
                row()
                    .h(px(58.))
                    .px(px(18.))
                    .gap(px(10.))
                    .flex_shrink_0()
                    .child(dynamic(move || Icon::Settings.draw(19., palette().accent)))
                    .child(
                        text("Settings")
                            .text_size(px(18.))
                            .text_color(move || rgb(palette().text))
                            .font_weight(FontWeight::SEMIBOLD)
                            .when(!reduce_motion(), fade_colors),
                    )
                    .child(spacer())
                    .child(dynamic(move || {
                        tool(Icon::Close, "Close settings", move || {
                            self.go(Command::Dismiss)
                        })
                        .element_ref(&close)
                        .test_id("close-settings")
                    })),
            )
            .child(tabs)
            .child(
                scroll()
                    .element_ref(&panel)
                    .role(AccessibilityRole::TabPanel)
                    .min_h(px(0.))
                    .flex_shrink_1()
                    .child(
                        when(
                            move || self.settings_tab.get() == SettingsTab::Appearance,
                            move || self.appearance_settings(small).p(padding),
                        )
                        .otherwise(move || {
                            dynamic(move || {
                                self.preferences_revision.get();
                                let tab = self.settings_tab.get();
                                self.data.with(|ws| {
                                    let prefs = &ws.library.preferences;
                                    match tab {
                                        SettingsTab::Appearance => None,
                                        SettingsTab::Dates => Some(
                                            self.date_settings(prefs, small, renamed).p(padding),
                                        ),
                                        SettingsTab::Summaries => {
                                            Some(self.summary_settings(prefs).p(padding))
                                        }
                                    }
                                })
                            })
                        }),
                    ),
            )
            .child(dynamic(move || {
                self.error
                    .get()
                    .map(|message| label(message, 13., palette().warm).p(px(14.)))
            }))
    }

    fn appearance_settings(self, small: bool) -> View {
        let gap = px(if small { 5. } else { 10. });
        let theme_card = |&(theme, title): &(Theme, &'static str)| {
            let palette = theme.colors();
            let active = move || self.theme.get() == theme;
            let preview = row()
                .w_full()
                .h(px(43.))
                .rounded(px(6.))
                .overflow_hidden()
                .bg(rgb(palette.paper))
                .child(
                    view()
                        .h_full()
                        .w(relative(0.3))
                        .bg(rgb(palette.panel))
                        .pt(px(8.))
                        .gap(px(5.))
                        .items_center()
                        .child(view().size(px(6.)).rounded_full().bg(rgb(palette.warm)))
                        .child(
                            view()
                                .w(relative(0.8))
                                .h(px(8.))
                                .rounded(px(2.))
                                .bg(rgb(palette.highlight)),
                        ),
                )
                .child(
                    view()
                        .flex_1()
                        .gap(px(4.))
                        .px(px(7.))
                        .child(
                            view()
                                .w(relative(0.58))
                                .h(px(4.))
                                .rounded_full()
                                .bg(rgb(palette.accent)),
                        )
                        .child(
                            view()
                                .w_full()
                                .h(px(2.))
                                .rounded_full()
                                .bg(rgb(palette.muted)),
                        )
                        .child(
                            view()
                                .w(relative(0.72))
                                .h(px(2.))
                                .rounded_full()
                                .bg(rgb(palette.muted)),
                        ),
                );
            button(title, move || {
                self.configure(|p| p.theme = theme);
            })
            .test_id(&format!("theme-{title}"))
            .flex_1()
            .flex_col()
            .h(px(80.))
            .gap(px(5.))
            .p(px(5.))
            .border_1()
            .border_color(move || {
                let ui = self.theme.get().colors();
                rgb(if active() { ui.accent } else { ui.line })
            })
            .bg(move || {
                if active() {
                    rgb(self.theme.get().colors().highlight)
                } else {
                    rgba(0)
                }
            })
            .child(preview)
            .child(
                text(title)
                    .text_size(px(12.5))
                    .when(!reduce_motion(), fade_colors)
                    .text_color(move || {
                        let ui = self.theme.get().colors();
                        rgb(if active() { ui.accent } else { ui.secondary })
                    }),
            )
        };
        let themes = [
            (Theme::Dusk, "Dusk"),
            (Theme::Aurora, "Aurora"),
            (Theme::Ember, "Ember"),
            (Theme::Linen, "Linen"),
            (Theme::Ocean, "Ocean"),
            (Theme::Forest, "Forest"),
            (Theme::Rose, "Rose"),
            (Theme::Frost, "Frost"),
        ];
        let themes = view().gap(gap).children(
            themes
                .chunks(4)
                .map(|chunk| row().gap(gap).children(chunk.iter().map(theme_card))),
        );
        view()
            .gap(px(10.))
            .child(dynamic(move || caption("Theme")))
            .child(themes)
            .child(dynamic(move || {
                self.preferences_revision.get();
                self.data
                    .with(|ws| self.sidebar_settings(&ws.library.preferences))
            }))
    }

    fn sidebar_settings(self, prefs: &Preferences) -> View {
        let density = group().children(
            [
                (Density::Compact, "Compact"),
                (Density::Default, "Default"),
                (Density::Roomy, "Roomy"),
            ]
            .into_iter()
            .map(|(mode, title)| {
                option(title, prefs.density == mode, move || {
                    self.configure(|p| p.density = mode);
                })
                .test_id(&format!("density-{title}"))
            }),
        );
        view()
            .gap(px(10.))
            .child(caption("Sidebar view").mt(px(6.)))
            .child(density)
            .when(is_desktop(), |s| {
                let enabled = prefs.auto_hide_sidebar;
                s.child(
                    setting_switch("Auto-hide sidebar", enabled, move || {
                        self.configure(|p| p.auto_hide_sidebar = !enabled);
                    })
                    .test_id("auto-hide-sidebar"),
                )
            })
    }

    fn date_settings(
        self,
        prefs: &Preferences,
        small: bool,
        renamed: Signal<Option<usize>>,
    ) -> View {
        let selected = prefs.date_format;
        let ui = colors();
        let example = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        let dates =
            view()
                .gap(px(4.))
                .children(
                    DateFormat::ALL
                        .chunks(if small { 2 } else { 4 })
                        .map(|formats| {
                            group().children(formats.iter().map(|&format| {
                                option(&format.format(example), selected == format, move || {
                                    if format != selected {
                                        renamed.set(None);
                                        self.configure(|p| p.date_format = format);
                                    }
                                })
                                .test_id(&format!("date-{format:?}"))
                            }))
                        }),
                );
        let enabled = prefs.previous_date_format.is_some();
        let description = match (renamed.get(), prefs.previous_date_format) {
            (Some(0), _) => "No notes use the previous format.".to_owned(),
            (Some(n), _) => format!("Renamed {}.", plural(n, "note")),
            (None, Some(previous)) => format!(
                "All projects · {} → {}",
                previous.format(example),
                prefs.date_format.format(example)
            ),
            (None, None) => "Choose a new format to rename existing daily notes.".to_owned(),
        };
        view()
            .gap(px(10.))
            .child(caption("Date format"))
            .child(dates)
            .child(label("Used for dates and new daily notes.", 12.5, ui.muted))
            .child(rule().my(px(4.)))
            .child(
                primary("Rename existing notes", Icon::Pen, move || {
                    renamed.set(self.rename_dates());
                })
                .test_id("rename-existing-notes")
                .disabled(move || !enabled)
                .disabled_style(|s| s.opacity(0.45)),
            )
            .child(label(description, 12.5, ui.muted))
    }

    fn summary_settings(self, prefs: &Preferences) -> View {
        let enabled = prefs.summaries_enabled;
        let settings = view().gap(px(10.)).child(
            setting_switch("Enable summaries", enabled, move || {
                self.configure(|p| p.summaries_enabled = !enabled);
            })
            .test_id("enable-summaries"),
        );
        if !enabled {
            return settings;
        }
        let ui = colors();
        let provider = prefs.provider;
        let model = prefs
            .models
            .get(&provider)
            .map_or("CLI default", String::as_str);
        let providers = [Provider::Omp, Provider::Claude, Provider::Codex];
        let mut levels = vec![
            (None, "CLI default"),
            (Some(ThinkingLevel::Low), "Low"),
            (Some(ThinkingLevel::Medium), "Medium"),
            (Some(ThinkingLevel::High), "High"),
            (Some(ThinkingLevel::XHigh), "Extra high"),
            (Some(ThinkingLevel::Max), "Max"),
        ];
        if provider == Provider::Omp {
            levels.splice(
                1..1,
                [
                    (Some(ThinkingLevel::Off), "Off"),
                    (Some(ThinkingLevel::Minimal), "Minimal"),
                ],
            );
        }
        let tones = vec![
            (Tone::Concise, "Concise"),
            (Tone::Optimistic, "Optimistic"),
            (Tone::Neutral, "Neutral"),
            (Tone::Professional, "Professional"),
            (Tone::Casual, "Casual"),
            (Tone::Empathetic, "Empathetic"),
        ];
        let perspectives = vec![
            (Perspective::FirstPerson, "First-person"),
            (Perspective::ThirdPerson, "Third-person"),
            (Perspective::Infer, "Infer from note"),
        ];
        let picker = button("Choose a summary model", move || {
            self.go(Command::Palette(Mode::Models))
        })
        .test_id("choose-model")
        .h(px(40.))
        .px(px(12.))
        .gap(px(10.))
        .bg(rgb(ui.panel))
        .hover(|s| s.bg(rgb(ui.highlight)))
        .child(label("Model", 13., ui.secondary))
        .child(
            label(model.to_owned(), 13., ui.accent)
                .flex_1()
                .text_right()
                .truncate(),
        )
        .child(Icon::Right.draw(14., ui.muted));
        let disclosure = format!(
            "Summary sends the open note to {}. Your model may process it remotely.",
            provider.name()
        );
        settings
            .child(caption("Provider"))
            .child(group().children(providers.into_iter().map(|cli| {
                option(cli.name(), provider == cli, move || {
                    self.configure(|p| p.provider = cli);
                })
                .test_id(&format!("provider-{}", cli.binary()))
            })))
            .child(picker)
            .child(summary_picker(
                "thinking-level",
                "Thinking level",
                levels,
                prefs.thinking.get(&provider).copied(),
                move |level| {
                    self.configure(|p| {
                        if let Some(level) = level {
                            p.thinking.insert(provider, level);
                        } else {
                            p.thinking.remove(&provider);
                        }
                    });
                },
            ))
            .child(summary_picker(
                "tone",
                "Tone",
                tones,
                prefs.tone,
                move |tone| {
                    self.configure(|p| p.tone = tone);
                },
            ))
            .child(summary_picker(
                "perspective",
                "Perspective",
                perspectives,
                prefs.perspective,
                move |perspective| {
                    self.configure(|p| p.perspective = perspective);
                },
            ))
            .child(
                setting_switch(
                    "Preview contents before summarizing",
                    prefs.preview_summary,
                    move || {
                        self.configure(|p| p.preview_summary = !p.preview_summary);
                    },
                )
                .test_id("preview-summary"),
            )
            .child(
                setting_switch(
                    "Redact sensitive data",
                    prefs.redact_sensitive_data,
                    move || {
                        self.configure(|p| p.redact_sensitive_data = !p.redact_sensitive_data);
                    },
                )
                .test_id("redact-sensitive-data"),
            )
            .when(prefs.redact_sensitive_data, |s| {
                s.child(
                    label(
                        "Masks IP addresses and common credentials in the title and text.",
                        12.5,
                        ui.muted,
                    )
                    .line_height(px(18.)),
                )
            })
            .child(label(disclosure, 12.5, ui.muted).line_height(px(18.)))
    }
}

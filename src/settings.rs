use crate::{
    app::{Command, Controller},
    palette::Mode,
    preferences::{DateFormat, Density, Preferences, Provider, Theme},
    style::*,
};
use chrono::NaiveDate;
use nsh_core::prelude::*;

fn caption(title: &str) -> Text {
    label(title.to_owned(), 14., colors().text).font_weight(FontWeight::SEMIBOLD)
}

fn option(title: &str, active: bool, action: impl Fn() + 'static) -> View {
    let ui = colors();
    button(title.to_owned(), action)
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

fn group() -> View {
    row()
        .bg(rgb(colors().panel))
        .p(px(3.))
        .gap(px(2.))
        .rounded(px(10.))
}

impl Controller {
    pub fn settings(self) -> View {
        let ui = colors();
        view()
            .test_id("preferences")
            .bg(rgb(ui.surface))
            .flex_shrink_1()
            .child(
                row()
                    .h(px(58.))
                    .px(px(18.))
                    .gap(px(10.))
                    .flex_shrink_0()
                    .child(Icon::Settings.draw(19., ui.accent))
                    .child(label("Settings", 18., ui.text).font_weight(FontWeight::SEMIBOLD))
                    .child(spacer())
                    .child(
                        tool(Icon::Close, "Close settings", move || {
                            self.go(Command::Dismiss)
                        })
                        .test_id("close-settings"),
                    ),
            )
            .child(rule())
            .child(
                scroll()
                    .min_h(px(0.))
                    .flex_shrink_1()
                    .child(dynamic(move || {
                        self.preferences_revision.get();
                        self.data
                            .with(|ws| self.settings_body(&ws.library.preferences))
                    })),
            )
            .child(dynamic(move || {
                self.error
                    .get()
                    .map(|message| label(message, 13., ui.warm).p(px(14.)))
            }))
    }

    fn settings_body(self, prefs: &Preferences) -> View {
        let ui = colors();
        let small = window().width.0 < 520.;
        let themes = row().gap(px(if small { 5. } else { 10. })).children(
            [
                (Theme::Dusk, "Dusk"),
                (Theme::Aurora, "Aurora"),
                (Theme::Ember, "Ember"),
                (Theme::Linen, "Linen"),
            ]
            .into_iter()
            .map(|(theme, title)| {
                let palette = theme.colors();
                let active = prefs.theme == theme;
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
                .border_color(rgb(if active { ui.accent } else { ui.line }))
                .when(active, |s| s.bg(rgb(ui.highlight)))
                .child(preview)
                .child(label(
                    title,
                    12.5,
                    if active { ui.accent } else { ui.secondary },
                ))
            }),
        );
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
        let example = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        let dates =
            view()
                .gap(px(4.))
                .children(
                    DateFormat::ALL
                        .chunks(if small { 2 } else { 4 })
                        .map(|formats| {
                            group().children(formats.iter().map(|&format| {
                                option(
                                    &format.format(example),
                                    prefs.date_format == format,
                                    move || {
                                        self.configure(|p| p.date_format = format);
                                    },
                                )
                                .test_id(&format!("date-{format:?}"))
                            }))
                        }),
                );
        view()
            .p(px(if small { 14. } else { 22. }))
            .gap(px(10.))
            .child(caption("Theme"))
            .child(themes)
            .child(caption("Sidebar view").mt(px(6.)))
            .child(density)
            .child(caption("Date format").mt(px(6.)))
            .child(dates)
            .child(label(
                "Used for dates and new daily notes. Existing files keep their names.",
                12.5,
                ui.muted,
            ))
            .when(is_desktop(), |s| {
                s.child(rule().my(px(5.)))
                    .child(self.summary_settings(prefs))
            })
    }

    fn summary_settings(self, prefs: &Preferences) -> View {
        let ui = colors();
        let provider = prefs.provider;
        let model = prefs
            .models
            .get(&provider)
            .map_or("CLI default", String::as_str);
        let providers = [Provider::Omp, Provider::Claude, Provider::Codex];
        let picker = button("Choose a summary model", move || {
            self.go(Command::Palette(Mode::Models))
        })
        .test_id("choose-model")
        .h(px(40.))
        .px(px(12.))
        .bg(rgb(ui.panel))
        .child(Icon::Spark.draw(15., ui.accent))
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
        view()
            .gap(px(10.))
            .child(caption("Summaries"))
            .child(group().children(providers.into_iter().map(|cli| {
                option(cli.name(), provider == cli, move || {
                    self.configure(|p| p.provider = cli);
                })
                .test_id(&format!("provider-{}", cli.binary()))
            })))
            .child(picker)
            .child(label(disclosure, 12.5, ui.muted).line_height(px(18.)))
    }
}

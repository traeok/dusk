use crate::{
    app::{Command, Controller, Workspace, bind_key},
    style::*,
};
use chrono::{Datelike, Duration, Local, Months, NaiveDate};
use nsh_core::prelude::*;

fn start(date: NaiveDate) -> NaiveDate {
    let first = date.with_day(1).unwrap();
    first - Duration::days(first.weekday().num_days_from_monday().into())
}

impl Controller {
    pub fn calendar(self, ws: &Workspace, month: NaiveDate, small: bool) -> View {
        let ui = colors();
        let today = Local::now().date_naive();
        let month = month.with_day(1).unwrap();
        let first = start(month);
        let project = ws.library.project();
        let next = month + Months::new(1);
        let prev = month - Months::new(1);
        let rows = ((next - first).num_days() + 6) / 7;
        for (k, d) in [("left", prev), ("right", next)] {
            bind_key(k, move || {
                if !self.in_palette() {
                    self.go(Command::Month(d))
                }
            });
        }
        let count = project
            .notes
            .iter()
            .filter(|n| n.date.is_some_and(|d| d >= month && d < next))
            .count();
        let controls = row()
            .gap(px(if small { 2. } else { 8. }))
            .mb(px(24.))
            .child(
                label(
                    month
                        .format(if small { "%b %Y" } else { "%B %Y" })
                        .to_string(),
                    if small { 23. } else { 32. },
                    ui.text,
                )
                .font_family(SERIF)
                .font_weight(FontWeight::BOLD),
            )
            .when(!small, |s| {
                s.child(
                    label(
                        format!("{count} {}", if count == 1 { "entry" } else { "entries" }),
                        13.,
                        ui.muted,
                    )
                    .ml(px(6.)),
                )
            })
            .child(spacer())
            .child(tool(Icon::Left, "Previous month", move || {
                self.go(Command::Month(prev))
            }))
            .child(
                button("Jump to current month", move || {
                    self.go(Command::Month(today))
                })
                .px(px(12.))
                .bg(rgb(ui.surface))
                .child(label("Today", 13., ui.secondary)),
            )
            .child(tool(Icon::Right, "Next month", move || {
                self.go(Command::Month(next))
            }));
        let weekdays = row().mb(px(10.)).children(
            ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
                .into_iter()
                .map(|d| label(d, 12., ui.muted).flex_1().text_center()),
        );
        let grid = view().flex_1().gap(px(4.)).children((0..rows).map(|week| {
            view()
                .flex_row()
                .flex_1()
                .gap(px(4.))
                .children((0..7).map(|col| {
                    let date = first + Duration::days(week * 7 + col);
                    let note = project.daily(date).map(|i| &project.notes[i]);
                    let current = date == today;
                    let outside = date.month() != month.month();
                    let mut cell =
                        button(ws.library.preferences.date_format.format(date), move || {
                            self.go(Command::Daily(date))
                        })
                        .test_id(&format!("day-{date}"))
                        .flex_1()
                        .h_full()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .flex_col()
                        .justify_start()
                        .pt(px(7.))
                        .bg(rgb(if current {
                            ui.highlight
                        } else if outside {
                            ui.panel
                        } else {
                            ui.surface
                        }))
                        .hover(|s| s.bg(rgb(ui.highlight)))
                        .child(
                            row()
                                .w(px(27.))
                                .h(px(27.))
                                .justify_center()
                                .rounded_full()
                                .when(current, |s| s.bg(rgb(ui.accent)))
                                .child(label(
                                    date.day().to_string(),
                                    13.,
                                    if current {
                                        ui.panel
                                    } else if outside {
                                        ui.quiet
                                    } else {
                                        ui.text
                                    },
                                )),
                        );
                    if let Some(n) = note {
                        cell = cell
                            .child(view().w(px(5.)).h(px(5.)).rounded_full().bg(rgb(ui.accent)));
                        if !small {
                            cell = cell.child(
                                label(n.preview.clone(), 12., ui.secondary)
                                    .number_of_lines(2)
                                    .px(px(6.)),
                            );
                        }
                    }
                    cell
                }))
        }));
        view()
            .flex_1()
            .p(px(if small { 12. } else { 32. }))
            .child(controls)
            .child(weekdays)
            .child(grid)
    }
}
#[cfg(test)]
mod tests {
    use super::{NaiveDate, snippet, start};

    #[test]
    fn calendar_leading_days_cross_year_and_start_on_monday() {
        let date = |year, month, day| NaiveDate::from_ymd_opt(year, month, day).unwrap();
        assert_eq!(start(date(2023, 1, 12)), date(2022, 12, 26));
        assert_eq!(start(date(2024, 1, 31)), date(2024, 1, 1));
        assert_eq!(start(date(2024, 2, 29)), date(2024, 1, 29));
    }

    #[test]
    fn snippet_skips_dividers_strips_inline_md_and_formats_tasks() {
        assert_eq!(snippet("---\n\n## Morning standup"), "Morning standup");
        assert_eq!(snippet("- [ ] Ship **release**"), "☐ Ship release");
        assert_eq!(snippet("- [x] Fix [[Bug|issue]]"), "☑ Fix issue");
        assert_eq!(snippet("   \n***\n#   "), "");
    }
}

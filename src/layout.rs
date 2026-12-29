use crate::{
    app::{Command, Controller, Page, Summary, Workspace},
    palette::Mode,
    reader,
    style::{Icon as I, *},
};
use chrono::{DateTime, Local};
use nsh_core::{
    element::{desktop, input},
    prelude::*,
};

impl Controller {
    pub fn workspace(self) -> View {
        let pinned = computed(move || !self.narrow.get() && self.sidebar.get());
        let compact = computed(|| window().width.0 < 640.);
        let body = view()
            .flex_row()
            .flex_1()
            .min_h(px(0.))
            .child(dynamic(move || {
                pinned.get().then(|| self.sidebar_view(false))
            }))
            .child(
                view()
                    .key("main")
                    .flex_1()
                    .min_w(px(0.))
                    .child(dynamic(move || {
                        if self.palette.get().is_some() {
                            return None;
                        }
                        self.error.get().map(|e| self.warning(e))
                    }))
                    .child(dynamic(move || {
                        self.revision.get();
                        let small = compact.get();
                        self.data.with(|ws| match ws.page {
                            Page::Note => self.note(ws, small),
                            Page::Calendar(month) => self.calendar(ws, month, small).into_element(),
                            Page::Graph => self.graph(ws).into_element(),
                        })
                    })),
            );
        view()
            .test_id("workspace")
            .flex_1()
            .bg(rgb(PAPER))
            .text_color(rgb(TEXT))
            .pt_safe_area()
            .pb(|| keyboard_height().max(safe_area().bottom))
            .child(dynamic(move || {
                self.revision.get();
                self.data
                    .with(|ws| self.toolbar(ws, pinned.get(), compact.get()))
            }))
            .child(body)
            .child(dynamic(move || {
                (self.narrow.get() && self.drawer.get()).then(|| {
                    view()
                        .absolute()
                        .top(px(0.))
                        .left(px(0.))
                        .size_full()
                        .flex_row()
                        .pt_safe_area()
                        .pb_safe_area()
                        .bg(rgba(0x05050bb0))
                        .child(self.sidebar_view(true))
                        .child(view().flex_1().on_press(move || self.drawer.set(false)))
                })
            }))
            .child(dynamic(move || {
                self.palette.get().map(|mode| self.overlay(mode))
            }))
    }

    fn toolbar(self, ws: &Workspace, pinned: bool, compact: bool) -> impl IntoElement + use<> {
        let toggle = tool(
            if self.narrow.get() {
                I::Menu
            } else {
                I::Sidebar
            },
            format!("Toggle sidebar   {}", shortcut("B")),
            move || self.go(Command::Sidebar),
        )
        .test_id("sidebar");
        let mut controls = row().gap(px(1.)).flex_shrink_0();
        for (i, cmd, hint, enabled) in [
            (I::Left, Command::Back, "Go back", ws.can_go_back()),
            (
                I::Right,
                Command::Forward,
                "Go forward",
                ws.can_go_forward(),
            ),
        ] {
            controls = if enabled {
                controls.child(tool(i, hint, move || self.go(cmd.clone())).w(px(29.)))
            } else {
                controls.child(row().w(px(29.)).justify_center().child(i.draw(17., QUIET)))
            };
        }
        let left = if pinned {
            row()
                .bg(rgb(PANEL))
                .h_full()
                .w(px((SIDE - desktop::title_bar().left.0).max(136.)))
                .px(px(14.))
                .gap(px(9.))
                .border_r_1()
                .border_color(rgb(LINE))
                .child(mark(27.))
                .child(label("Dusk", 17., TEXT).font_weight(FontWeight::SEMIBOLD))
                .child(spacer())
                .child(toggle)
        } else {
            row().pl(px(8.)).child(toggle)
        };
        let mut right = row()
            .flex_1()
            .min_w(px(0.))
            .px(px(if compact { 6. } else { 18. }))
            .gap(px(6.));
        if !compact {
            right = right
                .child(controls)
                .child(view().w(px(9.)))
                .child(
                    button("Switch project", move || {
                        self.go(Command::Palette(Mode::Projects))
                    })
                    .max_w(px(136.))
                    .px(px(6.))
                    .child(I::Folder.draw(15., MUTED))
                    .child(
                        label(ws.library.project().name.clone(), 13., MUTED)
                            .flex_shrink_1()
                            .truncate(),
                    ),
                )
                .child(I::Right.draw(12., QUIET));
        }
        right = right.child(
            label(ws.page_name().to_owned(), 13.5, SECONDARY)
                .font_weight(FontWeight::MEDIUM)
                .flex_1()
                .truncate(),
        );
        if compact || !pinned {
            right = right.child(tool(I::Search, "Search notes", move || {
                self.go(Command::Palette(Mode::Search))
            }));
        }
        if ws.page == Page::Note && ws.library.note().is_some() {
            if is_desktop() && !compact {
                right = right.child(
                    button("Summarize with omp", move || self.go(Command::Summary))
                        .px(px(10.))
                        .mr(px(4.))
                        .child(I::Spark.draw(16., ACCENT))
                        .child(label("Summary", 13., SECONDARY)),
                );
            }
            if compact {
                let edit = !ws.editing;
                right = right.child(
                    tool(
                        if edit { I::Pen } else { I::Book },
                        if edit { "Edit" } else { "Read" },
                        move || self.go(Command::Edit(edit)),
                    )
                    .test_id(if edit { "Edit" } else { "Read" }),
                );
            } else {
                let mut switcher = row().rounded(px(9.)).p(px(3.)).bg(rgb(PANEL));
                for (edit, title, icon) in [(false, "Read", I::Book), (true, "Edit", I::Pen)] {
                    let active = edit == ws.editing;
                    switcher = switcher.child(
                        button(format!("{title}   {}", shortcut("E")), move || {
                            self.go(Command::Edit(edit))
                        })
                        .test_id(title)
                        .h(px(28.))
                        .rounded(px(7.))
                        .gap(px(6.))
                        .px(px(11.))
                        .when(active, |s| {
                            s.bg(rgb(HIGHLIGHT)).hover(|s| s.bg(rgb(HIGHLIGHT)))
                        })
                        .child(icon.draw(14., if active { ACCENT } else { MUTED }))
                        .child(
                            label(title, 13., if active { TEXT } else { MUTED })
                                .font_weight(FontWeight::MEDIUM),
                        ),
                    );
                }
                right = right.child(switcher);
            }
        }
        if ws.page == Page::Graph && !compact {
            right = right.child(label(
                format!(
                    "{}   ·   {}",
                    plural(ws.library.project().notes.len(), "note"),
                    plural(ws.library.project().edges().len(), "link")
                ),
                13.,
                MUTED,
            ));
        }
        nsh_base::title_bar()
            .h(px(52.))
            .bg(rgb(if pinned { PANEL } else { PAPER }))
            .child(left)
            .child(right.h_full().bg(rgb(PAPER)))
    }

    fn sidebar_view(self, drawer: bool) -> View {
        let header = dynamic(move || {
            self.revision.get();
            let project = self.data.with(|ws| ws.library.project().name.clone());
            row()
                .h(px(46.))
                .mb(px(8.))
                .gap(px(4.))
                .child(
                    button("Switch or create projects", move || {
                        self.go(Command::Palette(Mode::Projects))
                    })
                    .test_id("project")
                    .flex_1()
                    .justify_start()
                    .h(px(38.))
                    .px(px(10.))
                    .child(I::Folder.draw(17., ACCENT))
                    .child(
                        label(project, 15., TEXT)
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .flex_shrink_1(),
                    )
                    .child(I::Down.draw(14., MUTED)),
                )
                .child(tool(
                    if drawer { I::Close } else { I::Pen },
                    if drawer { "Close sidebar" } else { "New note" },
                    move || {
                        if drawer {
                            self.drawer.set(false)
                        } else {
                            self.go(Command::Palette(Mode::New))
                        }
                    },
                ))
        });
        let mut side = view()
            .bg(rgb(PANEL))
            .border_r_1()
            .border_color(rgb(LINE))
            .w(px(SIDE))
            .h_full()
            .flex_shrink_0()
            .overflow_hidden();
        if drawer && is_desktop() {
            side = side.pt(px(48.));
        }
        side.child(
            view()
                .px(px(14.))
                .pt(px(4.))
                .child(header)
                .child(
                    button("Search all projects   Ctrl Alt Space", move || {
                        self.go(Command::Palette(Mode::Search))
                    })
                    .test_id("search")
                    .h(px(36.))
                    .px(px(12.))
                    .gap(px(10.))
                    .bg(rgb(SURFACE))
                    .child(I::Search.draw(16., MUTED))
                    .child(label("Search notes", 13.5, MUTED).flex_1())
                    .when(is_desktop(), |v| v.child(key(shortcut("K")))),
                )
                .child(dynamic(move || {
                    self.revision.get();
                    let today = Local::now().date_naive();
                    let (page, day) = self
                        .data
                        .with(|ws| (ws.page, ws.library.note().and_then(|n| n.date)));
                    let mut nav = view().mt(px(13.)).gap(px(2.));
                    if drawer {
                        nav = nav.child(
                            button("New note", move || self.go(Command::Palette(Mode::New)))
                                .justify_start()
                                .h(px(44.))
                                .px(px(11.))
                                .gap(px(12.))
                                .child(I::Pen.draw(17., ACCENT))
                                .child(label("New note", 14., TEXT)),
                        );
                    }
                    for (title, icon, cmd, selected) in [
                        (
                            "Today",
                            I::Today,
                            Command::Today,
                            page == Page::Note && day == Some(today),
                        ),
                        (
                            "Calendar",
                            I::Calendar,
                            Command::Calendar,
                            matches!(page, Page::Calendar(_)),
                        ),
                        ("Graph", I::Graph, Command::Graph, page == Page::Graph),
                    ] {
                        nav = nav.child(
                            button(title, move || self.go(cmd.clone()))
                                .test_id(title)
                                .justify_start()
                                .h(px(if drawer { 44. } else { 36. }))
                                .px(px(11.))
                                .gap(px(12.))
                                .when(selected, |s| s.bg(rgb(HIGHLIGHT)))
                                .child(icon.draw(
                                    17.,
                                    if selected {
                                        ACCENT
                                    } else if title == "Today" {
                                        WARM
                                    } else {
                                        MUTED
                                    },
                                ))
                                .child(
                                    label(title, 14., if selected { TEXT } else { SECONDARY })
                                        .flex_1(),
                                )
                                .when(title == "Today", |s| {
                                    s.child(label(today.format("%b %-d").to_string(), 12., MUTED))
                                }),
                        );
                    }
                    let count = self.data.with(|ws| ws.library.project().notes.len());
                    nav.child(rule().mt(px(14.)).mb(px(10.))).child(
                        row()
                            .pl(px(11.))
                            .pr(px(2.))
                            .mb(px(6.))
                            .gap(px(8.))
                            .child(label("Notes", 13., MUTED).font_weight(FontWeight::SEMIBOLD))
                            .child(label(count.to_string(), 12., MUTED))
                            .child(spacer())
                            .child(
                                tool(
                                    I::Plus,
                                    format!("New note   {}", shortcut("N")),
                                    move || self.go(Command::Palette(Mode::New)),
                                )
                                .test_id("new-note"),
                            ),
                    )
                })),
        )
        .child(dynamic(move || {
            self.revision.get();
            self.notes_revision.get();
            self.data.with(|ws| self.notes(ws))
        }))
        .child(dynamic(move || {
            self.revision.get();
            let count = self.data.with(|ws| ws.library.project().notes.len());
            (window().height.0 > 550. + count as f32 * 62.).then(hills)
        }))
        .when(is_desktop(), |v| {
            v.child(
                row()
                    .px(px(14.))
                    .h(px(54.))
                    .child(
                        button("Open project folder", move || self.go(Command::Reveal))
                            .px(px(10.))
                            .child(I::Folder.draw(16., MUTED))
                            .child(label("Open folder", 13., MUTED)),
                    )
                    .child(spacer())
                    .child(tool(
                        I::Refresh,
                        format!("Reload projects   {}", shortcut("R")),
                        move || self.go(Command::Reload),
                    )),
            )
        })
    }

    fn notes(self, ws: &Workspace) -> impl IntoElement + use<> {
        let p = ws.library.project();
        let current = ws.library.current;
        let items = p.recent.iter().enumerate().map(|(index, &i)| {
            let note = &p.notes[i];
            let selected = ws.page == Page::Note && p.active == Some(i);
            let preview = if note.preview.is_empty() {
                "Empty note".into()
            } else {
                note.preview.clone()
            };
            let icon = if note.date.is_some() {
                I::Calendar
            } else {
                I::Note
            };
            let item = button(note.title.clone(), move || {
                self.go(Command::Open {
                    project: current,
                    note: i,
                    edit: false,
                })
            })
            .test_id(&format!("note-{index}"))
            .h(px(62.))
            .items_start()
            .gap(px(10.))
            .rounded(px(9.))
            .px(px(12.))
            .py(px(10.))
            .when(selected, |s| {
                s.bg(rgb(HIGHLIGHT)).hover(|s| s.bg(rgb(HIGHLIGHT)))
            })
            .child(
                view()
                    .pt(px(2.))
                    .child(icon.draw(16., if selected { ACCENT } else { MUTED })),
            )
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.))
                    .gap(px(4.))
                    .child(
                        row()
                            .gap(px(6.))
                            .child(
                                label(
                                    note.title.clone(),
                                    14.,
                                    if selected { TEXT } else { SECONDARY },
                                )
                                .line_height(px(19.))
                                .font_weight(FontWeight::MEDIUM)
                                .truncate()
                                .flex_1(),
                            )
                            .child(label(
                                relative_time(note.modified),
                                11.,
                                if selected { ACCENT } else { MUTED },
                            )),
                    )
                    .child(
                        label(preview, 12.5, if selected { SECONDARY } else { MUTED })
                            .line_height(px(17.))
                            .truncate(),
                    ),
            );
            if selected {
                let active = element_ref();
                spawn(async move {
                    next_frame().await;
                    active.reveal(Default::default());
                });
                item.element_ref(&active)
            } else {
                item
            }
        });
        scroll().flex_1().min_h(px(0.)).child(
            view()
                .px(px(14.))
                .gap(px(3.))
                .children(items)
                .when(p.notes.is_empty(), |s| {
                    s.child(label("No notes yet", 13., MUTED).p(px(12.)))
                }),
        )
    }

    fn note(self, ws: &Workspace, small: bool) -> AnyElement {
        let Some(note) = ws.library.note() else {
            return view()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(px(18.))
                .child(mark(52.))
                .child(label("A fresh notebook", 30., TEXT).font_family(SERIF))
                .child(
                    row()
                        .gap(px(12.))
                        .child(primary("New note", I::Plus, move || {
                            self.go(Command::Palette(Mode::New))
                        }))
                        .child(
                            button("Open today", move || self.go(Command::Today))
                                .px(px(12.))
                                .child(I::Today.draw(17., WARM))
                                .child(label("Today", 14., SECONDARY)),
                        ),
                )
                .into_element();
        };
        let date = note
            .date
            .map(|d| d.format("%A, %B %-d, %Y").to_string())
            .unwrap_or_else(|| {
                DateTime::<Local>::from(note.modified)
                    .format("%B %-d, %Y")
                    .to_string()
            });
        let editing = ws.editing;
        let backlinks = ws.backlinks.len();
        let header = view()
            .gap(px(12.))
            .mb(px(if small { 22. } else { 30. }))
            .child(
                label(note.title.clone(), if small { 32. } else { 40. }, TEXT)
                    .font_family(SERIF)
                    .font_weight(FontWeight::BOLD)
                    .line_height(px(if small { 39. } else { 49. }))
                    .when(editing, |s| s.number_of_lines(2)),
            )
            .child(
                row()
                    .gap(px(9.))
                    .flex_wrap()
                    .child(I::Calendar.draw(14., MUTED))
                    .child(label(date, 12.5, MUTED))
                    .child(label("·", 14., QUIET))
                    .child(dynamic(move || {
                        let (words, dirty) = self.stats.get();
                        let mut info =
                            row()
                                .gap(px(9.))
                                .child(label(plural(words, "word"), 12.5, MUTED));
                        if editing {
                            info = info
                                .child(label("·", 14., QUIET))
                                .child(if dirty {
                                    I::Clock.draw(13., WARM).into_element()
                                } else {
                                    I::Check.draw(14., GREEN).into_element()
                                })
                                .child(label(
                                    if dirty { "Unsaved" } else { "Saved" },
                                    12.5,
                                    if dirty { WARM } else { MUTED },
                                ));
                        } else if words > 0 && !small {
                            info = info.child(label("·", 14., QUIET)).child(label(
                                format!("{} min read", words.div_ceil(200)),
                                12.5,
                                MUTED,
                            ));
                        }
                        info
                    }))
                    .when(!editing && backlinks > 0 && !small, |s| {
                        s.child(label("·", 14., QUIET))
                            .child(I::Link.draw(13., MUTED))
                            .child(label(plural(backlinks, "backlink"), 12.5, MUTED))
                    }),
            )
            .child(rule().mt(px(10.)));
        let column = view()
            .w_full()
            .max_w(px(COLUMN))
            .pt(px(if small { 17. } else { 42. }))
            .child(header);
        let pad = if small { 20. } else { 48. };
        if editing {
            let selection = stored(Selection::default());
            return view()
                .flex_1()
                .min_h(px(0.))
                .items_center()
                .px(px(pad))
                .child(
                    column
                        .flex_1()
                        .min_h(px(0.))
                        .child(
                            input()
                                .key(format!(
                                    "editor-{}-{}",
                                    ws.library.current,
                                    ws.library.project().active.unwrap()
                                ))
                                .test_id("editor")
                                .label("Markdown editor")
                                .element_ref(&self.editor)
                                .multiline(true)
                                .auto_focus(true)
                                .flex_1()
                                .min_h(px(0.))
                                .default_value(ws.draft.clone())
                                .placeholder("Start writing…")
                                .placeholder_color(rgb(MUTED))
                                .selection_color(rgb(ACCENT))
                                .text_color(rgb(PROSE))
                                .text_size(px(16.))
                                .line_height(px(27.))
                                .p(px(0.))
                                .on_selection_change(move |range: &Selection| {
                                    selection.replace(*range);
                                })
                                .on_change(move |s: &str| self.changed(s)),
                        )
                        .child(self.format_bar(small, selection)),
                )
                .into_element();
        }
        let project = ws.library.project();
        let mut article = column.child(dynamic(move || {
            self.summary
                .with(|summary| summary.as_ref().map(|s| self.summary_view(s)))
        }));
        if note.body.trim().is_empty() {
            article = article.child(
                row().child(
                    button("Start writing", move || self.go(Command::Edit(true)))
                        .child(I::Pen.draw(16., ACCENT))
                        .child(label("Start writing", 16., MUTED)),
                ),
            );
        } else {
            article = article.child(reader::body(&note.body, &project.dir, self));
        }
        if backlinks > 0 {
            let current = ws.library.current;
            article = article
                .child(rule().mt(px(40.)).mb(px(18.)))
                .child(
                    row()
                        .gap(px(8.))
                        .mb(px(10.))
                        .child(I::Backlink.draw(16., MUTED))
                        .child(label("Linked from", 13., MUTED).font_weight(FontWeight::SEMIBOLD)),
                )
                .children(ws.backlinks.iter().map(|&i| {
                    let n = &project.notes[i];
                    button(n.title.clone(), move || {
                        self.go(Command::Open {
                            project: current,
                            note: i,
                            edit: false,
                        })
                    })
                    .justify_start()
                    .gap(px(10.))
                    .child(I::Note.draw(15., MUTED))
                    .child(
                        label(n.title.clone(), 14., SECONDARY)
                            .truncate()
                            .max_w(relative(0.6)),
                    )
                    .child(label(n.preview.clone(), 13., MUTED).flex_1().truncate())
                    .child(I::Arrow.draw(14., MUTED))
                }));
        }
        scroll()
            .test_id("reader")
            .key(format!("reader-{}-{}", ws.library.current, note.title))
            .flex_1()
            .child(view().px(px(pad)).items_center().pb(px(60.)).child(article))
            .into_element()
    }

    fn format_bar(self, small: bool, selection: Stored<Selection>) -> View {
        let button_width = px(if small { 42. } else { 36. });
        let mut tools = row().h(px(60.)).border_t_1().border_color(rgb(LINE));
        for (icon, title, marker) in [
            (I::Bold, "Bold", "**"),
            (I::Italic, "Italic", "_"),
            (I::Strike, "Strikethrough", "~~"),
            (I::Code, "Inline code", "`"),
        ] {
            tools = tools.child(
                tool(icon, title, move || {
                    let range = selection.get();
                    let Some(replacement) = self
                        .data
                        .with(|ws| wrapped_selection(&ws.draft, range, marker))
                    else {
                        return;
                    };
                    self.editor.focus();
                    self.editor.set_selection(range.start, range.end);
                    self.editor.insert_text(replacement);
                    let shift = marker.len() as u32;
                    self.editor
                        .set_selection(range.start + shift, range.end + shift);
                })
                .test_id(title)
                .w(button_width)
                .h(button_width),
            );
        }
        tools
            .child(view().w(px(1.)).h(px(16.)).mx(px(5.)).bg(rgb(LINE)))
            .child(
                tool(
                    I::Link,
                    format!("Insert link   {}", shortcut("L")),
                    move || self.go(Command::Palette(Mode::Link)),
                )
                .test_id("insert-link")
                .w(button_width)
                .h(button_width),
            )
            .child(spacer())
            .when(!small, |s| {
                s.child(label("Markdown", 12., MUTED))
                    .child(view().w(px(16.)))
            })
            .child(
                button("Preview   Esc", move || self.go(Command::Edit(false)))
                    .px(px(8.))
                    .child(I::Book.draw(15., MUTED))
                    .child(label("Preview", 13., SECONDARY)),
            )
    }

    fn summary_view(self, summary: &Summary) -> View {
        let (value, ink) = match summary {
            Summary::Ready(s) => (s.as_str(), PROSE),
            Summary::Error(e) => (e.as_str(), WARM),
            Summary::Pending => ("Summarizing…", MUTED),
        };
        view()
            .p(px(16.))
            .rounded(px(12.))
            .bg(rgb(SURFACE))
            .mb(px(24.))
            .gap(px(6.))
            .child(
                row()
                    .gap(px(8.))
                    .child(I::Spark.draw(16., ACCENT))
                    .child(label("Summary", 14., TEXT).font_weight(FontWeight::SEMIBOLD))
                    .child(spacer())
                    .when(matches!(summary, Summary::Ready(_)), |v| {
                        v.child(tool(
                            if self.copied.get() { I::Check } else { I::Copy },
                            "Copy",
                            move || self.go(Command::CopySummary),
                        ))
                    })
                    .when(matches!(summary, Summary::Error(_)), |v| {
                        v.child(tool(I::Refresh, "Retry", move || {
                            self.go(Command::RetrySummary)
                        }))
                    })
                    .child(tool(I::Close, "Close summary", move || {
                        self.go(Command::CloseSummary)
                    })),
            )
            .child(label(value.to_owned(), 15., ink).line_height(px(23.)))
    }
    fn warning(self, message: String) -> View {
        row()
            .px(px(14.))
            .py(px(8.))
            .bg(rgb(SURFACE))
            .gap(px(10.))
            .child(label(message, 13., WARM).flex_1())
            .when(self.stats.get().1, |v| {
                v.child(
                    button("Save a copy", move || self.go(Command::Recover))
                        .test_id("recover")
                        .child(label("Save a copy", 13., TEXT)),
                )
            })
            .child(tool(I::Close, "Dismiss", move || self.go(Command::Dismiss)))
    }
}

// Native input offsets are UTF-16. Only replace a selection if both ends
// still fall on character boundaries in the current draft.
fn wrapped_selection(draft: &str, selection: Selection, marker: &str) -> Option<String> {
    let mut offset = 0;
    let mut start = None;
    for (byte, ch) in draft
        .char_indices()
        .chain(std::iter::once((draft.len(), '\0')))
    {
        if offset == selection.start {
            start = Some(byte);
        }
        if offset == selection.end {
            return Some(format!("{marker}{}{marker}", &draft[start?..byte]));
        }
        offset += ch.len_utf16() as u32;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_unicode_selections_and_empty_carets() {
        let format = |start, end| wrapped_selection("🍏 café", Selection { start, end }, "**");
        assert_eq!(format(3, 7).as_deref(), Some("**café**"));
        assert_eq!(format(7, 7).as_deref(), Some("****"));
        assert!(format(1, 2).is_none());
        assert!(format(2, 8).is_none());
    }
}

use crate::{
    app::{
        Command, Controller, Page, RenameTarget, SUMMARIZE_SHORTCUT, Summary, Workspace, bind_key,
    },
    editor::Format,
    palette::{Mode, Popover},
    preferences::Density,
    reader,
    store::{Entry, EntryGroup, split},
    style::{Icon as I, *},
};
use chrono::{DateTime, Local};
use nsh_core::{
    DragEvent, DragValue, PointerEvents, SubmitBehavior, TransformKind,
    element::{Input, desktop, input},
    prelude::*,
};
use std::{collections::HashSet, rc::Rc};

mod browser;

#[derive(Clone, PartialEq)]
pub(crate) struct SidebarSelection {
    anchor: Entry,
    entries: HashSet<Entry>,
}

impl Controller {
    pub fn workspace(self) -> View {
        provide_context(self.theme);
        let pinned = computed(move || !self.drawer_mode.get() && self.sidebar.get());
        let compact = computed(|| window().width.0 < 640.);
        let sidebar_opacity = animated_value(1.);
        effect(move || {
            if pinned.get() && !reduce_motion() {
                sidebar_opacity.set(0.);
                let _ = sidebar_opacity.timing(1., 220., Easing::EaseOut);
            }
        });
        // Rebuilding the reader after a task toggle should keep the text steady.
        let reading = computed(move || {
            self.revision.get();
            self.data.with(|ws| {
                (!ws.editing && ws.page == Page::Note)
                    .then(|| (ws.library.current, ws.library.project().active))
            })
        });
        let reader_opacity = animated_value(1.);
        effect(move || {
            if reading.get().is_some() && !reduce_motion() {
                reader_opacity.set(0.35);
                let _ = reader_opacity.timing(1., 220., Easing::EaseOut);
            }
        });
        let body = view()
            .flex_row()
            .flex_1()
            .min_h(px(0.))
            .pointer_events(move || {
                if self.palette.get().is_some() {
                    PointerEvents::None
                } else {
                    PointerEvents::Auto
                }
            })
            .child(dynamic(move || {
                pinned
                    .get()
                    .then(|| self.sidebar_view(false).bind_opacity(&sidebar_opacity))
            }))
            .child(
                view()
                    .key("main")
                    .flex_1()
                    .min_w(px(0.))
                    .child(dynamic(move || {
                        if self.palette.get().is_some() || self.popover.get().is_some() {
                            return None;
                        }
                        self.error.get().map(|e| self.warning(e))
                    }))
                    .child(dynamic(move || {
                        self.revision.get();
                        let small = compact.get();
                        self.data.with(|ws| match ws.page {
                            Page::Note => self.note(ws, small, reader_opacity),
                            Page::Calendar(month) => self.calendar(ws, month, small).into_element(),
                            Page::Graph => self.graph(ws).into_element(),
                        })
                    })),
            );
        view()
            .test_id("workspace")
            .flex_1()
            .bg(move || rgb(self.theme.get().colors().paper))
            .text_color(move || rgb(self.theme.get().colors().text))
            .when(!reduce_motion(), fade_colors)
            .pt_safe_area()
            .pb(|| keyboard_height().max(safe_area().bottom))
            .child(dynamic(move || {
                self.revision.get();
                self.preferences_revision.get();
                self.data
                    .with(|ws| self.toolbar(ws, pinned.get(), compact.get()))
            }))
            .child(body)
            .child(dynamic(move || {
                self.drawer_mode.get().then(|| self.drawer_layer())
            }))
            .child(dynamic(move || {
                self.popover.get().map(|(popover, anchor)| match popover {
                    Popover::Create(mode) => self.creation_popover(mode, anchor).into_element(),
                    Popover::Browse => self.browser_popover(anchor).into_element(),
                })
            }))
            // Only opening the overlay starts its entrance. Reactive style
            // changes inside it must not recreate its animation bindings.
            .child(when(
                move || self.palette.get().is_some(),
                move || self.overlay(),
            ))
            .child(dynamic(move || {
                self.link_countdown
                    .get()
                    .map(|seconds| self.link_notice(seconds))
            }))
    }

    fn link_notice(self, seconds: u8) -> View {
        let ui = colors();
        let message = match seconds {
            0 => "Link update pending".to_owned(),
            1 => "Updating links in 1 second".to_owned(),
            _ => format!("Updating links in {seconds} seconds"),
        };
        view()
            .absolute()
            .left(px(12.))
            .right(px(12.))
            .bottom(move || keyboard_height().max(safe_area().bottom) + px(16.))
            .items_center()
            .pointer_events(PointerEvents::BoxNone)
            .child(
                row()
                    .test_id("link-notice")
                    .max_w(relative(1.))
                    .px(px(12.))
                    .py(px(7.))
                    .gap(px(10.))
                    .rounded(px(12.))
                    .shadow_lg()
                    .border_1()
                    .border_color(rgb(ui.line))
                    .bg(rgb(ui.surface))
                    .child(I::Link.draw(16., ui.accent))
                    .child(label(message, 14., ui.text).flex_shrink_1())
                    .child(
                        button("Keep links as is", move || self.cancel_links())
                            .test_id("cancel-links")
                            .px(px(9.))
                            .bg(rgb(ui.highlight))
                            .child(
                                label("Keep links as is", 13., ui.accent)
                                    .font_weight(FontWeight::SEMIBOLD),
                            ),
                    ),
            )
    }

    fn drawer_layer(self) -> View {
        let auto_hide = self.auto_hide_sidebar.get();
        let present = signal(false);
        let progress = animated_value(0.);
        effect(move || {
            let open = self.drawer.get();
            if !auto_hide || reduce_motion() {
                progress.set(if open { 1. } else { 0. });
                present.set(open);
            } else if open {
                present.set(true);
                let _ = progress.timing(1., 260., Easing::Bezier(0.2, 0., 0.2, 1.));
            } else if present.get_untracked() {
                // Reopening replaces this animation, so its completion cannot hide the drawer.
                let exit = progress.timing(0., 210., Easing::EaseIn);
                spawn(async move {
                    if exit.await && !self.drawer.get_untracked() {
                        present.set(false);
                    }
                });
            }
        });
        let offset = progress.interpolate(&[0., 1.], &[-28., 0.]);
        view()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .size_full()
            .pointer_events(PointerEvents::BoxNone)
            .child(dynamic(move || {
                present.get().then(|| {
                    let mut panel = self.sidebar_view(true);
                    let opacity = if auto_hide {
                        panel = panel.bind_transform(TransformKind::TranslateX, &offset);
                        progress
                    } else {
                        settle(0., 1., 210.)
                    };
                    view()
                        .size_full()
                        .flex_row()
                        .pt_safe_area()
                        .pb_safe_area()
                        .pointer_events(move || {
                            if self.drawer.get() {
                                PointerEvents::Auto
                            } else {
                                PointerEvents::None
                            }
                        })
                        .accessibility_elements_hidden(move || !self.drawer.get())
                        .when(!auto_hide, |v| v.bg(rgba(0x05050bb0)))
                        .bind_opacity(&opacity)
                        .child(panel)
                        .child(view().flex_1().on_press(move || self.drawer.set(false)))
                })
            }))
            .child(dynamic(move || {
                (auto_hide && !self.drawer.get()).then(|| {
                    view()
                        .test_id("sidebar-edge")
                        .absolute()
                        .top(px(TITLE_BAR_HEIGHT))
                        .bottom(px(0.))
                        .left(px(0.))
                        .w(px(8.))
                        .on_mouse_enter(move |_: &MouseEvent| {
                            if !self.in_palette() {
                                self.drawer.set(true);
                            }
                        })
                })
            }))
    }

    fn toolbar(self, ws: &Workspace, pinned: bool, compact: bool) -> impl IntoElement + use<> {
        let ui = colors();
        let controls_width = desktop::title_bar().left.0;
        let available = window().width.0 - if pinned { SIDE } else { controls_width };
        let compact = compact || available < 640.;
        let toggle = tool(
            if self.drawer_mode.get() {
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
                controls.child(
                    row()
                        .w(px(29.))
                        .justify_center()
                        .child(i.draw(17., ui.quiet)),
                )
            };
        }
        let left = if pinned {
            // NSH already includes an 8-point gap after the macOS controls.
            let traffic_lights = os() == nsh_core::platform::Os::MacOs && controls_width > 0.;
            row()
                .bg(rgb(ui.panel))
                .h_full()
                .w(px((SIDE - controls_width).max(136.)))
                .pl(px(if traffic_lights { 10. } else { 14. }))
                .pr(px(14.))
                .gap(px(9.))
                .border_r_1()
                .border_color(rgb(ui.line))
                .child(mark(27.))
                .child(label("Dusk", 17., ui.text).font_weight(FontWeight::SEMIBOLD))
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
                    .child(I::Folder.draw(15., ui.muted))
                    .child(
                        label(ws.library.project().name.clone(), 13., ui.muted)
                            .flex_shrink_1()
                            .truncate(),
                    ),
                )
                .child(I::Right.draw(12., ui.quiet));
        }
        let (folder, title) = split(ws.page_name());
        if available > 760. && !folder.is_empty() {
            right = right
                .child(
                    label(folder.replace('/', "  ›  "), 13., ui.muted)
                        .max_w(px((available - 660.).min(200.)))
                        .truncate(),
                )
                .child(I::Right.draw(12., ui.quiet));
        }
        let title = label(title.to_owned(), 13.5, ui.secondary)
            .font_weight(FontWeight::MEDIUM)
            .truncate();
        if ws.page == Page::Note && ws.library.note().is_some() {
            right = right
                .child(self.popover_button(Popover::Browse, |open| {
                    button("Browse project notes", open)
                        .test_id("breadcrumb")
                        .min_w(px(0.))
                        .flex_shrink_1()
                        .px(px(8.))
                        .gap(px(5.))
                        .bg(move || {
                            if matches!(self.popover.get(), Some((Popover::Browse, _))) {
                                rgb(ui.highlight)
                            } else {
                                rgb(ui.paper)
                            }
                        })
                        .child(title.flex_shrink_1())
                        .child(I::Down.draw(13., ui.muted))
                }))
                .child(spacer());
        } else {
            right = right.child(title.flex_1());
        }
        if compact || !pinned {
            right = right.child(tool(I::Search, "Search notes", move || {
                self.go(Command::Palette(Mode::Search))
            }));
        }
        if ws.page == Page::Note && ws.library.note().is_some() {
            if let Some(i) = ws.library.project().active
                && !ws.library.project().folders.is_empty()
            {
                let group = ws.library.group([Entry::Note(i)]);
                right = right.child(
                    tool(I::Move, "Move note", move || {
                        self.go(Command::Palette(Mode::Move(group.clone())))
                    })
                    .test_id("move-note"),
                );
            }
            if is_desktop() && ws.library.preferences.summaries_enabled {
                bind_key(SUMMARIZE_SHORTCUT, move || {
                    if !self.in_palette() {
                        self.go(Command::Summary);
                    }
                });
                right = right.child(
                    button(
                        format!(
                            "Summarize with {}   {}",
                            ws.library.preferences.provider.name(),
                            key_label(SUMMARIZE_SHORTCUT)
                        ),
                        move || self.go(Command::Summary),
                    )
                    .test_id("summary")
                    .px(px(if compact { 7. } else { 10. }))
                    .mr(px(if compact { 0. } else { 4. }))
                    .child(I::Spark.draw(16., ui.accent))
                    .when(!compact, |s| s.child(label("Summarize", 13., ui.secondary))),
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
                let mut switcher = row().rounded(px(9.)).p(px(3.)).bg(rgb(ui.panel));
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
                            s.bg(rgb(ui.highlight)).hover(|s| s.bg(rgb(ui.highlight)))
                        })
                        .child(icon.draw(14., if active { ui.accent } else { ui.muted }))
                        .child(
                            label(title, 13., if active { ui.text } else { ui.muted })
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
                ui.muted,
            ));
        }
        nsh_base::title_bar()
            .h(px(TITLE_BAR_HEIGHT))
            .bg(rgb(if pinned { ui.panel } else { ui.paper }))
            .when(!reduce_motion(), fade_colors)
            .child(left)
            .child(
                right
                    .h_full()
                    .bg(rgb(ui.paper))
                    .when(!reduce_motion(), fade_colors),
            )
    }

    fn sidebar_view(self, drawer: bool) -> View {
        let ui = colors();
        let header = dynamic(move || {
            self.revision.get();
            let project = self.data.with(|ws| ws.library.project().name.clone());
            row()
                .h(px(46.))
                .mb(px(8.))
                .gap(px(4.))
                .child(
                    self.drop_destination(
                        button("Switch or create projects", move || {
                            self.go(Command::Palette(Mode::Projects))
                        }),
                        "",
                    )
                    .test_id("project")
                    .flex_1()
                    .justify_start()
                    .h(px(38.))
                    .px(px(10.))
                    .child(I::Folder.draw(17., ui.accent))
                    .child(
                        label(project, 15., ui.text)
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .flex_shrink_1(),
                    )
                    .child(I::Down.draw(14., ui.muted)),
                )
                .child(if drawer {
                    tool(I::Close, "Close sidebar", move || self.drawer.set(false))
                } else {
                    self.creation_button(Mode::New, |open| tool(I::Pen, "New note", open))
                })
        });
        let mut side = view()
            .test_id("sidebar-panel")
            .on_context_menu(move |e: &ContextMenuEvent| self.project_menu(e))
            .bg(rgb(ui.panel))
            .border_r_1()
            .border_color(rgb(ui.line))
            .when(!reduce_motion(), fade_colors)
            .w(px(SIDE))
            .h_full()
            .flex_shrink_0()
            .overflow_hidden();
        if drawer {
            side = side
                .when(is_desktop(), |s| s.pt(px(48.)))
                .when(!self.auto_hide_sidebar.get(), |s| {
                    s.bind_transform(TransformKind::TranslateX, &settle(-28., 0., 260.))
                })
                .when(self.auto_hide_sidebar.get(), |s| {
                    s.shadow_lg().on_mouse_leave(move |_: &MouseEvent| {
                        if !self.in_palette() {
                            self.drawer.set(false);
                        }
                    })
                });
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
                    .bg(rgb(ui.surface))
                    .child(I::Search.draw(16., ui.muted))
                    .child(label("Search notes", 13.5, ui.muted).flex_1())
                    .when(is_desktop(), |v| v.child(key(shortcut("K")))),
                )
                .child(dynamic(move || {
                    self.revision.get();
                    let today = Local::now().date_naive();
                    let (page, day, format) = self.data.with(|ws| {
                        (
                            ws.page,
                            ws.library.note().and_then(|n| n.date),
                            ws.library.preferences.date_format,
                        )
                    });
                    let mut nav = view().mt(px(13.)).gap(px(2.));
                    if drawer {
                        nav = nav.child(
                            self.creation_button(Mode::New, |open| button("New note", open))
                                .justify_start()
                                .h(px(44.))
                                .px(px(11.))
                                .gap(px(12.))
                                .child(I::Pen.draw(17., ui.accent))
                                .child(label("New note", 14., ui.text)),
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
                                .when(selected, |s| s.bg(rgb(ui.highlight)))
                                .child(icon.draw(
                                    17.,
                                    if selected {
                                        ui.accent
                                    } else if title == "Today" {
                                        ui.warm
                                    } else {
                                        ui.muted
                                    },
                                ))
                                .child(
                                    label(
                                        title,
                                        14.,
                                        if selected { ui.text } else { ui.secondary },
                                    )
                                    .flex_1(),
                                )
                                .when(title == "Today", |s| {
                                    s.child(label(format.format(today), 12., ui.muted))
                                }),
                        );
                    }
                    let count = self.data.with(|ws| ws.library.project().notes.len());
                    nav.child(rule().mt(px(14.)).mb(px(10.))).child(
                        self.drop_destination(row(), "")
                            .test_id("notes-root")
                            .pl(px(11.))
                            .pr(px(2.))
                            .mb(px(6.))
                            .gap(px(8.))
                            .child(label("Notes", 13., ui.muted).font_weight(FontWeight::SEMIBOLD))
                            .child(label(count.to_string(), 12., ui.muted))
                            .child(spacer())
                            .child(
                                self.creation_button(Mode::NewFolder(None), |open| {
                                    tool(I::NewFolder, "New folder", open)
                                })
                                .test_id("new-folder"),
                            )
                            .child(
                                self.creation_button(Mode::New, |open| {
                                    tool(I::Plus, format!("New note   {}", shortcut("N")), open)
                                })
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
        .child(
            row()
                .px(px(14.))
                .h(px(54.))
                .when(is_desktop(), |v| {
                    v.child(
                        button("Open project folder", move || self.go(Command::Reveal))
                            .px(px(10.))
                            .child(I::Folder.draw(16., ui.muted))
                            .child(label("Open folder", 13., ui.muted)),
                    )
                })
                .child(spacer())
                .child(
                    tool(
                        I::Refresh,
                        format!("Refresh all projects   {}", shortcut("R")),
                        move || self.go(Command::Reload),
                    )
                    .test_id("refresh"),
                )
                .child(
                    tool(I::Settings, "Settings", move || {
                        self.go(Command::Palette(Mode::Settings))
                    })
                    .test_id("settings"),
                ),
        )
    }

    fn drop_destination(self, target: View, folder: &str) -> View {
        let ui = colors();
        let over = signal(false);
        let folder = folder.to_owned();
        let destination = folder.clone();
        target
            .rounded(px(8.))
            .outline(px(1.))
            .outline_color(move || if over.get() { rgb(ui.accent) } else { rgba(0) })
            .bg(move || {
                if over.get() {
                    rgb(ui.highlight)
                } else {
                    rgba(0)
                }
            })
            .can_drop(move |value: &DragValue| {
                value
                    .downcast_ref::<EntryGroup>()
                    .is_some_and(|group| group.can_move_to(&destination))
            })
            .on_drag_enter(move |_: &DragEvent| over.set(true))
            .on_drag_leave(move |_: &DragEvent| over.set(false))
            .on_drop(move |event: &DragEvent| {
                over.set(false);
                let Some(group) = event.value.downcast_ref::<EntryGroup>() else {
                    return;
                };
                self.go(Command::Move(group.clone(), folder.clone()));
            })
    }

    fn sidebar_item(self, item: Entry, key: &str, icon: I, drag: EntryGroup) -> View {
        let ui = colors();
        let preview = if drag.entries.len() > 1 {
            plural(drag.entries.len(), "item")
        } else {
            split(key).1.to_owned()
        };
        button_view(key.to_owned())
            .drag_value(DragValue::new(drag))
            .drag_preview(
                row()
                    .max_w(px(SIDE - 28.))
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(9.))
                    .bg(rgb(ui.surface))
                    .border_1()
                    .border_color(rgb(ui.accent))
                    .shadow_lg()
                    .child(icon.draw(16., ui.accent))
                    .child(label(preview, 14., ui.text).truncate()),
            )
            .on_focus(move || self.sidebar_selection.set(Some(item)))
            .on_blur(move || {
                if self.sidebar_selection.get_untracked() == Some(item) {
                    self.sidebar_selection.set(None);
                }
            })
    }

    fn rename_field(self, target: RenameTarget, name: String, size: f32) -> Input {
        let ui = colors();
        let entry = target.entry();
        input()
            .test_id("rename")
            .label(if matches!(entry, Entry::Folder(_)) {
                "Folder name"
            } else {
                "Note title"
            })
            .default_value(name.clone())
            .auto_focus(true)
            .select_text_on_focus(true)
            .submit_behavior(SubmitBehavior::Submit)
            .min_w(px(0.))
            .px(px(5.))
            .py(px(0.))
            .rounded(px(5.))
            .border_1()
            .border_color(rgb(ui.accent))
            .bg(rgb(ui.paper))
            .text_color(rgb(ui.text))
            .selection_color(rgb(ui.accent))
            .text_size(px(size))
            .font_weight(FontWeight::MEDIUM)
            .on_change(move |_: &str| self.error.set(None))
            .on_submit(move |value: &str| {
                let value = value.trim();
                if value == name {
                    self.go(Command::Dismiss);
                } else {
                    self.go(Command::Rename(entry, value.to_owned()));
                }
            })
            .on_blur(move || {
                if self.renaming.get_untracked() == Some(target) {
                    self.renaming.set(None);
                    self.error.set(None);
                }
            })
    }

    fn select_entry(self, item: Entry, order: &[Entry], event: &PressEvent) -> bool {
        let modifiers = event.modifiers;
        let toggle = modifiers.cmd || modifiers.ctrl;
        if !toggle && !modifiers.shift {
            return false;
        }
        let mut selection = self.selected_entries.get_untracked().unwrap_or_else(|| {
            let active = self.data.with(|ws| {
                ws.library
                    .project()
                    .active
                    .map(Entry::Note)
                    .filter(|entry| ws.page == Page::Note && order.contains(entry))
            });
            SidebarSelection {
                anchor: active.unwrap_or(item),
                entries: active.into_iter().collect(),
            }
        });
        if modifiers.shift {
            let end = order.iter().position(|&entry| entry == item).unwrap();
            let start = order
                .iter()
                .position(|&i| i == selection.anchor)
                .unwrap_or(end);
            if !toggle {
                selection.entries.clear();
            }
            selection
                .entries
                .extend(&order[start.min(end)..=start.max(end)]);
        } else {
            selection.anchor = item;
            if !selection.entries.remove(&item) {
                selection.entries.insert(item);
            }
        }
        self.sidebar_selection.set(Some(item));
        self.selected_entries.set(Some(selection));
        true
    }

    fn notes(self, ws: &Workspace) -> impl IntoElement + use<> {
        let ui = colors();
        let renaming = self.renaming.get();
        let project = ws.library.project();
        let density = ws.library.preferences.density;
        let current = ws.library.current;
        let roomy = density == Density::Roomy;
        let compact = density == Density::Compact;
        let rows = browser::tree_rows(project, &project.collapsed);
        let order = Rc::new(rows.iter().map(|&(entry, _)| entry).collect::<Vec<_>>());
        let selection = self.selected_entries.get();
        let implicit = selection.is_none();
        let group = ws.library.group(order.iter().copied().filter(|entry| {
            selection
                .as_ref()
                .is_some_and(|s| s.entries.contains(entry))
        }));
        let mut list = view().px(px(14.)).gap(px(if roomy { 3. } else { 2. }));
        let mut height = 0.;
        for (item, depth) in rows {
            let selected = selection
                .as_ref()
                .is_some_and(|s| s.entries.contains(&item));
            let drag = if selected {
                group.clone()
            } else {
                ws.library.group([item])
            };
            let menu_group = drag.clone();
            let row_order = order.clone();
            let indent = depth.min(5) as f32 * 16.;
            let target = RenameTarget::Row(item);
            let rename = renaming == Some(target);
            let i = match item {
                Entry::Folder(i) => {
                    let path = &project.folders[i];
                    let open = !project.collapsed.contains(path);
                    let toggle = Command::ToggleFolder(path.clone());
                    let arrow = if open { I::Down } else { I::Right };
                    if rename {
                        list = list.child(
                            row()
                                .test_id(&format!("folder-{i}"))
                                .h(px(34.))
                                .pl(px(indent + 5.))
                                .gap(px(5.))
                                .child(arrow.draw(13., ui.muted))
                                .child(I::Folder.draw(16., ui.accent))
                                .child(
                                    self.rename_field(target, split(path).1.to_owned(), 13.5)
                                        .h(px(28.))
                                        .flex_1(),
                                ),
                        );
                        height += 37.;
                        continue;
                    }
                    list = list.child(
                        self.drop_destination(row(), path)
                            .test_id(&format!("folder-drop-{i}"))
                            .on_context_menu(move |e: &ContextMenuEvent| {
                                self.sidebar_menu(e, target, &menu_group)
                            })
                            .pl(px(indent))
                            .gap(px(1.))
                            .child(
                                self.sidebar_item(item, path, I::Folder, drag)
                                    .on_press(move |e: &PressEvent| {
                                        if self.select_entry(item, &row_order, e) {
                                            return;
                                        }
                                        self.sidebar_selection.set(Some(item));
                                        self.go(toggle.clone());
                                        self.selected_entries.set(Some(SidebarSelection {
                                            anchor: item,
                                            entries: HashSet::from([item]),
                                        }));
                                    })
                                    .test_id(&format!("folder-{i}"))
                                    .bg(move || {
                                        if selected
                                            || (implicit
                                                && self.sidebar_selection.get() == Some(item))
                                        {
                                            rgb(ui.highlight)
                                        } else {
                                            rgba(0)
                                        }
                                    })
                                    .flex_1()
                                    .min_w(px(0.))
                                    .px(px(5.))
                                    .gap(px(5.))
                                    .justify_start()
                                    .child(arrow.draw(13., ui.muted))
                                    .child(I::Folder.draw(16., ui.accent))
                                    .child(
                                        label(split(path).1.to_owned(), 13.5, ui.secondary)
                                            .font_weight(FontWeight::MEDIUM)
                                            .flex_1()
                                            .truncate(),
                                    ),
                            )
                            .child(
                                self.creation_button(Mode::NewFolder(Some(i)), |open| {
                                    tool(I::NewFolder, format!("New folder in {path}"), open)
                                })
                                .test_id(&format!("new-folder-{i}"))
                                .w(px(28.)),
                            )
                            .child(
                                self.creation_button(Mode::NewIn(i), |open| {
                                    tool(I::Plus, format!("New note in {path}"), open)
                                })
                                .test_id(&format!("new-note-{i}"))
                                .w(px(28.)),
                            ),
                    );
                    height += 37.;
                    continue;
                }
                Entry::Note(i) => i,
            };
            let note = &project.notes[i];
            let active = ws.page == Page::Note && project.active == Some(i);
            let selected = selected || (implicit && active);
            let icon = if note.date.is_some() {
                I::Calendar
            } else {
                I::Note
            };
            let size = if compact { 13. } else { 14. };
            let press = move |e: &PressEvent| {
                if !self.select_entry(item, &row_order, e) {
                    self.go(Command::Open {
                        project: current,
                        note: i,
                        edit: false,
                    });
                }
            };
            let title = if rename {
                self.rename_field(target, note.title().to_owned(), size)
                    .h(px(22.))
                    .into_element()
            } else {
                row()
                    .gap(px(6.))
                    .child(
                        label(
                            note.title().to_owned(),
                            size,
                            if selected { ui.text } else { ui.secondary },
                        )
                        .line_height(px(19.))
                        .font_weight(FontWeight::MEDIUM)
                        .truncate()
                        .flex_1()
                        .when(is_desktop(), |title| {
                            let press = press.clone();
                            title.focusable(false).on_press(move |e: &PressEvent| {
                                if e.clicks == 2
                                    && !e.modifiers.shift
                                    && !e.modifiers.cmd
                                    && !e.modifiers.ctrl
                                {
                                    self.go(Command::StartRename(target));
                                } else {
                                    press(e);
                                }
                            })
                        }),
                    )
                    .child(label(
                        relative_time(note.modified, ws.library.preferences.date_format),
                        11.,
                        if selected { ui.accent } else { ui.muted },
                    ))
                    .into_element()
            };
            let mut content = view()
                .flex_1()
                .min_w(px(0.))
                .gap(px(if roomy { 4. } else { 1. }))
                .child(title);
            if !compact {
                let preview = if note.preview.is_empty() {
                    "Empty note".into()
                } else {
                    note.preview.clone()
                };
                content = content.child(
                    label(
                        preview,
                        12.5,
                        if selected { ui.secondary } else { ui.muted },
                    )
                    .line_height(px(17.))
                    .truncate(),
                );
            }
            let item = if rename {
                row().justify_center()
            } else {
                self.sidebar_item(item, &note.key, icon, drag)
                    .on_press(press)
            }
            .test_id(&format!("note-{i}"))
            .on_context_menu(move |e: &ContextMenuEvent| self.sidebar_menu(e, target, &menu_group))
            .h(px(density.height()))
            .items_start()
            .gap(px(if roomy { 10. } else { 8. }))
            .rounded(px(9.))
            .pl(px(if project.folders.is_empty() {
                12.
            } else {
                23. + indent
            }))
            .pr(px(12.))
            .py(px(match density {
                Density::Compact => 7.,
                Density::Default => 6.,
                Density::Roomy => 10.,
            }))
            .when(selected, |s| {
                s.bg(rgb(ui.highlight)).hover(|s| s.bg(rgb(ui.highlight)))
            })
            .child(
                view()
                    .pt(px(2.))
                    .child(icon.draw(16., if selected { ui.accent } else { ui.muted })),
            )
            .child(content);
            height += density.height() + if roomy { 3. } else { 2. };
            list = list.child(
                if rename || (active && selection.is_none() && renaming.is_none()) {
                    let active = element_ref();
                    spawn(async move {
                        next_frame().await;
                        active.reveal(Default::default());
                    });
                    item.element_ref(&active)
                } else {
                    item
                },
            );
        }
        if project.notes.is_empty() && project.folders.is_empty() {
            list = list.child(label("No notes yet", 13., ui.muted).p(px(12.)));
        }
        view()
            .flex_1()
            .min_h(px(0.))
            .child(scroll().flex_1().min_h(px(0.)).child(list))
            .when(window().height.0 > 550. + height, |v| {
                v.child(hills(ws.library.preferences.theme))
            })
    }

    fn note(self, ws: &Workspace, small: bool, reader_opacity: AnimatedValue) -> AnyElement {
        let ui = colors();
        let Some(note) = ws.library.note() else {
            return view()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(px(18.))
                .child(mark(52.))
                .child(label("A fresh notebook", 30., ui.text).font_family(SERIF))
                .child(
                    row()
                        .gap(px(12.))
                        .child(
                            self.creation_button(Mode::New, |open| {
                                primary("New note", I::Plus, open)
                            }),
                        )
                        .child(
                            button("Open today", move || self.go(Command::Today))
                                .px(px(12.))
                                .child(I::Today.draw(17., ui.warm))
                                .child(label("Today", 14., ui.secondary)),
                        ),
                )
                .into_element();
        };
        let date = ws.library.preferences.date_format.format(
            note.date
                .unwrap_or_else(|| DateTime::<Local>::from(note.modified).date_naive()),
        );
        let editing = ws.editing;
        let backlinks = ws.backlinks.len();
        let active = ws.library.project().active.unwrap();
        let target = RenameTarget::Header(active);
        let title = note.title().to_owned();
        let header = view()
            .test_id("note-header")
            .on_context_menu(move |e: &ContextMenuEvent| self.note_menu(e, target))
            .gap(px(12.))
            .mb(px(if small { 22. } else { 30. }))
            .child(dynamic(move || {
                let size = if small { 32. } else { 40. };
                let height = px(if small { 39. } else { 49. });
                if self.renaming.get() == Some(target) {
                    self.rename_field(target, title.clone(), size)
                        .font_family(SERIF)
                        .font_weight(FontWeight::BOLD)
                        .h(height)
                        .into_element()
                } else {
                    label(title.clone(), size, ui.text)
                        .font_family(SERIF)
                        .font_weight(FontWeight::BOLD)
                        .line_height(height)
                        .when(editing, |s| s.number_of_lines(2))
                        .when(is_desktop(), |title| {
                            title.focusable(false).on_press(move |e: &PressEvent| {
                                self.selected_entries.set(None);
                                self.sidebar_selection.set(None);
                                if e.clicks == 2 {
                                    self.go(Command::StartRename(target));
                                }
                            })
                        })
                        .into_element()
                }
            }))
            .child(
                row()
                    .gap(px(9.))
                    .flex_wrap()
                    .child(I::Calendar.draw(14., ui.muted))
                    .child(label(date, 12.5, ui.muted))
                    .child(label("·", 14., ui.quiet))
                    .child(dynamic(move || {
                        let (words, dirty) = self.stats.get();
                        let mut info =
                            row()
                                .gap(px(9.))
                                .child(label(plural(words, "word"), 12.5, ui.muted));
                        if editing {
                            info = info
                                .child(label("·", 14., ui.quiet))
                                .child(if dirty {
                                    I::Clock.draw(13., ui.warm).into_element()
                                } else {
                                    I::Check.draw(14., ui.green).into_element()
                                })
                                .child(label(
                                    if dirty { "Unsaved" } else { "Saved" },
                                    12.5,
                                    if dirty { ui.warm } else { ui.muted },
                                ));
                        } else if words > 0 && !small {
                            info = info.child(label("·", 14., ui.quiet)).child(label(
                                format!("{} min read", words.div_ceil(200)),
                                12.5,
                                ui.muted,
                            ));
                        }
                        info
                    }))
                    .when(!editing && backlinks > 0 && !small, |s| {
                        s.child(label("·", 14., ui.quiet))
                            .child(I::Link.draw(13., ui.muted))
                            .child(label(plural(backlinks, "backlink"), 12.5, ui.muted))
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
            if is_desktop() {
                bind_key("mod+l", move || {
                    if !self.in_palette() {
                        self.go(Command::Palette(Mode::Link(selection.get())));
                    }
                });
            }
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
                                    "editor-{}-{}-{}",
                                    ws.library.current, active, ws.editor_version
                                ))
                                .test_id("editor")
                                .on_context_menu(move |e: &ContextMenuEvent| {
                                    self.editor_menu(e, selection.get())
                                })
                                .label("Markdown editor")
                                .on_focus(move || {
                                    self.selected_entries.set(None);
                                    self.sidebar_selection.set(None);
                                })
                                .element_ref(&self.editor)
                                .multiline(true)
                                // AppKit's text view can register I-beam cursor rectangles
                                // even when the workspace ignores pointer events. Keep the
                                // editor mounted, but hide its native view under palettes.
                                .when(os() == nsh_core::platform::Os::MacOs, |editor| {
                                    editor.style_when(
                                        move || {
                                            self.palette.get().is_some()
                                                || matches!(
                                                    self.popover.get(),
                                                    Some((Popover::Browse, _))
                                                )
                                        },
                                        |s| s.invisible(),
                                    )
                                })
                                .auto_focus(!self.in_palette())
                                .flex_1()
                                .min_h(px(0.))
                                .default_value(ws.draft.clone())
                                .placeholder("Start writing…")
                                .placeholder_color(rgb(ui.muted))
                                .selection_color(rgb(ui.accent))
                                .text_color(rgb(ui.prose))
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
                        .child(I::Pen.draw(16., ui.accent))
                        .child(label("Start writing", 16., ui.muted)),
                ),
            );
        } else {
            article = article.child(reader::body(&note.body, &project.dir, note.folder(), self));
        }
        if backlinks > 0 {
            let current = ws.library.current;
            article = article
                .child(rule().mt(px(40.)).mb(px(18.)))
                .child(
                    row()
                        .gap(px(8.))
                        .mb(px(10.))
                        .child(I::Backlink.draw(16., ui.muted))
                        .child(
                            label("Linked from", 13., ui.muted).font_weight(FontWeight::SEMIBOLD),
                        ),
                )
                .children(ws.backlinks.iter().map(|&i| {
                    let n = &project.notes[i];
                    button(n.key.clone(), move || {
                        self.go(Command::Open {
                            project: current,
                            note: i,
                            edit: false,
                        })
                    })
                    .justify_start()
                    .gap(px(10.))
                    .child(I::Note.draw(15., ui.muted))
                    .child(
                        label(n.key.clone(), 14., ui.secondary)
                            .truncate()
                            .max_w(relative(0.6)),
                    )
                    .child(label(n.preview.clone(), 13., ui.muted).flex_1().truncate())
                    .child(I::Arrow.draw(14., ui.muted))
                }));
        }
        scroll()
            .test_id("reader")
            .on_context_menu(move |e: &ContextMenuEvent| self.note_menu(e, target))
            .key(format!("reader-{}-{}", ws.library.current, note.key))
            .flex_1()
            .child(
                view()
                    .px(px(pad))
                    .items_center()
                    .pb(px(60.))
                    .child(article.bind_opacity(&reader_opacity)),
            )
            .into_element()
    }

    fn format_bar(self, small: bool, selection: Stored<Selection>) -> View {
        let ui = colors();
        let button_width = px(if small { 42. } else { 36. });
        let mut tools = row().h(px(60.)).border_t_1().border_color(rgb(ui.line));
        for (icon, title, marker) in [
            (I::Bold, "Bold", "**"),
            (I::Italic, "Italic", "_"),
            (I::Strike, "Strikethrough", "~~"),
            (I::Code, "Inline code", "`"),
        ] {
            tools = tools.child(
                tool(icon, title, move || {
                    self.format(selection.get(), Format::Inline(marker));
                })
                .test_id(title)
                .w(button_width)
                .h(button_width),
            );
        }
        tools
            .child(view().w(px(1.)).h(px(16.)).mx(px(5.)).bg(rgb(ui.line)))
            .child(
                tool(
                    I::Link,
                    format!("Insert link   {}", shortcut("L")),
                    move || self.go(Command::Palette(Mode::Link(selection.get()))),
                )
                .test_id("insert-link")
                .w(button_width)
                .h(button_width),
            )
            .child(spacer())
            .when(!small, |s| {
                s.child(label("Markdown", 12., ui.muted))
                    .child(view().w(px(16.)))
            })
            .child(
                button("Preview   Esc", move || self.go(Command::Edit(false)))
                    .px(px(8.))
                    .child(I::Book.draw(15., ui.muted))
                    .child(label("Preview", 13., ui.secondary)),
            )
    }

    fn summary_view(self, summary: &Summary) -> View {
        let ui = colors();
        let (value, ink) = match summary {
            Summary::Ready(s) => (s.as_str(), ui.prose),
            Summary::Error(e) => (e.as_str(), ui.warm),
            Summary::Pending => ("Summarizing…", ui.muted),
        };
        view()
            .when(self.palette.get_untracked().is_none(), |s| {
                s.bind_opacity(&settle(0.35, 1., 220.))
            })
            .p(px(16.))
            .rounded(px(12.))
            .bg(rgb(ui.surface))
            .when(!reduce_motion(), fade_colors)
            .mb(px(24.))
            .gap(px(6.))
            .child(
                row()
                    .gap(px(8.))
                    .child(I::Spark.draw(16., ui.accent))
                    .child(label("Summary", 14., ui.text).font_weight(FontWeight::SEMIBOLD))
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
        let ui = colors();
        row()
            .px(px(14.))
            .py(px(8.))
            .bg(rgb(ui.surface))
            .gap(px(10.))
            .child(label(message, 13., ui.warm).flex_1())
            .when(self.stats.get().1, |v| {
                v.child(
                    button("Save a copy", move || self.go(Command::Recover))
                        .test_id("recover")
                        .child(label("Save a copy", 13., ui.text)),
                )
            })
            .child(tool(I::Close, "Dismiss", move || self.go(Command::Dismiss)))
    }
}

// Native input offsets are UTF-16. Only replace a selection if both ends
// still fall on character boundaries in the current draft.

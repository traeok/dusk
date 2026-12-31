use crate::{
    app::{Command, Controller, bind_key},
    store::{Entry, EntryGroup, Library, join},
    style::*,
    summary::{self, Model},
};
use nsh_core::{
    Cursor, TransformKind,
    desktop::{WindowAttributes, WindowKind, WindowPosition},
    element::{desktop, input, overlay},
    prelude::*,
};
use regex::RegexBuilder;

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Popover {
    Create(Mode),
    Browse,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Search,
    New,
    NewIn(usize),
    NewFolder(Option<usize>),
    Move(EntryGroup),
    Extract(Selection),
    Settings,
    SummaryPreview,
    Models,
    Projects,
    NewProject,
    Link(Selection),
}

#[derive(Clone)]
struct Choice {
    icon: Icon,
    label: String,
    hint: String,
    command: Command,
}
impl Choice {
    fn new(
        icon: Icon,
        label: impl Into<String>,
        hint: impl Into<String>,
        command: Command,
    ) -> Self {
        Self {
            icon,
            label: label.into(),
            hint: hint.into(),
            command,
        }
    }
}
fn choices(mode: Mode, query: &str, library: &Library) -> Vec<Choice> {
    let mut results = Vec::new();
    let project = library.project();
    if matches!(mode, Mode::Projects | Mode::NewProject) {
        let key = query.to_lowercase();
        let mut exact = false;
        for (i, p) in library.projects.iter().enumerate() {
            let name = p.name.to_lowercase();
            exact |= name == key;
            if name == key || (mode == Mode::Projects && name.contains(&key)) {
                let notes = plural(p.notes.len(), "note");
                let hint = if i == library.current {
                    format!("Current · {notes}")
                } else {
                    notes
                };
                results.push(Choice::new(Icon::Folder, &p.name, hint, Command::Switch(i)));
            }
        }
        if query.is_empty() && mode == Mode::Projects {
            results.push(Choice::new(
                Icon::NewFolder,
                "New project",
                "",
                Command::Palette(Mode::NewProject),
            ));
        } else if !query.is_empty() && !exact {
            results.push(Choice::new(
                Icon::NewFolder,
                format!("Create “{query}”"),
                "Project",
                Command::AddProject(query.into()),
            ));
        }
        return results;
    }
    if let Mode::NewFolder(parent) = mode {
        if !query.is_empty() {
            let folder = parent.map_or("", |i| &project.folders[i]);
            results.push(Choice::new(
                Icon::NewFolder,
                format!("Create “{query}”"),
                if folder.is_empty() {
                    &project.name
                } else {
                    folder
                },
                Command::AddFolder(folder.to_owned(), query.into()),
            ));
        }
        return results;
    }
    if let Mode::Extract(range) = mode {
        if !query.is_empty() {
            results.push(Choice::new(
                Icon::Link,
                format!("Extract to “{query}”"),
                "Replace with link",
                Command::Extract(range, query.into()),
            ));
        }
        return results;
    }
    if let Mode::Move(group) = mode {
        for folder in std::iter::once("").chain(project.folders.iter().map(String::as_str)) {
            let label = if folder.is_empty() {
                "Project root"
            } else {
                folder
            };
            if group.can_move_to(folder) && label.to_lowercase().contains(&query.to_lowercase()) {
                results.push(Choice::new(
                    Icon::Folder,
                    label,
                    &project.name,
                    Command::Move(group.clone(), folder.into()),
                ));
            }
        }
        return results;
    }
    if matches!(mode, Mode::New | Mode::NewIn(_)) {
        let folder = if let Mode::NewIn(i) = mode {
            project.folders[i].as_str()
        } else {
            ""
        };
        let key = join(folder, query);
        if let Some(note) = project.find(&key) {
            results.push(Choice::new(
                Icon::Note,
                &project.notes[note].key,
                "Open existing",
                Command::Open {
                    project: library.current,
                    note,
                    edit: true,
                },
            ));
        } else if !query.is_empty() {
            results.push(Choice::new(
                Icon::Plus,
                format!("Create “{key}”"),
                &project.name,
                Command::Create(key),
            ));
        }
        return results;
    }
    let matcher = RegexBuilder::new(&regex::escape(query))
        .case_insensitive(true)
        .build()
        .ok();
    let mut matches = Vec::new();
    for (p, group) in library.projects.iter().enumerate() {
        if p != library.current && matches!(mode, Mode::Link(_)) {
            continue;
        }
        for &i in &group.recent {
            let note = &group.notes[i];
            let rank = if query.is_empty() {
                0
            } else if let Some(found) = matcher.as_ref().and_then(|r| r.find(note.title())) {
                if found.len() == note.title().len() {
                    0
                } else if found.start() == 0 {
                    1
                } else {
                    2
                }
            } else if matcher.as_ref().is_some_and(|r| r.is_match(&note.key)) {
                2
            } else if mode == Mode::Search
                && matcher.as_ref().is_some_and(|r| r.is_match(&note.body))
            {
                3
            } else {
                continue;
            };
            matches.push((rank, p, i));
        }
    }
    matches.sort_by_key(|&(rank, p, i)| {
        (
            rank,
            p != library.current,
            std::cmp::Reverse(library.projects[p].notes[i].modified),
        )
    });
    if !query.is_empty() && project.find(query).is_none() {
        let create = if let Mode::Link(range) = mode {
            Choice::new(
                Icon::Link,
                format!("Link to “{query}”"),
                "New title",
                Command::Insert(range, query.into()),
            )
        } else {
            Choice::new(
                Icon::Plus,
                format!("Create “{query}”"),
                &project.name,
                Command::Create(query.into()),
            )
        };
        results.push(create);
    }
    for (rank, p, i) in matches {
        let group = &library.projects[p];
        let note = &group.notes[i];
        let command = if let Mode::Link(range) = mode {
            Command::Insert(range, note.link_key(library.note()))
        } else {
            Command::Open {
                project: p,
                note: i,
                edit: false,
            }
        };
        let hint = if rank == 3 {
            format!("Text · {}", group.name)
        } else {
            group.name.clone()
        };
        let image = if note.date.is_some() {
            Icon::Calendar
        } else {
            Icon::Note
        };
        results.push(Choice::new(image, &note.key, hint, command));
    }
    if results.len() > 1
        && matches!(results[0].command, Command::Create(_) | Command::Insert(..))
        && !query.is_empty()
        && project.find(query).is_none()
    {
        results.swap(0, 1);
    }
    results
}

fn model_choices(models: &[Model], query: &str, selected: Option<&str>) -> Vec<Choice> {
    let needle = query.trim().to_lowercase();
    let mut results = Vec::new();
    if "cli default".contains(&needle) {
        results.push(Choice::new(
            if selected.is_none() {
                Icon::Check
            } else {
                Icon::Spark
            },
            "CLI default",
            "",
            Command::Model(None),
        ));
    }
    for model in models {
        if model.id.to_lowercase().contains(&needle) || model.label.to_lowercase().contains(&needle)
        {
            let icon = if Some(model.id.as_str()) == selected {
                Icon::Check
            } else {
                Icon::Spark
            };
            let hint = if model.id == model.label {
                ""
            } else {
                &model.id
            };
            results.push(Choice::new(
                icon,
                &model.label,
                hint,
                Command::Model(Some(model.id.clone())),
            ));
        }
    }
    results
}

impl Controller {
    pub fn creation_button(self, mode: Mode, build: impl FnOnce(Box<dyn Fn()>) -> View) -> View {
        self.popover_button(Popover::Create(mode), build)
    }

    pub fn popover_button(
        self,
        popover: Popover,
        build: impl FnOnce(Box<dyn Fn()>) -> View,
    ) -> View {
        let anchor = element_ref();
        build(Box::new(move || {
            if self
                .popover
                .get_untracked()
                .is_some_and(|(_, current)| current == anchor)
            {
                self.go(Command::Dismiss);
                return;
            }
            self.error.set(None);
            self.renaming.set(None);
            self.popover.set(Some((popover.clone(), anchor)));
        }))
        .element_ref(&anchor)
    }

    pub fn creation_popover(self, mode: Mode, anchor: ElementRef) -> impl IntoElement {
        let ui = colors();
        let folder = matches!(mode, Mode::NewFolder(_));
        let prompt = if folder { "Folder name" } else { "Note title" };
        let action = if folder {
            "Create folder"
        } else {
            "Create note"
        };
        let title = signal(String::new());
        let submit = move || {
            let choice = title.with_untracked(|name| {
                self.data
                    .with(|ws| choices(mode.clone(), name.trim(), &ws.library).pop())
            });
            if let Some(choice) = choice {
                self.go(choice.command);
            }
        };
        let submit_title = submit.clone();
        overlay()
            .anchor(&anchor)
            .offset(px(6.))
            .margin(px(10.))
            .on_cancel(move || self.go(Command::Dismiss))
            .on_press_outside(move |_: &Point<Points>| self.go(Command::Dismiss))
            .child(
                view()
                    .test_id("creation-popover")
                    .w(px(290.))
                    .max_w(|| px(window().width.0 - 20.))
                    .p(px(8.))
                    .rounded(px(12.))
                    .bg(rgb(ui.surface))
                    .border_1()
                    .border_color(rgb(ui.line))
                    .shadow_lg()
                    .child(
                        row()
                            .gap(px(8.))
                            .child(
                                input()
                                    .test_id("query")
                                    .placeholder(prompt)
                                    .label(prompt)
                                    .auto_focus(true)
                                    .flex_1()
                                    .min_w(px(0.))
                                    .h(px(36.))
                                    .px(px(10.))
                                    .rounded(px(7.))
                                    .bg(rgb(ui.paper))
                                    .text_size(px(15.))
                                    .text_color(rgb(ui.text))
                                    .placeholder_color(rgb(ui.muted))
                                    .selection_color(rgb(ui.accent))
                                    .on_change(move |value: &str| {
                                        title.set(value.to_owned());
                                        self.error.set(None);
                                    })
                                    .on_submit(move |_: &str| submit_title()),
                            )
                            .child(
                                button(action, submit)
                                    .test_id("confirm-creation")
                                    .size(px(36.))
                                    .bg(rgb(ui.accent))
                                    .hover(|s| s.opacity(0.9))
                                    .active(|s| s.opacity(0.8))
                                    .disabled(move || title.with(|name| name.trim().is_empty()))
                                    .disabled_style(|s| s.opacity(0.4))
                                    .child(Icon::Check.draw(18., ui.panel)),
                            ),
                    )
                    .child(dynamic(move || {
                        self.error
                            .get()
                            .map(|error| label(error, 13., ui.warm).p(px(6.)))
                    })),
            )
    }

    pub fn overlay(self) -> View {
        view()
            .cursor(Cursor::Default)
            .absolute()
            .left(px(0.))
            .top(px(0.))
            .size_full()
            .items_center()
            .px(px(16.))
            .pt_safe_area()
            .pb(|| keyboard_height().max(safe_area().bottom))
            .child(
                view()
                    .absolute()
                    .size_full()
                    .top(px(0.))
                    .left(px(0.))
                    .bg(rgba(0x04040b99))
                    .bind_opacity(&settle(0., 1., 200.))
                    .on_press(move || self.go(Command::Dismiss)),
            )
            .child(
                view()
                    .mt(px(if is_desktop() { 70. } else { 14. }))
                    .bind_opacity(&settle(0., 1., 240.))
                    .bind_transform(TransformKind::TranslateY, &settle(-12., 0., 240.))
                    .w_full()
                    .max_w(px(590.))
                    .max_h(relative(0.8))
                    .rounded(px(15.))
                    .shadow_2xl()
                    .border_1()
                    .border_color(move || rgb(self.theme.get().colors().line))
                    .when(!reduce_motion(), fade_colors)
                    .overflow_hidden()
                    .child(
                        when(
                            move || self.palette.get() == Some(Mode::Settings),
                            move || self.settings(),
                        )
                        .otherwise(move || {
                            dynamic(move || {
                                self.palette
                                    .get()
                                    .filter(|mode| *mode != Mode::Settings)
                                    .map(|mode| match mode {
                                        Mode::SummaryPreview => self.summary_preview(),
                                        _ => self.palette_view(mode, false),
                                    })
                            })
                        }),
                    ),
            )
    }

    fn summary_preview(self) -> View {
        let ui = colors();
        let preview = view()
            .test_id("summary-preview")
            .bg(rgb(ui.surface))
            .flex_shrink_1()
            .child(
                row()
                    .h(px(56.))
                    .px(px(18.))
                    .flex_shrink_0()
                    .gap(px(10.))
                    .child(Icon::Spark.draw(18., ui.accent))
                    .child(
                        label("Review before sending", 17., ui.text)
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(spacer())
                    .child(tool(Icon::Close, "Close preview", move || {
                        self.go(Command::Dismiss)
                    })),
            )
            .child(rule());
        let request = match self.summary_request() {
            Ok(request) => request,
            Err(error) => {
                return preview.child(label(format!("{error:#}"), 14., ui.warm).p(px(18.)));
            }
        };
        let provider = request.provider.name();
        let field = if request.system_prompt.is_some() {
            "Note"
        } else {
            "Prompt"
        };
        let system = request.system_prompt.clone();
        let prompt = signal(request.prompt.clone());
        let editor = element_ref();
        let pending = stored(Some(request));
        let reset = move || {
            if let Some(original) = pending.with(|r| r.as_ref().map(|r| r.prompt.clone())) {
                prompt.set(original);
                editor.focus();
            }
        };
        let send = move || {
            if self.palette.get_untracked() != Some(Mode::SummaryPreview) {
                return;
            }
            let text = prompt.get_untracked();
            if text.trim().is_empty() {
                return;
            }
            if let Some(mut request) = pending.replace(None) {
                request.prompt = text;
                self.send_summary(request);
            }
        };
        let shortcut = "mod+enter";
        if is_desktop() {
            bind_key(shortcut, send);
        }
        let content = view()
            .flex_shrink_1()
            .min_h(px(0.))
            .p(px(18.))
            .gap(px(8.))
            .when_some(system, |v, system| {
                v.child(
                    label("System instructions", 13., ui.secondary)
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(
                    scroll()
                        .max_h(px(120.))
                        .min_h(px(0.))
                        .flex_shrink_1()
                        .child(
                            label(system, 13., ui.prose)
                                .test_id("summary-system")
                                .font_family("monospace")
                                .line_height(px(20.)),
                        ),
                )
            })
            .child(label(
                format!("{field} · Edits apply only to this summary"),
                13.,
                ui.secondary,
            ))
            .child(
                input()
                    .test_id("summary-prompt")
                    .label("Edit text before sending")
                    .element_ref(&editor)
                    .auto_focus(true)
                    .multiline(true)
                    .value(prompt)
                    .h(px(280.))
                    .flex_shrink_1()
                    .min_h(px(80.))
                    .p(px(12.))
                    .rounded(px(8.))
                    .bg(rgb(ui.paper))
                    .font_family("monospace")
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .text_color(rgb(ui.prose))
                    .selection_color(rgb(ui.accent))
                    .on_change(move |text: &str| prompt.set(text.to_owned())),
            );
        preview.child(content).child(rule()).child(
            row()
                .flex_shrink_0()
                .p(px(14.))
                .gap(px(8.))
                .child(label(provider, 13., ui.muted).flex_1().truncate())
                .child(
                    button("Restore the original preview", reset)
                        .test_id("reset-summary")
                        .px(px(12.))
                        .disabled(move || {
                            prompt.with(|text| {
                                pending.with(|r| r.as_ref().is_none_or(|r| r.prompt == *text))
                            })
                        })
                        .disabled_style(|s| s.opacity(0.4))
                        .child(label("Reset", 13., ui.secondary)),
                )
                .child(
                    button("Cancel", move || self.go(Command::Dismiss))
                        .test_id("cancel-summary")
                        .px(px(12.))
                        .child(label("Cancel", 13., ui.secondary)),
                )
                .child(
                    primary("Summarize", Icon::Spark, send)
                        .when(is_desktop(), |button| {
                            button.child(label(key_label(shortcut), 12., ui.panel))
                        })
                        .disabled(move || prompt.with(|text| text.trim().is_empty()))
                        .disabled_style(|s| s.opacity(0.4))
                        .test_id("send-summary"),
                ),
        )
    }

    pub fn search_window(self) -> desktop::Window {
        let mut attributes = WindowAttributes::default();
        attributes.close_on_blur = Some(true);
        attributes.close_on_escape = Some(true);
        attributes.resizable = Some(false);
        attributes.activate = Some(true);
        desktop::window()
            .id("quick-search")
            .kind(WindowKind::Popup)
            .title("Dusk — Quick search")
            .default_size(size(px(590.), px(388.)))
            .default_position(WindowPosition::Center)
            .attributes(attributes)
            .on_open_change(move |_: &desktop::OpenChange| {
                self.popup.replace(None);
            })
            .content(move || {
                provide_context(self.theme);
                self.palette_view(Mode::Search, true)
            })
    }

    fn palette_view(self, mode: Mode, detached: bool) -> View {
        let ui = colors();
        let (icon, prompt, hint) = match &mode {
            Mode::Search => (
                Icon::Search,
                "Search notes or type a new title",
                "Type a title to create a note",
            ),
            Mode::New | Mode::NewIn(_) => (Icon::Pen, "Note title", "Type a title and press Enter"),
            Mode::NewFolder(_) => (
                Icon::NewFolder,
                "Folder name",
                "Type a folder name and press Enter",
            ),
            Mode::Extract(..) => (
                Icon::Link,
                "New note title",
                "Enter a title to replace the selection with a link",
            ),
            Mode::Move(group) => {
                let prompt = match group.entries.as_ref() {
                    [(Entry::Note(_), _)] => "Move note to…",
                    [(Entry::Folder(_), _)] => "Move folder to…",
                    _ => "Move selection to…",
                };
                (Icon::Folder, prompt, "No matching folders")
            }
            Mode::Models => (Icon::Spark, "Filter models", "No matching models"),
            Mode::Settings | Mode::SummaryPreview => unreachable!(),
            Mode::Projects => (
                Icon::Folder,
                "Find or create a project",
                "Type a name to create a project",
            ),
            Mode::NewProject => (
                Icon::NewFolder,
                "Project name",
                "Type a name and press Enter",
            ),
            Mode::Link(_) => (
                Icon::Link,
                "Link to a note",
                "Type a title to insert a link",
            ),
        };
        let catalog = stored(Vec::<Model>::new());
        let query_text = stored(String::new());
        let filter_mode = mode.clone();
        let filter = move |query: &str| {
            self.data.with(|ws| {
                if filter_mode == Mode::Models {
                    let prefs = &ws.library.preferences;
                    let model = prefs.models.get(&prefs.provider).map(String::as_str);
                    catalog.with(|models| model_choices(models, query, model))
                } else {
                    choices(filter_mode.clone(), query.trim(), &ws.library)
                }
            })
        };
        let results = stored(filter(""));
        let version = signal(0u64);
        let selected = signal(0usize);
        let list = element_ref();
        let refresh = signal(0u64);
        let status = signal(None::<String>);
        if mode == Mode::Models {
            let provider = self.data.with(|ws| ws.library.preferences.provider);
            let filter = filter.clone();
            effect(move || {
                refresh.get();
                status.set(Some(format!("Loading models from {}…", provider.name())));
                let filter = filter.clone();
                spawn(async move {
                    match summary::models(provider).await {
                        Ok(models) => {
                            catalog.replace(models);
                            results.replace(query_text.with(|text| filter(text)));
                            selected.set(0);
                            version.update(|v| *v += 1);
                            status.set(None);
                        }
                        Err(e) => status.set(Some(format!("{e:#}"))),
                    }
                });
            });
        }
        let submit = move |edit: bool| {
            let chosen = results.with(|r| {
                r.get(selected.get_untracked())
                    .map(|item| item.command.clone())
            });
            if let Some(mut cmd) = chosen {
                if edit && let Command::Open { edit, .. } = &mut cmd {
                    *edit = true;
                }
                self.go(cmd);
            }
        };
        for (key, down) in [("up", false), ("down", true)] {
            bind_key(key, move || {
                let n = results.with(|r| r.len());
                if n > 0 {
                    selected.update(|i| *i = (*i + if down { 1 } else { n - 1 }) % n);
                }
            });
        }
        bind_key("shift+enter", move || submit(true));
        let models = mode == Mode::Models;
        let field = input()
            .test_id("query")
            .cursor(Cursor::Text)
            .placeholder(prompt)
            .label(prompt)
            .auto_focus(true)
            .flex_1()
            .p(px(0.))
            .text_size(px(17.))
            .text_color(rgb(ui.text))
            .placeholder_color(rgb(ui.muted))
            .selection_color(rgb(ui.accent))
            .on_change(move |query: &str| {
                if models {
                    query_text.replace(query.to_owned());
                }
                results.replace(filter(query));
                self.error.set(None);
                selected.set(0);
                list.scroll_to_offset(px(0.), false);
                version.update(|v| *v += 1);
            })
            .on_submit(move |_: &str| submit(false));
        view()
            .key(format!("{mode:?}"))
            .cursor(Cursor::Default)
            .bg(rgb(ui.surface))
            .when(detached, |v| v.flex_1())
            .child(
                row()
                    .px(px(18.))
                    .h(px(62.))
                    .gap(px(14.))
                    .when(mode == Mode::Models, |s| {
                        s.child(tool(Icon::Left, "Back to settings", move || {
                            self.go(Command::Palette(Mode::Settings))
                        }))
                    })
                    .when(mode != Mode::Models, |s| s.child(icon.draw(20., ui.accent)))
                    .child(field)
                    .when(mode == Mode::Models, |s| {
                        s.child(
                            tool(Icon::Refresh, "Reload models", move || {
                                refresh.update(|v| *v += 1)
                            })
                            .test_id("reload-models"),
                        )
                    })
                    .child(tool(Icon::Close, "Dismiss", move || {
                        self.go(Command::Dismiss)
                    })),
            )
            .child(rule())
            .child(
                scroll()
                    .element_ref(&list)
                    .when(detached, |s| s.flex_1())
                    .when(!detached, |s| s.max_h(px(320.)).flex_shrink_1())
                    .child(dynamic(move || {
                        version.get();
                        let index = selected.get();
                        results.with(|r| {
                            let mut menu = view().gap(px(2.));
                            if r.is_empty() {
                                return menu.child(label(hint, 14., ui.muted).p(px(20.)));
                            }
                            menu = menu.p(px(8.));
                            for (i, item) in r.iter().enumerate() {
                                let active = i == index;
                                let cmd = item.command.clone();
                                let mut choice =
                                    button(item.label.clone(), move || self.go(cmd.clone()))
                                        .test_id(&format!("choice-{i}"))
                                        .gap(px(12.))
                                        .h(px(43.))
                                        .px(px(12.))
                                        .justify_start()
                                        .child(
                                            item.icon.draw(
                                                17.,
                                                if active { ui.accent } else { ui.muted },
                                            ),
                                        )
                                        .child(
                                            label(
                                                item.label.clone(),
                                                14.,
                                                if active { ui.text } else { ui.secondary },
                                            )
                                            .flex_1()
                                            .truncate(),
                                        )
                                        .child(
                                            label(item.hint.clone(), 12., ui.muted)
                                                .max_w(relative(0.32))
                                                .truncate(),
                                        );
                                if active {
                                    let active_ref = element_ref();
                                    spawn(async move {
                                        next_frame().await;
                                        active_ref.reveal(Default::default());
                                    });
                                    choice = choice
                                        .element_ref(&active_ref)
                                        .bg(rgb(ui.highlight))
                                        .child(Icon::Enter.draw(14., ui.accent));
                                }
                                menu = menu.child(choice);
                            }
                            menu
                        })
                    })),
            )
            .child(dynamic(move || {
                if let Some(error) = self.error.get() {
                    return Some(label(error, 13., ui.warm).p(px(12.)).into_element());
                }
                if let Some(message) = status.get() {
                    return Some(label(message, 13., ui.secondary).p(px(14.)).into_element());
                }
                (is_desktop() && (detached || window().width.0 > 520.)).then(|| {
                    row()
                        .px(px(18.))
                        .gap(px(16.))
                        .h(px(42.))
                        .bg(rgb(ui.panel))
                        .child(key("↵  Select"))
                        .when(mode == Mode::Search, |s| s.child(key("Shift ↵  Edit")))
                        .child(spacer())
                        .child(key("↑ ↓  Navigate"))
                        .into_element()
                })
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::{Command, Library, Mode, choices};

    #[test]
    fn search_ranks_titles_above_text_across_projects_and_links_stay_local() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut library = Library::open(dir.path().to_path_buf())?;
        library
            .project_mut()
            .create("Harbor", "Sunset at the pier")?;
        let other = library.add_project("Trips")?;
        library.projects[other].create("Sunset", "")?;
        let found = choices(Mode::Search, "sunset", &library);
        assert!(matches!(found[0].command, Command::Open {project, ..} if project == other));
        assert!(found.iter().any(|r| r.label == "Harbor"));
        let local = choices(Mode::Link(Default::default()), "sunset", &library);
        assert!(!local.iter().any(|r| r.label == "Sunset"));
        let unmatched = choices(Mode::Search, "Moonrise", &library);
        assert!(matches!(&unmatched[0].command, Command::Create(title) if title == "Moonrise"));
        Ok(())
    }
}

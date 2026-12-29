use crate::{
    app::{Command, Controller, bind_key},
    store::Library,
    style::*,
};
use nsh_core::{
    desktop::{WindowAttributes, WindowKind, WindowPosition},
    element::{desktop, input},
    prelude::*,
};
use regex::RegexBuilder;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Search,
    New,
    Projects,
    NewProject,
    Link,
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
    if mode == Mode::New {
        if let Some(note) = project.find(query) {
            results.push(Choice::new(
                Icon::Note,
                &project.notes[note].title,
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
                format!("Create “{query}”"),
                &project.name,
                Command::Create(query.into()),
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
        if p != library.current && mode == Mode::Link {
            continue;
        }
        for &i in &group.recent {
            let note = &group.notes[i];
            let rank = if query.is_empty() {
                0
            } else if let Some(found) = matcher.as_ref().and_then(|r| r.find(&note.title)) {
                if found.len() == note.title.len() {
                    0
                } else if found.start() == 0 {
                    1
                } else {
                    2
                }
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
        let create = if mode == Mode::Link {
            Choice::new(
                Icon::Link,
                format!("Link to “{query}”"),
                "New title",
                Command::Insert(query.into()),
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
        let command = if mode == Mode::Link {
            Command::Insert(note.title.clone())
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
        results.push(Choice::new(image, &note.title, hint, command));
    }
    if results.len() > 1
        && matches!(results[0].command, Command::Create(_) | Command::Insert(_))
        && !query.is_empty()
        && project.find(query).is_none()
    {
        results.swap(0, 1);
    }
    results
}

impl Controller {
    pub fn overlay(self, mode: Mode) -> View {
        view()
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
                    .on_press(move || self.go(Command::Dismiss)),
            )
            .child(
                view()
                    .mt(px(if is_desktop() { 70. } else { 14. }))
                    .w_full()
                    .max_w(px(590.))
                    .max_h(relative(0.8))
                    .rounded(px(15.))
                    .shadow_2xl()
                    .border_1()
                    .border_color(rgb(0x464353))
                    .overflow_hidden()
                    .child(self.palette_view(mode, false)),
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
            .content(move || self.palette_view(Mode::Search, true))
    }

    fn palette_view(self, mode: Mode, detached: bool) -> View {
        let (icon, prompt, hint) = match mode {
            Mode::Search => (
                Icon::Search,
                "Search notes or type a new title",
                "Type a title to create a note",
            ),
            Mode::New => (Icon::Pen, "Note title", "Type a title and press Enter"),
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
            Mode::Link => (
                Icon::Link,
                "Link to a note",
                "Type a title to insert a link",
            ),
        };
        let filter = move |query: &str| {
            self.data
                .with(|ws| choices(mode, query.trim(), &ws.library))
        };
        let results = stored(filter(""));
        let version = signal(0u64);
        let selected = signal(0usize);
        let list = element_ref();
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
        let field = input()
            .test_id("query")
            .placeholder(prompt)
            .label(prompt)
            .auto_focus(true)
            .flex_1()
            .p(px(0.))
            .text_size(px(17.))
            .text_color(rgb(TEXT))
            .placeholder_color(rgb(MUTED))
            .selection_color(rgb(ACCENT))
            .on_change(move |query: &str| {
                results.replace(filter(query));
                self.error.set(None);
                selected.set(0);
                list.scroll_to_offset(px(0.), false);
                version.update(|v| *v += 1);
            })
            .on_submit(move |_: &str| submit(false));
        view()
            .key(format!("{mode:?}"))
            .bg(rgb(SURFACE))
            .when(detached, |v| v.flex_1())
            .child(
                row()
                    .px(px(18.))
                    .h(px(62.))
                    .gap(px(14.))
                    .child(icon.draw(20., ACCENT))
                    .child(field)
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
                                return menu.child(label(hint, 14., MUTED).p(px(20.)));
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
                                            item.icon
                                                .draw(17., if active { ACCENT } else { MUTED }),
                                        )
                                        .child(
                                            label(
                                                item.label.clone(),
                                                14.,
                                                if active { TEXT } else { SECONDARY },
                                            )
                                            .flex_1()
                                            .truncate(),
                                        )
                                        .child(
                                            label(item.hint.clone(), 12., MUTED)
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
                                        .bg(rgb(HIGHLIGHT))
                                        .child(Icon::Enter.draw(14., ACCENT));
                                }
                                menu = menu.child(choice);
                            }
                            menu
                        })
                    })),
            )
            .child(dynamic(move || {
                if let Some(error) = self.error.get() {
                    return Some(label(error, 13., WARM).p(px(12.)).into_element());
                }
                (is_desktop() && (detached || window().width.0 > 520.)).then(|| {
                    row()
                        .px(px(18.))
                        .gap(px(16.))
                        .h(px(42.))
                        .bg(rgb(PANEL))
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
        let local = choices(Mode::Link, "sunset", &library);
        assert!(!local.iter().any(|r| r.label == "Sunset"));
        let unmatched = choices(Mode::Search, "Moonrise", &library);
        assert!(matches!(&unmatched[0].command, Command::Create(title) if title == "Moonrise"));
        Ok(())
    }
}

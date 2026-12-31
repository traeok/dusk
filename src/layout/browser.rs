use super::*;
use crate::store::Project;
use nsh_core::{Cursor, element::overlay, overlay::Align};
use std::{collections::HashMap, path::Path};

// Both views use the same folder-first tree and the project's recent note order.
pub(super) fn tree_rows(project: &Project, collapsed: &HashSet<String>) -> Vec<(Entry, usize)> {
    let mut children = HashMap::<_, Vec<_>>::new();
    for (i, path) in project.folders.iter().enumerate() {
        children
            .entry(split(path).0)
            .or_default()
            .push(Entry::Folder(i));
    }
    for &i in &project.recent {
        children
            .entry(project.notes[i].folder())
            .or_default()
            .push(Entry::Note(i));
    }
    let mut stack = vec![children.remove("").unwrap_or_default().into_iter()];
    let mut rows = Vec::new();
    while let Some(items) = stack.last_mut() {
        let Some(item) = items.next() else {
            stack.pop();
            continue;
        };
        rows.push((item, stack.len() - 1));
        if let Entry::Folder(i) = item {
            let path = &project.folders[i];
            if !collapsed.contains(path)
                && let Some(nested) = children.remove(path.as_str())
            {
                stack.push(nested.into_iter());
            }
        }
    }
    rows
}

fn filtered_rows(
    project: &Project,
    collapsed: &HashSet<String>,
    query: &str,
) -> Vec<(Entry, usize)> {
    let mut rows = tree_rows(project, collapsed);
    if query.is_empty() {
        return rows;
    }
    // Keep the ancestors of matching notes so identical titles remain distinct.
    let mut matches = HashSet::new();
    for key in project
        .folders
        .iter()
        .map(String::as_str)
        .chain(project.notes.iter().map(|n| n.key.as_str()))
    {
        if key.to_lowercase().contains(query) {
            matches.insert(key);
            let mut parent = split(key).0;
            while !parent.is_empty() && matches.insert(parent) {
                parent = split(parent).0;
            }
        }
    }
    rows.retain(|(entry, _)| matches.contains(project.key(*entry)));
    rows
}

impl Controller {
    pub(super) fn browser_popover(self, anchor: ElementRef) -> impl IntoElement {
        let ui = colors();
        let (project, active, initial) = self.data.with(|ws| {
            let project = ws.library.project();
            let mut collapsed = project.collapsed.clone();
            if let Some(note) = ws.library.note() {
                collapsed.retain(|folder| !Path::new(note.folder()).starts_with(folder));
            }
            (
                ws.library.current,
                project.active.map(Entry::Note),
                collapsed,
            )
        });
        let collapsed = signal(initial);
        let filtered = signal(HashSet::<String>::new());
        let query = signal(String::new());
        let selected = signal(active);
        let folders = move || {
            if query.get().is_empty() {
                collapsed
            } else {
                filtered
            }
        };
        let rows = computed(move || {
            let query = query.get();
            self.data.with(|ws| {
                folders().with(|closed| filtered_rows(ws.library.project(), closed, &query))
            })
        });
        let choose = move |entry: Entry, edit: bool| match entry {
            Entry::Folder(i) => {
                let path = self.data.with(|ws| ws.library.project().folders[i].clone());
                folders().update(|closed| {
                    if !closed.remove(&path) {
                        closed.insert(path);
                    }
                });
                selected.set(Some(entry));
            }
            Entry::Note(_) if Some(entry) == active && !edit => self.go(Command::Dismiss),
            Entry::Note(note) => self.go(Command::Open {
                project,
                note,
                edit,
            }),
        };
        let submit = move |edit| {
            if let Some(entry) = selected.get_untracked() {
                choose(entry, edit);
            }
        };
        for (key, down) in [("up", false), ("down", true)] {
            bind_key(key, move || {
                rows.with_untracked(|rows| {
                    let n = rows.len();
                    if n == 0 {
                        return;
                    }
                    let current = selected.get_untracked();
                    let i = rows.iter().position(|(item, _)| Some(*item) == current);
                    let next = match i {
                        Some(i) if down => (i + 1) % n,
                        Some(i) => (i + n - 1) % n,
                        None if down => 0,
                        None => n - 1,
                    };
                    selected.set(Some(rows[next].0));
                });
            });
        }
        bind_key("shift+enter", move || submit(true));
        let search = input()
            .test_id("browser-search")
            .cursor(Cursor::Text)
            .label("Search this project")
            .placeholder("Search files and folders")
            .auto_focus(is_desktop())
            .flex_1()
            .min_w(px(0.))
            .h(px(36.))
            .p(px(0.))
            .text_size(px(14.))
            .text_color(rgb(ui.text))
            .placeholder_color(rgb(ui.muted))
            .selection_color(rgb(ui.accent))
            .on_change(move |value: &str| {
                let term = value.trim().to_lowercase();
                let empty = term.is_empty();
                filtered.set(HashSet::new());
                query.set(term);
                selected.set(rows.with_untracked(|rows| {
                    if empty && rows.iter().any(|(item, _)| Some(*item) == active) {
                        return active;
                    }
                    rows.iter()
                        .find(|(item, _)| matches!(item, Entry::Note(_)))
                        .or_else(|| rows.first())
                        .map(|(item, _)| *item)
                }));
            })
            .on_submit(move |_: &str| submit(false));
        overlay()
            .anchor(&anchor)
            .align(Align::Start)
            .offset(px(6.))
            .margin(px(10.))
            .on_cancel(move || self.go(Command::Dismiss))
            .on_press_outside(move |_: &Point<Points>| self.go(Command::Dismiss))
            .child(
                view()
                    .test_id("file-browser")
                    .w(px(356.))
                    .max_w(|| px(window().width.0 - 20.))
                    .p(px(7.))
                    .gap(px(6.))
                    .rounded(px(14.))
                    .bg(rgb(ui.surface))
                    .border_1()
                    .border_color(rgb(ui.line))
                    .shadow_lg()
                    .child(
                        row()
                            .px(px(10.))
                            .gap(px(9.))
                            .rounded(px(8.))
                            .bg(rgb(ui.paper))
                            .child(I::Search.draw(16., ui.muted))
                            .child(search),
                    )
                    .child(
                        scroll()
                            .max_h(|| {
                                px((window().height.0 - keyboard_height().0 - 134.)
                                    .clamp(80., 386.))
                            })
                            .child(dynamic(move || {
                                let selected = selected.get();
                                rows.with(|rows| {
                                    folders().with(|closed| {
                                        self.data.with(|ws| {
                                            browser_rows(
                                                ws.library.project(),
                                                rows,
                                                closed,
                                                selected,
                                                choose,
                                            )
                                        })
                                    })
                                })
                            })),
                    ),
            )
    }
}

fn browser_rows(
    project: &Project,
    rows: &[(Entry, usize)],
    closed: &HashSet<String>,
    selected: Option<Entry>,
    choose: impl Fn(Entry, bool) + Copy + 'static,
) -> View {
    let ui = colors();
    let mut list = view().gap(px(2.));
    if rows.is_empty() {
        return list.child(label("No matching files or folders", 13., ui.muted).p(px(12.)));
    }
    for &(entry, depth) in rows {
        let current = matches!(entry, Entry::Note(i) if project.active == Some(i));
        let highlighted = Some(entry) == selected;
        let key = project.key(entry);
        let (id, icon) = match entry {
            Entry::Folder(i) => (format!("browser-folder-{i}"), I::Folder),
            Entry::Note(i) => (
                format!("browser-note-{i}"),
                if project.notes[i].date.is_some() {
                    I::Calendar
                } else {
                    I::Note
                },
            ),
        };
        let mut item = button(key.to_owned(), move || choose(entry, false))
            .test_id(&id)
            .justify_start()
            .pl(px(8. + depth.min(6) as f32 * 15.))
            .pr(px(10.))
            .gap(px(7.))
            .h(px(if is_desktop() { 33. } else { 42. }));
        if matches!(entry, Entry::Folder(_)) {
            let arrow = if closed.contains(key) {
                I::Right
            } else {
                I::Down
            };
            item = item.child(arrow.draw(12., ui.muted));
        } else {
            item = item.child(view().w(px(12.)));
        }
        if highlighted {
            let element = element_ref();
            spawn(async move {
                next_frame().await;
                element.reveal(Default::default());
            });
            item = item
                .element_ref(&element)
                .bg(rgb(ui.highlight))
                .hover(|s| s.bg(rgb(ui.highlight)));
        }
        let ink = if highlighted || current {
            ui.accent
        } else {
            ui.secondary
        };
        let icon_ink = if matches!(entry, Entry::Folder(_)) || current {
            ui.accent
        } else {
            ui.muted
        };
        list = list.child(
            item.child(icon.draw(15., icon_ink))
                .child(
                    label(split(key).1.to_owned(), 13.5, ink)
                        .flex_1()
                        .truncate(),
                )
                .when(current, |s| s.child(I::Check.draw(14., ui.accent))),
        );
    }
    list
}

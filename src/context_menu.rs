use crate::{
    app::{Command, Controller, Page},
    palette::Mode,
    store::Entry,
};
use nsh_core::{
    desktop::MenuRole,
    element::desktop::{self, MenuItem as Item},
    platform::Os,
    prelude::*,
};
use std::path::PathBuf;

fn copy(label: &str, value: String) -> Item {
    Item::new(label).on_select(move || drop(set_clipboard_text(value.clone())))
}

impl Controller {
    fn popup(self, event: &ContextMenuEvent, items: Vec<Item>) {
        // An autosave can rebuild the sidebar while the menu is open.
        self.owner
            .run(|| drop(desktop::popup_menu_at(items, event.page_position)));
    }

    fn action(self, label: &str, cmd: Command) -> Item {
        Item::new(label).on_select(move || self.go(cmd.clone()))
    }

    fn reveal(self, path: PathBuf) -> Item {
        let label = match os() {
            Os::MacOs => "Show in Finder",
            Os::Windows => "Show in File Explorer",
            _ => "Show in File Manager",
        };
        Item::new(label).on_select(move || {
            let reveal = reveal_path(path.clone());
            spawn(async move {
                if let Err(e) = reveal.await {
                    self.error.set(Some(e));
                }
            });
        })
    }

    pub fn project_menu(self, event: &ContextMenuEvent) {
        use Command::*;
        let dir = self.data.with(|ws| ws.library.project().dir.clone());
        self.popup(
            event,
            vec![
                self.action("New Note…", Palette(Mode::New))
                    .shortcut("mod+n"),
                self.action("New Folder…", Palette(Mode::NewFolder(None))),
                Item::separator(),
                self.action("Switch Project…", Palette(Mode::Projects)),
                self.action("New Project…", Palette(Mode::NewProject)),
                Item::separator(),
                self.action("Open Project Folder", Reveal),
                copy("Copy Project Path", dir.display().to_string()),
                self.action("Refresh", Reload).shortcut("mod+r"),
                Item::separator(),
                self.action("Settings…", Palette(Mode::Settings))
                    .shortcut("mod+,"),
            ],
        );
    }

    pub fn folder_menu(self, event: &ContextMenuEvent, i: usize) {
        use Command::*;
        let (folder, path, collapsed) = self.data.with(|ws| {
            let project = ws.library.project();
            let folder = &project.folders[i];
            (
                folder.clone(),
                project.dir.join(folder),
                project.collapsed.contains(folder),
            )
        });
        self.popup(
            event,
            vec![
                self.action("New Note Here…", Palette(Mode::NewIn(i))),
                self.action("New Subfolder…", Palette(Mode::NewFolder(Some(i)))),
                Item::separator(),
                self.action("Rename Folder…", Palette(Mode::Rename(Entry::Folder(i)))),
                self.action(
                    if collapsed {
                        "Expand Folder"
                    } else {
                        "Collapse Folder"
                    },
                    ToggleFolder(folder),
                ),
                copy("Copy Folder Path", path.display().to_string()),
                self.reveal(path),
            ],
        );
    }

    pub fn note_menu(self, event: &ContextMenuEvent, i: usize) {
        use Command::*;
        let (project, active, editing, can_move, key, link, path) = self.data.with(|ws| {
            let p = ws.library.project();
            let n = &p.notes[i];
            (
                ws.library.current,
                ws.page == Page::Note && p.active == Some(i),
                ws.editing,
                !p.folders.is_empty(),
                n.key.clone(),
                n.wiki_link(),
                n.path().to_owned(),
            )
        });
        let open = |edit| Open {
            project,
            note: i,
            edit,
        };
        let mut items = if active {
            vec![self.action(
                if editing { "Preview" } else { "Edit Note" },
                Edit(!editing),
            )]
        } else {
            vec![
                self.action("Open Note", open(false)),
                self.action("Edit Note", open(true)),
            ]
        };
        items.extend([
            Item::separator(),
            self.action("Rename…", Palette(Mode::Rename(Entry::Note(i)))),
            self.action("Move to Folder…", Palette(Mode::Move(i)))
                .disabled(!can_move),
            self.action("Duplicate", Duplicate(i)),
            Item::separator(),
            copy("Copy Note Link", link),
            Item::new("Copy Markdown").on_select(move || {
                let body = self.data.with(|ws| {
                    if active {
                        ws.draft.clone()
                    } else {
                        ws.library.project().notes[i].body.clone()
                    }
                });
                drop(set_clipboard_text(body));
            }),
            copy("Copy File Path", path.display().to_string()),
            self.reveal(path),
            Item::separator(),
            Item::new("Move to Trash…")
                .destructive(true)
                .on_select(move || {
                    self.trash_note(project, i, key.clone());
                }),
        ]);
        self.popup(event, items);
    }

    fn trash_note(self, project: usize, i: usize, key: String) {
        let answer = nsh_base::alert_dialog()
            .title(format!("Move “{key}” to the Trash?"))
            .description("The Markdown file will be moved to the system trash. Links to this note will stop working.")
            .cancel("cancel", "Cancel")
            .destructive("trash", "Move to Trash")
            .show();
        spawn(async move {
            match answer.await {
                Ok(r) if r.action.as_deref() == Some("trash") => {}
                Ok(_) => return,
                Err(e) => return self.error.set(Some(e)),
            }
            if !self.save() {
                return;
            }
            let file = self.data.with(|ws| {
                anyhow::ensure!(ws.library.current == project, "The project changed");
                let note = ws.library.project().checked_note(i)?;
                anyhow::ensure!(note.key == key, "The note changed");
                Ok(note.path().to_owned())
            });
            let path = match file {
                Ok(path) => path,
                Err(e) => return self.error.set(Some(format!("{e:#}"))),
            };
            match move_to_trash(path).await {
                Ok(_) => self.go(Command::Reload),
                Err(e) => self.error.set(Some(e)),
            }
        });
    }

    pub fn editor_menu(self, event: &ContextMenuEvent, range: Selection) {
        use crate::editor::Format::*;
        use MenuRole::*;
        let format =
            |label: &str, style| Item::new(label).on_select(move || self.format(range, style));
        let selected = range.start != range.end;
        self.editor.focus();
        self.popup(
            event,
            vec![
                Item::role(Undo),
                Item::role(Redo),
                Item::separator(),
                Item::role(Cut).disabled(!selected),
                Item::role(Copy).disabled(!selected),
                Item::role(Paste),
                Item::role(SelectAll),
                Item::separator(),
                Item::submenu(
                    "Format",
                    [
                        format("Bold", Inline("**")),
                        format("Italic", Inline("_")),
                        format("Strikethrough", Inline("~~")),
                        format("Inline Code", Inline("`")),
                        format("Code Block", CodeBlock),
                    ],
                ),
                Item::submenu(
                    "Turn Into",
                    [
                        format("Paragraph", Lines("")),
                        format("Heading 1", Lines("# ")),
                        format("Heading 2", Lines("## ")),
                        format("Heading 3", Lines("### ")),
                        Item::separator(),
                        format("Bulleted List", Lines("- ")),
                        format("Numbered List", Lines("1. ")),
                        format("Checklist", Lines("- [ ] ")),
                        format("Block Quote", Lines("> ")),
                    ],
                ),
                self.action("Link to Note…", Command::Palette(Mode::Link(range)))
                    .shortcut("mod+l"),
                format("Web Link", WebLink),
                Item::new("Insert Date").on_select(move || {
                    let date = self.data.with(|ws| {
                        ws.library
                            .preferences
                            .date_format
                            .format(chrono::Local::now().date_naive())
                    });
                    self.replace(range, date);
                }),
                self.action(
                    "Extract to New Note…",
                    Command::Palette(Mode::Extract(range)),
                )
                .disabled(!selected),
                Item::separator(),
                self.action("Preview", Command::Edit(false))
                    .shortcut("escape"),
            ],
        );
    }
}

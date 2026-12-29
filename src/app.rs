use crate::{
    palette::Mode,
    preferences::{Preferences, Theme},
    reader::Link,
    store::{Entry, Library},
    summary,
};
use anyhow::{Context as _, Result, ensure};
use chrono::{Local, NaiveDate};
use nsh_core::{
    desktop::WindowAttributes, element::desktop, keymap::When, platform::Lifecycle, prelude::*,
};
use std::{path::PathBuf, time::Duration};

#[cfg(test)]
mod spotlight_tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Note,
    Calendar(NaiveDate),
    Graph,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Location {
    project: usize,
    note: Option<usize>,
    page: Page,
}

#[derive(Clone)]
pub(crate) enum Command {
    Palette(Mode),
    Open {
        project: usize,
        note: usize,
        edit: bool,
    },
    Switch(usize),
    AddProject(String),
    Create(String),
    Follow(Link),
    AddFolder(String, String),
    ToggleFolder(String),
    Move(usize, String),
    Rename(Entry, String),
    Duplicate(usize),
    Extract(Selection, String),
    Daily(NaiveDate),
    Today,
    Calendar,
    Month(NaiveDate),
    Graph,
    Edit(bool),
    Insert(Selection, String),
    Toggle(usize),
    Model(Option<String>),
    Summary,
    RetrySummary,
    CloseSummary,
    CopySummary,
    Back,
    Forward,
    Sidebar,
    Reveal,
    Reload,
    Save,
    Recover,
    Dismiss,
}

#[derive(PartialEq)]
pub(crate) enum Summary {
    Pending,
    Ready(String),
    Error(String),
}

pub(crate) struct Workspace {
    pub library: Library,
    pub page: Page,
    pub editing: bool,
    pub draft: String,
    pub dirty: bool,
    pub backlinks: Vec<usize>,
    back: Vec<Location>,
    forward: Vec<Location>,
}

impl Workspace {
    pub fn new(library: Library) -> Self {
        let mut ws = Self {
            library,
            page: Page::Note,
            editing: false,
            draft: String::new(),
            dirty: false,
            backlinks: vec![],
            back: vec![],
            forward: vec![],
        };
        ws.load(false);
        ws
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }
    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    fn location(&self) -> Location {
        Location {
            project: self.library.current,
            note: self.library.project().active,
            page: self.page,
        }
    }

    pub fn page_name(&self) -> &str {
        match self.page {
            Page::Calendar(_) => "Calendar",
            Page::Graph => "Graph",
            Page::Note => self.library.note().map_or("Notes", |n| &n.key),
        }
    }

    fn load(&mut self, edit: bool) {
        self.editing = false;
        self.backlinks.clear();
        self.draft.clear();
        if self.page == Page::Note
            && let Some(note) = self.library.note()
        {
            self.editing = edit || note.body.is_empty();
            self.draft.clone_from(&note.body);
            let project = self.library.project();
            for (i, other) in project.notes.iter().enumerate() {
                if Some(i) != project.active
                    && other
                        .links
                        .iter()
                        .any(|link| project.resolve(i, link) == project.active)
                {
                    self.backlinks.push(i);
                }
            }
        }
    }

    fn save(&mut self) -> Result<()> {
        if self.dirty {
            self.library.project_mut().save(self.draft.clone())?;
            self.dirty = false;
        }
        Ok(())
    }

    fn recover(&mut self) -> Result<()> {
        let note = self.library.note().context("No open note to recover")?;
        let name = format!(
            "{} (copy {})",
            note.key,
            Local::now().format("%Y%m%d-%H%M%S")
        );
        let index = self.library.project_mut().create(&name, &self.draft)?;
        self.library.project_mut().active = Some(index);
        self.dirty = false;
        self.library.remember()?;
        self.reload()?;
        Ok(())
    }

    fn reload(&mut self) -> Result<()> {
        self.library = Library::open(self.library.root.clone())?;
        self.back.clear();
        self.forward.clear();
        self.load(self.editing);
        Ok(())
    }

    fn navigate(&mut self, command: Command) -> Result<()> {
        use Command::*;
        let here = self.location();
        let mut to = here;
        let mut edit = false;
        let mut record = true;
        match command {
            AddProject(name) => {
                let project = self.library.add_project(&name)?;
                return self.navigate(Switch(project));
            }
            Switch(project) => {
                let group = self
                    .library
                    .projects
                    .get(project)
                    .context("Project no longer exists")?;
                to = Location {
                    project,
                    note: group.active,
                    page: Page::Note,
                };
            }
            Open {
                project,
                note,
                edit: editing,
            } => {
                let group = self
                    .library
                    .projects
                    .get(project)
                    .context("Project no longer exists")?;
                ensure!(note < group.notes.len(), "Note no longer exists");
                to = Location {
                    project,
                    note: Some(note),
                    page: Page::Note,
                };
                edit = editing;
            }
            Create(title) => {
                to.note = Some(self.library.project_mut().open_or_create(&title)?);
                to.page = Page::Note;
            }
            Follow(link) => {
                let p = self.library.project();
                let key = p.target(p.active.context("No open note")?, &link)?;
                return self.navigate(Create(key));
            }
            Duplicate(i) => {
                to.note = Some(self.library.project_mut().duplicate(i)?);
                to.page = Page::Note;
                edit = true;
            }
            Move(i, folder) => {
                self.library.project_mut().move_note(i, &folder)?;
                self.load(self.editing);
                return Ok(());
            }
            Rename(entry, title) => {
                self.library.project_mut().rename(entry, &title)?;
                self.load(self.editing);
                return Ok(());
            }
            Today => return self.navigate(Daily(Local::now().date_naive())),
            Daily(date) => {
                if let Some(i) = self.library.project().daily(date) {
                    to.note = Some(i);
                    to.page = Page::Note;
                } else {
                    return self
                        .navigate(Create(self.library.preferences.date_format.format(date)));
                }
            }
            Calendar => {
                let date = self
                    .library
                    .note()
                    .and_then(|n| n.date)
                    .unwrap_or_else(|| Local::now().date_naive());
                to.page = Page::Calendar(date);
            }
            Month(date) => {
                self.page = Page::Calendar(date);
                return Ok(());
            }
            Graph => to.page = Page::Graph,
            Back | Forward => {
                let (from, dest) = if matches!(command, Back) {
                    (&mut self.back, &mut self.forward)
                } else {
                    (&mut self.forward, &mut self.back)
                };
                let Some(previous) = from.pop() else {
                    return Ok(());
                };
                dest.push(here);
                to = previous;
                record = false;
            }
            Edit(enabled) => {
                if here.page == Page::Note && here.note.is_some() {
                    self.editing = enabled;
                }
                return Ok(());
            }
            Toggle(offset) => {
                let mut body = self.draft.clone();
                let checked = match body.as_bytes().get(offset) {
                    Some(b' ') => "x",
                    Some(b'x' | b'X') => " ",
                    _ => return Ok(()),
                };
                body.replace_range(offset..offset + 1, checked);
                self.library.project_mut().save(body.clone())?;
                self.draft = body;
                return Ok(());
            }
            Reload => return self.reload(),
            _ => unreachable!("not a navigation command"),
        }
        if here != to && record {
            self.back.push(here);
            self.forward.clear();
        }
        self.library.current = to.project;
        self.library.project_mut().active = to.note;
        if to.page == Page::Note
            && let Some(note) = self.library.note()
        {
            let folder = note.folder().to_owned();
            self.library.project_mut().expand(&folder);
        }
        self.page = to.page;
        self.load(edit);
        Ok(())
    }
}

// Native input owns the caret, composition and undo history. A change to the
// save indicator or a search query must never replace the editor subtree.
#[derive(Clone, Copy)]
pub(crate) struct Controller {
    pub data: Stored<Workspace>,
    pub editor: ElementRef,
    pub revision: Signal<u64>,
    pub notes_revision: Signal<u64>,
    pub preferences_revision: Signal<u64>,
    pub stats: Signal<(usize, bool)>,
    pub sidebar: Signal<bool>,
    pub theme: Signal<Theme>,
    pub narrow: Memo<bool>,
    pub drawer: Signal<bool>,
    pub palette: Signal<Option<Mode>>,
    pub popup: Stored<Option<desktop::WindowRef>>,
    pub error: Signal<Option<String>>,
    pub summary: Signal<Option<Summary>>,
    pub copied: Signal<bool>,
    main: Stored<desktop::WindowRef>,
    pub owner: Owner,
    saving: Stored<Option<Spawned<()>>>,
    summarizing: Stored<Option<Spawned<()>>>,
}

impl Controller {
    pub fn open() -> Result<Self> {
        let root = std::env::var_os("DUSK_HOME")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                if is_desktop() {
                    dirs::document_dir().or_else(dirs::home_dir)
                } else {
                    data_dir()
                }
                .map(|dir| dir.join("Dusk"))
            })
            .context("Cannot find a directory for your notes")?;
        let this = Self::new(Library::open(root)?);
        this.bind();
        Ok(this)
    }

    fn new(library: Library) -> Self {
        let ws = Workspace::new(library);
        let words = ws.library.note().map_or(0, |n| n.words);
        Self {
            theme: signal(ws.library.preferences.theme),
            data: stored(ws),
            editor: element_ref(),
            revision: signal(0),
            notes_revision: signal(0),
            preferences_revision: signal(0),
            stats: signal((words, false)),
            sidebar: signal(true),
            narrow: computed(|| window().width.0 < 810.),
            drawer: signal(false),
            palette: signal(None),
            popup: stored(None),
            error: signal(None),
            summary: signal(None),
            copied: signal(false),
            main: stored(desktop::current_window()),
            owner: Owner::current(),
            saving: stored(None),
            summarizing: stored(None),
        }
    }

    fn bind(self) {
        effect(move || {
            use nsh_core::platform::Appearance;
            set_color_scheme(if self.theme.get() == Theme::Linen {
                Appearance::Light
            } else {
                Appearance::Dark
            });
        });
        on_back_press(move || {
            if self.escape() {
                return true;
            }
            if self.data.with(|ws| ws.can_go_back()) {
                self.go(Command::Back);
                return true;
            }
            false
        });
        effect(move || {
            if lifecycle() != Lifecycle::Active {
                self.save();
            }
        });
        effect(move || {
            if !self.narrow.get() {
                self.drawer.set(false);
            }
        });
        if !is_desktop() {
            return;
        }
        let main = self.main.get();
        let mut attributes = WindowAttributes::default();
        attributes.close_on_press = Some(false);
        main.set(attributes);
        main.on_close_press(move |_| {
            if self.save() {
                desktop::quit();
            }
        });
        desktop::on_quit_request(move || {
            if self.save() {
                desktop::quit();
            } else {
                desktop::cancel_quit_request();
            }
        });
        main.on_focus_change(move |focused| {
            if !focused {
                self.save();
            }
        });
        effect(move || {
            self.revision.get();
            let mut attrs = WindowAttributes::default();
            attrs.title =
                Some(self.data.with(|ws| {
                    format!("{} — {} — Dusk", ws.page_name(), ws.library.project().name)
                }));
            self.main.get().set(attrs);
        });
        let registration = desktop::register_global_shortcut("ctrl+alt+space", move || {
            let foreground = self
                .main
                .get()
                .state()
                .is_some_and(|s| s.focused && s.visible && !s.minimized);
            self.quick_search(foreground);
        });
        spawn(async move {
            if !registration.await {
                self.error.set(Some(
                    "Global search shortcut unavailable. Use Search in Dusk.".into(),
                ));
            }
        });
        for (key, command) in [
            ("mod+k", Command::Palette(Mode::Search)),
            ("mod+,", Command::Palette(Mode::Settings)),
            ("mod+n", Command::Palette(Mode::New)),
            ("mod+d", Command::Today),
            ("mod+s", Command::Save),
            ("mod+b", Command::Sidebar),
            ("mod+r", Command::Reload),
            ("alt+left", Command::Back),
            ("alt+right", Command::Forward),
        ] {
            bind_key(key, move || {
                if self.in_palette() {
                    if key == "mod+k" {
                        self.go(Command::Dismiss);
                    }
                } else {
                    self.go(command.clone());
                }
            });
        }
        bind_key("mod+e", move || {
            if !self.in_palette()
                && self
                    .data
                    .with(|ws| ws.page == Page::Note && ws.library.note().is_some())
            {
                self.go(Command::Edit(!self.data.with(|ws| ws.editing)));
            }
        });
        bind_key("escape", move || {
            self.escape();
        });
    }

    fn escape(self) -> bool {
        if self.palette.get_untracked() == Some(Mode::Models) && self.popup.get().is_none() {
            self.go(Command::Palette(Mode::Settings));
        } else if self.in_palette() || self.error.get_untracked().is_some() {
            self.go(Command::Dismiss);
        } else if self.drawer.get_untracked() {
            self.drawer.set(false);
        } else if self.summary.with_untracked(Option::is_some) {
            self.go(Command::CloseSummary);
        } else if self.data.with(|ws| ws.editing) {
            self.go(Command::Edit(false));
        } else {
            return false;
        }
        true
    }

    pub fn in_palette(self) -> bool {
        self.popup.get().is_some() || self.palette.get_untracked().is_some()
    }

    fn quick_search(self, foreground: bool) {
        if self.popup.get().is_some() {
            self.close_popup();
        } else if foreground {
            if self.palette.get_untracked() == Some(Mode::Search) {
                self.go(Command::Dismiss);
            } else {
                self.go(Command::Palette(Mode::Search));
            }
        } else {
            self.error.set(None);
            self.popup
                .replace(desktop::open_window(self.search_window()));
        }
    }

    fn close_popup(self) {
        if let Some(window) = self.popup.replace(None) {
            window.close();
        }
    }

    pub fn changed(self, value: &str) {
        if !self.data.with(|ws| {
            if !ws.editing || ws.draft == value {
                return false;
            }
            ws.draft.clear();
            ws.draft.push_str(value);
            ws.dirty = true;
            true
        }) {
            return;
        }
        self.stats.set((value.split_whitespace().count(), true));
        let pending = self.owner.run(|| {
            set_timeout(Duration::from_millis(320), move || {
                self.saving.replace(None);
                self.save();
            })
        });
        if let Some(old) = self.saving.replace(Some(pending)) {
            old.cancel();
        }
    }

    pub fn save(self) -> bool {
        if let Some(old) = self.saving.replace(None) {
            old.cancel();
        }
        if !self.data.with(|ws| ws.dirty) {
            return true;
        }
        match self.data.with(Workspace::save) {
            Ok(()) => {
                self.stats.update(|(_, dirty)| *dirty = false);
                self.notes_revision.update(|r| *r += 1);
                self.error.set(None);
                true
            }
            Err(e) => {
                self.palette.set(None);
                self.close_popup();
                self.drawer.set(false);
                self.error.set(Some(format!("Not saved: {e:#}")));
                false
            }
        }
    }

    fn close_summary(self) {
        if let Some(task) = self.summarizing.replace(None) {
            task.cancel();
        }
        self.summary.set(None);
        self.copied.set(false);
    }

    fn summarize(self) -> Result<()> {
        let (title, body, provider, model) = self
            .data
            .with(|ws| {
                let prefs = &ws.library.preferences;
                ws.library.note().map(|n| {
                    (
                        n.title().to_owned(),
                        n.body.clone(),
                        prefs.provider,
                        prefs.models.get(&prefs.provider).cloned(),
                    )
                })
            })
            .context("No open note")?;
        ensure!(
            !body.trim().is_empty(),
            "Write something before summarizing this note"
        );
        if self.data.with(|ws| ws.editing) {
            self.go(Command::Edit(false));
        }
        self.close_summary();
        self.summary.set(Some(Summary::Pending));
        let task = self.owner.run(|| {
            spawn(async move {
                let result = summary::summarize(provider, model.as_deref(), &title, &body).await;
                self.summary.set(Some(match result {
                    Ok(value) => Summary::Ready(value),
                    Err(e) => Summary::Error(format!("{e:#}")),
                }));
            })
        });
        self.summarizing.replace(Some(task));
        Ok(())
    }

    pub fn configure(self, update: impl FnOnce(&mut Preferences)) -> bool {
        let result = self.data.with(|ws| {
            let previous = ws.library.preferences.clone();
            update(&mut ws.library.preferences);
            if let Err(e) = ws.library.remember() {
                ws.library.preferences = previous;
                return Err(e);
            }
            Ok((previous, ws.library.preferences.clone()))
        });
        match result {
            Ok((previous, prefs)) => {
                self.error.set(None);
                self.theme.set(prefs.theme);
                self.preferences_revision.update(|r| *r += 1);
                if previous.date_format != prefs.date_format {
                    self.revision.update(|r| *r += 1);
                } else if previous.density != prefs.density {
                    self.notes_revision.update(|r| *r += 1);
                }
                if previous.provider != prefs.provider || previous.models != prefs.models {
                    self.close_summary();
                }
                true
            }
            Err(e) => {
                self.error
                    .set(Some(format!("Could not save preferences: {e:#}")));
                false
            }
        }
    }

    pub fn go(self, cmd: Command) {
        if let Err(e) = self.execute(cmd) {
            self.error.set(Some(format!("{e:#}")));
        }
    }

    fn execute(self, cmd: Command) -> Result<()> {
        use Command::*;
        let refocus = matches!(cmd, Move(..) | Rename(..));
        let mut warning = None;
        match cmd {
            Edit(active) if self.data.with(|ws| ws.editing == active) => return Ok(()),
            Dismiss => {
                if self.popup.get().is_some() {
                    self.close_popup();
                    return Ok(());
                }
                self.palette.set(None);
                self.error.set(None);
                if self.data.with(|ws| ws.editing) {
                    self.editor.focus();
                }
                return Ok(());
            }
            Sidebar => {
                let visible = if self.narrow.get_untracked() {
                    self.drawer
                } else {
                    self.sidebar
                };
                visible.update(|v| *v = !*v);
                return Ok(());
            }
            Reveal => {
                let dir = self.data.with(|ws| ws.library.project().dir.clone());
                spawn(async move {
                    if let Err(e) = open_path(dir).await {
                        self.error.set(Some(e));
                    }
                });
                return Ok(());
            }
            ToggleFolder(folder) => {
                self.data.with(|ws| {
                    let collapsed = &mut ws.library.project_mut().collapsed;
                    if !collapsed.remove(&folder) {
                        collapsed.insert(folder);
                    }
                });
                self.notes_revision.update(|r| *r += 1);
                return self
                    .data
                    .with(|ws| ws.library.remember())
                    .context("Cannot remember folded folders");
            }
            Recover => self.data.with(Workspace::recover)?,
            _ if !self.save() => return Ok(()),
            Save => return Ok(()),
            AddFolder(parent, name) => {
                self.data
                    .with(|ws| ws.library.project_mut().add_folder(&parent, &name))?;
                self.revision.update(|r| *r += 1);
                self.go(Dismiss);
                if self.narrow.get_untracked() {
                    self.drawer.set(true);
                }
                return Ok(());
            }
            Palette(mode) => {
                if mode == Mode::Settings && self.data.with(|ws| ws.editing) {
                    self.editor.blur();
                }
                self.drawer.set(false);
                self.error.set(None);
                self.palette.set(Some(mode));
                return Ok(());
            }
            Insert(range, title) => return self.insert_link(range, &title),
            Extract(range, title) => return self.extract_note(range, &title),
            Model(model) => {
                if self.configure(|prefs| {
                    if let Some(id) = model {
                        prefs.models.insert(prefs.provider, id);
                    } else {
                        prefs.models.remove(&prefs.provider);
                    }
                }) {
                    self.go(Palette(Mode::Settings));
                }
                return Ok(());
            }
            Summary if self.summary.with_untracked(Option::is_some) => {
                self.close_summary();
                return Ok(());
            }
            Summary | RetrySummary => return self.summarize(),
            CloseSummary => {
                self.close_summary();
                return Ok(());
            }
            CopySummary => {
                self.summary.with_untracked(|s| {
                    if let Some(crate::app::Summary::Ready(body)) = s {
                        drop(set_clipboard_text(body.clone()));
                        self.copied.set(true);
                    }
                });
                return Ok(());
            }
            _ => self.data.with(|ws| -> Result<()> {
                let previous = ws.location();
                let remember = matches!(cmd, Move(..) | Rename(..) | Open { .. });
                ws.navigate(cmd)?;
                let current = ws.location();
                // A preference write can fail after the note has already opened.
                // Keep the displayed editor in sync with its actual save target.
                if (remember
                    || (current.project, current.note) != (previous.project, previous.note))
                    && let Err(e) = ws.library.remember()
                {
                    warning = Some(format!("Cannot remember the open note: {e:#}"));
                }
                Ok(())
            })?,
        }
        self.close_summary();
        self.error.set(warning);
        self.palette.set(None);
        self.drawer.set(false);
        if self.popup.get().is_some() {
            self.close_popup();
            let main = self.main.get();
            main.show();
            if main.state().is_some_and(|s| s.minimized) {
                main.restore();
            }
            main.focus();
        }
        let words = self
            .data
            .with(|ws| ws.library.note().map_or(0, |n| n.words));
        self.stats.set((words, false));
        self.theme
            .set(self.data.with(|ws| ws.library.preferences.theme));
        self.revision.update(|r| *r += 1);
        if refocus && self.data.with(|ws| ws.editing) {
            self.editor.focus();
        }
        Ok(())
    }
}

pub(crate) fn bind_key(key: &str, f: impl Fn() + 'static) {
    let options = KeyOptions {
        when: When::Always,
        ..Default::default()
    };
    on_key_with(key, options, move |_| f());
}

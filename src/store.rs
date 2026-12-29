use crate::{
    preferences::{DateFormat, Preferences},
    reader, style,
};
use anyhow::{Context, Result, bail, ensure};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::SystemTime,
};
use tempfile::NamedTempFile;

pub(crate) struct Note {
    pub key: String,
    pub body: String,
    pub preview: String,
    pub modified: SystemTime,
    pub links: Vec<reader::Link>,
    pub words: usize,
    pub date: Option<NaiveDate>,
    path: PathBuf,
}

impl Note {
    pub fn title(&self) -> &str {
        split(&self.key).1
    }

    pub fn folder(&self) -> &str {
        split(&self.key).0
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn wiki_link(&self) -> String {
        format!("[[{}]]", self.link_key(None))
    }

    pub fn link_key(&self, from: Option<&Note>) -> String {
        // A bare title resolves to a sibling first. Qualify links copied for
        // an unknown destination as well as links from inside a folder.
        if self.folder().is_empty() && from.is_none_or(|n| !n.folder().is_empty()) {
            format!("/{}", self.key)
        } else {
            self.key.clone()
        }
    }

    fn load(path: PathBuf, key: String) -> Result<Self> {
        let body =
            fs::read_to_string(&path).with_context(|| format!("Reading {}", path.display()))?;
        let modified = path.metadata()?.modified()?;
        let date = DateFormat::parse(split(&key).1);
        Ok(Self {
            links: reader::links(&body),
            words: body.split_whitespace().count(),
            preview: style::snippet(&body),
            body,
            key,
            modified,
            path,
            date,
        })
    }

    fn save(&mut self, body: String) -> Result<()> {
        if self.body == body {
            return Ok(());
        }
        let disk = fs::read_to_string(&self.path).context("Cannot read the original file")?;
        ensure!(
            disk == self.body,
            "The file changed outside Dusk. Save a copy to keep both versions."
        );
        write_file(&self.path, body.as_bytes(), true)?;
        self.modified = SystemTime::now();
        self.words = body.split_whitespace().count();
        self.preview = style::snippet(&body);
        self.links = reader::links(&body);
        self.body = body;
        Ok(())
    }
}

fn write_file(path: &Path, contents: &[u8], replace: bool) -> Result<()> {
    let mut temp = NamedTempFile::new_in(path.parent().context("Missing project folder")?)?;
    temp.write_all(contents)?;
    if replace {
        temp.persist(path)?;
    } else {
        temp.persist_noclobber(path)?;
    }
    Ok(())
}

// On a case-insensitive volume, a change in capitalization names the
// original file. Never follow a symlink at the destination for this check.
fn same_path(source: &Path, dest: &Path) -> Result<bool> {
    Ok(
        dest.try_exists()?
            && !dest.is_symlink()
            && source.canonicalize()? == dest.canonicalize()?,
    )
}

pub(crate) fn validate(name: &str) -> Result<()> {
    ensure!(!name.is_empty(), "Enter a name");
    ensure!(
        name.len() <= 180,
        "Name is too long (maximum 180 characters)"
    );
    ensure!(
        name.trim() == name && !name.starts_with('.') && !name.ends_with('.'),
        "Names cannot start or end with a space or period"
    );
    ensure!(
        !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|', '[', ']', '#'])
            && !name.chars().any(char::is_control),
        "Names cannot contain path or link characters"
    );
    let base = name
        .split('.')
        .next()
        .unwrap()
        .trim_end()
        .to_ascii_uppercase();
    let numbered = base
        .strip_prefix("COM")
        .or_else(|| base.strip_prefix("LPT"));
    ensure!(
        !matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            && !numbered.is_some_and(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_digit()),
        "This name is reserved by the system"
    );
    Ok(())
}

pub(crate) fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

pub(crate) fn split(key: &str) -> (&str, &str) {
    key.rsplit_once('/').unwrap_or(("", key))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    Folder(usize),
    Note(usize),
}

pub(crate) struct Project {
    pub name: String,
    pub dir: PathBuf,
    pub notes: Vec<Note>,
    pub folders: Vec<String>,
    pub collapsed: HashSet<String>,
    pub active: Option<usize>,
    pub recent: Vec<usize>,
    by_key: HashMap<String, usize>,
    by_title: HashMap<String, Option<usize>>,
    by_day: HashMap<NaiveDate, usize>,
}

impl Project {
    fn load(dir: PathBuf, name: String, selected: Option<&String>) -> Result<Self> {
        let mut notes = Vec::new();
        let mut folders = Vec::new();
        let mut pending = vec![String::new()];
        while let Some(folder) = pending.pop() {
            let entries = match fs::read_dir(dir.join(&folder)) {
                Ok(entries) => entries,
                Err(e) if folder.is_empty() => return Err(e.into()),
                Err(e) => {
                    eprintln!("Skipping unreadable folder {folder}: {e}");
                    continue;
                }
            };
            for entry in entries {
                let entry = entry?;
                let Ok(filename) = entry.file_name().into_string() else {
                    continue;
                };
                if filename.starts_with('.') || filename.contains('\\') {
                    continue;
                }
                let kind = entry.file_type()?;
                if kind.is_dir() {
                    let key = join(&folder, &filename);
                    folders.push(key.clone());
                    pending.push(key);
                } else if kind.is_file() {
                    let Some((title, ext)) = filename.rsplit_once('.') else {
                        continue;
                    };
                    if ext.eq_ignore_ascii_case("md") {
                        match Note::load(entry.path(), join(&folder, title)) {
                            Ok(note) => notes.push(note),
                            Err(error) => eprintln!("Skipping unreadable note: {error:#}"),
                        }
                    }
                }
            }
        }
        folders.sort_by_cached_key(|s| s.to_lowercase());
        notes.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.key.cmp(&b.key)));
        let mut project = Self {
            name,
            dir,
            recent: (0..notes.len()).collect(),
            notes,
            folders,
            collapsed: HashSet::new(),
            active: None,
            by_key: HashMap::new(),
            by_title: HashMap::new(),
            by_day: HashMap::new(),
        };
        project.index();
        project.active = selected
            .and_then(|key| project.find(key))
            .or_else(|| project.recent.first().copied());
        Ok(project)
    }

    fn index(&mut self) {
        self.by_key.clear();
        self.by_title.clear();
        self.by_day.clear();
        for (i, note) in self.notes.iter().enumerate() {
            self.by_key.insert(note.key.to_lowercase(), i);
            self.by_title
                .entry(note.title().to_lowercase())
                .and_modify(|n| *n = None)
                .or_insert(Some(i));
            if let Some(date) = note.date {
                // Prefer the project root, then a stable path if several entries share a date.
                let rank = |n: usize| (!self.notes[n].folder().is_empty(), &self.notes[n].key);
                let slot = self.by_day.entry(date).or_insert(i);
                if rank(i) < rank(*slot) {
                    *slot = i;
                }
            }
        }
    }

    pub fn daily(&self, date: NaiveDate) -> Option<usize> {
        self.by_day.get(&date).copied()
    }

    pub fn find(&self, key: &str) -> Option<usize> {
        self.by_key.get(&key.to_lowercase()).copied()
    }

    pub fn target(&self, from: usize, link: &reader::Link) -> Result<String> {
        let folder = self.notes[from].folder();
        match link {
            reader::Link::Markdown(path) => relative_key(folder, path),
            reader::Link::Wiki(path) if path.starts_with("./") || path.starts_with("../") => {
                relative_key(folder, path)
            }
            reader::Link::Wiki(path) if path.contains('/') => {
                relative_key("", path.strip_prefix('/').unwrap_or(path))
            }
            reader::Link::Wiki(title) => {
                let local = join(folder, title);
                if self.find(&local).is_some() {
                    return Ok(local);
                }
                if self.find(title).is_some() {
                    return Ok(title.clone());
                }
                match self.by_title.get(&title.to_lowercase()) {
                    Some(Some(i)) => Ok(self.notes[*i].key.clone()),
                    Some(None) => {
                        bail!("Several notes are named “{title}”. Include the folder in the link.")
                    }
                    None => Ok(local),
                }
            }
        }
    }

    pub fn resolve(&self, from: usize, link: &reader::Link) -> Option<usize> {
        self.find(&self.target(from, link).ok()?)
    }

    pub fn expand(&mut self, mut folder: &str) {
        while !folder.is_empty() {
            self.collapsed.remove(folder);
            folder = split(folder).0;
        }
    }

    // Recheck every component at write time in case a directory was replaced
    // by a symlink since the last reload.
    fn check_folder(&self, folder: &str) -> Result<PathBuf> {
        let mut path = self.dir.clone();
        ensure!(
            path.symlink_metadata()?.is_dir(),
            "Invalid project directory"
        );
        if !folder.is_empty() {
            for name in folder.split('/') {
                ensure!(
                    !matches!(name, "" | "." | "..") && !name.contains(['\\', ':']),
                    "Invalid folder path"
                );
                path.push(name);
                ensure!(path.symlink_metadata()?.is_dir(), "Invalid folder path");
            }
        }
        Ok(path)
    }

    pub fn add_folder(&mut self, parent: &str, name: &str) -> Result<()> {
        validate(name)?;
        let key = join(parent, name);
        let folded = key.to_lowercase();
        ensure!(
            !self.folders.iter().any(|s| s.to_lowercase() == folded),
            "A folder with that name already exists"
        );
        fs::create_dir(self.check_folder(parent)?.join(name)).context("Cannot create folder")?;
        self.folders.push(key);
        self.folders.sort_by_cached_key(|s| s.to_lowercase());
        self.expand(parent);
        Ok(())
    }

    pub fn create(&mut self, key: &str, body: &str) -> Result<usize> {
        let (folder, title) = split(key);
        validate(title)?;
        ensure!(
            !key.starts_with('/')
                && (folder.is_empty() || self.folders.iter().any(|s| s == folder)),
            "Choose an existing folder before creating a note"
        );
        ensure!(
            self.find(key).is_none(),
            "A note with that title already exists"
        );
        let path = self.check_folder(folder)?.join(format!("{title}.md"));
        write_file(&path, body.as_bytes(), false).context("Cannot create note")?;
        let i = self.notes.len();
        self.notes.push(Note::load(path, key.to_owned())?);
        self.index();
        self.recent.insert(0, i);
        Ok(i)
    }

    pub fn checked_note(&self, i: usize) -> Result<&Note> {
        let note = self.notes.get(i).context("Note no longer exists")?;
        self.check_folder(note.folder())?;
        ensure!(note.path.symlink_metadata()?.is_file(), "Invalid note file");
        ensure!(
            fs::read_to_string(&note.path)? == note.body,
            "The file changed outside Dusk. Refresh before continuing."
        );
        Ok(note)
    }

    pub fn duplicate(&mut self, i: usize) -> Result<usize> {
        let note = self.checked_note(i)?;
        let mut key = format!("{} (copy)", note.key);
        let mut count = 2;
        while self.find(&key).is_some() {
            key = format!("{} (copy {count})", note.key);
            count += 1;
        }
        self.create(&key, &note.body.clone())
    }

    pub fn move_note(&mut self, i: usize, folder: &str) -> Result<()> {
        let title = self.notes[i].title().to_owned();
        self.relocate(i, folder, &title)
    }

    pub fn key(&self, entry: Entry) -> &str {
        match entry {
            Entry::Note(i) => &self.notes[i].key,
            Entry::Folder(i) => &self.folders[i],
        }
    }

    pub fn rename(&mut self, entry: Entry, title: &str) -> Result<()> {
        validate(title)?;
        let old = self.key(entry).to_owned();
        let parent = split(&old).0;
        if let Entry::Note(i) = entry {
            return self.relocate(i, parent, title);
        }

        let new = join(parent, title);
        let source = self.check_folder(&old)?;
        let dest = self.check_folder(parent)?.join(title);
        let folded = new.to_lowercase();
        ensure!(
            !self
                .folders
                .iter()
                .any(|s| *s != old && s.to_lowercase() == folded)
                && (!dest.try_exists()? || same_path(&source, &dest)?),
            "A folder or file with that name already exists"
        );
        fs::rename(&source, &dest).context("Cannot rename folder")?;

        // Keep note indices stable for navigation history and the open editor.
        let prefix = format!("{old}/");
        for key in &mut self.folders {
            if *key == old || key.starts_with(&prefix) {
                let collapsed = self.collapsed.remove(key);
                key.replace_range(..old.len(), &new);
                if collapsed {
                    self.collapsed.insert(key.clone());
                }
            }
        }
        self.folders.sort_by_cached_key(|f| f.to_lowercase());
        for note in &mut self.notes {
            if note.key.starts_with(&prefix) {
                note.key.replace_range(..old.len(), &new);
                note.path = dest.join(note.path.strip_prefix(&source).unwrap());
            }
        }
        self.index();
        Ok(())
    }

    fn relocate(&mut self, i: usize, folder: &str, title: &str) -> Result<()> {
        let note = self.checked_note(i)?;
        let key = join(folder, title);
        if key == note.key {
            return Ok(());
        }
        ensure!(
            self.find(&key).is_none_or(|existing| existing == i),
            "A note with that title already exists in this folder"
        );
        let ext = note
            .path
            .extension()
            .context("Missing Markdown extension")?
            .to_string_lossy();
        let dest = self.check_folder(folder)?.join(format!("{title}.{ext}"));
        if same_path(&note.path, &dest)? {
            fs::rename(&note.path, &dest).context("Cannot rename note")?;
        } else {
            // Linking first preserves metadata and atomically refuses any existing destination.
            fs::hard_link(&note.path, &dest).context("Cannot move or rename note")?;
            if let Err(e) = fs::remove_file(&note.path) {
                let _ = fs::remove_file(dest);
                return Err(e).context("Cannot remove the original note");
            }
        }
        self.notes[i].path = dest;
        self.notes[i].key = key;
        self.notes[i].date = DateFormat::parse(title);
        self.index();
        self.expand(folder);
        Ok(())
    }

    pub fn open_or_create(&mut self, key: &str) -> Result<usize> {
        if let Some(i) = self.find(key) {
            Ok(i)
        } else {
            self.create(key, "")
        }
    }

    pub fn save(&mut self, body: String) -> Result<()> {
        let active = self.active.context("No open note")?;
        self.check_folder(self.notes[active].folder())?;
        ensure!(
            self.notes[active].path.symlink_metadata()?.is_file(),
            "Invalid note file"
        );
        self.notes[active].save(body)?;
        if let Some(at) = self.recent.iter().position(|i| *i == active) {
            self.recent[..=at].rotate_right(1);
        }
        Ok(())
    }

    pub fn edges(&self) -> Vec<(usize, usize)> {
        let mut edges = Vec::new();
        let mut seen = HashSet::new();
        for (from, note) in self.notes.iter().enumerate() {
            for link in &note.links {
                if let Some(to) = self.resolve(from, link)
                    && seen.insert((from, to))
                {
                    edges.push((from, to));
                }
            }
        }
        edges
    }
}

fn relative_key(folder: &str, path: &str) -> Result<String> {
    let mut parts: Vec<_> = folder.split('/').filter(|s| !s.is_empty()).collect();
    for part in path.split('/') {
        match part {
            "." => (),
            ".." => {
                parts.pop().context("Link points outside the project")?;
            }
            "" => bail!("Invalid link path"),
            name => parts.push(name),
        }
    }
    Ok(parts.join("/"))
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Selection {
    preferences: Preferences,
    project: String,
    notes: HashMap<String, String>,
    collapsed: HashMap<String, HashSet<String>>,
}

pub(crate) struct Library {
    pub root: PathBuf,
    pub projects: Vec<Project>,
    pub current: usize,
    pub preferences: Preferences,
}

impl Library {
    pub fn open(root: PathBuf) -> Result<Self> {
        let root = std::path::absolute(root)?;
        fs::create_dir_all(&root).with_context(|| format!("Creating {}", root.display()))?;
        let mut selection: Selection = fs::read(root.join(".dusk.json"))
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        let mut projects = Vec::new();
        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if entry.file_type()?.is_dir() && !name.starts_with('.') {
                let active = selection.notes.get(&name);
                let mut project = Project::load(entry.path(), name, active)?;
                if let Some(mut collapsed) = selection.collapsed.remove(&project.name) {
                    collapsed.retain(|folder| project.folders.contains(folder));
                    project.collapsed = collapsed;
                }
                projects.push(project);
            }
        }
        projects.sort_by_cached_key(|p| p.name.to_lowercase());
        let current = projects
            .iter()
            .position(|p| p.name == selection.project)
            .unwrap_or(0);
        let mut library = Self {
            root,
            projects,
            current,
            preferences: selection.preferences,
        };
        if library.projects.is_empty() {
            library.add_project("Personal")?;
            if !library.root.join(".dusk.json").exists() {
                let project = library.project_mut();
                let keys = KEYS.replace("{mod}", &style::shortcut(""));
                project.create("Keyboard shortcuts", &keys)?;
                project.create("Markdown examples", MARKDOWN)?;
                project.active = Some(project.create(
                    "Writing in Dusk",
                    &GUIDE.replace("{mod}", &style::shortcut("")),
                )?);
                library.remember()?;
            }
        }
        Ok(library)
    }

    pub fn add_project(&mut self, name: &str) -> Result<usize> {
        validate(name)?;
        let key = name.to_lowercase();
        if self.projects.iter().any(|p| p.name.to_lowercase() == key) {
            bail!("A project with that name already exists");
        }
        let dir = self.root.join(name);
        fs::create_dir(&dir).context("Cannot create project")?;
        let i = self.projects.len();
        self.projects
            .push(Project::load(dir, name.to_string(), None)?);
        Ok(i)
    }

    pub fn remember(&self) -> Result<()> {
        let selection = Selection {
            preferences: self.preferences.clone(),
            project: self.project().name.clone(),
            collapsed: self
                .projects
                .iter()
                .filter(|p| !p.collapsed.is_empty())
                .map(|p| (p.name.clone(), p.collapsed.clone()))
                .collect(),
            notes: self
                .projects
                .iter()
                .filter_map(|p| Some((p.name.clone(), p.notes[p.active?].key.clone())))
                .collect(),
        };
        write_file(
            &self.root.join(".dusk.json"),
            &serde_json::to_vec(&selection)?,
            true,
        )
    }

    pub fn project(&self) -> &Project {
        &self.projects[self.current]
    }
    pub fn project_mut(&mut self) -> &mut Project {
        &mut self.projects[self.current]
    }
    pub fn note(&self) -> Option<&Note> {
        let project = self.project();
        Some(&project.notes[project.active?])
    }
}

const GUIDE: &str = "Press **{mod}K** to find a note in any project. Type a new title and press **Enter** to start a note in this one.\n\n\
## A daily page\n\n\
Open **Today** for a page named after the date. In Calendar, pick a day to revisit it or write the first entry.\n\n\
- [ ] Write down one thing to revisit tomorrow\n\
- [ ] Link it to an existing note\n\n\
## Linking notes\n\n\
Put a title inside double brackets, like `[[Markdown examples]]`. Follow the link to open the note, or switch to Graph to see the connections.\n\n\
See [[Markdown examples]] and [[Keyboard shortcuts]].\n";

const MARKDOWN: &str = r#"Switch to **Edit** to see the source of this page.

## Inline styles

Use **bold**, *emphasis*, ~~a correction~~ or `inline code`. A link to [[Writing in Dusk]] stays inside this project.

> A block quote can hold a passage worth keeping.

## Tasks

- [x] Pick a title
- [ ] Make a first draft

## Code

```rust
fn main() {
    let project = "Personal";
    println!("{project}");
}
```

## Tables

| Mark | Meaning |
| --- | --- |
| `#` | Heading |
| `-` | List item |
| `---` | Divider |
"#;

const KEYS: &str = r#"Keep your hands on the keyboard while you write.

| Shortcut | Action |
| --- | --- |
| Ctrl Alt Space | Search from another app while Dusk is running |
| {mod}K | Search all projects |
| {mod}N | New note |
| {mod}D | Open today |
| {mod}E | Switch between reading and editing |
| {mod}L | Insert a link while editing |
| {mod}S | Save now |
| {mod}R | Reload project folders |
| {mod}B | Show or hide the sidebar |
| Alt Left / Right | Go back or forward |

## In search

Use the arrow keys to choose a result. **Enter** opens it, **Shift Enter** opens it for editing, and **Esc** returns to the current page.

[[Writing in Dusk]]
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn daily_pages_are_idempotent_and_scoped_to_a_project() -> Result<()> {
        let temp = tempdir()?;
        let mut lib = Library::open(temp.path().to_owned())?;
        let title = "2024-02-29";
        let first = lib.project_mut().open_or_create(title)?;
        lib.project_mut().active = Some(first);
        lib.project_mut().save("morning".into())?;
        assert_eq!(lib.project_mut().open_or_create(title)?, first);
        assert_eq!(lib.note().unwrap().body, "morning");
        lib.current = lib.add_project("Research")?;
        let second = lib.project_mut().open_or_create(title)?;
        lib.project_mut().active = Some(second);
        assert_eq!(lib.note().unwrap().body, "");
        lib.remember()?;
        let reopened = Library::open(temp.path().to_owned())?;
        assert_eq!(reopened.project().name, "Research");
        assert_eq!(
            reopened.note().unwrap().date,
            NaiveDate::from_ymd_opt(2024, 2, 29)
        );
        assert_eq!(
            fs::read_to_string(temp.path().join("Personal/2024-02-29.md"))?,
            "morning"
        );
        assert!(DateFormat::parse("2023-02-29").is_none());
        assert!(DateFormat::parse("2024-2-9").is_none());
        Ok(())
    }

    #[test]
    fn duplicate_titles_and_external_edits_never_overwrite_markdown() -> Result<()> {
        let temp = tempdir()?;
        let mut lib = Library::open(temp.path().to_owned())?;
        let p = lib.project_mut();
        let i = p.create("Résumé", "initial")?;
        p.active = Some(i);
        assert!(p.create("RÉSUMÉ", "other").is_err());
        for invalid in ["../escape", "..", "CON", "a:b", "a\\b", " "] {
            assert!(p.create(invalid, "").is_err());
        }
        assert!(p.create(&"a".repeat(181), "").is_err());
        let file = p.dir.join("Résumé.md");
        fs::write(&file, "external")?;
        assert!(p.save("internal".into()).is_err());
        assert_eq!(fs::read_to_string(file)?, "external");
        Ok(())
    }

    #[test]
    fn renaming_keeps_the_tree_and_dates_in_sync_and_refuses_collisions() -> Result<()> {
        let temp = tempdir()?;
        let mut lib = Library::open(temp.path().to_owned())?;
        let p = lib.project_mut();
        p.add_folder("", "drafts")?;
        p.add_folder("drafts", "Art")?;
        p.add_folder("", "Travel")?;
        let i = p.create("drafts/Art/sketch", "drawing")?;
        p.create("drafts/Art/Notes", "existing")?;
        p.collapsed.insert("drafts/Art".into());
        assert!(p.rename(Entry::Folder(0), "Travel").is_err());
        p.rename(Entry::Folder(0), "Drafts")?;
        assert!(p.collapsed.contains("Drafts/Art"));
        p.rename(Entry::Note(i), "Sketch")?;
        assert_eq!(p.notes[i].key, "Drafts/Art/Sketch");
        assert!(p.rename(Entry::Note(i), "Notes").is_err());
        p.rename(Entry::Note(i), "2026-12-29")?;
        assert_eq!(p.daily(DateFormat::parse("2026-12-29").unwrap()), Some(i));
        assert_eq!(fs::read_to_string(p.notes[i].path())?, "drawing");
        assert_eq!(
            fs::read_to_string(p.dir.join("Drafts/Art/Notes.md"))?,
            "existing"
        );
        Ok(())
    }

    #[test]
    fn graph_follows_real_local_links_after_edits() -> Result<()> {
        let temp = tempdir()?;
        let mut lib = Library::open(temp.path().to_owned())?;
        lib.current = lib.add_project("Fieldwork")?;
        let p = lib.project_mut();
        let a = p.create("Soil", "[[water table]] `[[Air]]` [[Missing]]")?;
        let b = p.create("Water table", "")?;
        let c = p.create("Air", "")?;
        assert_eq!(p.edges(), [(a, b)]);
        p.active = Some(a);
        p.save("[air](Air.md) [[Air]]".into())?;
        assert_eq!(p.edges(), [(a, c)]);
        Ok(())
    }

    #[test]
    fn unreadable_non_utf8_markdown_files_do_not_block_opening_library() -> Result<()> {
        let temp = tempdir()?;
        let personal = temp.path().join("Personal");
        fs::create_dir_all(&personal)?;
        fs::write(personal.join("Valid.md"), "hello")?;
        fs::write(personal.join("Corrupt.md"), [0xff, 0xfe, 0x00, 0x80])?;
        let lib = Library::open(temp.path().to_owned())?;
        assert!(lib.project().find("Valid").is_some());
        assert!(lib.project().find("Corrupt").is_none());
        Ok(())
    }

    #[test]
    fn relative_links_and_nested_selection_survive_reload() -> Result<()> {
        let temp = tempdir()?;
        let root = temp.path().join("Notes");
        for path in ["Travel/Maps", "Home", "Empty", ".hidden"] {
            fs::create_dir_all(root.join(path))?;
        }
        fs::write(root.join("Travel/Maps/One.MD"), "map")?;
        fs::write(root.join(".hidden/Secret.md"), "secret")?;
        fs::write(root.join("Travel/.ignore.md"), "hidden")?;
        let mut lib = Library::open(temp.path().to_owned())?;
        let p = lib.project_mut();
        assert_eq!(p.folders, ["Empty", "Home", "Travel", "Travel/Maps"]);
        assert_eq!(p.notes.len(), 1);
        let local = p.create("Travel/Ideas", "away")?;
        let other = p.create("Home/Ideas", "here")?;
        let index = p.create("Index", "[[Ideas]] [[one]]")?;
        let source = p.create("Travel/Plan", "[[Ideas]] [[Home/Ideas]] [map](Maps/One.md) [index](../Index.md) [bad](../../Index.md)")?;
        assert_eq!(
            p.edges(),
            [
                (index, 0),
                (source, local),
                (source, other),
                (source, 0),
                (source, index)
            ]
        );
        assert!(p.target(index, &p.notes[index].links[0]).is_err());
        assert!(p.target(source, &p.notes[source].links[4]).is_err());
        p.active = Some(other);
        assert!(p.move_note(other, "Travel").is_err());
        assert_eq!(fs::read_to_string(root.join("Travel/Ideas.md"))?, "away");
        assert_eq!(fs::read_to_string(root.join("Home/Ideas.md"))?, "here");
        p.move_note(other, "Travel/Maps")?;
        p.save("moved".into())?;
        lib.remember()?;
        let lib = Library::open(temp.path().to_owned())?;
        assert_eq!(lib.note().unwrap().key, "Travel/Maps/Ideas");
        assert_eq!(lib.note().unwrap().body, "moved");
        assert!(!root.join("Home/Ideas.md").exists());
        Ok(())
    }

    #[test]
    fn settings_are_compatible_with_old_libraries_and_model_picks_are_independent() -> Result<()> {
        use crate::preferences::Provider;
        let tmp = tempdir()?;
        fs::create_dir(tmp.path().join("Lab"))?;
        fs::write(tmp.path().join("Lab/Sample.md"), "One")?;
        fs::write(
            tmp.path().join(".dusk.json"),
            r#"{"project":"Lab","notes":{"Lab":"Sample"}}"#,
        )?;
        let mut lib = Library::open(tmp.path().to_owned())?;
        assert_eq!(lib.note().unwrap().title(), "Sample");
        assert_eq!(lib.preferences, Preferences::default());
        let date = NaiveDate::from_ymd_opt(2024, 2, 9).unwrap();
        for format in DateFormat::ALL {
            assert_eq!(DateFormat::parse(&format.format(date)), Some(date));
        }
        lib.preferences.provider = Provider::Claude;
        lib.preferences
            .models
            .insert(Provider::Claude, "alias".into());
        lib.preferences
            .models
            .insert(Provider::Codex, "codex-id".into());
        lib.remember()?;
        assert_eq!(
            Library::open(tmp.path().to_owned())?.preferences,
            lib.preferences
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_and_traversal_cannot_redirect_nested_writes() -> Result<()> {
        use std::os::unix::fs::symlink;
        let temp = tempdir()?;
        let outside = tempdir()?;
        let dir = temp.path().join("Lab");
        fs::create_dir(&dir)?;
        fs::write(outside.path().join("Secret.md"), "external")?;
        symlink(outside.path(), dir.join("Linked"))?;
        symlink(outside.path().join("Secret.md"), dir.join("Secret.md"))?;
        let mut lib = Library::open(temp.path().to_owned())?;
        let p = lib.project_mut();
        assert!(p.folders.is_empty() && p.notes.is_empty());
        for bad in ["../escape", "/outside", ".hidden", "nested/folder", "a\\b"] {
            assert!(p.add_folder("", bad).is_err());
        }
        p.add_folder("", "Local")?;
        p.active = Some(p.create("Local/Secret", "external")?);
        fs::rename(dir.join("Local"), dir.join("Backup"))?;
        symlink(outside.path(), dir.join("Local"))?;
        assert!(p.create("Local/Other", "").is_err());
        assert!(p.save("changed".into()).is_err());
        assert!(p.add_folder("Local", "test").is_err());
        assert!(p.move_note(p.active.unwrap(), "").is_err());
        assert_eq!(
            fs::read_to_string(outside.path().join("Secret.md"))?,
            "external"
        );
        Ok(())
    }
}

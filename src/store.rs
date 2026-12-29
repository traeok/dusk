use crate::{reader, style};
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
    pub title: String,
    pub body: String,
    pub preview: String,
    pub modified: SystemTime,
    pub links: Vec<String>,
    pub words: usize,
    pub date: Option<NaiveDate>,
    path: PathBuf,
}

impl Note {
    fn load(path: PathBuf, title: String) -> Result<Self> {
        let body =
            fs::read_to_string(&path).with_context(|| format!("Reading {}", path.display()))?;
        let modified = path.metadata()?.modified()?;
        let date = parse_day(&title);
        Ok(Self {
            links: reader::links(&body),
            words: body.split_whitespace().count(),
            preview: style::snippet(&body),
            body,
            title,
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

pub(crate) fn parse_day(title: &str) -> Option<NaiveDate> {
    let day = NaiveDate::parse_from_str(title, "%Y-%m-%d").ok()?;
    (day.to_string() == title).then_some(day)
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

fn validate(name: &str) -> Result<()> {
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

pub(crate) struct Project {
    pub name: String,
    pub dir: PathBuf,
    pub notes: Vec<Note>,
    pub active: Option<usize>,
    pub recent: Vec<usize>,
    by_title: HashMap<String, usize>,
}

impl Project {
    fn load(dir: PathBuf, name: String, selected: Option<&String>) -> Result<Self> {
        let mut notes = Vec::new();
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if !entry.file_type()?.is_file()
                || !path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
            {
                continue;
            }
            let Some(title) = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
                continue;
            };
            if !title.starts_with('.') {
                match Note::load(path, title) {
                    Ok(note) => notes.push(note),
                    Err(error) => eprintln!("Skipping unreadable note: {error:#}"),
                }
            }
        }
        notes.sort_by(|a, b| {
            b.modified
                .cmp(&a.modified)
                .then_with(|| a.title.cmp(&b.title))
        });
        let by_title: HashMap<_, _> = notes
            .iter()
            .enumerate()
            .map(|(i, note)| (note.title.to_lowercase(), i))
            .collect();
        let recent = (0..notes.len()).collect::<Vec<_>>();
        let active = selected
            .and_then(|n| by_title.get(&n.to_lowercase()))
            .or_else(|| recent.first())
            .copied();
        Ok(Self {
            name,
            dir,
            notes,
            recent,
            active,
            by_title,
        })
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.by_title.get(&name.to_lowercase()).copied()
    }

    pub fn create(&mut self, name: &str, body: &str) -> Result<usize> {
        validate(name)?;
        ensure!(
            self.find(name).is_none(),
            "A note with that title already exists"
        );
        let path = self.dir.join(format!("{name}.md"));
        write_file(&path, body.as_bytes(), false).context("Cannot create note")?;
        let i = self.notes.len();
        self.notes.push(Note::load(path, name.to_string())?);
        self.by_title.insert(name.to_lowercase(), i);
        self.recent.insert(0, i);
        Ok(i)
    }

    pub fn open_or_create(&mut self, name: &str) -> Result<usize> {
        if let Some(i) = self.find(name) {
            Ok(i)
        } else {
            self.create(name, "")
        }
    }

    pub fn save(&mut self, body: String) -> Result<()> {
        let active = self.active.context("No open note")?;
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
            for name in &note.links {
                if let Some(to) = self.find(name)
                    && seen.insert((from, to))
                {
                    edges.push((from, to));
                }
            }
        }
        edges
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Selection {
    project: String,
    notes: HashMap<String, String>,
}

pub(crate) struct Library {
    pub root: PathBuf,
    pub projects: Vec<Project>,
    pub current: usize,
}

impl Library {
    pub fn open(root: PathBuf) -> Result<Self> {
        fs::create_dir_all(&root).with_context(|| format!("Creating {}", root.display()))?;
        let selection: Selection = fs::read(root.join(".dusk.json"))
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
                projects.push(Project::load(entry.path(), name, active)?);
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
            project: self.project().name.clone(),
            notes: self
                .projects
                .iter()
                .filter_map(|p| Some((p.name.clone(), p.notes[p.active?].title.clone())))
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
        assert!(parse_day("2023-02-29").is_none());
        assert!(parse_day("2024-2-9").is_none());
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
}

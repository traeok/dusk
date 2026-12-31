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
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};
use tempfile::NamedTempFile;

mod links;
pub(crate) use links::LinkUpdates;

// A rename preserves the file ID. Include creation time when available to
// distinguish a newly created file that reused a deleted file's inode.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct FileId {
    volume: u64,
    index: u128,
    created: Option<SystemTime>,
}

impl FileId {
    #[cfg(unix)]
    fn read(_: &fs::File, metadata: &fs::Metadata) -> Option<Self> {
        use std::os::unix::fs::MetadataExt;
        (metadata.ino() != 0).then(|| Self {
            volume: metadata.dev(),
            index: metadata.ino().into(),
            created: metadata.created().ok(),
        })
    }

    #[cfg(windows)]
    fn read(file: &fs::File, metadata: &fs::Metadata) -> Option<Self> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ID_INFO, FileIdInfo, GetFileInformationByHandleEx,
        };
        let mut info = FILE_ID_INFO::default();
        // SAFETY: The file handle is live and the buffer matches FileIdInfo.
        let ok = unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileIdInfo,
                std::ptr::from_mut(&mut info).cast(),
                size_of::<FILE_ID_INFO>() as u32,
            )
        };
        let index = u128::from_le_bytes(info.FileId.Identifier);
        (ok != 0 && index != 0).then(|| Self {
            volume: info.VolumeSerialNumber,
            index,
            created: metadata.created().ok(),
        })
    }
}

pub(crate) struct Note {
    pub key: String,
    pub body: String,
    pub preview: String,
    pub modified: SystemTime,
    pub links: Vec<reader::Link>,
    pub words: usize,
    pub date: Option<NaiveDate>,
    path: PathBuf,
    file_id: Option<FileId>,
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

    pub fn same_version(&self, other: &Note) -> bool {
        self.path == other.path
            && self.file_id == other.file_id
            && self.body == other.body
            && self.modified == other.modified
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
        let mut file =
            fs::File::open(&path).with_context(|| format!("Opening {}", path.display()))?;
        let mut body = String::new();
        file.read_to_string(&mut body)
            .with_context(|| format!("Reading {}", path.display()))?;
        let metadata = file.metadata()?;
        let modified = metadata.modified()?;
        let file_id = FileId::read(&file, &metadata);
        let date = DateFormat::parse(split(&key).1);
        Ok(Self {
            links: reader::links(&body),
            words: body.split_whitespace().count(),
            preview: style::snippet(&body),
            body,
            key,
            modified,
            path,
            file_id,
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
        let file = write_file(&self.path, body.as_bytes(), true)?;
        let metadata = file.metadata().ok();
        self.file_id = metadata.as_ref().and_then(|m| FileId::read(&file, m));
        self.modified = metadata
            .and_then(|m| m.modified().ok())
            .unwrap_or_else(SystemTime::now);
        self.words = body.split_whitespace().count();
        self.preview = style::snippet(&body);
        self.links = reader::links(&body);
        self.body = body;
        Ok(())
    }
}

fn write_file(path: &Path, contents: &[u8], replace: bool) -> Result<fs::File> {
    let mut temp = NamedTempFile::new_in(path.parent().context("Missing project folder")?)?;
    temp.write_all(contents)?;
    Ok(if replace {
        temp.persist(path)?
    } else {
        temp.persist_noclobber(path)?
    })
}

fn move_file(source: &Path, dest: &Path) -> Result<()> {
    // Linking first preserves metadata and atomically refuses any existing destination.
    fs::hard_link(source, dest).context("Cannot move or rename note")?;
    if let Err(e) = fs::remove_file(source) {
        let _ = fs::remove_file(dest);
        return Err(e).context("Cannot remove the original note");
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Entry {
    Folder(usize),
    Note(usize),
}

// Row indices can change while a drag, menu or confirmation is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EntryGroup {
    project: usize,
    pub entries: Arc<[(Entry, String)]>,
}

impl EntryGroup {
    pub fn can_move_to(&self, folder: &str) -> bool {
        self.entries.iter().any(|(_, key)| split(key).0 != folder)
            && !self
                .entries
                .iter()
                .any(|(entry, key)| entry.blocks_drop(key, folder))
    }

    pub fn checked_entries(&self, library: &Library) -> Result<Vec<Entry>> {
        ensure!(library.current == self.project, "The project changed");
        let project = library.project();
        self.entries
            .iter()
            .map(|(entry, key)| {
                let matches = match *entry {
                    Entry::Folder(i) => project.folders.get(i) == Some(key),
                    Entry::Note(i) => project.notes.get(i).is_some_and(|note| note.key == *key),
                };
                ensure!(matches, "The selection changed");
                Ok(*entry)
            })
            .collect()
    }
}

impl Entry {
    pub fn blocks_drop(self, key: &str, folder: &str) -> bool {
        matches!(self, Self::Folder(_)) && Path::new(folder).starts_with(key)
    }

    fn move_path(self, source: &Path, dest: &Path) -> Result<()> {
        match self {
            Self::Note(_) => move_file(source, dest),
            Self::Folder(_) => {
                ensure!(
                    !dest.try_exists()?,
                    "A folder or file with that name already exists"
                );
                fs::rename(source, dest).context("Cannot move folder")
            }
        }
    }
}

fn move_all<'a>(moves: impl Iterator<Item = (Entry, &'a Path, &'a Path)>) -> Result<()> {
    let mut completed: Vec<(Entry, &Path, &Path)> = Vec::new();
    for (entry, source, dest) in moves {
        if let Err(error) = entry.move_path(source, dest) {
            for (item, original, moved) in completed.into_iter().rev() {
                item.move_path(moved, original)
                    .with_context(|| format!("Could not undo move after {error:#}"))?;
            }
            return Err(error);
        }
        completed.push((entry, source, dest));
    }
    Ok(())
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
    pub fn load(dir: PathBuf, name: String, selected: Option<&String>) -> Result<Self> {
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
        folders.sort_by_cached_key(|s| (s.to_lowercase(), s.clone()));
        notes.sort_by(Self::by_recency);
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

    fn by_recency(a: &Note, b: &Note) -> std::cmp::Ordering {
        b.modified.cmp(&a.modified).then_with(|| a.key.cmp(&b.key))
    }

    fn unique_files(&self) -> HashMap<FileId, Option<usize>> {
        let mut files = HashMap::new();
        for (i, note) in self.notes.iter().enumerate() {
            if let Some(id) = note.file_id {
                files
                    .entry(id)
                    .and_modify(|index| *index = None)
                    .or_insert(Some(i));
            }
        }
        files
    }

    // A manual reload can run before the watcher has updated the saved path.
    pub fn moved_active(&self, previous: &Project) -> Option<usize> {
        let old = &previous.notes[previous.active?];
        let id = old.file_id?;
        previous.unique_files().get(&id).copied().flatten()?;
        let index = self.unique_files().get(&id).copied().flatten()?;
        (self.notes[index].path != old.path).then_some(index)
    }

    pub fn select_moved(&mut self, index: usize) {
        self.active = Some(index);
        let folder = self.notes[index].folder().to_owned();
        self.expand(&folder);
    }

    // Match renames before matching paths. A file can move and another file
    // can take its old path in the same batch. Hard links are ambiguous.
    pub fn reconcile(&mut self, previous: &Project) -> Vec<Option<usize>> {
        let old_files = previous.unique_files();
        let new_files = self.unique_files();
        let mut positions = HashMap::new();
        let mut remaining: HashMap<_, _> = previous
            .notes
            .iter()
            .enumerate()
            .map(|(i, note)| (note.path(), i))
            .collect();
        for (id, old) in old_files {
            if let (Some(i), Some(Some(j))) = (old, new_files.get(&id)) {
                positions.insert(self.notes[*j].path.clone(), i);
                remaining.remove(previous.notes[i].path());
            }
        }
        // Atomic saves replace the file ID while retaining the same path.
        for note in &self.notes {
            if let Some(&i) = remaining.get(note.path()) {
                positions.entry(note.path.clone()).or_insert(i);
            }
        }
        // Keep row indices stable for the editor and sort the sidebar separately.
        self.notes
            .sort_by_key(|note| positions.get(note.path()).copied().unwrap_or(usize::MAX));
        let mut indices = vec![None; previous.notes.len()];
        for (j, note) in self.notes.iter().enumerate() {
            if let Some(&i) = positions.get(note.path()) {
                indices[i] = Some(j);
            }
        }
        self.recent
            .sort_by(|&a, &b| Self::by_recency(&self.notes[a], &self.notes[b]));
        self.index();
        self.active = self.recent.first().copied();
        indices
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
        let note = self.note_file(i)?;
        ensure!(
            fs::read_to_string(&note.path)? == note.body,
            "The file changed outside Dusk. Refresh before continuing."
        );
        Ok(note)
    }

    fn note_file(&self, i: usize) -> Result<&Note> {
        let note = self.notes.get(i).context("Note no longer exists")?;
        self.check_folder(note.folder())?;
        ensure!(note.path.symlink_metadata()?.is_file(), "Invalid note file");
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

    fn top_level(&self, entries: &[Entry]) -> Vec<Entry> {
        let folders: HashSet<_> = entries
            .iter()
            .filter_map(|&entry| match entry {
                Entry::Folder(i) => Some(Path::new(&self.folders[i])),
                Entry::Note(_) => None,
            })
            .collect();
        entries
            .iter()
            .copied()
            .filter(|&entry| {
                let parent = split(self.key(entry)).0;
                !Path::new(parent).ancestors().any(|p| folders.contains(p))
            })
            .collect()
    }

    pub fn trash_paths(&self, entries: &[Entry]) -> Result<Vec<PathBuf>> {
        self.top_level(entries)
            .into_iter()
            .map(|entry| match entry {
                Entry::Note(i) => Ok(self.checked_note(i)?.path.clone()),
                Entry::Folder(i) => {
                    let folder = &self.folders[i];
                    let path = self.check_folder(folder)?;
                    for (index, note) in self.notes.iter().enumerate() {
                        if Path::new(note.folder()).starts_with(folder) {
                            self.checked_note(index)?;
                        }
                    }
                    Ok(path)
                }
            })
            .collect()
    }

    pub fn move_entries(&mut self, entries: &[Entry], folder: &str) -> Result<()> {
        if let [Entry::Note(i)] = entries {
            return self.move_note(*i, folder);
        }
        let target = self.check_folder(folder)?;
        for &entry in entries {
            if let Entry::Folder(i) = entry {
                let key = self.folders.get(i).context("Folder no longer exists")?;
                ensure!(
                    !entry.blocks_drop(key, folder),
                    "Cannot move a folder into itself"
                );
            }
        }
        let mut destinations = HashSet::new();
        let mut note_titles = HashSet::new();
        let mut moves = Vec::new();
        for entry in self.top_level(entries) {
            let key = self.key(entry);
            let (parent, title) = split(key);
            if parent == folder {
                continue;
            }
            let (source, dest) = match entry {
                Entry::Folder(_) => {
                    let new = join(folder, title).to_lowercase();
                    ensure!(
                        !self.folders.iter().any(|f| f.to_lowercase() == new),
                        "A folder with that name already exists"
                    );
                    (self.check_folder(key)?, target.join(title))
                }
                Entry::Note(i) => {
                    let note = self.checked_note(i)?;
                    ensure!(
                        note_titles.insert(title.to_lowercase()),
                        "Selected notes have the same title"
                    );
                    (note.path.clone(), self.destination(i, folder, title)?)
                }
            };
            ensure!(
                destinations.insert(dest.to_string_lossy().to_lowercase()) && !dest.try_exists()?,
                "A folder or file with that name already exists"
            );
            moves.push((entry, source, dest));
        }
        move_all(
            moves
                .iter()
                .map(|(entry, source, dest)| (*entry, source.as_path(), dest.as_path())),
        )?;
        for (entry, source, dest) in moves {
            match entry {
                Entry::Folder(i) => {
                    let old = self.folders[i].clone();
                    let new = join(folder, split(&old).1);
                    self.update_folder_paths(&old, &new, &source, &dest);
                }
                Entry::Note(i) => {
                    let note = &mut self.notes[i];
                    note.key = join(folder, note.title());
                    note.path = dest;
                }
            }
        }
        self.folders.sort_by_cached_key(|f| f.to_lowercase());
        self.index();
        self.expand(folder);
        Ok(())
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
        self.update_folder_paths(&old, &new, &source, &dest);
        self.folders.sort_by_cached_key(|f| f.to_lowercase());
        self.index();
        Ok(())
    }

    fn update_folder_paths(&mut self, old: &str, new: &str, source: &Path, dest: &Path) {
        // Keep note indices stable for navigation history and the open editor.
        let prefix = format!("{old}/");
        for key in &mut self.folders {
            if *key == old || key.starts_with(&prefix) {
                let collapsed = self.collapsed.remove(key);
                key.replace_range(..old.len(), new);
                if collapsed {
                    self.collapsed.insert(key.clone());
                }
            }
        }
        for note in &mut self.notes {
            if note.key.starts_with(&prefix) {
                note.key.replace_range(..old.len(), new);
                note.path = dest.join(note.path.strip_prefix(source).unwrap());
            }
        }
    }

    fn destination(&self, i: usize, folder: &str, title: &str) -> Result<PathBuf> {
        ensure!(
            self.find(&join(folder, title))
                .is_none_or(|existing| existing == i),
            "A note with that title already exists in this folder"
        );
        let ext = self.notes[i]
            .path
            .extension()
            .context("Missing Markdown extension")?
            .to_string_lossy();
        Ok(self.check_folder(folder)?.join(format!("{title}.{ext}")))
    }

    fn relocate(&mut self, i: usize, folder: &str, title: &str) -> Result<()> {
        let note = self.checked_note(i)?;
        let key = join(folder, title);
        if key == note.key {
            return Ok(());
        }
        let dest = self.destination(i, folder, title)?;
        if same_path(&note.path, &dest)? {
            fs::rename(&note.path, &dest).context("Cannot rename note")?;
        } else {
            move_file(&note.path, &dest)?;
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
        self.save_note(active, body)?;
        if let Some(at) = self.recent.iter().position(|i| *i == active) {
            self.recent[..=at].rotate_right(1);
        }
        Ok(())
    }

    fn save_note(&mut self, index: usize, body: String) -> Result<()> {
        self.note_file(index)?;
        self.notes[index].save(body)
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
    fn date_renames(&self) -> impl Iterator<Item = (usize, usize, String)> + '_ {
        let previous = self.preferences.previous_date_format;
        let format = self.preferences.date_format;
        self.projects
            .iter()
            .enumerate()
            .flat_map(move |(project, group)| {
                group
                    .notes
                    .iter()
                    .enumerate()
                    .filter_map(move |(index, note)| {
                        let date = note.date?;
                        let previous = previous?;
                        (previous != format && previous.format(date) == note.title())
                            .then(|| (project, index, format.format(date)))
                    })
            })
    }

    pub fn rename_dates(&mut self, links: &mut LinkUpdates) -> Result<usize> {
        let mut moves = Vec::new();
        let mut destinations = HashSet::new();
        let mut snapshots = HashMap::new();
        for (group, index, title) in self.date_renames() {
            let project = &self.projects[group];
            let note = project.checked_note(index)?;
            let dest = project
                .destination(index, note.folder(), &title)
                .with_context(|| format!("Cannot rename {}/{}", project.name, note.key))?;
            ensure!(
                destinations.insert(dest.to_string_lossy().to_lowercase()) && !dest.try_exists()?,
                "{} already exists",
                dest.display()
            );
            snapshots
                .entry(group)
                .or_insert_with(|| project.link_snapshot());
            moves.push((
                group,
                index,
                join(note.folder(), &title),
                note.path.clone(),
                dest,
            ));
        }
        move_all(moves.iter().map(|(_, index, _, source, dest)| {
            (Entry::Note(*index), source.as_path(), dest.as_path())
        }))?;
        let count = moves.len();
        for (group, index, key, _, dest) in moves {
            let note = &mut self.projects[group].notes[index];
            note.key = key;
            note.path = dest;
        }
        for (group, before) in snapshots {
            let project = &mut self.projects[group];
            project.index();
            links.track(before, project, None);
        }
        Ok(count)
    }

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
                let intro = if cfg!(target_os = "ios") {
                    "Tap **Search** to find a note in any project. Enter a new title and tap the result to create a note. Tap the pencil to edit the open note.".to_owned()
                } else {
                    "Press **{mod}K** to find a note in any project. Type a new title and press **Enter** to start a note in this one."
                        .replace("{mod}", &style::shortcut(""))
                };
                project.active =
                    Some(project.create("Writing in Dusk", &format!("{intro}\n\n{GUIDE}"))?);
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
        )?;
        Ok(())
    }

    pub fn group(&self, entries: impl IntoIterator<Item = Entry>) -> EntryGroup {
        EntryGroup {
            project: self.current,
            entries: entries
                .into_iter()
                .map(|entry| (entry, self.project().key(entry).to_owned()))
                .collect(),
        }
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

const GUIDE: &str = "## A daily page\n\n\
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
    fn date_rename_checks_all_projects_before_moving_any_files() -> Result<()> {
        let dir = tempdir()?;
        let mut lib = Library::open(dir.path().to_owned())?;
        lib.preferences.previous_date_format = Some(DateFormat::Iso);
        lib.preferences.date_format = DateFormat::Written;
        lib.project_mut().create("2024-01-01", "First")?;
        let lab = lib.add_project("Lab")?;
        lib.projects[lab].create("2024-02-29", "Second")?;
        lib.projects[lab].create("Feb 29, 2024", "Existing")?;
        let mut links = LinkUpdates::default();
        assert!(lib.rename_dates(&mut links).is_err());
        assert!(!links.take_changed());
        assert_eq!(
            fs::read_to_string(dir.path().join("Personal/2024-01-01.md"))?,
            "First"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("Lab/2024-02-29.md"))?,
            "Second"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("Lab/Feb 29, 2024.md"))?,
            "Existing"
        );
        assert!(!dir.path().join("Personal/Jan 1, 2024.md").exists());
        Ok(())
    }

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
    fn mixed_moves_preserve_nested_notes_and_reject_cycles_and_conflicts() -> Result<()> {
        let temp = tempdir()?;
        let mut lib = Library::open(temp.path().to_owned())?;
        let p = lib.project_mut();
        p.add_folder("", "Archive")?;
        p.add_folder("", "Inbox")?;
        p.add_folder("Inbox", "Sources")?;
        let nested = p.create("Inbox/Sources/Reading", "inside")?;
        let loose = p.create("Loose", "outside")?;
        p.active = Some(nested);
        p.collapsed.insert("Inbox/Sources".into());
        let entries = [Entry::Note(loose), Entry::Folder(1), Entry::Note(nested)];
        assert!(p.move_entries(&entries, "Inbox/Sources").is_err());
        assert!(p.move_entries(&entries, "Inbox").is_err());
        p.add_folder("Archive", "Inbox")?;
        let entries = [
            Entry::Note(loose),
            Entry::Folder(2),
            Entry::Note(nested),
            Entry::Folder(3),
        ];
        assert!(p.move_entries(&entries, "Archive").is_err());
        assert_eq!(p.checked_note(loose)?.key, "Loose");
        assert_eq!(p.checked_note(nested)?.key, "Inbox/Sources/Reading");
        p.rename(Entry::Folder(1), "Other")?;
        p.move_entries(&entries, "Archive")?;
        assert_eq!(p.active, Some(nested));
        assert_eq!(p.checked_note(nested)?.key, "Archive/Inbox/Sources/Reading");
        assert_eq!(p.checked_note(loose)?.key, "Archive/Loose");
        assert!(p.collapsed.contains("Archive/Inbox/Sources"));
        assert_eq!(p.find("Archive/Inbox/Sources/Reading"), Some(nested));
        assert!(!p.dir.join("Archive/Reading.md").exists());
        Ok(())
    }

    #[test]
    fn moving_multiple_notes_checks_all_destinations_before_writing() -> Result<()> {
        let temp = tempdir()?;
        let mut lib = Library::open(temp.path().to_owned())?;
        let p = lib.project_mut();
        p.add_folder("", "Archive")?;
        let first = p.create("First", "one")?;
        let second = p.create("Second", "two")?;
        let existing = p.create("Archive/Second", "existing")?;
        assert!(
            p.move_entries(&[Entry::Note(first), Entry::Note(second)], "Archive")
                .is_err()
        );
        assert_eq!(p.checked_note(first)?.key, "First");
        assert_eq!(p.checked_note(second)?.key, "Second");
        assert_eq!(p.checked_note(existing)?.body, "existing");
        assert!(!p.dir.join("Archive/First.md").exists());
        assert!(
            p.move_entries(&[Entry::Note(second), Entry::Note(existing)], "")
                .is_err()
        );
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
            r#"{"project":"Lab","notes":{"Lab":"Sample"},"preferences":{"models":{"claude":"alias"}}}"#,
        )?;
        let mut lib = Library::open(tmp.path().to_owned())?;
        assert_eq!(lib.note().unwrap().title(), "Sample");
        assert!(!lib.preferences.summaries_enabled);
        assert!(lib.preferences.preview_summary);
        assert!(lib.preferences.redact_sensitive_data);
        assert_eq!(lib.preferences.models[&Provider::Claude], "alias");
        let date = NaiveDate::from_ymd_opt(2024, 2, 9).unwrap();
        for format in DateFormat::ALL {
            assert_eq!(DateFormat::parse(&format.format(date)), Some(date));
        }
        lib.preferences.provider = Provider::Claude;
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

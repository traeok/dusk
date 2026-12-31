use super::*;
use crate::reader::Link;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};

// Keep the resolved targets from before the move. Looking them up afterwards
// could silently redirect a bare title to a different note with the same name.
pub(crate) struct LinkSnapshot {
    paths: Vec<PathBuf>,
    links: Vec<(usize, Link, usize)>,
}

impl Project {
    pub fn link_snapshot(&self) -> LinkSnapshot {
        let mut links = Vec::new();
        for (from, note) in self.notes.iter().enumerate() {
            for link in &note.links {
                if let Some(to) = self.resolve(from, link) {
                    links.push((from, link.clone(), to));
                }
            }
        }
        LinkSnapshot {
            paths: self.notes.iter().map(|note| note.path.clone()).collect(),
            links,
        }
    }

    fn destination_link(&self, from: usize, link: &Link, to: usize) -> Option<String> {
        let source = &self.notes[from];
        let target = &self.notes[to];
        match link {
            Link::Wiki(path) => {
                if target.key.contains(['[', ']', '|', '#', '\n', '\r']) {
                    return None;
                }
                let key = if !path.contains('/') && source.folder() == target.folder() {
                    target.title().to_owned()
                } else {
                    target.link_key(Some(source))
                };
                // A qualified project-root link must bypass sibling shadowing.
                let key = if self.resolve(from, &Link::Wiki(key.clone())) == Some(to) {
                    key
                } else {
                    format!("/{}", target.key)
                };
                (key != *path).then_some(key)
            }
            Link::Markdown(path) => {
                let mut source = Path::new(source.folder()).components().peekable();
                let mut target = target
                    .path
                    .strip_prefix(&self.dir)
                    .ok()?
                    .components()
                    .peekable();
                while source.peek().is_some() && source.peek() == target.peek() {
                    source.next();
                    target.next();
                }
                const URL: &AsciiSet = &NON_ALPHANUMERIC
                    .remove(b'-')
                    .remove(b'.')
                    .remove(b'_')
                    .remove(b'~');
                let mut relative = "../".repeat(source.count());
                if relative.is_empty() && path.starts_with("./") {
                    relative.push_str("./");
                }
                for part in target {
                    if !relative.is_empty() && !relative.ends_with('/') {
                        relative.push('/');
                    }
                    relative.push_str(
                        &utf8_percent_encode(part.as_os_str().to_str()?, URL).to_string(),
                    );
                }
                Some(relative)
            }
        }
    }
}

type Targets = HashMap<Link, PathBuf>;

#[derive(Default)]
pub(crate) struct LinkUpdates {
    // Paths keep pending updates independent of sidebar indices and project switches.
    pending: HashMap<PathBuf, Targets>,
    changed: bool,
}

impl LinkUpdates {
    pub fn track(
        &mut self,
        before: LinkSnapshot,
        project: &Project,
        indices: Option<&[Option<usize>]>,
    ) {
        let index = |i: usize| match indices {
            Some(indices) => indices[i],
            None => Some(i),
        };
        let moved: HashMap<_, _> = before
            .paths
            .iter()
            .enumerate()
            .filter_map(|(i, path)| {
                let new = project.notes[index(i)?].path();
                (path != new).then_some((path.as_path(), new))
            })
            .collect();
        if moved.is_empty() {
            return;
        }
        // A second move during the countdown follows the original destination.
        for (source, mut targets) in std::mem::take(&mut self.pending) {
            let mut source = source;
            if let Some(path) = moved.get(source.as_path()) {
                source = path.to_path_buf();
                self.changed = true;
            }
            for target in targets.values_mut() {
                if let Some(path) = moved.get(target.as_path()) {
                    *target = path.to_path_buf();
                    self.changed = true;
                }
            }
            self.pending.entry(source).or_default().extend(targets);
        }
        for (from, link, to) in before.links {
            let (Some(i), Some(j)) = (index(from), index(to)) else {
                continue;
            };
            let source = &project.notes[i];
            let target = &project.notes[j];
            if !moved.contains_key(before.paths[to].as_path())
                && (source.path == before.paths[from] || project.resolve(i, &link) == Some(j))
            {
                continue;
            }
            if source.links.contains(&link) && project.destination_link(i, &link, j).is_some() {
                self.pending
                    .entry(source.path.clone())
                    .or_default()
                    .entry(link)
                    .or_insert_with(|| target.path.clone());
                self.changed = true;
            }
        }
    }

    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    pub fn apply(&mut self, library: &mut Library) -> Option<String> {
        let mut errors = Vec::new();
        for project in &mut library.projects {
            let paths: HashMap<_, _> = project
                .notes
                .iter()
                .enumerate()
                .map(|(i, note)| (note.path.clone(), i))
                .collect();
            for i in 0..project.notes.len() {
                let note = &project.notes[i];
                let Some(mut targets) = self.pending.remove(note.path()) else {
                    continue;
                };
                // A destination may have disappeared during the countdown,
                // especially after switching projects. Never create a dead link.
                targets.retain(|link, path| {
                    if !note.links.contains(link) {
                        return false;
                    }
                    let available = paths
                        .get(path)
                        .is_some_and(|&j| project.note_file(j).is_ok());
                    if !available {
                        errors.push(format!("{}: destination is no longer available", note.key));
                    }
                    available
                });
                if targets.is_empty() {
                    continue;
                }
                let body = reader::rewrite_links(&note.body, |link| {
                    let j = *paths.get(targets.get(link)?)?;
                    project.destination_link(i, link, j)
                });
                if let Some(body) = body
                    && let Err(error) = project.save_note(i, body)
                {
                    errors.push(format!("{}: {error:#}", project.notes[i].key));
                }
            }
        }
        for path in self.pending.keys() {
            errors.push(format!("{} is no longer available", path.display()));
        }
        self.pending.clear();
        if errors.is_empty() {
            None
        } else {
            Some(format!("Could not update links in {}", errors.join(", ")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_before_moving_and_rewrites_only_links_to_the_original_note() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut library = Library::open(dir.path().to_owned())?;
        let project = library.project_mut();
        project.add_folder("", "Notes")?;
        project.add_folder("", "Archive")?;
        let target = project.create("Notes/Old", "Original")?;
        project.create("Old", "Other")?;
        let source = project.create(
            "Notes/Source",
            concat!(
                "é [[Old#section|alias]] [[Notes/Old.md]] [[/Old]] \\[[Old]] `[[Old]]`\r\n",
                "[Old.md](./Old.md?x=1#part \"Old.md\") ![img](Old.md) [a][ref] [b][ref]\r\n",
                "\r\n[ref]: <Old.md#section> \"title\"\r\n[unused]: Old.md\r\n"
            ),
        )?;
        let mut updates = LinkUpdates::default();
        let before = project.link_snapshot();
        project.move_note(target, "Archive")?;
        updates.track(before, project, None);
        let before = project.link_snapshot();
        project.rename(Entry::Note(target), "New name")?;
        updates.track(before, project, None);
        assert!(updates.take_changed());
        assert_eq!(updates.apply(&mut library), None);
        let project = library.project();
        let note = &project.notes[source];
        assert_eq!(
            note.body,
            concat!(
                "é [[Archive/New name#section|alias]] [[Archive/New name.md]] [[/Old]] \\[[Old]] `[[Old]]`\r\n",
                "[Old.md](../Archive/New%20name.md?x=1#part \"Old.md\") ![img](Old.md) [a][ref] [b][ref]\r\n",
                "\r\n[ref]: <../Archive/New%20name.md#section> \"title\"\r\n[unused]: Old.md\r\n"
            )
        );
        assert_eq!(fs::read_to_string(note.path())?, note.body);
        assert_eq!(
            note.links
                .iter()
                .filter(|link| project.resolve(source, link) == Some(target))
                .count(),
            5
        );
        Ok(())
    }

    #[test]
    fn preserves_external_edits_during_the_countdown() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut library = Library::open(dir.path().to_owned())?;
        let project = library.project_mut();
        let target = project.create("Original", "Content")?;
        let source = project.create("Source", "[[Original]]")?;
        let before = project.link_snapshot();
        project.rename(Entry::Note(target), "Renamed")?;
        let mut updates = LinkUpdates::default();
        updates.track(before, project, None);
        let path = project.notes[source].path.clone();
        fs::write(&path, "Changed outside Dusk")?;
        assert!(updates.apply(&mut library).unwrap().contains("Source"));
        assert_eq!(fs::read_to_string(path)?, "Changed outside Dusk");
        Ok(())
    }
}

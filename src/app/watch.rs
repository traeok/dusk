use super::*;
use notify::{Config, PollWatcher, RecommendedWatcher, RecursiveMode, Watcher};
use smol::channel;

fn watch(dir: &Path, changes: channel::Sender<()>) -> notify::Result<Box<dyn Watcher + Send>> {
    let handler = move |event: notify::Result<notify::Event>| {
        // Reading the project can itself generate access events.
        match event {
            Ok(event) if event.kind.is_access() && !event.need_rescan() => {}
            Ok(_) => {
                let _ = changes.try_send(());
            }
            Err(_) => {
                changes.close();
            }
        }
    };
    let config = Config::default().with_follow_symlinks(false);
    if let Ok(mut native) = RecommendedWatcher::new(handler.clone(), config)
        && native.watch(dir, RecursiveMode::Recursive).is_ok()
    {
        return Ok(Box::new(native));
    }

    // Some environments deny native file events. Compare contents because
    // the polling backend's timestamps only have whole-second precision.
    let mut poll = PollWatcher::new(
        handler,
        config
            .with_poll_interval(Duration::from_secs(1))
            .with_compare_contents(true),
    )?;
    poll.watch(dir, RecursiveMode::Recursive)?;
    Ok(Box::new(poll))
}

impl Controller {
    pub(super) fn watch_project(self) {
        let project = computed(move || {
            self.revision.get();
            self.data.with(|ws| {
                let project = ws.library.project();
                (project.dir.clone(), project.name.clone())
            })
        });
        let task = stored(None::<Spawned<()>>);
        effect(move || {
            let (dir, name) = project.get();
            if let Some(previous) = task.replace(None) {
                previous.cancel();
            }
            task.replace(Some(self.owner.run(|| spawn(self.monitor(dir, name)))));
        });
    }

    async fn monitor(self, dir: PathBuf, name: String) {
        loop {
            let path = dir.clone();
            let (send, changes) = channel::bounded(1);
            let watcher = smol::unblock(move || watch(&path, send)).await;
            loop {
                // Scan after registration to cover changes during startup or
                // while this project was inactive. Coalesce bursts of atomic writes.
                timer(Duration::from_millis(150)).await;
                let _ = changes.try_recv();
                if self.refresh_project(&dir, &name).await.is_err()
                    || watcher.is_err()
                    || changes.recv().await.is_err()
                {
                    break;
                }
            }
            drop(watcher);
            timer(Duration::from_secs(2)).await;
        }
    }

    pub(super) fn refresh_blocked(self) -> bool {
        // Prompts can hold row indices. A dirty draft must retain its original
        // disk version for the existing save conflict check.
        self.data.with(|ws| ws.dirty)
            || self
                .palette
                .get()
                .is_some_and(|mode| mode != Mode::Settings)
            || self.renaming.get().is_some()
            || self.popover.get().is_some()
            || self.popup.get().is_some()
    }

    async fn refresh_project(self, dir: &Path, name: &str) -> Result<()> {
        loop {
            if self.refresh_blocked() {
                timer(Duration::from_millis(250)).await;
                continue;
            }
            let revision = (self.revision.get(), self.notes_revision.get());
            let path = dir.to_owned();
            let project_name = name.to_owned();
            let project = smol::unblock(move || Project::load(path, project_name, None)).await?;
            if self.data.with(|ws| ws.library.project().dir != dir) {
                return Ok(());
            }
            // A save or navigation during the scan may have superseded it.
            if self.refresh_blocked()
                || revision != (self.revision.get(), self.notes_revision.get())
            {
                continue;
            }
            let Some(keep_editor) = self.data.with(|ws| ws.refresh_project(project)) else {
                return Ok(());
            };
            self.schedule_links();
            self.selected_entries.set(None);
            self.sidebar_selection.set(None);
            self.redraw_project(keep_editor);
            return Ok(());
        }
    }
}

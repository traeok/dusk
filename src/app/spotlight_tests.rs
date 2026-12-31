use super::*;
use nsh_core::{
    element::Root,
    platform::{Idiom, Os},
};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::fs;

#[derive(Clone, PartialEq, Debug, Props)]
struct TestProps {
    path: String,
}

#[component]
fn Notebook(props: TestProps) -> impl IntoElement {
    crate::shell(move || {
        let mut library = Library::open(props.path.clone().into()).unwrap();
        let lab = library.add_project("Lab").unwrap();
        library.projects[lab]
            .create("Orbit", "A satellite")
            .unwrap();
        let controller = Controller::new(library);
        controller.bind();
        if is_desktop() {
            bind_key("f8", move || {
                controller.main.get().minimize();
                controller.quick_search(false);
            });
        }
        controller.workspace()
    })
}

struct Desk {
    app: Headless,
    dir: tempfile::TempDir,
}
impl Desk {
    fn new(os: Os) -> Self {
        Self::with_clock(os, nsh_core::time::Clock::system())
    }

    fn with_clock(os: Os, clock: nsh_core::time::Clock) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_string_lossy().to_string();
        let mut config = EngineConfig::new(Root::new::<Notebook>(move || TestProps {
            path: path.clone(),
        }));
        config.clock = clock;
        config.viewport = size(px(if os.is_desktop() { 1160. } else { 390. }), px(784.));
        config.environment.os = os;
        config.environment.idiom = if os.is_desktop() {
            Idiom::Desktop
        } else {
            Idiom::Phone
        };
        let mut app = Headless::start(config).unwrap();
        app.wait_for("id:reader").unwrap();
        Self { app, dir }
    }
}

#[test]
fn breadcrumb_browses_folders_and_searches_only_the_active_project() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    let folder = desk.dir.path().join("Personal/Research");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("Methods.md"), "Study notes").unwrap();
    app.press("id:refresh").unwrap();
    app.press("id:folder-0").unwrap();
    app.press("id:breadcrumb").unwrap();
    app.wait_for("id:file-browser").unwrap();
    assert!(!app.shows("id:file-browser >> Methods"));
    app.press("id:browser-folder-0").unwrap();
    app.wait_for("id:file-browser >> Methods").unwrap();
    app.press_key("escape").unwrap();
    assert!(!app.shows("id:file-browser"));
    assert!(!app.shows("Methods"));
    app.press("id:breadcrumb").unwrap();
    app.type_text("id:browser-search", "Orbit").unwrap();
    app.wait_for("No matching files or folders").unwrap();
    app.clear("id:browser-search").unwrap();
    app.type_text("id:browser-search", "mEtH").unwrap();
    app.wait_for("id:file-browser >> Research").unwrap();
    app.wait_for("id:file-browser >> Methods").unwrap();
    app.press("id:browser-folder-0").unwrap();
    assert!(!app.shows("id:file-browser >> Methods"));
    app.press("id:browser-folder-0").unwrap();
    app.wait_for("id:file-browser >> Methods").unwrap();
    app.press_key("down").unwrap();
    app.submit("id:browser-search").unwrap();
    app.wait_for("Study notes").unwrap();
    app.press_key("alt+left").unwrap();
    app.wait_for("A daily page").unwrap();
}

#[test]
fn breadcrumb_keyboard_navigation_preserves_drafts_and_supports_compact_layouts() {
    for os in [Os::MacOs, Os::Ios, Os::Android] {
        let mut desk = Desk::new(os);
        let app = &mut desk.app;
        app.press("id:Edit").unwrap();
        app.type_text("id:editor", "An edit").unwrap();
        app.press("id:breadcrumb").unwrap();
        app.wait_for("id:file-browser").unwrap();
        let layout = app.screen().layout("id:file-browser").unwrap().unwrap();
        assert!(!layout.clipped);
        app.press("id:breadcrumb").unwrap();
        assert!(!app.shows("id:file-browser"));
        app.wait_for("id:editor").unwrap();
        app.press("id:breadcrumb").unwrap();
        if os.is_desktop() {
            app.press_key("down").unwrap();
            app.submit("id:browser-search").unwrap();
        } else {
            app.press("id:file-browser >> Markdown examples").unwrap();
        }
        app.wait_for("id:note-header >> Markdown examples").unwrap();
        assert!(!app.shows("id:file-browser"));
        assert!(
            fs::read_to_string(desk.dir.path().join("Personal/Writing in Dusk.md"))
                .unwrap()
                .contains("An edit")
        );
    }
}

#[test]
fn active_project_tracks_nested_changes_without_manual_refresh() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    let project = desk.dir.path().join("Personal");
    let folder = project.join("Sources");
    fs::create_dir(&folder).unwrap();
    app.wait_for("Sources").unwrap();
    let file = folder.join("External.md");
    fs::write(&file, "First version").unwrap();
    app.wait_for("External").unwrap();
    app.press("External").unwrap();
    app.wait_for("First version").unwrap();
    fs::write(&file, "Second version").unwrap();
    app.wait_for("Second version").unwrap();
    app.press_key("alt+left").unwrap();
    app.wait_for("A daily page").unwrap();
    fs::rename(&folder, project.join("References")).unwrap();
    app.wait_for("References").unwrap();
    fs::remove_dir_all(project.join("References")).unwrap();
    app.wait_for_gone("External", Duration::from_secs(3))
        .unwrap();
}

#[test]
fn dates_renames_only_the_previous_format_across_projects() {
    let clock = nsh_core::time::Clock::manual(std::time::SystemTime::UNIX_EPOCH);
    let mut desk = Desk::with_clock(Os::MacOs, clock);
    let app = &mut desk.app;
    let root = desk.dir.path();
    let project = root.join("Personal");
    let lab = root.join("Lab");
    fs::create_dir(lab.join("Daily")).unwrap();
    fs::write(lab.join("Index.md"), "[[Daily/2024-02-29]]").unwrap();
    fs::write(lab.join("12-31-2024.md"), "Other format").unwrap();
    fs::write(project.join("2024-01-02.md"), "January notes").unwrap();
    fs::write(project.join("2024-01-02 journal.md"), "Journal").unwrap();
    app.press("id:refresh").unwrap();
    app.press("2024-01-02").unwrap();
    app.press("id:settings").unwrap();
    app.press("id:settings-Dates").unwrap();
    app.press("id:date-DayFirst").unwrap();
    assert!(project.join("2024-01-02.md").exists());
    app.press("id:close-settings").unwrap();
    app.press("id:refresh").unwrap();
    fs::write(lab.join("Daily/2024-02-29.MD"), "Leap day").unwrap();
    app.press("id:settings").unwrap();
    app.press("id:settings-Dates").unwrap();
    app.press("id:rename-existing-notes").unwrap();
    app.wait_for("Renamed 2 notes.").unwrap();
    assert_eq!(
        fs::read_to_string(lab.join("Daily/29.02.2024.MD")).unwrap(),
        "Leap day"
    );
    assert!(lab.join("12-31-2024.md").exists());
    assert!(project.join("2024-01-02 journal.md").exists());
    assert!(!project.join("2024-01-02.md").exists());
    app.wait_for("id:link-notice").unwrap();
    app.run_for(Duration::from_secs(5)).unwrap();
    assert_eq!(
        fs::read_to_string(lab.join("Index.md")).unwrap(),
        "[[Daily/29.02.2024]]"
    );
    app.press("id:close-settings").unwrap();
    app.wait_for("id:note-header >> 02.01.2024").unwrap();
    app.wait_for("January notes").unwrap();
    assert_eq!(
        Library::open(root.to_owned()).unwrap().note().unwrap().key,
        "02.01.2024"
    );
}

#[test]
fn link_countdown_can_be_cancelled_and_updates_after_five_seconds() {
    let clock = nsh_core::time::Clock::manual(std::time::SystemTime::UNIX_EPOCH);
    let mut desk = Desk::with_clock(Os::MacOs, clock);
    let app = &mut desk.app;
    let project = desk.dir.path().join("Personal");
    let source = project.join("Writing in Dusk.md");
    let original = fs::read_to_string(&source).unwrap();
    app.pause_clock().unwrap();
    app.press("id:note-0 >> Keyboard shortcuts").unwrap();
    app.press("id:note-0 >> Keyboard shortcuts").unwrap();
    app.type_text("id:rename", "Keys").unwrap();
    app.submit("id:rename").unwrap();
    app.wait_for("Updating links in 5 seconds").unwrap();
    app.press("id:cancel-links").unwrap();
    app.run_for(Duration::from_secs(6)).unwrap();
    assert_eq!(fs::read_to_string(&source).unwrap(), original);
    assert!(project.join("Keys.md").is_file());
    fs::rename(
        project.join("Keys.md"),
        project.join("Keyboard shortcuts.md"),
    )
    .unwrap();
    app.press("id:refresh").unwrap();
    fs::rename(
        project.join("Keyboard shortcuts.md"),
        project.join("Shortcuts.md"),
    )
    .unwrap();
    app.press("id:refresh").unwrap();
    app.wait_for("id:link-notice").unwrap();
    app.run_for(Duration::from_secs(4)).unwrap();
    app.wait_for("Updating links in 1 second").unwrap();
    assert_eq!(fs::read_to_string(&source).unwrap(), original);
    app.run_for(Duration::from_secs(1)).unwrap();
    assert_eq!(
        fs::read_to_string(&source).unwrap(),
        original.replace("[[Keyboard shortcuts]]", "[[Shortcuts]]")
    );
    assert!(!app.shows("id:link-notice"));
}

#[test]
fn external_move_updates_links_in_the_open_editor() {
    let clock = nsh_core::time::Clock::manual(std::time::SystemTime::UNIX_EPOCH);
    let mut desk = Desk::with_clock(Os::MacOs, clock);
    let app = &mut desk.app;
    let project = desk.dir.path().join("Personal");
    let source = project.join("Writing in Dusk.md");
    app.pause_clock().unwrap();
    app.press("id:Edit").unwrap();
    fs::create_dir(project.join("Archive")).unwrap();
    fs::rename(
        project.join("Keyboard shortcuts.md"),
        project.join("Archive/Keys.md"),
    )
    .unwrap();
    app.run_for(Duration::from_millis(300)).unwrap();
    app.wait_for("id:link-notice").unwrap();
    app.run_for(Duration::from_secs(5)).unwrap();
    let body = fs::read_to_string(&source).unwrap();
    assert!(body.contains("[[Archive/Keys]]"));
    assert_eq!(
        app.screen().input_text("id:editor").unwrap(),
        Some(body.as_str())
    );
    app.type_text("id:editor", "extra").unwrap();
    app.press_key("mod+s").unwrap();
    let saved = fs::read_to_string(source).unwrap();
    assert!(saved.contains("[[Archive/Keys]]") && saved.contains("extra"));
}

#[test]
fn reading_follows_external_renames_and_moves_inside_the_project() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    let root = desk.dir.path();
    let project = root.join("Personal");
    let original = project.join("Writing in Dusk.md");
    let renamed = project.join("Journal.md");
    let folder = project.join("Archive");
    fs::create_dir(&folder).unwrap();
    app.wait_for("Archive").unwrap();
    app.press("Archive").unwrap();
    fs::rename(&original, &renamed).unwrap();
    fs::write(&original, "A different note").unwrap();
    app.wait_for("Journal").unwrap();
    app.wait_for("A daily page").unwrap();
    fs::rename(&renamed, folder.join("Journal.md")).unwrap();
    app.wait_for("Archive/Journal").unwrap();
    app.wait_for("A daily page").unwrap();
    fs::rename(&folder, project.join("Records")).unwrap();
    app.wait_for("Records/Journal").unwrap();
    app.wait_for("A daily page").unwrap();
    app.press("id:refresh").unwrap();
    app.wait_for("Records/Journal").unwrap();
    fs::rename(
        project.join("Records/Journal.md"),
        project.join("Records/Final.md"),
    )
    .unwrap();
    app.press("id:refresh").unwrap();
    app.wait_for("Records/Final").unwrap();
    app.wait_for("A daily page").unwrap();
    fs::rename(project.join("Records/Final.md"), root.join("Lab/Final.md")).unwrap();
    app.wait_for_gone("Records/Final", Duration::from_secs(4))
        .unwrap();
    assert!(!app.shows("Final"));
}

#[test]
fn project_switch_retargets_watcher_and_keeps_editor_focused() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    let lab = desk.dir.path().join("Lab");
    app.press_key("mod+k").unwrap();
    app.type_text("id:query", "Orbit").unwrap();
    app.press_key("shift+enter").unwrap();
    app.wait_for("id:editor").unwrap();
    fs::write(lab.join("Comet.md"), "New note").unwrap();
    app.wait_for("Comet").unwrap();
    app.press_key("x").unwrap();
    app.press_key("mod+s").unwrap();
    assert!(
        fs::read_to_string(lab.join("Orbit.md"))
            .unwrap()
            .contains('x')
    );
    fs::write(desk.dir.path().join("Personal/Return.md"), "Back home").unwrap();
    app.press_key("alt+left").unwrap();
    app.wait_for("Return").unwrap();
    app.wait_for("A daily page").unwrap();
}

#[test]
fn reading_and_editing() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    assert_eq!(
        app.screen()
            .layout("id:reader")
            .unwrap()
            .unwrap()
            .bounds
            .origin
            .x,
        px(crate::style::SIDE)
    );
    app.press("id:Edit").unwrap();
    app.type_text("id:editor", "Hello world").unwrap();
    app.press_key("mod+s").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for("id:reader").unwrap();
    assert!(
        fs::read_to_string(desk.dir.path().join("Personal/Writing in Dusk.md"))
            .unwrap()
            .contains("Hello world")
    );
}

#[test]
fn focused_search_opens_other_project_and_goes_back() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    app.press_key("mod+k").unwrap();
    app.type_text("id:query", "Orbit").unwrap();
    assert_eq!(app.window_ids().unwrap(), ["notebook"]);
    app.submit("id:query").unwrap();
    app.wait_for("A satellite").unwrap();
    app.press_key("alt+left").unwrap();
    app.wait_for("A daily page").unwrap();
}

#[test]
fn invalid_title_can_be_corrected_and_new_note_formatted() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    app.press_key("mod+n").unwrap();
    app.type_text("id:query", "bad/name").unwrap();
    app.submit("id:query").unwrap();
    app.wait_for("Choose an existing folder before creating a note")
        .unwrap();
    app.clear("id:query").unwrap();
    app.type_text("id:query", "Draft").unwrap();
    app.submit("id:query").unwrap();
    app.press("id:Bold").unwrap();
    app.type_text("id:editor", "🌅").unwrap();
    app.press("id:Read").unwrap();
    assert_eq!(
        fs::read_to_string(desk.dir.path().join("Personal/Draft.md")).unwrap(),
        "**🌅**"
    );
}

#[test]
fn background_dismissal_leaves_workspace_minimized() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    app.press_key("f8").unwrap();
    app.wait_for("id:query").unwrap();
    assert!(app.window_state("notebook").unwrap().unwrap().minimized);
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:query", Duration::from_secs(1))
        .unwrap();
    assert!(app.window_state("notebook").unwrap().unwrap().minimized);
}

#[test]
fn background_search_restores_only_on_commit_and_opens_clean_editor() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    app.press_key("f8").unwrap();
    app.type_text("id:query", "Orbit").unwrap();
    assert!(app.window_state("notebook").unwrap().unwrap().minimized);
    app.press_key("shift+enter").unwrap();
    app.wait_for("id:editor").unwrap();
    assert!(app.shows("Saved"));
    assert!(!app.window_state("notebook").unwrap().unwrap().minimized);
    assert!(app.window_state("quick-search").unwrap().is_none());
}

#[test]
fn inserting_a_link_surfaces_conflict_and_saves_a_copy_in_the_right_project() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    app.press("id:search").unwrap();
    app.type_text("id:query", "Orbit").unwrap();
    app.press_key("shift+enter").unwrap();
    app.wait_for("id:editor").unwrap();
    let file = desk.dir.path().join("Lab/Orbit.md");
    fs::write(&file, "external edit").unwrap();
    fs::write(
        desk.dir.path().join(".dusk.json"),
        r#"{"project":"Personal","notes":{}}"#,
    )
    .unwrap();
    app.press("id:insert-link").unwrap();
    app.type_text("id:query", "Launch").unwrap();
    app.submit("id:query").unwrap();
    app.wait_for("id:recover").unwrap();
    app.press("id:recover").unwrap();
    app.wait_for("Saved").unwrap();
    assert_eq!(fs::read_to_string(file).unwrap(), "external edit");
    let library = Library::open(desk.dir.path().to_owned()).unwrap();
    assert_eq!(library.project().name, "Lab");
    let note = library.note().unwrap();
    assert!(note.title().starts_with("Orbit (copy "));
    assert!(note.body.contains("[[Launch]]"));
}

#[test]
fn recovery_requires_an_active_note_and_navigation_checks_bounds() {
    let dir = tempfile::tempdir().unwrap();
    let mut ws = Workspace::new(Library::open(dir.path().to_owned()).unwrap());
    ws.navigate(Command::AddProject("Empty".into())).unwrap();
    assert!(ws.recover().is_err());
    assert!(ws.navigate(Command::Switch(99)).is_err());
    assert!(
        ws.navigate(Command::Open {
            project: 0,
            note: 999,
            edit: false
        })
        .is_err()
    );
}

#[test]
fn on_phones_the_drawer_opens_graph_and_calendar_without_covering_the_note() {
    for os in [Os::Ios, Os::Android] {
        let mut desk = Desk::new(os);
        let app = &mut desk.app;
        assert_eq!(
            app.screen()
                .layout("id:reader")
                .unwrap()
                .unwrap()
                .bounds
                .size
                .width,
            px(390.)
        );
        app.press("id:sidebar").unwrap();
        app.press("id:Graph").unwrap();
        app.wait_for("id:network").unwrap();
        app.press("id:sidebar").unwrap();
        app.press("id:Calendar").unwrap();
        let date = Local::now().date_naive();
        app.press(&format!("id:day-{date}")).unwrap();
        app.type_text("id:editor", "An entry").unwrap();
        app.back().unwrap();
        app.wait_for("id:reader").unwrap();
        assert_eq!(
            fs::read_to_string(desk.dir.path().join(format!("Personal/{date}.md"))).unwrap(),
            "An entry"
        );
    }
}

#[test]
fn task_toggles_are_written_to_markdown() {
    let mut desk = Desk::new(Os::MacOs);
    let path = desk.dir.path().join("Personal/Writing in Dusk.md");
    let original = fs::read_to_string(&path).unwrap();
    let task = "label:Link it to an existing note";
    desk.app.press(task).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        original.replace("[ ] Link", "[x] Link")
    );
    desk.app.press(task).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
}

#[test]
fn closing_a_window_with_unsaved_conflicts_keeps_the_editor_open() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    let path = desk.dir.path().join("Personal/Writing in Dusk.md");
    app.press_key("mod+e").unwrap();
    fs::write(&path, "external edit").unwrap();
    app.type_text("id:editor", "local edit").unwrap();
    app.press_window_close("notebook").unwrap();
    assert!(!app.quit());
    app.wait_for("id:recover").unwrap();
    app.press("id:recover").unwrap();
    app.press_window_close("notebook").unwrap();
    assert!(app.quit());
    assert_eq!(fs::read_to_string(&path).unwrap(), "external edit");
}

fn drag_to(app: &mut Headless, source: &str, target: &str) {
    let center = |selector| {
        app.screen()
            .layout(selector)
            .unwrap()
            .unwrap()
            .bounds
            .center()
    };
    let by = center(target) - center(source);
    app.drag_and_hold(source, by, Default::default()).unwrap();
    let style = app.screen().view_style(target).unwrap().unwrap();
    assert!(style.background_color.is_some());
    app.drop_held().unwrap();
}

#[test]
fn dragging_a_note_between_folders_and_back_to_root() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    let project = desk.dir.path().join("Personal");
    for name in ["Archive", "Inbox"] {
        app.press("id:new-folder").unwrap();
        app.type_text("id:query", name).unwrap();
        app.submit("id:query").unwrap();
    }
    app.press("id:folder-0").unwrap();
    let mut previous = project.join("Keyboard shortcuts.md");
    let body = fs::read_to_string(&previous).unwrap();
    for (target, path) in [
        ("id:folder-drop-0", "Archive/Keyboard shortcuts.md"),
        ("id:folder-drop-1", "Inbox/Keyboard shortcuts.md"),
        ("id:notes-root", "Keyboard shortcuts.md"),
    ] {
        drag_to(app, "id:note-0", target);
        assert!(!previous.exists());
        previous = project.join(path);
        assert_eq!(fs::read_to_string(&previous).unwrap(), body);
    }
}

#[test]
fn dragging_selected_notes_uses_visible_order_and_respects_toggles() {
    for os in [Os::MacOs, Os::Windows] {
        let mut desk = Desk::new(os);
        let app = &mut desk.app;
        let project = desk.dir.path().join("Personal");
        app.press("id:new-folder").unwrap();
        app.type_text("id:query", "Archive").unwrap();
        app.submit("id:query").unwrap();
        app.press("id:folder-0").unwrap();
        app.press("id:note-2").unwrap();
        for (modifier, target) in [
            ("shift", "id:note-0 >> Keyboard shortcuts"),
            ("mod", "id:note-1"),
        ] {
            app.hold_keys(modifier, true).unwrap();
            app.press(target).unwrap();
            app.hold_keys(modifier, false).unwrap();
        }
        app.wait_for("id:note-header >> Writing in Dusk").unwrap();
        drag_to(app, "id:note-0", "id:folder-drop-0");
        assert!(project.join("Archive/Keyboard shortcuts.md").exists());
        assert!(project.join("Archive/Writing in Dusk.md").exists());
        assert!(project.join("Markdown examples.md").exists());
    }
}

#[test]
fn dragging_a_mixed_selection_from_either_row_type() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    let project = desk.dir.path().join("Personal");
    for (action, name) in [
        ("id:new-folder", "Archive"),
        ("id:new-folder", "Inbox"),
        ("id:new-folder-1", "Sources"),
    ] {
        app.press(action).unwrap();
        app.type_text("id:query", name).unwrap();
        app.submit("id:query").unwrap();
    }
    app.press("id:folder-0").unwrap();
    app.press("id:folder-1").unwrap();
    app.hold_keys("shift", true).unwrap();
    app.press("id:note-2").unwrap();
    app.hold_keys("shift", false).unwrap();
    drag_to(app, "id:folder-1", "id:folder-drop-0");
    assert!(project.join("Archive/Inbox/Sources").is_dir());
    assert!(!project.join("Archive/Sources").exists());
    assert!(project.join("Archive/Writing in Dusk.md").exists());
    assert!(project.join("Markdown examples.md").exists());

    app.press("id:note-2").unwrap();
    app.hold_keys("mod", true).unwrap();
    app.press("id:folder-1").unwrap();
    app.hold_keys("mod", false).unwrap();
    drag_to(app, "id:note-2", "id:notes-root");
    assert!(project.join("Inbox/Sources").is_dir());
    assert!(project.join("Writing in Dusk.md").exists());
    assert!(!project.join("Archive/Inbox").exists());
}

#[test]
fn dropping_an_open_note_saves_its_draft_and_rejects_a_conflicting_name() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    let project = desk.dir.path().join("Personal");
    app.press("id:new-folder").unwrap();
    app.type_text("id:query", "Drafts").unwrap();
    app.submit("id:query").unwrap();
    app.press("id:new-note-0").unwrap();
    app.type_text("id:query", "Keyboard shortcuts").unwrap();
    app.submit("id:query").unwrap();
    app.type_text("id:editor", "My draft").unwrap();
    let original = project.join("Keyboard shortcuts.md");
    let body = fs::read_to_string(&original).unwrap();
    drag_to(app, "id:note-3", "id:project");
    app.wait_for("A note with that title already exists in this folder")
        .unwrap();
    assert_eq!(fs::read_to_string(original).unwrap(), body);
    let draft = project.join("Drafts/Keyboard shortcuts.md");
    assert_eq!(fs::read_to_string(&draft).unwrap(), "My draft");
    app.press_key("escape").unwrap();
    app.right_click("id:note-3").unwrap();
    app.choose_menu_item("Rename").unwrap();
    app.type_text("id:rename", "Notes").unwrap();
    app.submit("id:rename").unwrap();
    app.type_text("id:editor", " continued").unwrap();
    drag_to(app, "id:note-3", "id:project");
    assert_eq!(
        fs::read_to_string(project.join("Notes.md")).unwrap(),
        "My draft continued"
    );
    assert!(!project.join("Drafts/Notes.md").exists());
}

#[test]
fn nested_sidebar_creation_collapse_search_and_move() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    let project = desk.dir.path().join("Personal");
    for (action, name) in [
        ("id:new-folder", "Research"),
        ("id:new-folder-0", "Sources"),
        ("id:new-note-1", "Reading list"),
    ] {
        app.press(action).unwrap();
        app.type_text("id:query", name).unwrap();
        app.submit("id:query").unwrap();
    }
    app.type_text("id:editor", "Read this next").unwrap();
    app.press("id:Read").unwrap();
    let file = project.join("Research/Sources/Reading list.md");
    assert_eq!(fs::read_to_string(&file).unwrap(), "Read this next");
    app.press("id:folder-0").unwrap();
    app.press("id:refresh").unwrap();
    assert!(!app.shows("id:folder-1"));
    app.press("id:search").unwrap();
    app.type_text("id:query", "Sources/Reading").unwrap();
    app.submit("id:query").unwrap();
    app.wait_for("id:folder-1").unwrap();
    app.press("id:move-note").unwrap();
    app.press("id:choice-0").unwrap();
    assert!(!file.exists());
    assert_eq!(
        fs::read_to_string(project.join("Reading list.md")).unwrap(),
        "Read this next"
    );
    app.press("id:refresh").unwrap();
    app.wait_for("Read this next").unwrap();
    assert_eq!(
        Library::open(desk.dir.path().to_owned())
            .unwrap()
            .note()
            .unwrap()
            .key,
        "Reading list"
    );
}

#[test]
fn settings_change_the_visible_workspace_and_persist() {
    use crate::preferences::{DateFormat, Density, Provider, Theme};
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    let row_height = |app: &Headless| {
        app.screen()
            .layout("id:note-0")
            .unwrap()
            .unwrap()
            .bounds
            .size
            .height
    };
    assert_eq!(row_height(app), px(50.));
    app.press("id:settings").unwrap();
    app.wait_for("id:preferences").unwrap();
    assert!(app.screen().selected("id:settings-Appearance").unwrap());
    assert!(!app.shows("id:choose-model"));
    app.press("id:density-Roomy").unwrap();
    assert_eq!(row_height(app), px(62.));
    app.press("id:density-Compact").unwrap();
    assert_eq!(row_height(app), px(34.));
    let panel = app.screen().id("id:preferences").unwrap();
    let tab = app.screen().id("id:settings-Appearance").unwrap();
    let card = app.screen().id("id:theme-Linen").unwrap();
    let frame = app
        .screen()
        .layout("id:preferences")
        .unwrap()
        .unwrap()
        .bounds;
    app.press("id:theme-Linen").unwrap();
    assert_eq!(app.screen().id("id:preferences").unwrap(), panel);
    assert_eq!(app.screen().id("id:settings-Appearance").unwrap(), tab);
    assert_eq!(app.screen().id("id:theme-Linen").unwrap(), card);
    let tab_color = |app: &Headless, selector| {
        app.screen()
            .view_style(selector)
            .unwrap()
            .unwrap()
            .background_color
    };
    let highlight = Some(Theme::Linen.colors().highlight << 8 | 0xff);
    assert_eq!(tab_color(app, "id:settings-Appearance"), highlight);
    assert_eq!(tab_color(app, "id:settings-Dates"), None);
    assert_eq!(
        app.screen()
            .view_style("id:theme-Linen")
            .unwrap()
            .unwrap()
            .background_color,
        Some(Theme::Linen.colors().highlight << 8 | 0xff)
    );
    assert_eq!(
        app.screen()
            .layout("id:preferences")
            .unwrap()
            .unwrap()
            .bounds,
        frame
    );
    assert_eq!(
        app.screen()
            .view_style("id:preferences")
            .unwrap()
            .unwrap()
            .background_color,
        Some(Theme::Linen.colors().surface << 8 | 0xff)
    );
    let paper = app
        .screen()
        .view_style("id:workspace")
        .unwrap()
        .unwrap()
        .background_color;
    assert_eq!(paper, Some(Theme::Linen.colors().paper << 8 | 0xff));
    app.press("id:settings-Dates").unwrap();
    assert_eq!(tab_color(app, "id:settings-Dates"), highlight);
    assert_eq!(tab_color(app, "id:settings-Appearance"), None);
    assert!(!app.shows("id:theme-Linen"));
    app.press("id:date-DayFirst").unwrap();
    app.press("id:settings-Summaries").unwrap();
    app.press("id:enable-summaries").unwrap();
    assert!(
        !app.screen()
            .layout("id:choose-model")
            .unwrap()
            .unwrap()
            .clipped
    );
    app.press("id:provider-claude").unwrap();
    app.press("id:close-settings").unwrap();
    app.press("id:Today").unwrap();
    let date = Local::now().date_naive();
    let title = DateFormat::DayFirst.format(date);
    let lib = Library::open(desk.dir.path().to_owned()).unwrap();
    assert!(lib.preferences.summaries_enabled);
    assert_eq!(lib.preferences.provider, Provider::Claude);
    assert_eq!(lib.preferences.density, Density::Compact);
    assert_eq!(lib.preferences.theme, Theme::Linen);
    assert_eq!(lib.preferences.date_format, DateFormat::DayFirst);
    assert_eq!(lib.note().unwrap().key, title);
    app.press_key("mod+,").unwrap();
    app.press_key("tab").unwrap();
    app.press_key("right").unwrap();
    assert!(app.screen().selected("id:settings-Dates").unwrap());
    app.press("id:date-Iso").unwrap();
    app.press_key("escape").unwrap();
    app.press("id:Calendar").unwrap();
    app.press(&format!("id:day-{date}")).unwrap();
    app.type_text("id:editor", "same day").unwrap();
    app.press_key("mod+s").unwrap();
    assert_eq!(
        fs::read_to_string(lib.project().dir.join(format!("{title}.md"))).unwrap(),
        "same day"
    );
    assert!(!lib.project().dir.join(format!("{date}.md")).exists());
}

#[test]
fn auto_hide_sidebar_reveals_on_hover_without_resizing_the_note() {
    let clock = nsh_core::time::Clock::manual(std::time::SystemTime::UNIX_EPOCH);
    let mut desk = Desk::with_clock(Os::MacOs, clock);
    let app = &mut desk.app;
    app.press("id:settings").unwrap();
    app.press("id:theme-Ocean").unwrap();
    app.press("id:auto-hide-sidebar").unwrap();
    app.press("id:close-settings").unwrap();
    assert!(!app.screen().matches("id:sidebar-panel").unwrap());
    let reader = app.screen().layout("id:reader").unwrap().unwrap().bounds;
    assert_eq!(reader.origin.x, px(0.));
    app.pause_clock().unwrap();
    app.hover("id:sidebar-edge").unwrap();
    app.run_for(Duration::from_millis(300)).unwrap();
    app.wait_for("id:sidebar-panel").unwrap();
    app.hover("id:note-0").unwrap();
    assert_eq!(
        app.screen().layout("id:reader").unwrap().unwrap().bounds,
        reader
    );
    app.hover("id:reader").unwrap();
    app.run_for(Duration::from_millis(100)).unwrap();
    assert!(app.screen().matches("id:sidebar-panel").unwrap());
    assert!(app.screen().matches("id:sidebar-edge").unwrap());
    app.hover("id:sidebar-edge").unwrap();
    app.run_for(Duration::from_millis(300)).unwrap();
    assert!(app.screen().matches("id:sidebar-panel").unwrap());
    app.hover("id:note-0").unwrap();
    app.hover("id:reader").unwrap();
    app.run_for(Duration::from_millis(300)).unwrap();
    assert!(!app.screen().matches("id:sidebar-panel").unwrap());
    app.resume_clock().unwrap();
    app.press_key("mod+b").unwrap();
    app.press("id:note-0").unwrap();
    assert!(!app.screen().matches("id:sidebar-panel").unwrap());
    let prefs = Library::open(desk.dir.path().to_owned())
        .unwrap()
        .preferences;
    assert!(prefs.auto_hide_sidebar);
    assert_eq!(prefs.theme, crate::preferences::Theme::Ocean);
    app.press_key("mod+,").unwrap();
    app.press("id:theme-Frost").unwrap();
    app.press("id:auto-hide-sidebar").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for("id:sidebar-panel").unwrap();
    assert!(!app.screen().matches("id:sidebar-edge").unwrap());
}

#[test]
fn phone_settings_and_folder_actions_are_reachable() {
    let mut desk = Desk::new(Os::Ios);
    let app = &mut desk.app;
    app.press("id:sidebar").unwrap();
    app.press("id:settings").unwrap();
    assert!(!app.shows("id:auto-hide-sidebar"));
    app.press("id:theme-Aurora").unwrap();
    assert!(!app.shows("id:settings-Summaries"));
    app.press("id:settings-Dates").unwrap();
    app.press("id:date-Written").unwrap();
    assert!(!app.shows("id:choose-model"));
    app.back().unwrap();
    app.press("id:sidebar").unwrap();
    app.press("id:new-folder").unwrap();
    app.wait_for("id:creation-popover").unwrap();
    app.type_text("id:query", "Inbox").unwrap();
    app.press("id:confirm-creation").unwrap();
    app.wait_for("id:new-note-0").unwrap();
    assert!(desk.dir.path().join("Personal/Inbox").is_dir());
}

// Isolate PATH in a child test process so concurrent tests never run the
// fixtures, and these UI tests can never send notes to an installed CLI.
#[cfg(unix)]
#[test]
fn picks_and_uses_each_providers_own_model() {
    use std::os::unix::fs::PermissionsExt;
    if std::env::var_os("DUSK_FIXTURE_CLI").is_none() {
        let bin = tempfile::tempdir().unwrap();
        for name in ["codex", "claude", "omp"] {
            let path = bin.path().join(name);
            fs::write(&path, r#"#!/bin/sh
case "$1" in
  app-server)
    read -r init
    echo '{"id":0,"result":{}}'
    read -r ready
    read -r request
    echo '{"id":1,"result":{"data":[{"model":"test-codex"}]}}'
    exit;;
  models)
    echo '{"models":[{"provider":"test","id":"omp"}]}'
    exit;;
esac
case "$*" in
  *stream-json*)
    read -r init
    echo '{"type":"control_response","response":{"request_id":"dusk","response":{"models":[{"value":"test-claude"}]}}}'
    exit;;
  *"Writing in Dusk"*) exit 1;;
esac
case "$*" in
  *"--thinking high"*|*"--effort high"*|*'model_reasoning_effort="high"'*) ;;
  *) exit 1;;
esac
while [ "$1" != "--model" ]; do
  if [ "$1" = "--system-prompt" ]; then
    printf '%s' "$2" > "$DUSK_FIXTURE_DIR/system"
  fi
  shift || exit 1
done
cat > "$DUSK_FIXTURE_DIR/prompt"
note=$(cat "$DUSK_FIXTURE_DIR/prompt")
case "$note" in
  *'# Writing in Dusk'*'API_TOKEN=[redacted]'*|*'# Writing in Dusk'*'API_TOKEN=fixture-secret'*) ;;
  *) exit 1;;
esac
echo "Summary by $2"
"#).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .env("DUSK_FIXTURE_CLI", "1")
            .env("DUSK_FIXTURE_DIR", bin.path())
            .env("PATH", format!("{}:/usr/bin:/bin", bin.path().display()))
            .args([
                "--exact",
                "app::spotlight_tests::picks_and_uses_each_providers_own_model",
            ])
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    app.press("id:settings").unwrap();
    app.press("id:settings-Summaries").unwrap();
    app.press("id:enable-summaries").unwrap();
    app.press("id:close-settings").unwrap();
    app.press("id:Edit").unwrap();
    app.type_text(
        "id:editor",
        "\nAPI_TOKEN=fixture-secret\nProject: private-name",
    )
    .unwrap();
    let fixture = std::path::PathBuf::from(std::env::var_os("DUSK_FIXTURE_DIR").unwrap());
    for (provider, model) in [
        ("codex", "test-codex"),
        ("omp", "test/omp"),
        ("claude", "test-claude"),
    ] {
        app.press("id:settings").unwrap();
        app.press("id:settings-Summaries").unwrap();
        app.press(&format!("id:provider-{provider}")).unwrap();
        app.press("id:thinking-level").unwrap();
        app.press("High").unwrap();
        app.press("id:choose-model").unwrap();
        app.wait_for(model).unwrap();
        app.type_text("id:query", "test").unwrap();
        app.submit("id:query").unwrap();
        app.wait_for("id:preferences").unwrap();
        assert!(app.shows(model));
        app.press("id:close-settings").unwrap();
        app.press_key("mod+shift+s").unwrap();
        app.wait_for("id:summary-preview").unwrap();
        if provider == "codex" {
            app.press("id:cancel-summary").unwrap();
            assert!(!fixture.join("prompt").exists());
            app.press("id:summary").unwrap();
            app.wait_for("id:summary-preview").unwrap();
        }
        let field = "id:summary-prompt";
        let original = app.screen().input_text(field).unwrap().unwrap().to_owned();
        assert!(original.contains("API_TOKEN=[redacted]"));
        assert!(original.contains("Project: private-name"));
        let mut prompt = original.replace("private-name", "[removed]");
        app.clear(field).unwrap();
        app.type_text(field, &prompt).unwrap();
        let system = app.screen().match_texts("id:summary-system").unwrap().pop();
        assert_eq!(system.is_some(), provider != "codex");
        assert!(!app.shows(&format!("Summary by {model}")));
        if provider == "codex" {
            app.press_key("enter").unwrap();
            prompt.push('\n');
            assert_eq!(
                app.screen().input_text(field).unwrap(),
                Some(prompt.as_str())
            );
            assert!(!fixture.join("prompt").exists());
            app.press_key("cmd+enter").unwrap();
        } else {
            if provider == "omp" {
                app.press("id:reset-summary").unwrap();
                prompt = original;
                assert_eq!(
                    app.screen().input_text(field).unwrap(),
                    Some(prompt.as_str())
                );
            }
            app.press("id:send-summary").unwrap();
        }
        app.wait_for(&format!("Summary by {model}")).unwrap();
        assert_eq!(fs::read_to_string(fixture.join("prompt")).unwrap(), prompt);
        if let Some(system) = system {
            assert_eq!(fs::read_to_string(fixture.join("system")).unwrap(), system);
        }
    }
    for (switch, preview, token) in [
        ("id:preview-summary", false, "[redacted]"),
        ("id:redact-sensitive-data", false, "fixture-secret"),
        ("id:preview-summary", true, "fixture-secret"),
    ] {
        app.press("id:summary").unwrap();
        app.press("id:settings").unwrap();
        app.press("id:settings-Summaries").unwrap();
        app.press(switch).unwrap();
        app.press("id:close-settings").unwrap();
        let expected = format!("API_TOKEN={token}\nProject: private-name");
        app.press("id:summary").unwrap();
        if preview {
            let text = app
                .screen()
                .input_text("id:summary-prompt")
                .unwrap()
                .unwrap();
            assert!(text.contains(&expected));
            app.press("id:send-summary").unwrap();
        } else {
            assert!(!app.screen().matches("id:summary-preview").unwrap());
        }
        app.wait_for("Summary by test-claude").unwrap();
        assert!(
            fs::read_to_string(fixture.join("prompt"))
                .unwrap()
                .contains(&expected)
        );
    }
    assert!(
        fs::read_to_string(desk.dir.path().join("Personal/Writing in Dusk.md"))
            .unwrap()
            .contains("API_TOKEN=fixture-secret\nProject: private-name")
    );
    app.press("id:settings").unwrap();
    app.press("id:settings-Summaries").unwrap();
    app.press("id:enable-summaries").unwrap();
    app.press("id:close-settings").unwrap();
    assert!(!app.screen().matches("id:summary").unwrap());
    assert!(!app.shows("Summary by test-claude"));
    app.press("id:settings").unwrap();
    app.press("id:settings-Summaries").unwrap();
    app.press("id:enable-summaries").unwrap();
    assert!(!app.shows("Summary by test-claude"));
    app.press("id:provider-codex").unwrap();
    assert!(app.shows("test-codex"));
    app.press("id:thinking-level").unwrap();
    app.press("CLI default").unwrap();
    app.press("id:choose-model").unwrap();
    app.press_key("escape").unwrap();
    assert!(app.screen().selected("id:settings-Summaries").unwrap());
    app.press("id:choose-model").unwrap();
    app.press("id:choice-0").unwrap();
    app.wait_for("CLI default").unwrap();
    let lib = Library::open(desk.dir.path().to_owned()).unwrap();
    assert_eq!(lib.preferences.models.len(), 2);
    assert_eq!(lib.preferences.thinking.len(), 2);
    assert!(
        !lib.preferences
            .thinking
            .contains_key(&crate::preferences::Provider::Codex)
    );

    for os in [Os::Windows, Os::Linux] {
        let mut desk = Desk::new(os);
        let mut library = Library::open(desk.dir.path().to_owned()).unwrap();
        library.preferences = lib.preferences.clone();
        library.preferences.provider = crate::preferences::Provider::Claude;
        library.remember().unwrap();
        let app = &mut desk.app;
        app.press("id:refresh").unwrap();
        app.press("id:summary").unwrap();
        app.type_text("id:summary-prompt", "\nAPI_TOKEN=[redacted]")
            .unwrap();
        app.press_key("ctrl+enter").unwrap();
        app.wait_for("Summary by test-claude").unwrap();
        assert!(!app.screen().matches("id:summary-preview").unwrap());
    }
}

#[test]
fn canceling_the_summary_preview_keeps_the_editor_and_draft() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    app.press("id:settings").unwrap();
    app.press("id:settings-Summaries").unwrap();
    app.press("id:enable-summaries").unwrap();
    app.press("id:close-settings").unwrap();
    app.press("id:Edit").unwrap();
    app.clear("id:editor").unwrap();
    let body = "https://notes.example.org/?token=abc123&mode=read\n10.0.0.8";
    app.type_text("id:editor", body).unwrap();
    app.press("id:summary").unwrap();
    assert_eq!(
        app.screen().input_text("id:summary-prompt").unwrap(),
        Some("# Writing in Dusk\n\nhttps://notes.example.org/?token=[redacted]&mode=read\n[ip]")
    );
    app.press_keys(&["mod+a", "x"]).unwrap();
    assert_eq!(
        app.screen().input_text("id:summary-prompt").unwrap(),
        Some("x")
    );
    app.press("id:reset-summary").unwrap();
    assert_eq!(
        app.screen().input_text("id:summary-prompt").unwrap(),
        Some("# Writing in Dusk\n\nhttps://notes.example.org/?token=[redacted]&mode=read\n[ip]")
    );
    app.press_keys(&["mod+a", "z"]).unwrap();
    assert_eq!(
        app.screen().input_text("id:summary-prompt").unwrap(),
        Some("z")
    );
    app.press("id:cancel-summary").unwrap();
    assert_eq!(app.screen().input_text("id:editor").unwrap(), Some(body));
    app.press_key("mod+shift+s").unwrap();
    app.wait_for("id:summary-preview").unwrap();
    assert_eq!(
        app.screen().input_text("id:summary-prompt").unwrap(),
        Some("# Writing in Dusk\n\nhttps://notes.example.org/?token=[redacted]&mode=read\n[ip]")
    );
    app.press_keys(&["mod+a", "y"]).unwrap();
    assert_eq!(
        app.screen().input_text("id:summary-prompt").unwrap(),
        Some("y")
    );
    app.press_key("escape").unwrap();
    assert!(app.screen().matches("id:editor").unwrap());
    assert!(!app.screen().matches("id:summary-preview").unwrap());
}

#[test]
fn summaries_require_opt_in_and_preserve_settings_when_disabled() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    assert!(!app.screen().matches("id:summary").unwrap());
    app.press("id:Edit").unwrap();
    app.press_key("mod+shift+s").unwrap();
    assert!(app.screen().matches("id:editor").unwrap());
    app.press("id:Read").unwrap();
    app.press("id:settings").unwrap();
    app.press("id:settings-Summaries").unwrap();
    let switch = "id:enable-summaries";
    assert_eq!(
        app.screen().accessibility_state(switch).unwrap().checked,
        Some(nsh_core::Checked::False)
    );
    for id in [
        "id:provider-omp",
        "id:choose-model",
        "id:thinking-level",
        "id:tone",
        "id:perspective",
        "id:preview-summary",
        "id:redact-sensitive-data",
    ] {
        assert!(!app.screen().matches(id).unwrap());
    }
    app.press(switch).unwrap();
    let redact = "id:redact-sensitive-data";
    assert_eq!(
        app.screen().accessibility_state(redact).unwrap().checked,
        Some(nsh_core::Checked::True)
    );
    app.press(redact).unwrap();
    let preview = "id:preview-summary";
    assert_eq!(
        app.screen().accessibility_state(preview).unwrap().checked,
        Some(nsh_core::Checked::True)
    );
    app.press(preview).unwrap();
    app.press("id:tone").unwrap();
    app.press("Optimistic").unwrap();
    app.press("id:close-settings").unwrap();
    app.wait_for("id:summary").unwrap();
    app.press_key("mod+,").unwrap();
    app.press("id:settings-Summaries").unwrap();
    app.press(switch).unwrap();
    app.press("id:close-settings").unwrap();
    assert!(!app.screen().matches("id:summary").unwrap());
    let prefs = Library::open(desk.dir.path().to_owned())
        .unwrap()
        .preferences;
    assert!(!prefs.summaries_enabled);
    assert!(!prefs.preview_summary);
    assert!(!prefs.redact_sensitive_data);
    assert_eq!(prefs.tone, crate::preferences::Tone::Optimistic);
    app.press("id:refresh").unwrap();
    assert!(!app.screen().matches("id:summary").unwrap());
    app.press_key("mod+,").unwrap();
    app.press("id:settings-Summaries").unwrap();
    app.press(switch).unwrap();
    assert!(app.screen().matches("id:tone >> Optimistic").unwrap());
    assert_eq!(
        app.screen().accessibility_state(redact).unwrap().checked,
        Some(nsh_core::Checked::False)
    );
}

#[test]
fn summary_style_settings_persist_across_providers_and_reopening() {
    use crate::preferences::{Perspective, Provider, ThinkingLevel, Tone};
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    app.press("id:settings").unwrap();
    app.press("id:settings-Summaries").unwrap();
    app.press("id:enable-summaries").unwrap();
    assert!(app.screen().matches("id:tone >> Concise").unwrap());
    assert!(
        app.screen()
            .matches("id:perspective >> Infer from note")
            .unwrap()
    );
    app.press("id:thinking-level").unwrap();
    app.wait_for("Extra high").unwrap();
    app.press_key("escape").unwrap();
    assert!(app.screen().matches("id:settings-Summaries").unwrap());
    assert!(!app.shows("Extra high"));
    app.press("id:thinking-level").unwrap();
    app.press("Low").unwrap();
    app.press("id:tone").unwrap();
    app.press("Optimistic").unwrap();
    app.press("id:perspective").unwrap();
    app.press("First-person").unwrap();
    app.press("id:provider-claude").unwrap();
    assert!(
        app.screen()
            .matches("id:thinking-level >> CLI default")
            .unwrap()
    );
    assert!(
        app.screen()
            .matches("id:perspective >> First-person")
            .unwrap()
    );
    app.press("id:thinking-level").unwrap();
    app.press("High").unwrap();
    app.press("id:perspective").unwrap();
    app.press("Third-person").unwrap();
    app.press("id:close-settings").unwrap();
    let prefs = Library::open(desk.dir.path().to_owned())
        .unwrap()
        .preferences;
    assert_eq!(prefs.thinking[&Provider::Omp], ThinkingLevel::Low);
    assert_eq!(prefs.thinking[&Provider::Claude], ThinkingLevel::High);
    assert_eq!(prefs.tone, Tone::Optimistic);
    assert_eq!(prefs.perspective, Perspective::ThirdPerson);
    app.press_key("mod+,").unwrap();
    app.press("id:settings-Summaries").unwrap();
    assert!(app.screen().matches("id:tone >> Optimistic").unwrap());
    assert!(
        app.screen()
            .matches("id:perspective >> Third-person")
            .unwrap()
    );
    app.press("id:perspective").unwrap();
    app.press("Infer from note").unwrap();
    assert!(
        app.screen()
            .matches("id:perspective >> Infer from note")
            .unwrap()
    );
}

#[test]
fn settings_scrolls_and_keeps_the_editor_draft_in_a_small_window() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    app.set_viewport(size(px(360.), px(320.))).unwrap();
    app.press("id:Edit").unwrap();
    app.type_text("id:editor", "Draft in progress").unwrap();
    app.press_key("mod+,").unwrap();
    assert!(!app.screen().matches("id:editor").unwrap());
    app.hover("id:preferences").unwrap();
    app.hover("id:settings-Dates").unwrap();
    app.hover("id:theme-Ember").unwrap();
    app.press("id:theme-Ember").unwrap();
    app.scroll("id:preferences", px(500.)).unwrap();
    app.press("id:settings-Summaries").unwrap();
    app.press("id:enable-summaries").unwrap();
    assert!(
        !app.screen()
            .layout("id:provider-codex")
            .unwrap()
            .unwrap()
            .clipped
    );
    app.press("id:provider-codex").unwrap();
    app.press_key("escape").unwrap();
    assert!(app.screen().matches("id:editor").unwrap());
    app.hover("id:editor").unwrap();
    app.type_text("id:editor", " more").unwrap();
    app.press("id:Read").unwrap();
    let lib = Library::open(desk.dir.path().to_owned()).unwrap();
    assert_eq!(
        lib.preferences.provider,
        crate::preferences::Provider::Codex
    );
    assert!(lib.note().unwrap().body.contains("Draft in progress"));
    assert!(lib.note().unwrap().body.contains(" more"));
}

#[test]
fn command_palette_hides_the_native_editor_until_dismissed() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    app.press("id:Edit").unwrap();
    app.type_text("id:editor", "Draft").unwrap();
    app.press_key("mod+k").unwrap();
    assert!(!app.screen().matches("id:editor").unwrap());
    app.hover("id:query").unwrap();
    app.type_text("id:query", "Orbit").unwrap();
    app.hover("id:choice-0").unwrap();
    app.press_key("escape").unwrap();
    assert!(app.screen().matches("id:editor").unwrap());
    app.press_char("!").unwrap();
    assert!(
        app.screen()
            .input_text("id:editor")
            .unwrap()
            .unwrap()
            .ends_with("Draft!")
    );
}

#[test]
fn double_clicking_a_note_title_renames_it_in_place() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    let title = "id:note-header >> Writing in Dusk";
    app.press(title).unwrap();
    assert!(!app.shows("id:rename"));
    app.press(title).unwrap();
    app.wait_for("id:note-header >> id:rename").unwrap();
    app.press_key("escape").unwrap();
    let title = "id:note-0 >> Keyboard shortcuts";
    app.press(title).unwrap();
    app.wait_for("id:note-header >> Keyboard shortcuts")
        .unwrap();
    app.press(title).unwrap();
    app.wait_for("id:note-0 >> id:rename").unwrap();
    app.type_text("id:rename", "Keys").unwrap();
    app.submit("id:rename").unwrap();
    assert!(desk.dir.path().join("Personal/Keys.md").exists());
}

#[test]
fn f2_targets_the_selected_folder_or_note_and_respects_open_prompts() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    app.press("id:new-folder").unwrap();
    app.press_key("f2").unwrap();
    assert!(!app.shows("id:rename"));
    app.type_text("id:query", "Inbox").unwrap();
    app.submit("id:query").unwrap();
    app.press("id:folder-0").unwrap();
    app.press_key("f2").unwrap();
    app.type_text("id:folder-0 >> id:rename", "Archive")
        .unwrap();
    app.submit("id:rename").unwrap();
    assert!(desk.dir.path().join("Personal/Archive").is_dir());
    app.press("id:note-0").unwrap();
    app.press_key("f2").unwrap();
    app.wait_for("id:note-0 >> id:rename").unwrap();
    app.press_key("escape").unwrap();
    app.press_key("mod+b").unwrap();
    app.press_key("f2").unwrap();
    app.wait_for("id:note-header >> id:rename").unwrap();
    app.press_key("escape").unwrap();
    app.press_key("mod+b").unwrap();
    app.right_click("id:note-0").unwrap();
    app.choose_menu_item("Move to Folder…").unwrap();
    app.press("id:choice-0").unwrap();
    app.press("id:folder-0").unwrap();
    assert!(!app.shows("id:note-0"));
    app.press("id:note-header >> Keyboard shortcuts").unwrap();
    app.press_key("f2").unwrap();
    app.wait_for("id:note-header >> id:rename").unwrap();
}

#[test]
fn inline_rename_keeps_the_editor_open_and_allows_correction_or_cancel() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    let dir = desk.dir.path().join("Personal");
    app.press("id:Edit").unwrap();
    app.type_text("id:editor", "Draft").unwrap();
    app.right_click("id:note-header").unwrap();
    app.choose_menu_item("Rename").unwrap();
    app.type_text("id:note-header >> id:rename", "Keyboard shortcuts")
        .unwrap();
    app.submit("id:rename").unwrap();
    app.wait_for("A note with that title already exists in this folder")
        .unwrap();
    app.press_key("escape").unwrap();
    assert!(!app.shows("id:rename"));
    assert!(dir.join("Writing in Dusk.md").exists());
    app.right_click("id:note-header").unwrap();
    app.choose_menu_item("Rename").unwrap();
    app.type_text("id:rename", "Revised").unwrap();
    app.submit("id:rename").unwrap();
    app.type_text("id:editor", " continued").unwrap();
    app.press_key("mod+s").unwrap();
    assert!(!dir.join("Writing in Dusk.md").exists());
    assert!(
        fs::read_to_string(dir.join("Revised.md"))
            .unwrap()
            .contains("Draft continued")
    );
}

#[test]
fn sidebar_menus_target_the_clicked_row_and_keep_the_open_draft() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    let personal = desk.dir.path().join("Personal");
    let file = personal.join("Keyboard shortcuts.md");
    let keys = fs::read_to_string(&file).unwrap();
    app.right_click("id:project").unwrap();
    app.choose_menu_item("New Folder…").unwrap();
    app.type_text("id:query", "Reference").unwrap();
    app.submit("id:query").unwrap();
    app.right_click("id:folder-0").unwrap();
    app.choose_menu_item("New Note Here…").unwrap();
    app.type_text("id:query", "Draft").unwrap();
    app.submit("id:query").unwrap();
    app.type_text("id:editor", "in progress").unwrap();
    app.right_click("id:note-3").unwrap();
    app.choose_menu_item("Copy Markdown").unwrap();
    assert_eq!(app.screen().clipboard(), Some("in progress"));
    app.right_click("id:note-0").unwrap();
    app.choose_menu_item("Move to Folder…").unwrap();
    app.press("id:choice-0").unwrap();
    assert!(!file.exists());
    app.right_click("id:note-0").unwrap();
    app.choose_menu_item("Rename").unwrap();
    app.type_text("id:note-0 >> id:rename", "Tips").unwrap();
    app.submit("id:rename").unwrap();
    let tips = personal.join("Reference/Tips.md");
    assert_eq!(fs::read_to_string(&tips).unwrap(), keys);
    app.right_click("id:note-0").unwrap();
    app.choose_menu_item("Copy Note Link").unwrap();
    assert_eq!(app.screen().clipboard(), Some("[[Reference/Tips]]"));
    app.right_click("id:note-0").unwrap();
    app.choose_menu_item("Move to Trash…").unwrap(); // Headless chooses Cancel.
    assert!(tips.exists());
    app.type_text("id:editor", "!").unwrap();
    app.press_key("mod+s").unwrap();
    assert_eq!(
        fs::read_to_string(personal.join("Reference/Draft.md")).unwrap(),
        "in progress!"
    );
    app.right_click("id:note-0").unwrap();
    app.choose_menu_item("Duplicate").unwrap();
    assert_eq!(
        fs::read_to_string(personal.join("Reference/Tips (copy).md")).unwrap(),
        keys
    );
}

#[test]
fn editor_menu_formats_unicode_and_extracts_to_a_link_without_clobbering() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    let dir = desk.dir.path().join("Personal");
    app.press("id:new-note").unwrap();
    app.type_text("id:query", "Discarded").unwrap();
    app.press_key("escape").unwrap();
    assert!(!app.shows("id:creation-popover"));
    app.press("id:new-note").unwrap();
    app.type_text("id:query", "Original").unwrap();
    app.submit("id:query").unwrap();
    app.type_text("id:editor", "🍏 café").unwrap();
    app.press_key("mod+a").unwrap();
    app.right_click("id:editor").unwrap();
    app.choose_menu_item("Format > Bold").unwrap();
    app.press_key("mod+s").unwrap();
    let source = dir.join("Original.md");
    assert_eq!(fs::read_to_string(&source).unwrap(), "**🍏 café**");
    app.right_click("id:editor").unwrap();
    app.choose_menu_item("Format > Bold").unwrap();
    app.right_click("id:editor").unwrap();
    app.choose_menu_item("Turn Into > Checklist").unwrap();
    app.press_key("mod+s").unwrap();
    assert_eq!(fs::read_to_string(&source).unwrap(), "- [ ] 🍏 café");
    app.right_click("id:editor").unwrap();
    app.choose_menu_item("Extract to New Note…").unwrap();
    app.type_text("id:query", "Original").unwrap();
    app.submit("id:query").unwrap();
    app.wait_for("A note with that title already exists")
        .unwrap();
    assert_eq!(fs::read_to_string(&source).unwrap(), "- [ ] 🍏 café");
    app.clear("id:query").unwrap();
    app.type_text("id:query", "Groceries").unwrap();
    app.submit("id:query").unwrap();
    app.press_key("mod+s").unwrap();
    assert_eq!(fs::read_to_string(&source).unwrap(), "[[Groceries]]");
    assert_eq!(
        fs::read_to_string(dir.join("Groceries.md")).unwrap(),
        "- [ ] 🍏 café"
    );
    app.press("id:Read").unwrap();
    app.wait_for("id:reader").unwrap();
}

#[test]
fn menu_renames_nested_folders_and_links_selected_text_to_a_note() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    let dir = desk.dir.path().join("Personal");
    for (target, item, name) in [
        ("id:project", "New Folder…", "Drafts"),
        ("id:folder-0", "New Subfolder…", "Summer"),
        ("id:folder-1", "New Note Here…", "Journal"),
    ] {
        app.right_click(target).unwrap();
        app.choose_menu_item(item).unwrap();
        app.type_text("id:query", name).unwrap();
        app.submit("id:query").unwrap();
    }
    app.type_text("id:editor", "read this").unwrap();
    app.press_key("mod+a").unwrap();
    app.right_click("id:editor").unwrap();
    app.choose_menu_item("Link to Note…").unwrap();
    app.type_text("id:query", "Markdown examples").unwrap();
    app.submit("id:query").unwrap();
    app.right_click("id:folder-0").unwrap();
    app.choose_menu_item("Rename Folder").unwrap();
    app.type_text("id:folder-0 >> id:rename", "Ideas").unwrap();
    app.submit("id:rename").unwrap();
    assert!(!dir.join("Drafts").exists());
    let journal = dir.join("Ideas/Summer/Journal.md");
    assert_eq!(
        fs::read_to_string(&journal).unwrap(),
        "[[/Markdown examples|read this]]"
    );
    app.press_key("mod+a").unwrap();
    app.right_click("id:editor").unwrap();
    app.choose_menu_item("Insert Date").unwrap();
    app.press("id:Read").unwrap();
    let date = Local::now().date_naive().to_string();
    assert_eq!(fs::read_to_string(&journal).unwrap(), date);
    app.right_click(&format!("id:reader >> {date} >> nth=1"))
        .unwrap();
    app.choose_menu_item("Copy Note Link").unwrap();
    assert_eq!(app.screen().clipboard(), Some("[[Ideas/Summer/Journal]]"));
    let lib = Library::open(desk.dir.path().to_owned()).unwrap();
    assert_eq!(lib.note().unwrap().key, "Ideas/Summer/Journal");
}

#[test]
fn mixed_selection_menu_moves_and_trashes_only_top_level_items() {
    use nsh_core::file_dialog::FileRequest;
    use nsh_testing::DialogAnswer;
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    let project = desk.dir.path().join("Personal");
    for (action, name) in [
        ("id:new-folder", "Archive"),
        ("id:new-folder", "Inbox"),
        ("id:new-folder-1", "Sources"),
    ] {
        app.press(action).unwrap();
        app.type_text("id:query", name).unwrap();
        app.submit("id:query").unwrap();
    }
    app.press("id:folder-1").unwrap();
    app.hold_keys("shift", true).unwrap();
    app.press("id:note-2").unwrap();
    app.hold_keys("shift", false).unwrap();
    app.right_click("id:note-2").unwrap();
    app.choose_menu_item("Move to Folder…").unwrap();
    app.press("id:choice-0").unwrap();
    let folder = project.join("Archive/Inbox");
    let note = project.join("Archive/Writing in Dusk.md");
    assert!(folder.join("Sources").is_dir());
    assert!(note.is_file());
    assert!(project.join("Keyboard shortcuts.md").is_file());

    app.press("id:folder-1").unwrap();
    app.hold_keys("shift", true).unwrap();
    app.press("id:note-2").unwrap();
    app.hold_keys("shift", false).unwrap();
    app.on_open_dialog(vec![]).unwrap();
    app.answer_dialogs_myself();
    app.right_click("id:folder-1").unwrap();
    app.choose_menu_item("Move to Trash…").unwrap();
    app.answer_dialog(DialogAnswer::Press("Cancel".into()))
        .unwrap();
    assert!(app.screen().file_requests().is_empty());
    app.right_click("id:note-2").unwrap();
    app.choose_menu_item("Move to Trash…").unwrap();
    let original = fs::read_to_string(&note).unwrap();
    fs::write(&note, "changed after confirmation opened").unwrap();
    app.answer_dialog(DialogAnswer::Press("Move to Trash".into()))
        .unwrap();
    assert!(app.screen().file_requests().is_empty());
    fs::write(&note, original).unwrap();
    app.press_key("escape").unwrap();
    app.right_click("id:folder-1").unwrap();
    app.choose_menu_item("Move to Trash…").unwrap();
    app.answer_dialog(DialogAnswer::Press("Move to Trash".into()))
        .unwrap();
    assert_eq!(
        app.screen().file_requests(),
        [
            FileRequest::MoveToTrash(folder),
            FileRequest::MoveToTrash(note)
        ]
    );
}

#[test]
fn trash_menu_checks_the_disk_and_asks_before_sending_a_file_to_the_os() {
    use nsh_core::file_dialog::FileRequest;
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    let file = desk.dir.path().join("Personal/Keyboard shortcuts.md");
    app.on_open_dialog(vec![]).unwrap(); // Record OS file requests without touching the trash.
    app.answer_dialogs_myself();
    for changed in [true, false] {
        app.right_click("id:note-0").unwrap();
        app.choose_menu_item("Move to Trash…").unwrap();
        assert!(
            app.pending_dialog()
                .unwrap()
                .title
                .as_ref()
                .unwrap()
                .contains("Keyboard shortcuts")
        );
        let original = fs::read_to_string(&file).unwrap();
        if changed {
            fs::write(&file, "changed after the prompt opened").unwrap();
        }
        app.answer_dialog(nsh_testing::DialogAnswer::Press("Move to Trash".into()))
            .unwrap();
        if changed {
            assert!(app.screen().file_requests().is_empty());
            fs::write(&file, original).unwrap();
        } else {
            assert!(
                matches!(app.screen().file_requests(), [FileRequest::MoveToTrash(path)] if path == &file)
            );
        }
    }
}

#[test]
fn desktop_context_menus_and_keyboard_links_share_the_editor_selection() {
    for os in [Os::MacOs, Os::Linux, Os::Windows] {
        let mut desk = Desk::new(os);
        let app = &mut desk.app;
        app.right_click("id:note-0").unwrap();
        app.choose_menu_item("Edit Note").unwrap();
        app.clear("id:editor").unwrap();
        app.type_text("id:editor", "example").unwrap();
        app.press_key("mod+a").unwrap();
        app.right_click("id:editor").unwrap();
        app.close_menu().unwrap();
        app.press_key("mod+l").unwrap();
        app.type_text("id:query", "Writing in Dusk").unwrap();
        app.submit("id:query").unwrap();
        app.right_click("id:editor").unwrap();
        app.choose_menu_item("Preview").unwrap();
        app.wait_for("id:reader").unwrap();
        assert_eq!(
            fs::read_to_string(desk.dir.path().join("Personal/Keyboard shortcuts.md")).unwrap(),
            "[[Writing in Dusk|example]]"
        );
    }
}

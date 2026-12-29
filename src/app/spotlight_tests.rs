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
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_string_lossy().to_string();
        let mut config = EngineConfig::new(Root::new::<Notebook>(move || TestProps {
            path: path.clone(),
        }));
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
    app.wait_for("Names cannot contain path or link characters")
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
    assert!(note.title.starts_with("Orbit (copy "));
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

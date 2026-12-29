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
    assert!(
        !app.screen()
            .layout("id:choose-model")
            .unwrap()
            .unwrap()
            .clipped
    );
    app.press("id:density-Roomy").unwrap();
    assert_eq!(row_height(app), px(62.));
    app.press("id:density-Compact").unwrap();
    assert_eq!(row_height(app), px(34.));
    app.press("id:theme-Linen").unwrap();
    let paper = app
        .screen()
        .view_style("id:workspace")
        .unwrap()
        .unwrap()
        .background_color;
    assert_eq!(paper, Some(Theme::Linen.colors().paper << 8 | 0xff));
    app.press("id:date-DayFirst").unwrap();
    app.press("id:provider-claude").unwrap();
    app.press("id:close-settings").unwrap();
    app.press("id:Today").unwrap();
    let date = Local::now().date_naive();
    let title = DateFormat::DayFirst.format(date);
    let lib = Library::open(desk.dir.path().to_owned()).unwrap();
    assert_eq!(lib.preferences.provider, Provider::Claude);
    assert_eq!(lib.preferences.density, Density::Compact);
    assert_eq!(lib.preferences.theme, Theme::Linen);
    assert_eq!(lib.preferences.date_format, DateFormat::DayFirst);
    assert_eq!(lib.note().unwrap().key, title);
    app.press_key("mod+,").unwrap();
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
fn phone_settings_and_folder_actions_are_reachable() {
    let mut desk = Desk::new(Os::Ios);
    let app = &mut desk.app;
    app.press("id:sidebar").unwrap();
    app.press("id:settings").unwrap();
    app.press("id:theme-Aurora").unwrap();
    app.press("id:date-Written").unwrap();
    assert!(!app.shows("id:choose-model"));
    app.back().unwrap();
    app.press("id:sidebar").unwrap();
    app.press("id:new-folder").unwrap();
    app.type_text("id:query", "Inbox").unwrap();
    app.submit("id:query").unwrap();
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
while [ "$1" != "--model" ]; do shift || exit 1; done
grep -q '# Writing in Dusk' || exit 1
echo "Summary by $2"
"#).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .env("DUSK_FIXTURE_CLI", "1")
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
    for (provider, model) in [
        ("codex", "test-codex"),
        ("omp", "test/omp"),
        ("claude", "test-claude"),
    ] {
        app.press("id:settings").unwrap();
        app.press(&format!("id:provider-{provider}")).unwrap();
        app.press("id:choose-model").unwrap();
        app.wait_for(model).unwrap();
        app.type_text("id:query", "test").unwrap();
        app.submit("id:query").unwrap();
        app.wait_for("id:preferences").unwrap();
        assert!(app.shows(model));
        app.press("id:close-settings").unwrap();
        app.press("id:summary").unwrap();
        app.wait_for(&format!("Summary by {model}")).unwrap();
    }
    app.press("id:settings").unwrap();
    app.press("id:provider-codex").unwrap();
    assert!(app.shows("test-codex"));
    app.press("id:choose-model").unwrap();
    app.press("id:choice-0").unwrap();
    app.wait_for("CLI default").unwrap();
    let lib = Library::open(desk.dir.path().to_owned()).unwrap();
    assert_eq!(lib.preferences.models.len(), 2);
}

#[test]
fn settings_scrolls_and_keeps_the_editor_draft_in_a_small_window() {
    let mut desk = Desk::new(Os::MacOs);
    let app = &mut desk.app;
    app.set_viewport(size(px(360.), px(480.))).unwrap();
    app.press("id:Edit").unwrap();
    app.type_text("id:editor", "Draft in progress").unwrap();
    app.press_key("mod+,").unwrap();
    app.press("id:theme-Ember").unwrap();
    app.scroll("id:preferences", px(500.)).unwrap();
    app.press("id:provider-codex").unwrap();
    app.press_key("escape").unwrap();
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

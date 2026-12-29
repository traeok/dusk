use nsh_core::{
    desktop::{TitleBarStyle, WindowAttributes, WindowPosition},
    element::{Root, desktop},
    platform::{Appearance, Os},
    prelude::*,
};

mod app;
mod calendar;
mod context_menu;
mod editor;
mod graph;
mod images;
mod layout;
mod palette;
mod preferences;
mod reader;
mod settings;
mod store;
mod style;
mod summary;

#[native_module("app/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

#[component]
pub fn App() -> impl IntoElement {
    shell(notebook)
}

fn shell(content: impl Fn() -> View + Clone + 'static) -> AnyElement {
    if !is_desktop() {
        return content().into_element();
    }
    let mut attrs = WindowAttributes::default();
    attrs.min_size = Some(Some(size(px(360.), px(480.))));
    let bar = attrs.title_bar.get_or_insert_default();
    bar.style = TitleBarStyle::Hidden;
    bar.height = Some(px(style::TITLE_BAR_HEIGHT));
    if os() == Os::MacOs {
        // Match the left margin to the space above the 14-point traffic lights.
        let inset = px((style::TITLE_BAR_HEIGHT - 14.) / 2.);
        bar.controls_offset = Some(point(inset, inset));
    }
    desktop::window()
        .id("notebook")
        .title("Dusk")
        .attributes(attrs)
        .default_size(size(px(1160.), px(784.)))
        .default_position(WindowPosition::Center)
        .content(content)
        .into_element()
}

fn notebook() -> View {
    match app::Controller::open() {
        Ok(controller) => controller.workspace(),
        Err(e) => view()
            .flex_1()
            .bg(rgb(style::colors().paper))
            .p(px(36.))
            .child(
                text(format!("Could not open your notebook\n{e:#}"))
                    .text_color(rgb(style::colors().text)),
            ),
    }
}

pub fn root() -> Root {
    Root::new::<App>(|| ()).appearance(Appearance::Dark)
}

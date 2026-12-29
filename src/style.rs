use chrono::{DateTime, Local};
use nsh_core::{element::ImageSrc, prelude::*};
use std::time::SystemTime;

use crate::preferences::{DateFormat, Theme};

#[derive(Clone, Copy)]
pub(crate) struct Colors {
    pub panel: u32,
    pub paper: u32,
    pub surface: u32,
    pub line: u32,
    pub text: u32,
    pub prose: u32,
    pub secondary: u32,
    pub muted: u32,
    pub quiet: u32,
    pub accent: u32,
    pub highlight: u32,
    pub warm: u32,
    pub green: u32,
    pub hover: u32,
}

impl Theme {
    pub fn colors(self) -> Colors {
        match self {
            Self::Dusk => Colors {
                panel: 0x14141c,
                paper: 0x1b1b23,
                surface: 0x24242f,
                line: 0x30303c,
                text: 0xf4f2f7,
                prose: 0xd7d6df,
                secondary: 0xc6c4d1,
                muted: 0x9795a9,
                quiet: 0x69687b,
                accent: 0xc3b2ff,
                highlight: 0x343047,
                warm: 0xffc49e,
                green: 0x94d3ba,
                hover: 0xffffff0c,
            },
            Self::Aurora => Colors {
                panel: 0x0e1c23,
                paper: 0x14252c,
                surface: 0x1c323a,
                line: 0x2b444c,
                text: 0xe9faf5,
                prose: 0xcde2e0,
                secondary: 0xb6d3d2,
                muted: 0x8faeb3,
                quiet: 0x64848e,
                accent: 0x81e1ce,
                highlight: 0x24464c,
                warm: 0xffcf96,
                green: 0xb0dd8c,
                hover: 0xc6fff610,
            },
            Self::Ember => Colors {
                panel: 0x21181d,
                paper: 0x2a2024,
                surface: 0x35292e,
                line: 0x49353c,
                text: 0xfff3ea,
                prose: 0xe8d7ce,
                secondary: 0xdbc3bd,
                muted: 0xb2989a,
                quiet: 0x8f737a,
                accent: 0xffae89,
                highlight: 0x523638,
                warm: 0xffd285,
                green: 0xb7d8a9,
                hover: 0xffe4d411,
            },
            Self::Linen => Colors {
                panel: 0xf1ece2,
                paper: 0xfffcf5,
                surface: 0xf8f4eb,
                line: 0xdcd5c6,
                text: 0x282c29,
                prose: 0x383a35,
                secondary: 0x4b514a,
                muted: 0x686b62,
                quiet: 0x85897d,
                accent: 0x22685d,
                highlight: 0xdce9de,
                warm: 0xa34c28,
                green: 0x32744f,
                hover: 0x28443a11,
            },
        }
    }
}

pub(crate) fn colors() -> Colors {
    use_context::<Colors>().unwrap_or_else(|| Theme::Dusk.colors())
}

pub const COLUMN: f32 = 680.;
pub const SIDE: f32 = 270.;
pub const TITLE_BAR_HEIGHT: f32 = 52.;

#[cfg(target_os = "macos")]
pub const SERIF: &str = "Iowan Old Style";
#[cfg(target_os = "windows")]
pub const SERIF: &str = "Georgia";
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub const SERIF: &str = "serif";

pub fn shortcut(k: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("⌘{k}")
    } else {
        format!("Ctrl {k}")
    }
}

pub fn row() -> View {
    view().flex_row().items_center()
}
pub fn spacer() -> View {
    view().flex_1()
}
pub fn rule() -> View {
    let ui = colors();
    view().h(px(1.)).bg(rgb(ui.line)).flex_shrink_0()
}
pub fn label(s: impl Into<SharedString>, size: f32, ink: u32) -> Text {
    text(s.into()).text_size(px(size)).text_color(rgb(ink))
}

pub fn button(hint: impl Into<SharedString>, action: impl Fn() + 'static) -> View {
    let ui = colors();
    let hint = hint.into();
    row()
        .h(px(34.))
        .gap(px(8.))
        .justify_center()
        .rounded(px(8.))
        .flex_shrink_0()
        .role(AccessibilityRole::Button)
        .label(hint.clone())
        .tooltip(
            view()
                .px(px(9.))
                .py(px(5.))
                .rounded(px(6.))
                .bg(rgb(ui.line))
                .child(label(hint, 12., ui.text))
                .into_element(),
        )
        .cursor_pointer()
        .hover(|s| s.bg(rgba(ui.hover)))
        .active(|s| s.bg(rgb(ui.highlight)))
        .on_press(action)
}

pub fn tool(icon: Icon, hint: impl Into<SharedString>, action: impl Fn() + 'static) -> View {
    let ui = colors();
    button(hint, action)
        .w(px(34.))
        .child(icon.draw(17., ui.secondary))
}

pub fn primary(title: &'static str, icon: Icon, action: impl Fn() + 'static) -> View {
    let ui = colors();
    button(title, action)
        .bg(rgb(ui.accent))
        .px(px(14.))
        .hover(|s| s.opacity(0.9))
        .active(|s| s.opacity(0.8))
        .child(icon.draw(16., ui.panel))
        .child(label(title, 13.5, ui.panel).font_weight(FontWeight::SEMIBOLD))
}

pub fn key(s: impl Into<SharedString>) -> Text {
    let ui = colors();
    label(s, 11.5, ui.muted).font_weight(FontWeight::MEDIUM)
}

pub fn mark(size: f32) -> impl IntoElement {
    svg(ImageSrc::svg_markup(include_str!("../assets/dusk.svg")))
        .w(px(size))
        .h(px(size))
}
pub fn hills(theme: Theme) -> impl IntoElement {
    // Preserve the original sunset for Dusk. Recolor the sky and successive
    // ridges together so the illustration fades into the sidebar at both ends.
    let original = [
        "29263f", "765671", "dd9787", "725773", "514362", "39334f", "2b283e", "201e2d",
    ];
    let shades = match theme {
        Theme::Dusk => original,
        Theme::Aurora => [
            "163445", "397676", "e4b190", "516f79", "315663", "1c4351", "153543", "122934",
        ],
        Theme::Ember => [
            "412731", "965052", "ef905d", "925055", "6a3a42", "522d39", "3b242c", "302027",
        ],
        Theme::Linen => [
            "eee6d8", "efd2b5", "ffc18f", "92a49a", "77918a", "54796e", "92ab9c", "c8d6c6",
        ],
    };
    let mut art = include_str!("../assets/horizon.svg").to_owned();
    if theme != Theme::Dusk {
        art = art.replace("#14141c", &format!("#{:06x}", theme.colors().panel));
        for (from, to) in original.into_iter().zip(shades) {
            art = art.replace(from, to);
        }
    }
    svg(ImageSrc::svg_markup(&art)).w(px(SIDE)).h(px(142.))
}

#[derive(Copy, Clone)]
pub enum Icon {
    Search,
    Plus,
    Today,
    Calendar,
    Graph,
    Note,
    Folder,
    NewFolder,
    Refresh,
    Move,
    Settings,
    Down,
    Left,
    Right,
    Sidebar,
    Pen,
    Book,
    Link,
    Spark,
    Close,
    Check,
    Arrow,
    Copy,
    Minus,
    Backlink,
    Clock,
    Enter,
    Menu,
    Bold,
    Italic,
    Code,
    Strike,
}
impl Icon {
    pub fn draw(self, size: f32, color: u32) -> impl IntoElement {
        let path = match self {
            Self::Search => "M20.5 20.5 16 16M18 10.5a7.5 7.5 0 1 1-15 0 7.5 7.5 0 1 1 15 0",
            Self::Plus => "M5 12h14M12 5v14",
            Self::Minus => "M5 12h14",
            Self::Close => "m6 6 12 12M6 18 18 6",
            Self::Today => "M7 16a5 5 0 0 1 10 0M2 16h20M6 20h12M12 3v3M3.5 8l2 2M20.5 8l-2 2",
            Self::Calendar => {
                "M7 3v4m10-4v4M3 10h18M5 5h14q2 0 2 2v12q0 2-2 2H5q-2 0-2-2V7q0-2 2-2ZM8 14h1m3 0h1m3 0h.2M8 17h1m3 0h1"
            }
            Self::Graph => {
                "M14 5a3 3 0 1 1-6 0 3 3 0 1 1 6 0ZM8 18a3 3 0 1 1-6 0 3 3 0 1 1 6 0ZM22 16a3 3 0 1 1-6 0 3 3 0 1 1 6 0ZM6.3 15.2l3.4-7.4M13 7.4l4 6M8 17.7l8-1.3"
            }
            Self::Note => "M6 3h8l5 5v11q0 2-2 2H6q-2 0-2-2V5q0-2 2-2ZM13 3v6h6M8 13h7m-7 4h5",
            Self::Folder => "M4 5h5l2 2h9q1.5 0 1.5 2v9q0 2-2 2h-15q-2 0-2-2V7Q2.5 5 4 5ZM3 10h18",
            Self::NewFolder => {
                "M4 5h5l2 2h9q1.5 0 1.5 2v9q0 2-2 2h-15q-2 0-2-2V7Q2.5 5 4 5ZM9 13h6m-3-3v6"
            }
            Self::Move => "M3 11V6q0-2 2-2h5l2 3h7q2 0 2 2v9q0 2-2 2h-8M2 16h11m-4-4 4 4-4 4",
            Self::Settings => {
                "M9.5 3 10 1.8h4L15 5l2 .9 3-1 2 3.5-2.4 2.4v2.4l2.4 2.4-2 3.5-3-1-2 .9-1 3.2h-4L9 19l-2-.9-3 1-2-3.5 2.4-2.4v-2.4L2 8.4l2-3.5 3 1L9 5ZM15.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 1 1 7 0"
            }
            Self::Refresh => "M20 10a8 8 0 0 0-14-3L4 10m0-6v6h6M4 14a8 8 0 0 0 14 3l2-3m0 6v-6h-6",
            Self::Down => "m6 9 6 6 6-6",
            Self::Left => "m15 5-7 7 7 7",
            Self::Right => "m9 5 7 7-7 7",
            Self::Sidebar => "M5 4h14q2 0 2 2v12q0 2-2 2H5q-2 0-2-2V6q0-2 2-2ZM9 4v16",
            Self::Pen => "M4 16 16 4q1.5-1.5 3 0l1 1q1.5 1.5 0 3L8 20l-5 1ZM14 6l4 4M13 21h8",
            Self::Book => "M12 6Q7 3 2 5v14q5-2 10 1 5-3 10-1V5q-5-2-10 1v14",
            Self::Link => "M9 15l6-6M7 10l-3 3a5 5 0 0 0 7 7l3-3m-4-10 3-3a5 5 0 0 1 7 7l-3 3",
            Self::Spark => "M10 4Q9 12 2 13q7 1 8 9 1-8 8-9-7-1-8-9ZM19 2v6m-3-3h6",
            Self::Check => "m4 12 5 5L20 6",
            Self::Arrow => "M6 18 18 6M7 6h11v11",
            Self::Copy => {
                "M10 9h9q2 0 2 2v8q0 2-2 2h-9q-2 0-2-2v-8q0-2 2-2ZM4 15q-1 0-1-2V5q0-2 2-2h8q2 0 2 2"
            }
            Self::Backlink => "M9 5 3 11l6 6M3 11h12q6 0 6 7",
            Self::Clock => "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM12 7v5l3 2",
            Self::Enter => "M20 5v9H4m5-5-5 5 5 5",
            Self::Menu => "M3 6h18M3 12h18M3 18h18",
            Self::Bold => "M6 4h7a4 4 0 0 1 0 8H6Zm0 8h8a4 4 0 0 1 0 8H6Z",
            Self::Italic => "M10 4h9M5 20h9M15 4 9 20",
            Self::Code => "m7 6-5 6 5 6m10-12 5 6-5 6M14 4l-4 16",
            Self::Strike => "M17 7q-1-3-5-3-6 0-6 4 0 3 6 4t6 4q0 4-6 4-5 0-6-3M3 12h18",
        };
        let markup = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path fill="none" stroke="#{color:06x}" stroke-width="1.75" stroke-linejoin="round" stroke-linecap="round" d="{path}"/></svg>"##
        );
        svg(ImageSrc::svg_markup(&markup))
            .w(px(size))
            .h(px(size))
            .flex_shrink_0()
    }
}

pub(crate) fn plural(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

pub(crate) fn relative_time(time: SystemTime, format: DateFormat) -> String {
    let now = Local::now();
    let then: DateTime<Local> = time.into();
    let delta = now.signed_duration_since(then);
    if delta.num_seconds() < 60 {
        "Now".to_owned()
    } else if delta.num_minutes() < 60 {
        format!("{}m", delta.num_minutes())
    } else if delta.num_hours() < 24 && then.date_naive() == now.date_naive() {
        format!("{}h", delta.num_hours())
    } else if then.date_naive() == now.date_naive() - chrono::Duration::days(1) {
        "Yest".to_owned()
    } else {
        format.format(then.date_naive())
    }
}

pub(crate) fn snippet(body: &str) -> String {
    for raw in body.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Skip horizontal rules (`---`, `***`, `___`) and code fence lines (```).
        if trimmed.starts_with("```")
            || (trimmed.len() >= 3
                && (trimmed.bytes().all(|b| b == b'-' || b == b' ')
                    || trimmed.bytes().all(|b| b == b'*' || b == b' ')
                    || trimmed.bytes().all(|b| b == b'_' || b == b' ')))
        {
            continue;
        }
        let cleaned = trimmed.trim_start_matches(['#', '>', ' ']);
        let line = if let Some(rest) = cleaned
            .strip_prefix("- [ ] ")
            .or_else(|| cleaned.strip_prefix("* [ ] "))
        {
            format!("☐ {}", strip_inline_md(rest.trim()))
        } else if let Some(rest) = cleaned
            .strip_prefix("- [x] ")
            .or_else(|| cleaned.strip_prefix("- [X] "))
            .or_else(|| cleaned.strip_prefix("* [x] "))
            .or_else(|| cleaned.strip_prefix("* [X] "))
        {
            format!("☑ {}", strip_inline_md(rest.trim()))
        } else {
            let body_line = cleaned.trim_start_matches(['-', '*', '+', ' ']).trim();
            strip_inline_md(body_line)
        };
        if !line.is_empty() {
            return line;
        }
    }
    String::new()
}

fn strip_inline_md(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("[[")
            && let Some(end) = after.find("]]")
        {
            let inner = &after[..end];
            let label = inner
                .split_once('|')
                .map(|(_, alias)| alias.trim())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| inner.split('#').next().unwrap_or(inner).trim());
            out.push_str(label);
            rest = &after[end + 2..];
            continue;
        }
        let ch = rest.chars().next().unwrap();
        if !matches!(ch, '*' | '_' | '`' | '~') {
            out.push(ch);
        }
        rest = &rest[ch.len_utf8()..];
    }
    out.trim().to_owned()
}

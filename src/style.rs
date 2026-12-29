use chrono::{DateTime, Local};
use nsh_core::{element::ImageSrc, prelude::*};
use std::time::SystemTime;

pub const PANEL: u32 = 0x14141c;
pub const PAPER: u32 = 0x1b1b23;
pub const SURFACE: u32 = 0x24242f;
pub const LINE: u32 = 0x30303c;
pub const TEXT: u32 = 0xf4f2f7;
pub const PROSE: u32 = 0xd7d6df;
pub const SECONDARY: u32 = 0xc6c4d1;
pub const MUTED: u32 = 0x9795a9;
pub const QUIET: u32 = 0x69687b;
pub const ACCENT: u32 = 0xc3b2ff;
pub const HIGHLIGHT: u32 = 0x343047;
pub const WARM: u32 = 0xffc49e;
pub const GREEN: u32 = 0x94d3ba;
pub const HOVER: u32 = 0xffffff0c;
pub const COLUMN: f32 = 680.;
pub const SIDE: f32 = 270.;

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
    view().h(px(1.)).bg(rgb(LINE)).flex_shrink_0()
}
pub fn label(s: impl Into<SharedString>, size: f32, ink: u32) -> Text {
    text(s.into()).text_size(px(size)).text_color(rgb(ink))
}

pub fn button(hint: impl Into<SharedString>, action: impl Fn() + 'static) -> View {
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
                .bg(rgb(LINE))
                .child(label(hint, 12., TEXT))
                .into_element(),
        )
        .cursor_pointer()
        .hover(|s| s.bg(rgba(HOVER)))
        .active(|s| s.bg(rgba(0xffffff18)))
        .on_press(action)
}

pub fn tool(icon: Icon, hint: impl Into<SharedString>, action: impl Fn() + 'static) -> View {
    button(hint, action)
        .w(px(34.))
        .child(icon.draw(17., SECONDARY))
}

pub fn primary(title: &'static str, icon: Icon, action: impl Fn() + 'static) -> View {
    button(title, action)
        .bg(rgb(ACCENT))
        .px(px(14.))
        .hover(|s| s.bg(rgb(0xd5c9ff)))
        .active(|s| s.bg(rgb(0xb2a0ec)))
        .child(icon.draw(16., PANEL))
        .child(label(title, 13.5, PANEL).font_weight(FontWeight::SEMIBOLD))
}

pub fn key(s: impl Into<SharedString>) -> Text {
    label(s, 11.5, MUTED).font_weight(FontWeight::MEDIUM)
}

pub fn mark(size: f32) -> impl IntoElement {
    svg(ImageSrc::svg_markup(include_str!("../assets/dusk.svg")))
        .w(px(size))
        .h(px(size))
}
pub fn hills() -> impl IntoElement {
    svg(ImageSrc::svg_markup(include_str!("../assets/horizon.svg")))
        .w(px(SIDE))
        .h(px(142.))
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

pub(crate) fn relative_time(time: SystemTime) -> String {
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
    } else if then.format("%Y").to_string() == now.format("%Y").to_string() {
        then.format("%b %-d").to_string()
    } else {
        then.format("%b %Y").to_string()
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

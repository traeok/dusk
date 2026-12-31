use crate::app::{Command, Controller};
use markdown::{ParseOptions, mdast::Node, to_mdast};
use nsh_base::text_view::{
    Image, TextViewClasses, TextViewCodeAction, TextViewContextMenuSelectEvent,
    TextViewImageContext, TextViewLinkPressEvent, TextViewMenuItem as Item, TextViewTaskPressEvent,
    text_view,
};
use nsh_core::prelude::*;
use percent_encoding::{NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use regex::Regex;
use std::{
    borrow::Cow,
    collections::HashMap,
    fmt::Write as _,
    ops::Range,
    path::Path,
    sync::{Arc, LazyLock},
};

pub fn body(source: &str, dir: &Path, folder: &str, app: Controller) -> impl IntoElement + use<> {
    let (markdown, offsets) = display_source(source);
    let tasks = task_offsets(&markdown, &offsets);
    let markdown = signal(markdown);
    let project = dir.to_owned();
    let folder = folder.to_owned();
    let ui = crate::style::colors();
    let task_motion = if reduce_motion() {
        ""
    } else {
        "transition duration-[190ms] ease-out active:scale-[0.8]"
    };
    let classes = TextViewClasses {
        root: Some(
            format!(
                "text-[16px] leading-[27px] text-[#{:06x}] gap-[15px]",
                ui.prose
            )
            .into(),
        ),
        heading: Some(format!("font-semibold text-[#{:06x}]", ui.text).into()),
        heading1: Some("text-[26px] leading-[34px] mt-[14px]".into()),
        heading2: Some("text-[21px] leading-[28px] mt-[12px]".into()),
        heading3: Some("text-[18px] leading-[26px] mt-[8px]".into()),
        link: Some(format!("text-[#{:06x}] no-underline hover:underline", ui.accent).into()),
        strong: Some(format!("font-semibold text-[#{:06x}]", ui.text).into()),
        task_marker: Some(
            format!(
                "border-[#{:06x}] rounded-[4px] hover:border-[#{:06x}] {task_motion}",
                ui.muted, ui.accent
            )
            .into(),
        ),
        task_marker_checked: Some(
            format!(
                "bg-[#{:06x}] border-[#{:06x}] text-[#{:06x}] scale-[1.1]",
                ui.accent, ui.accent, ui.panel
            )
            .into(),
        ),
        code: Some(
            format!(
                "bg-[#{:06x}] text-[#{:06x}] rounded-[4px] text-[14px]",
                ui.highlight, ui.accent
            )
            .into(),
        ),
        code_block: Some(
            format!(
                "bg-[#{:06x}] border-[#{:06x}] rounded-[10px]",
                ui.panel, ui.line
            )
            .into(),
        ),
        blockquote: Some(
            format!(
                "border-[#{:06x}] pl-[16px] text-[#{:06x}]",
                ui.accent, ui.secondary
            )
            .into(),
        ),
        table_head: Some(format!("bg-[#{:06x}]", ui.surface).into()),
        table_cell: Some(format!("border-[#{:06x}]", ui.line).into()),
        ..Default::default()
    };
    text_view()
        .markdown(move || markdown.get())
        .classes(classes)
        .selectable(true)
        .context_menu(vec![
            Item::new(Item::OPEN_LINK),
            Item::new(Item::COPY_LINK),
            Item::new(Item::COPY),
            Item::new("markdown").with_label("Copy Markdown"),
            Item::new("note").with_label("Copy Note Link"),
            Item::new("edit").with_label("Edit Note"),
        ])
        .on_context_menu_select(move |event: &TextViewContextMenuSelectEvent| {
            match event.id.as_ref() {
                "edit" => app.go(Command::Edit(true)),
                "markdown" => drop(set_clipboard_text(app.data.with(|ws| ws.draft.clone()))),
                "note" => app.data.with(|ws| {
                    if let Some(note) = ws.library.note() {
                        drop(set_clipboard_text(note.wiki_link()));
                    }
                }),
                _ => {}
            }
        })
        .code_block_actions(vec![TextViewCodeAction::new("copy")])
        .on_task_press(move |event: &TextViewTaskPressEvent| {
            if let Some(&Some(offset)) = tasks.get(event.index as usize) {
                app.go(Command::Toggle(offset));
                markdown.set(app.data.with(|ws| display_source(&ws.draft).0));
            }
        })
        .on_link_press(move |event: &TextViewLinkPressEvent| {
            let url = &event.url;
            if let Some(link) = link_target(url) {
                app.go(Command::Follow(link));
            } else if web_url(url) {
                drop(open_url(url.to_string()));
            }
        })
        .render_image(
            move |InContext(image, _): &InContext<Image, TextViewImageContext>| {
                crate::images::render(
                    image.src.clone(),
                    image.alt.clone(),
                    project.clone(),
                    folder.clone(),
                )
            },
        )
}

fn display_source(source: &str) -> (SharedString, Arc<[Offset]>) {
    let mut display = DisplaySource::default();
    if source.contains("[[") {
        references(source, |item| {
            if let Reference::Wiki {
                span, title, label, ..
            } = item
            {
                display.push(source, span, title, label);
            }
        });
    }
    display.finish(source)
}

// NSH identifies tasks in document order, with footnotes after the body.
// Map just GFM list items back through rewritten wiki links to file bytes.
fn task_offsets(markdown: &str, offsets: &[Offset]) -> Vec<Option<usize>> {
    if !markdown.contains("[ ]") && !markdown.contains("[x]") && !markdown.contains("[X]") {
        return vec![];
    }
    let root = to_mdast(markdown, &ParseOptions::gfm()).expect("GFM is infallible");
    let mut tasks = vec![];
    let mut footnotes = vec![];
    let Node::Root(root) = root else { return tasks };
    for block in &root.children {
        let target = if matches!(block, Node::FootnoteDefinition(_)) {
            &mut footnotes
        } else {
            &mut tasks
        };
        walk(block, &mut |node| {
            if let Node::ListItem(item) = node
                && item.checked.is_some()
            {
                target.push(item.position.as_ref().and_then(|p| {
                    let start = p.start.offset;
                    let line = markdown[start..p.end.offset].lines().next()?;
                    Some(original_offset(offsets, start + line.find('[')? + 1))
                }));
            }
        });
    }
    tasks.extend(footnotes);
    tasks
}

pub fn relative_path(url: &str) -> Option<Cow<'_, str>> {
    raw_path(url).and_then(decode_path)
}
pub fn web_url(url: &str) -> bool {
    url.split_once("://").is_some_and(|(scheme, _)| {
        scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http")
    })
}

fn raw_path(url: &str) -> Option<&str> {
    let raw = url.split(['#', '?']).next()?;
    (!raw.is_empty() && !raw.starts_with(['/', '\\']) && !raw.contains(':')).then_some(raw)
}

fn decode_path(raw: &str) -> Option<Cow<'_, str>> {
    let path = percent_decode_str(raw).decode_utf8().ok()?;
    (!path.starts_with(['/', '\\']) && !path.contains([':', '\0'])).then_some(path)
}

fn strip_md(path: &str) -> Option<&str> {
    let (stem, extension) = path.rsplit_once('.')?;
    extension.eq_ignore_ascii_case("md").then_some(stem)
}

fn title(path: &str) -> Option<&str> {
    let name = path.rsplit(['/', '\\']).next()?.trim();
    (!matches!(name, "" | "." | "..") && !path.contains([':', '\0'])).then_some(path)
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Link {
    Wiki(String),
    Markdown(String),
}

fn link_target(url: &str) -> Option<Link> {
    if let Some(target) = url.strip_prefix("dusk-wiki:") {
        let path = percent_decode_str(target).decode_utf8().ok()?;
        return Some(Link::Wiki(title(&path)?.replace('\\', "/")));
    }
    let stem = decode_path(strip_md(raw_path(url)?)?)?;
    Some(Link::Markdown(title(&stem)?.replace('\\', "/")))
}

pub(crate) fn links(source: &str) -> Vec<Link> {
    let mut result = Vec::new();
    if source.contains('[') {
        references(source, |reference| match reference {
            Reference::Wiki { title, .. } => result.push(Link::Wiki(title.replace('\\', "/"))),
            Reference::Link(url, _) => result.extend(link_target(url)),
        });
    }
    result
}

enum Reference<'a> {
    Wiki {
        span: Range<usize>,
        title: &'a str,
        label: &'a str,
    },
    Link(&'a str, Option<Range<usize>>),
}

// The Markdown AST gives the position of the whole link or definition.
// Locate the destination after the label so identical label text is untouched.
fn destination(source: &str, node: &Node, url: &str) -> Option<Range<usize>> {
    let pos = node.position()?;
    let text = &source[pos.start.offset..pos.end.offset];
    let value = match node {
        Node::Link(link) => {
            let start = link
                .children
                .last()
                .and_then(Node::position)
                .map_or(pos.start.offset, |p| p.end.offset);
            source[start..pos.end.offset].split_once("](")?.1
        }
        Node::Definition(_) => text.split_once("]:")?.1,
        _ => return None,
    }
    .trim_start();
    let value = value.strip_prefix('<').unwrap_or(value);
    let path = raw_path(url)?;
    if !value.starts_with(path) {
        return None;
    }
    source.substr_range(&value[..path.len()]).map(Into::into)
}

pub(crate) fn rewrite_links(
    source: &str,
    mut replace: impl FnMut(&Link) -> Option<String>,
) -> Option<String> {
    let mut edits = Vec::new();
    references(source, |reference| {
        let (link, span) = match reference {
            Reference::Wiki { title, .. } => (
                Link::Wiki(title.replace('\\', "/")),
                source.substr_range(title).map(Into::into),
            ),
            Reference::Link(url, span) => {
                let Some(link) = link_target(url) else { return };
                (link, span)
            }
        };
        if let Some(span) = span
            && let Some(value) = replace(&link)
        {
            edits.push((span, value));
        }
    });
    if edits.is_empty() {
        return None;
    }
    // Several references can share the same definition.
    edits.sort_by_key(|(span, _)| span.start);
    edits.dedup_by_key(|(span, _)| span.start);
    let mut body = source.to_owned();
    for (span, value) in edits.into_iter().rev() {
        body.replace_range(span, &value);
    }
    Some(body)
}

fn walk<'a>(node: &'a Node, visit: &mut impl FnMut(&'a Node)) {
    visit(node);
    if let Some(children) = node.children() {
        for child in children {
            // A linked image still needs its source, but link labels are not links.
            if !matches!(node, Node::Link(_) | Node::LinkReference(_))
                || matches!(child, Node::Image(_) | Node::ImageReference(_))
            {
                walk(child, visit);
            }
        }
    }
}

fn references(source: &str, mut visit: impl FnMut(Reference<'_>)) {
    let root = to_mdast(source, &ParseOptions::gfm()).expect("GFM has no syntax errors");
    let mut definitions = HashMap::new();
    if source.contains("]:") {
        walk(&root, &mut |node| {
            if let Node::Definition(def) = node {
                definitions
                    .entry(def.identifier.as_str())
                    .or_insert((def.url.as_str(), destination(source, node, &def.url)));
            }
        });
    }
    walk(&root, &mut |node| match node {
        Node::Link(link) => visit(Reference::Link(
            &link.url,
            destination(source, node, &link.url),
        )),
        Node::LinkReference(link) => {
            if let Some((url, span)) = definitions.get(link.identifier.as_str()) {
                visit(Reference::Link(url, span.clone()));
            }
        }
        Node::Text(text) => {
            if let Some(pos) = &text.position {
                wiki_links(source, pos.start.offset..pos.end.offset, &mut visit);
            }
        }
        _ => {}
    });
}

// Search original prose spans, not the decoded AST text: escaped brackets and
// entities must stay literal, and all edits must be indexed in UTF-8 bytes.
fn wiki_links(source: &str, span: Range<usize>, visit: &mut impl FnMut(Reference<'_>)) {
    static WIKI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\[[^\[\]\r\n]+\]\]").unwrap());
    let start = span.start;
    for found in WIKI.find_iter(&source[span]) {
        let span = start + found.start()..start + found.end();
        let before = &source[..span.start];
        if before.ends_with('!')
            || before.bytes().rev().take_while(|&c| c == b'\\').count() % 2 == 1
        {
            continue;
        }
        let inner = &source[span.start + 2..span.end - 2];
        let (target, alias) = inner.split_once('|').unwrap_or((inner, ""));
        let target = target
            .trim_end_matches('\\')
            .split('#')
            .next()
            .unwrap()
            .trim();
        if let Some(title) = title(strip_md(target).unwrap_or(target)) {
            let alias = alias.trim();
            visit(Reference::Wiki {
                span,
                title,
                label: if alias.is_empty() { title } else { alias },
            });
        }
    }
}

// After each wiki replacement, untouched bytes resume a one-to-one mapping.
struct Offset {
    display: usize,
    source: usize,
}

fn original_offset(offsets: &[Offset], display: usize) -> usize {
    let end = offsets.partition_point(|offset| offset.display <= display);
    match offsets[..end].last() {
        Some(offset) => offset.source + (display - offset.display),
        None => display,
    }
}

#[derive(Default)]
struct DisplaySource {
    text: String,
    offsets: Vec<Offset>,
}

impl DisplaySource {
    fn push(&mut self, source: &str, span: Range<usize>, title: &str, label: &str) {
        let from = self.offsets.last().map_or(0, |offset| offset.source);
        if span.start < from || span.end > source.len() {
            return;
        }
        self.text.push_str(&source[from..span.start]);
        self.text.push('[');
        for ch in label.chars() {
            if matches!(ch, '\\' | '*' | '_' | '<' | '>' | '&' | '~' | '`' | '|') {
                self.text.push('\\');
            }
            self.text.push(ch);
        }
        write!(
            self.text,
            "](dusk-wiki:{})",
            utf8_percent_encode(title, NON_ALPHANUMERIC)
        )
        .unwrap();
        self.offsets.push(Offset {
            display: self.text.len(),
            source: span.end,
        });
    }

    fn finish(mut self, source: &str) -> (SharedString, Arc<[Offset]>) {
        let from = self.offsets.last().map_or(0, |offset| offset.source);
        self.text.push_str(&source[from..]);
        (self.text.into(), self.offsets.into())
    }
}

#[cfg(test)]
mod tests {
    use super::{DisplaySource, Reference, links, original_offset, references};

    #[test]
    fn links_in_prose_only() {
        let source = r#"[[Inbox|next]] and `[[code]] [no](code.md)` and \[[literal]]

```md
- [ ] [[fenced]]
[link](hidden.md)
```

    [[indented]]

[See [[not a link]]](https://example.org) ![alt](image.md)

[Notes](./My%20Notes.md#ideas) and [later][ref]

[ref]: pages/Read%20Later.MD
[unused]: Other.md"#;
        assert_eq!(
            links(source),
            [
                super::Link::Wiki("Inbox".into()),
                super::Link::Markdown("./My Notes".into()),
                super::Link::Markdown("pages/Read Later".into())
            ]
        );
    }

    #[test]
    fn task_offsets_survive_unicode_crlf_and_wiki_replacements() {
        let source =
            "- [ ] café [[猫|cat]]\r\n- [X] [[Long title|short]]\r\n  - [x] τέλος `[[code]]`";
        let mut display = DisplaySource::default();
        references(source, |reference| {
            if let Reference::Wiki {
                span, title, label, ..
            } = reference
            {
                display.push(source, span, title, label);
            }
        });
        let (rendered, offsets) = display.finish(source);
        assert!(rendered.contains("[cat](dusk-wiki:%E7%8C%AB)"));
        assert!(rendered.ends_with("`[[code]]`"));
        let positions = super::task_offsets(&rendered, &offsets);
        assert_eq!(positions.len(), 3);
        for (index, marker) in ["[ ]", "[X]", "[x]"].into_iter().enumerate() {
            let offset = original_offset(&offsets, rendered.find(marker).unwrap() + 1);
            assert_eq!(offset, source.find(marker).unwrap() + 1);
            assert_eq!(positions[index], Some(offset));
        }
    }

    #[test]
    fn absolute_and_external_paths_are_not_note_titles() {
        assert!(links("[a](https://host/a.md) [b](file:///b.md) [c](//host/c.md) [d](%2Fd.md) [e](javascript:bad.md)").is_empty());
    }

    #[test]
    fn display_source_ignores_out_of_order_spans_without_panicking() {
        let source = "[[Alpha]] and [[Beta]]";
        let mut display = DisplaySource::default();
        display.push(source, 14..22, "Beta", "Beta");
        display.push(source, 0..9, "Alpha", "Alpha");
        let (rendered, _) = display.finish(source);
        assert!(rendered.contains("[Beta](dusk-wiki:Beta)"));
    }
}

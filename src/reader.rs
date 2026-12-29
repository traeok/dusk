use crate::app::{Command, Controller};
use markdown::{ParseOptions, mdast::Node, to_mdast};
use nsh_base::text_view::{
    Image, TextViewClasses, TextViewCodeAction, TextViewImageContext, TextViewLinkPressEvent,
    TextViewTaskPressEvent, text_view,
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

pub fn body(source: &str, dir: &Path, app: Controller) -> impl IntoElement + use<> {
    let mut display = DisplaySource::default();
    if source.contains("[[") {
        references(source, |item| {
            if let Reference::Wiki { span, title, label } = item {
                display.push(source, span, title, label);
            }
        });
    }
    let (markdown, offsets) = display.finish(source);
    let tasks = task_offsets(&markdown, &offsets);
    let project = dir.to_owned();
    let classes = TextViewClasses {
        root: Some("text-[16px] leading-[27px] text-[#d7d6df] gap-[15px]".into()),
        heading: Some("font-semibold text-[#f4f2f7]".into()),
        heading1: Some("text-[26px] leading-[34px] mt-[14px]".into()),
        heading2: Some("text-[21px] leading-[28px] mt-[12px]".into()),
        heading3: Some("text-[18px] leading-[26px] mt-[8px]".into()),
        link: Some("text-[#c3b2ff] no-underline hover:underline".into()),
        strong: Some("font-semibold text-[#f4f2f7]".into()),
        task_marker: Some("border-[#9795a9] rounded-[4px]".into()),
        task_marker_checked: Some("bg-[#c3b2ff] border-[#c3b2ff] text-[#14141c]".into()),
        code: Some("bg-[#302c41] text-[#cfbfff] rounded-[4px] text-[14px]".into()),
        code_block: Some("bg-[#14141c] border-[#363540] rounded-[10px]".into()),
        blockquote: Some("border-[#ab96ec] pl-[16px] text-[#c6c4d1]".into()),
        table_head: Some("bg-[#262631]".into()),
        table_cell: Some("border-[#393844]".into()),
        ..Default::default()
    };
    text_view()
        .markdown(markdown)
        .classes(classes)
        .selectable(true)
        .code_block_actions(vec![TextViewCodeAction::new("copy")])
        .on_task_press(move |event: &TextViewTaskPressEvent| {
            if let Some(&Some(offset)) = tasks.get(event.index as usize) {
                app.go(Command::Toggle(offset));
            }
        })
        .on_link_press(move |event: &TextViewLinkPressEvent| {
            let url = &event.url;
            if let Some(title) = markdown_target(url) {
                app.go(Command::Create(title));
            } else if web_url(url) {
                drop(open_url(url.to_string()));
            }
        })
        .render_image(
            move |InContext(image, _): &InContext<Image, TextViewImageContext>| {
                crate::images::render(image.src.clone(), image.alt.clone(), project.clone())
            },
        )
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

fn title(stem: &str) -> Option<&str> {
    let name = stem.rsplit(['/', '\\']).next()?.trim();
    (!matches!(name, "" | "." | "..") && !name.contains(':')).then_some(name)
}

fn markdown_target(url: &str) -> Option<String> {
    let stem = decode_path(strip_md(raw_path(url)?)?)?;
    Some(title(&stem)?.to_owned())
}

pub(crate) fn links(source: &str) -> Vec<String> {
    let mut result = Vec::new();
    if source.contains('[') {
        references(source, |reference| match reference {
            Reference::Wiki { title, .. } => result.push(title.to_owned()),
            Reference::Link(url) => result.extend(markdown_target(url)),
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
    Link(&'a str),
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
                    .or_insert(def.url.as_str());
            }
        });
    }
    walk(&root, &mut |node| match node {
        Node::Link(link) => visit(Reference::Link(&link.url)),
        Node::LinkReference(link) => {
            if let Some(url) = definitions.get(link.identifier.as_str()) {
                visit(Reference::Link(url));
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
            "]({}.md)",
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
        assert_eq!(links(source), ["Inbox", "My Notes", "Read Later"]);
    }

    #[test]
    fn task_offsets_survive_unicode_crlf_and_wiki_replacements() {
        let source =
            "- [ ] café [[猫|cat]]\r\n- [X] [[Long title|short]]\r\n  - [x] τέλος `[[code]]`";
        let mut display = DisplaySource::default();
        references(source, |reference| {
            if let Reference::Wiki { span, title, label } = reference {
                display.push(source, span, title, label);
            }
        });
        let (rendered, offsets) = display.finish(source);
        assert!(rendered.contains("[cat](%E7%8C%AB.md)"));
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
        assert!(rendered.contains("[Beta](Beta.md)"));
    }
}

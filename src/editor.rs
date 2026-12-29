use crate::{app::Controller, store};
use anyhow::{Context as _, Result, ensure};
use nsh_core::prelude::*;
use regex::Regex;
use std::{ops::Range, sync::LazyLock};

#[derive(Clone, Copy)]
pub(crate) enum Format {
    Inline(&'static str),
    Lines(&'static str),
    CodeBlock,
    WebLink,
}

struct Edit {
    range: Selection,
    text: String,
    selection: Selection,
}

// Native text inputs use UTF-16 offsets. Never split a surrogate pair or
// apply a range that no longer fits the draft.
fn bytes(text: &str, range: Selection) -> Option<Range<usize>> {
    let mut offset = 0;
    let mut start = None;
    for (byte, ch) in text
        .char_indices()
        .chain(std::iter::once((text.len(), '\0')))
    {
        if offset == range.start {
            start = Some(byte);
        }
        if offset == range.end {
            return Some(start?..byte);
        }
        offset += ch.len_utf16() as u32;
    }
    None
}

fn utf16_len(text: &str) -> u32 {
    text.encode_utf16().count() as u32
}

fn convert_lines(body: &str, prefix: &str, newline: &str) -> String {
    static MARKER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:#{1,6}|>|[-+*](?:[ \t]+\[[ xX]\])?|[0-9]+[.)])[ \t]+").unwrap()
    });
    let mut count = 0;
    body.split('\n')
        .map(|line| {
            let line = line.trim_end_matches('\r');
            let raw = line.trim_start_matches([' ', '\t']);
            if !body.is_empty() && raw.is_empty() {
                return line.to_owned();
            }
            let indent = &line[..line.len() - raw.len()];
            let marker = MARKER.find(raw).map_or("", |m| m.as_str());
            let content = &raw[marker.len()..];
            count += 1;
            if prefix == "1. " {
                format!("{indent}{count}. {content}")
            } else if prefix == "- [ ] " && (marker.contains("[x]") || marker.contains("[X]")) {
                format!("{indent}- [x] {content}")
            } else {
                format!("{indent}{prefix}{content}")
            }
        })
        .collect::<Vec<_>>()
        .join(newline)
}

fn edit(text: &str, mut range: Selection, style: Format) -> Option<Edit> {
    let at = bytes(text, range)?;
    let selected = &text[at.clone()];
    let before = &text[..at.start];
    let after = &text[at.end..];
    let (value, offset, length) = match style {
        Format::Inline(marker) => {
            let shift = utf16_len(marker);
            if before.ends_with(marker) && after.starts_with(marker) {
                range.start -= shift;
                range.end += shift;
                (selected.to_owned(), 0, utf16_len(selected))
            } else if let Some(inner) = selected
                .strip_prefix(marker)
                .and_then(|s| s.strip_suffix(marker))
            {
                (inner.to_owned(), 0, utf16_len(inner))
            } else {
                (
                    format!("{marker}{selected}{marker}"),
                    shift,
                    utf16_len(selected),
                )
            }
        }
        Format::WebLink => {
            if selected.is_empty() || crate::reader::web_url(selected) {
                let url = if selected.is_empty() {
                    "https://"
                } else {
                    selected
                };
                (format!("[link text]({url})"), 1, utf16_len("link text"))
            } else {
                (
                    format!("[{selected}](https://)"),
                    utf16_len(selected) + 3,
                    utf16_len("https://"),
                )
            }
        }
        Format::CodeBlock | Format::Lines(_) => {
            // Include the whole current line, but not the next line when
            // the selection ends precisely at its start.
            let left = before.rsplit('\n').next()?;
            let right = if selected.ends_with('\n') {
                ""
            } else {
                after.split('\n').next()?.trim_end_matches('\r')
            };
            range.start -= utf16_len(left);
            range.end += utf16_len(right);
            let block = &text[at.start - left.len()..at.end + right.len()];
            let body = block
                .strip_suffix("\r\n")
                .or_else(|| block.strip_suffix('\n'))
                .unwrap_or(block);
            range.end -= (block.len() - body.len()) as u32;
            let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
            if let Format::Lines(prefix) = style {
                let converted = convert_lines(body, prefix, newline);
                let size = utf16_len(&converted);
                if selected.is_empty() {
                    (converted, size, 0)
                } else {
                    (converted, 0, size)
                }
            } else {
                let longest = body.split(|c| c != '`').map(str::len).max().unwrap_or(0);
                let fence = "`".repeat((longest + 1).max(3));
                (
                    format!("{fence}{newline}{body}{newline}{fence}"),
                    utf16_len(&fence) + utf16_len(newline),
                    utf16_len(body),
                )
            }
        }
    };
    let start = range.start + offset;
    Some(Edit {
        range,
        text: value,
        selection: Selection {
            start,
            end: start + length,
        },
    })
}

impl Controller {
    pub fn replace(self, range: Selection, value: String) {
        self.editor.focus();
        self.editor.set_selection(range.start, range.end);
        self.editor.insert_text(value);
    }

    pub fn format(self, range: Selection, style: Format) {
        if let Some(change) = self.data.with(|ws| edit(&ws.draft, range, style)) {
            self.replace(change.range, change.text);
            self.editor
                .set_selection(change.selection.start, change.selection.end);
        }
    }

    pub fn insert_link(self, range: Selection, target: &str) -> Result<()> {
        let link = self.data.with(|ws| -> Result<_> {
            let at = bytes(&ws.draft, range).context("Select the text again")?;
            let label = &ws.draft[at];
            ensure!(
                !label.contains(['[', ']', '\r', '\n']),
                "Select a single line without brackets"
            );
            Ok(if label.trim().is_empty() || target == label {
                format!("[[{target}]]")
            } else {
                format!("[[{target}|{label}]]")
            })
        })?;
        self.palette.set(None);
        self.error.set(None);
        self.replace(range, link);
        Ok(())
    }

    pub fn extract_note(self, range: Selection, title: &str) -> Result<()> {
        store::validate(title)?;
        let link = self.data.with(|ws| -> Result<_> {
            ensure!(ws.editing, "Open the editor to extract text");
            let at = bytes(&ws.draft, range).context("Select the text again")?;
            let selected = &ws.draft[at];
            ensure!(!selected.trim().is_empty(), "Select some text to extract");
            let folder = ws.library.note().context("No open note")?.folder();
            let key = store::join(folder, title);
            let project = ws.library.project_mut();
            project.create(&key, selected)?;
            project.expand(store::split(&key).0);
            let trailing = &selected[selected.trim_end_matches(['\n', '\r']).len()..];
            Ok(format!("[[{key}]]{trailing}"))
        })?;
        // Create first so a title conflict can never cost the selection.
        // Keep the original editor mounted and make one undoable insertion.
        self.palette.set(None);
        self.error.set(None);
        self.replace(range, link);
        self.notes_revision.update(|r| *r += 1);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_unicode_selections_and_empty_carets() {
        let format = |start, end| {
            edit("🍏 café", Selection { start, end }, Format::Inline("**")).map(|e| e.text)
        };
        assert_eq!(format(3, 7).as_deref(), Some("**café**"));
        assert_eq!(format(7, 7).as_deref(), Some("****"));
        assert!(format(1, 2).is_none());
        assert!(format(2, 8).is_none());
    }

    #[test]
    fn line_edits_keep_indent_line_endings_and_the_next_line() {
        let input = "🌤️\r\n  * [x] study\r\n\r\n- read\r\nwrite";
        let range = Selection {
            start: utf16_len("🌤️\r\n  * [x] st"),
            end: utf16_len(input) - 5,
        };
        let change = edit(input, range, Format::Lines("1. ")).unwrap();
        let mut output = input.to_owned();
        output.replace_range(bytes(input, change.range).unwrap(), &change.text);
        assert_eq!(output, "🌤️\r\n  1. study\r\n\r\n2. read\r\nwrite");
        let change = edit(input, range, Format::Lines("- [ ] ")).unwrap();
        assert_eq!(change.text, "  - [x] study\r\n\r\n- [ ] read");
        let change = edit(
            "hello",
            Selection { start: 2, end: 2 },
            Format::Lines("## "),
        )
        .unwrap();
        assert_eq!(change.text, "## hello");
        assert_eq!(change.selection, Selection { start: 8, end: 8 });
    }

    #[test]
    fn links_select_the_missing_part_and_fences_accommodate_backticks() {
        let change = edit("🍊", Selection { start: 0, end: 2 }, Format::WebLink).unwrap();
        assert_eq!(
            &change.text[bytes(&change.text, change.selection).unwrap()],
            "https://"
        );
        let url = "https://example.org";
        let change = edit(
            url,
            Selection {
                start: 0,
                end: utf16_len(url),
            },
            Format::WebLink,
        )
        .unwrap();
        assert_eq!(change.text, "[link text](https://example.org)");
        assert_eq!(
            &change.text[bytes(&change.text, change.selection).unwrap()],
            "link text"
        );
        let change = edit("```", Selection::default(), Format::CodeBlock).unwrap();
        assert_eq!(change.text, "````\n```\n````");
    }
}

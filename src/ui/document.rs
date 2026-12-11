use super::*;
use crate::structured::Syntax;
use std::ops::Range;

impl App {
    pub(super) fn syntax(&self) -> Option<Syntax> {
        self.library
            .current()
            .and_then(|entry| entry.source.as_ref())
            .and_then(|source| Syntax::from_path(&source.path))
    }

    pub(super) unsafe fn update_document_font(&self) {
        let font = if self.syntax().is_some() {
            self.fonts.code
        } else {
            self.fonts.editor
        };
        SendMessageW(self.editor, WM_SETFONT, font as usize, 1);
    }

    pub(super) unsafe fn format_document(&mut self) {
        let Some(syntax) = self.syntax() else {
            return;
        };
        let body = normalized(&get_text(self.editor));
        let formatted = match syntax.format(&body) {
            Ok(formatted) => formatted,
            Err(error) => {
                message(
                    self.hwnd,
                    &format!("Could not format {}.\n\n{error}", syntax.name()),
                    MB_ICONINFORMATION,
                );
                return;
            }
        };
        if body.trim_end_matches('\n') != formatted {
            let caret = selection(self.editor).start;
            let terminators = &body[body.trim_end_matches('\n').len()..];
            let formatted = if !terminators.is_empty() && !formatted.ends_with('\n') {
                formatted + terminators
            } else {
                formatted
            };
            replace_text(
                self.editor,
                0..body.encode_utf16().count() as i32,
                &formatted,
            );
            let caret = caret.min(formatted.encode_utf16().count() as i32);
            select_text(self.editor, caret..caret);
            self.changed(PendingChange::Body);
            self.sync_editor();
            self.notice = format!("Formatted {}", syntax.name());
            self.refresh();
        }
        SetFocus(self.editor);
    }

    pub(super) unsafe fn emphasize(&mut self, bold: bool) {
        if self.is_private_note() {
            return;
        }
        if self.library.current().is_none()
            || self.is_board()
            || self.syntax().is_some()
            || self.gallery
        {
            return;
        }
        if self.previewing {
            self.toggle_preview(false);
        }
        let text = normalized(&get_text(self.editor));
        let selected = selection(self.editor);
        let (range, replacement, next) = emphasis_edit(&text, selected, bold);
        replace_text(self.editor, range, &replacement);
        select_text(self.editor, next);
        self.changed(PendingChange::Body);
        SetFocus(self.editor);
    }
}

fn emphasis_edit(
    text: &str,
    selection: Range<i32>,
    bold: bool,
) -> (Range<i32>, String, Range<i32>) {
    let mut count = 0;
    let mut first = None;
    let mut last = text.len();
    for (offset, ch) in text.char_indices() {
        if count >= selection.start {
            first.get_or_insert(offset);
        }
        if count >= selection.end {
            last = offset;
            break;
        }
        count += ch.len_utf16() as i32;
    }
    let first = first.unwrap_or(last);
    let chosen = &text[first..last];
    let marker = if bold { "**" } else { "*" };
    let length = marker.len() as i32;
    let before = text[..first]
        .bytes()
        .rev()
        .take_while(|&byte| byte == b'*')
        .count();
    let after = text[last..]
        .bytes()
        .take_while(|&byte| byte == b'*')
        .count();
    let has_wrappers = if bold {
        before >= 2 && after >= 2
    } else {
        before % 2 == 1 && after % 2 == 1
    };
    if has_wrappers {
        let start = selection.start - length;
        return (
            start..selection.end + length,
            chosen.to_owned(),
            start..selection.end - length,
        );
    }
    let leading = chosen.bytes().take_while(|&byte| byte == b'*').count();
    let trailing = chosen
        .bytes()
        .rev()
        .take_while(|&byte| byte == b'*')
        .count();
    if chosen.len() >= marker.len() * 2
        && chosen.starts_with(marker)
        && chosen.ends_with(marker)
        && (bold || leading % 2 == 1 && trailing % 2 == 1)
    {
        let replacement = chosen[marker.len()..chosen.len() - marker.len()].to_owned();
        let next = selection.start..selection.end - length * 2;
        return (selection, replacement, next);
    }
    let next = selection.start + length..selection.end + length;
    (selection, format!("{marker}{chosen}{marker}"), next)
}

pub(super) unsafe fn highlight(
    editor: HWND,
    syntax: Syntax,
    text: &str,
    palette: theme::Palette,
    dark: bool,
) {
    let (key, literal) = if dark {
        (rgb(154, 199, 252), rgb(247, 187, 137))
    } else {
        (rgb(28, 79, 145), rgb(137, 65, 24))
    };
    syntax_colors(
        editor,
        text,
        syntax,
        palette.ink,
        [key, palette.accent, literal, palette.muted, palette.muted],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_emphasis_preserves_unicode_and_toggles_markers() {
        let (span, replacement, caret) = emphasis_edit("🌱 فارسی", 3..8, true);
        assert_eq!(
            (span, replacement.as_str(), caret),
            (3..8, "**فارسی**", 5..10)
        );
        assert_eq!(
            emphasis_edit("**abc**", 2..5, true),
            (0..7, "abc".into(), 0..3)
        );
        assert_eq!(
            emphasis_edit("**abc**", 2..5, false),
            (2..5, "*abc*".into(), 3..6)
        );
        assert_eq!(emphasis_edit("", 0..0, false), (0..0, "**".into(), 1..1));
    }
}

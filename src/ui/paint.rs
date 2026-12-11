use super::*;
use crate::store::{Content, MarkColor, MarkIcon};

const CENTER_LINE: u32 = DT_SINGLELINE | DT_VCENTER;

pub(super) struct Regions {
    pub window: RECT,
    pub sidebar: i32,
    pub main_left: i32,
    pub main_right: i32,
    pub content: RECT,
    search: RECT,
    pub list: RECT,
    pub footer: i32,
    pub compact: bool,
    pub sidebar_visible: bool,
    pub main_visible: bool,
    slim_sidebar: bool,
    open_x: i32,
    save_x: i32,
    more_x: i32,
    zoom_x: i32,
    side_note: RECT,
    side_board: RECT,
}

impl App {
    pub(super) unsafe fn regions(&self) -> Regions {
        let mut window = RECT::default();
        GetClientRect(self.hwnd, &mut window);
        Regions::calculate(
            window,
            self.dpi,
            |id| self.button_width(id),
            self.narrow_library,
            self.library.sidebar_width,
            self.library.sidebar_hidden,
        )
    }

    fn button_width(&self, id: u16) -> i32 {
        let label_width = self
            .buttons
            .iter()
            .find(|button| button.id == id)
            .map_or(0, |button| button.text_width);
        let minimum = match id {
            MORE => return self.px(38),
            BOLD | ITALIC => return self.px(34),
            GALLERY_PREVIOUS | GALLERY_NEXT => return self.px(36),
            NEW_NOTE => 109,
            NEW_BOARD => 124,
            ADD_TEXT => 99,
            ADD_IMAGE => 115,
            LIBRARY_TOGGLE => 106,
            BOARD_ZOOM => 60,
            DIRECTION => 127,
            _ => 73,
        };
        let padding = if button_icon(id).is_some() { 45 } else { 24 };
        (label_width + self.px(padding)).max(self.px(minimum))
    }

    pub(super) unsafe fn layout(&self) {
        let area = self.regions();
        let s = |n| self.px(n);
        let board = self.is_board();
        let active = area.main_visible && self.library.current().is_some() && !self.gallery;
        let private = active && self.is_private_note();
        let password = private
            && self
                .library
                .current()
                .is_some_and(store::Entry::has_password);
        let note_tools = active && !board && !private;
        let reading = active && board && self.board.preview_note.is_some();
        let board_tools = active && board && !reading;
        let structured = self.syntax().is_some();
        let button = |id, x, y, height, visible| {
            place(
                self.button(id),
                rect(x, s(y), self.button_width(id), s(height)),
                visible,
            )
        };
        place(self.button(NEW_NOTE), area.side_note, area.sidebar_visible);
        place(
            self.button(NEW_BOARD),
            area.side_board,
            area.sidebar_visible,
        );
        if area.sidebar_visible && !area.compact {
            place(
                self.button(LIBRARY_TOGGLE),
                rect(area.sidebar - s(54), s(22), s(34), s(36)),
                true,
            );
        } else {
            button(
                LIBRARY_TOGGLE,
                if area.main_visible {
                    area.main_left
                } else {
                    area.sidebar - s(20) - self.button_width(LIBRARY_TOGGLE)
                },
                22,
                36,
                true,
            );
        }
        let gallery_width = if area.slim_sidebar {
            s(36)
        } else {
            self.button_width(GALLERY)
        };
        let extra_x = area.main_left + self.button_width(LIBRARY_TOGGLE) + s(8);
        let gallery_rect = if area.sidebar_visible {
            rect(
                area.sidebar - s(20) - gallery_width,
                s(176),
                gallery_width,
                s(27),
            )
        } else {
            rect(extra_x, s(22), gallery_width, s(36))
        };
        place(
            self.button(GALLERY),
            gallery_rect,
            area.sidebar_visible || extra_x + gallery_width + s(8) < area.open_x,
        );
        place(
            self.button(QUICK_CAPTURE),
            rect(s(16), area.footer + s(6), area.sidebar - s(32), s(32)),
            area.sidebar_visible,
        );
        button(
            REVEAL_CAPTURE,
            area.main_left,
            151,
            32,
            private && !password,
        );
        button(UNLOCK_NOTE, area.main_left, 151, 32, password);
        place(
            self.button(GROUPS),
            rect(s(20), s(176), (gallery_rect.left - s(27)).max(0), s(27)),
            area.sidebar_visible && !self.linking_note,
        );
        button(MORE, area.more_x, 22, 36, area.main_visible);
        button(SAVE, area.save_x, 22, 36, area.main_visible);
        button(OPEN, area.open_x, 22, 36, area.main_visible);
        EnableWindow(self.button(SAVE), i32::from(active));
        button(WRITE, area.main_left, 151, 32, note_tools && !structured);
        button(
            READ,
            area.main_left + self.button_width(WRITE) + s(7),
            151,
            32,
            note_tools && !structured,
        );
        button(
            DIRECTION,
            area.main_right - self.button_width(DIRECTION),
            151,
            32,
            note_tools && !structured,
        );
        let format_x = area.main_left + self.button_width(WRITE) + self.button_width(READ) + s(17);
        let room_for_formatting = format_x + s(74) < area.main_right - self.button_width(DIRECTION);
        button(
            BOLD,
            format_x,
            151,
            32,
            note_tools && !structured && room_for_formatting,
        );
        button(
            ITALIC,
            format_x + s(39),
            151,
            32,
            note_tools && !structured && room_for_formatting,
        );
        button(
            FORMAT_DOCUMENT,
            area.main_left,
            151,
            32,
            note_tools && structured,
        );
        button(ADD_TEXT, area.main_left, 151, 32, board_tools);
        button(
            ADD_IMAGE,
            area.main_left + self.button_width(ADD_TEXT) + s(8),
            151,
            32,
            board_tools,
        );
        let link_x =
            area.main_left + self.button_width(ADD_TEXT) + self.button_width(ADD_IMAGE) + s(16);
        button(LINK_NOTE, link_x, 151, 32, board_tools);
        button(
            BOARD_HOME,
            area.main_right - self.button_width(BOARD_HOME),
            151,
            32,
            board_tools
                && area.main_right - area.main_left
                    >= link_x - area.main_left
                        + self.button_width(LINK_NOTE)
                        + self.button_width(BOARD_HOME)
                        + s(10),
        );
        place(
            self.button(BOARD_ZOOM),
            rect(
                area.zoom_x,
                area.footer + s(5),
                self.button_width(BOARD_ZOOM),
                s(29),
            ),
            board_tools,
        );
        place(
            self.search,
            rect(
                area.search.left + s(32),
                area.search.top + s(8),
                area.search.right - area.search.left - s(43),
                s(22),
            ),
            area.sidebar_visible,
        );
        place(
            self.list,
            area.list,
            area.sidebar_visible && !self.filtered.is_empty(),
        );
        InvalidateRect(self.list, null(), 1);
        place(
            self.title,
            rect(
                area.main_left,
                s(89),
                area.main_right - area.main_left,
                s(47),
            ),
            active,
        );
        let page = inset(area.content, s(if area.compact { 12 } else { 21 }), s(15));
        let editing = note_tools && !self.previewing;
        let numbered = editing && self.library.line_numbers && !self.line_number_gutter.is_null();
        let gutter_width = if numbered { s(56) } else { 0 };
        place(
            self.editor,
            RECT {
                left: page.left + gutter_width,
                ..page
            },
            editing,
        );
        place(
            self.line_number_gutter,
            rect(page.left, page.top, gutter_width, page.bottom - page.top),
            numbered,
        );
        if numbered {
            InvalidateRect(self.line_number_gutter, null(), 0);
        }
        let reader = self.reader_frame(area.content);
        let close_width = self.button_width(CLOSE_CANVAS_PREVIEW);
        place(
            self.button(CLOSE_CANVAS_PREVIEW),
            rect(
                reader.right - close_width - s(10),
                reader.top + s(8),
                close_width,
                s(31),
            ),
            reading,
        );
        let preview_area = if reading {
            rect(
                reader.left + s(13),
                reader.top + s(49),
                reader.right - reader.left - s(26),
                (reader.bottom - reader.top - s(59)).max(0),
            )
        } else {
            page
        };
        place(
            self.preview,
            preview_area,
            reading || active && !board && self.previewing,
        );
        if board_tools {
            self.place_card_editor();
        } else {
            ShowWindow(self.card_editor, SW_HIDE);
        }
        let grid = self.gallery_grid(&area);
        place(
            self.button(CANCEL_LINK),
            rect(
                area.main_left,
                area.footer + s(5),
                self.button_width(CANCEL_LINK),
                s(29),
            ),
            self.linking_note && area.main_visible,
        );
        let paging = self.gallery && area.main_visible && grid.pages > 1;
        for (id, offset, enabled) in [
            (GALLERY_PREVIOUS, 79, grid.page > 0),
            (GALLERY_NEXT, 36, grid.page + 1 < grid.pages),
        ] {
            place(
                self.button(id),
                rect(
                    area.main_right - s(offset),
                    area.footer + s(5),
                    s(36),
                    s(29),
                ),
                paging,
            );
            EnableWindow(self.button(id), i32::from(enabled));
        }
        for scrollbar in self.scrollbars {
            scrollbar::sync(scrollbar);
        }
        for button in &self.buttons {
            InvalidateRect(button.window, null(), 0);
        }
        self.refresh();
    }

    pub(super) unsafe fn paint(&mut self) {
        let mut paint = PAINTSTRUCT::default();
        let dest = BeginPaint(self.hwnd, &mut paint);
        let area = self.regions();
        let invalid = paint.rcPaint;
        let width = invalid.right - invalid.left;
        let height = invalid.bottom - invalid.top;
        if width > 0 && height > 0 {
            let dc = CreateCompatibleDC(dest);
            let bitmap = CreateCompatibleBitmap(dest, width, height);
            if !dc.is_null() && !bitmap.is_null() {
                let old = SelectObject(dc, bitmap);
                SetViewportOrgEx(dc, -invalid.left, -invalid.top, null_mut());
                IntersectClipRect(dc, invalid.left, invalid.top, invalid.right, invalid.bottom);
                self.paint_frame(dc, &area);
                BitBlt(
                    dest,
                    invalid.left,
                    invalid.top,
                    width,
                    height,
                    dc,
                    invalid.left,
                    invalid.top,
                    SRCCOPY,
                );
                SelectObject(dc, old);
            } else {
                self.paint_frame(dest, &area);
            }
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            if !dc.is_null() {
                DeleteDC(dc);
            }
        }
        EndPaint(self.hwnd, &paint);
    }

    unsafe fn paint_frame(&mut self, dc: HDC, area: &Regions) {
        let c = self.palette;
        let dpi = self.dpi;
        let s = |number: i32| (number * dpi + 48) / 96;
        fill(dc, area.window, c.paper);
        if area.sidebar_visible {
            fill(dc, rect(0, 0, area.sidebar, area.window.bottom), c.side);
            fill(
                dc,
                rect(area.sidebar - 1, 0, 1, area.window.bottom),
                if self.sidebar_drag.is_some() {
                    c.accent
                } else {
                    c.border
                },
            );
            if !area.compact {
                let middle = area.window.bottom / 2;
                let grip = rect(area.sidebar - s(2), middle - s(14), s(4), s(28));
                rounded(dc, grip, s(3), c.border, c.border);
            }
            rounded(
                dc,
                rect(s(20), s(22), s(35), s(35)),
                s(12),
                c.primary,
                c.primary,
            );
            logo(dc, s(27), s(29), s(21), c.on_primary);
            label(
                dc,
                self.fonts.brand,
                rect(s(65), s(16), (area.sidebar - s(126)).max(s(66)), s(43)),
                if area.slim_sidebar {
                    "Still"
                } else {
                    "Still Notes"
                },
                c.ink,
                CENTER_LINE | DT_END_ELLIPSIS,
            );

            rounded(dc, area.search, s(12), c.field, c.border);
            icon(dc, Icon::Search, s(30), s(139), s(16), c.muted);
            if self.linking_note {
                label(
                    dc,
                    self.fonts.strong,
                    rect(s(22), s(176), s(145), s(26)),
                    "Library",
                    c.ink,
                    CENTER_LINE,
                );
            }
            if self.filtered.is_empty() {
                let text = if self.library.entries.is_empty() {
                    "Create a note or canvas."
                } else {
                    "No matching notes or canvases."
                };
                label(
                    dc,
                    self.fonts.small,
                    rect(s(22), s(220), area.sidebar - s(44), s(50)),
                    text,
                    c.muted,
                    DT_WORDBREAK,
                );
            }

            fill(
                dc,
                rect(s(20), area.footer, area.sidebar - s(40), 1),
                c.border,
            );
        }
        if !area.main_visible {
            return;
        }
        if self.gallery {
            self.paint_gallery(dc, area);
            return;
        }

        let Some(entry) = self.library.current() else {
            label(
                dc,
                self.fonts.title,
                rect(
                    area.main_left,
                    s(102),
                    area.main_right - area.main_left,
                    s(49),
                ),
                "Your notes",
                c.ink,
                CENTER_LINE,
            );
            label(
                dc,
                self.fonts.ui,
                rect(
                    area.main_left,
                    s(165),
                    area.main_right - area.main_left,
                    s(48),
                ),
                "Start with a new note, create a canvas, or open a file.",
                c.muted,
                DT_WORDBREAK,
            );
            return;
        };

        let board = entry.kind == Kind::Canvas;
        if !area.compact && area.sidebar_visible {
            icon(
                dc,
                if board { Icon::Canvas } else { Icon::Note },
                area.main_left,
                s(29),
                s(18),
                c.accent,
            );
            let descriptor = if board {
                "Canvas".to_owned()
            } else if let Some(source) = &entry.source {
                source
                    .path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            } else if entry.has_password() {
                "Password-protected note".to_owned()
            } else if entry.private.is_some() {
                "Private capture".to_owned()
            } else {
                "Markdown note".to_owned()
            };
            label(
                dc,
                self.fonts.strong,
                rect(
                    area.main_left + s(26),
                    s(22),
                    area.open_x - area.main_left - s(36),
                    s(35),
                ),
                &descriptor,
                c.accent,
                CENTER_LINE | DT_END_ELLIPSIS,
            );
        }
        fill(
            dc,
            rect(area.main_left, s(71), area.main_right - area.main_left, 1),
            c.border,
        );

        if board {
            let count = entry.cards.len();
            self.paint_board(dc, area);
            if let Some(note) = self.canvas_preview_entry() {
                let reader = self.reader_frame(area.content);
                rounded(dc, reader, s(16), c.field, c.accent);
                icon(
                    dc,
                    Icon::Note,
                    reader.left + s(14),
                    reader.top + s(15),
                    s(17),
                    c.accent,
                );
                let title_width =
                    reader.right - reader.left - self.button_width(CLOSE_CANVAS_PREVIEW) - s(56);
                let title: String = note.name().chars().take(180).collect();
                label(
                    dc,
                    self.fonts.strong,
                    rect(
                        reader.left + s(41),
                        reader.top + s(6),
                        title_width.max(0),
                        s(36),
                    ),
                    &title,
                    c.ink,
                    CENTER_LINE | DT_END_ELLIPSIS,
                );
                fill(
                    dc,
                    rect(
                        reader.left + s(13),
                        reader.top + s(43),
                        reader.right - reader.left - s(26),
                        1,
                    ),
                    c.border,
                );
            }
            self.paint_footer(
                dc,
                area,
                &if count == 1 {
                    "1 card".to_owned()
                } else {
                    format!("{count} cards")
                },
            );
        } else if entry.private.is_some() {
            self.paint_footer(
                dc,
                area,
                if entry.has_password() {
                    "Password required"
                } else {
                    "Encrypted on this PC"
                },
            );
        } else {
            let count = entry.body.chars().count();
            let words = entry.body.split_whitespace().count();
            rounded(dc, area.content, s(16), c.field, c.border);
            self.paint_footer(
                dc,
                area,
                &format!(
                    "{}  ·  {}",
                    plural(words, "word"),
                    plural(count, "character")
                ),
            );
        }
    }

    fn reader_frame(&self, content: RECT) -> RECT {
        let gutter = self.px(9);
        let available = (content.right - content.left - 2 * gutter).max(0);
        let width = available.min(self.px(1020));
        rect(
            content.left + gutter + (available - width) / 2,
            content.top + gutter,
            width,
            (content.bottom - content.top - 2 * gutter).max(0),
        )
    }

    unsafe fn paint_footer(&self, dc: HDC, area: &Regions, details: &str) {
        let c = self.palette;
        let s = |n| self.px(n);
        let status = if self.save_error.is_some() {
            "Save failed. Use Ctrl+S to retry."
        } else if self.dirty {
            "Saving…"
        } else if !self.notice.is_empty() {
            &self.notice
        } else {
            "Saved to library"
        };
        let color = if self.save_error.is_some() {
            c.warning
        } else {
            c.accent
        };
        let dot = rect(area.main_left + s(1), area.footer + s(17), s(7), s(7));
        rounded(dc, dot, s(7), color, color);
        let width = (area.main_right - area.main_left) / 2;
        label(
            dc,
            self.fonts.small,
            rect(
                area.main_left + s(15),
                area.footer + s(3),
                width - s(16),
                s(34),
            ),
            status,
            c.muted,
            CENTER_LINE | DT_END_ELLIPSIS,
        );
        let right = if self.is_board() {
            area.zoom_x - s(12)
        } else {
            area.main_right
        };
        label(
            dc,
            self.fonts.small,
            rect(
                area.main_right - width,
                area.footer + s(3),
                (right - area.main_right + width).max(0),
                s(34),
            ),
            details,
            c.muted,
            CENTER_LINE | DT_RIGHT | DT_END_ELLIPSIS,
        );
    }

    unsafe fn paint_board(&mut self, dc: HDC, area: &Regions) {
        let c = self.palette;
        let s = |number: i32| (number * self.dpi + 48) / 96;
        let scale = self.board_scale();
        let z = |number: i32| (f64::from(number) * scale).round() as i32;
        let card_font = self.board.card_font(z(15).max(8));
        rounded(dc, area.content, s(16), c.board, c.border);
        let saved = SaveDC(dc);
        let inner = inset(area.content, s(2), s(2));
        if IntersectClipRect(dc, inner.left, inner.top, inner.right, inner.bottom) == NULLREGION {
            RestoreDC(dc, saved);
            return;
        }
        let pitch = z(21).max(s(10));
        let start_x =
            inner.left + (area.content.left + z(self.board.pan.x) - inner.left).rem_euclid(pitch);
        let start_y =
            inner.top + (area.content.top + z(self.board.pan.y) - inner.top).rem_euclid(pitch);
        for y in (start_y..inner.bottom).step_by(pitch as usize) {
            for x in (start_x..inner.right).step_by(pitch as usize) {
                SetPixelV(dc, x, y, c.dot);
            }
        }
        let Some(entry) = self.library.current() else {
            RestoreDC(dc, saved);
            return;
        };
        if entry.cards.is_empty() {
            let center = (inner.left + inner.right) / 2;
            let middle = (inner.top + inner.bottom) / 2;
            rounded(
                dc,
                rect(center - s(23), middle - s(71), s(46), s(46)),
                s(14),
                c.selected,
                c.selected,
            );
            icon(
                dc,
                Icon::Canvas,
                center - s(11),
                middle - s(59),
                s(22),
                c.accent,
            );
            label(
                dc,
                self.fonts.brand,
                rect(inner.left, middle - s(11), inner.right - inner.left, s(38)),
                "Your canvas is empty",
                c.ink,
                CENTER_LINE | DT_CENTER,
            );
            label(
                dc,
                self.fonts.ui,
                rect(
                    inner.left + s(22),
                    middle + s(34),
                    inner.right - inner.left - s(44),
                    s(54),
                ),
                "Add a text card or drop an image here.",
                c.muted,
                DT_CENTER | DT_WORDBREAK,
            );
        }
        let visible: Vec<_> = entry
            .cards
            .iter()
            .map(|card| {
                let bounds = self.board_card_rect(area.content, card);
                let mut clip = RECT::default();
                (bounds, IntersectRect(&mut clip, &bounds, &inner) != 0)
            })
            .collect();
        for (index, card) in entry.cards.iter().enumerate() {
            let (bounds, drawn) = visible[index];
            if !drawn {
                continue;
            }
            let selected = self.board.selected == Some(index);
            let shade = if selected { c.accent } else { c.border };
            let mut shadow = bounds;
            OffsetRect(&mut shadow, z(1), z(3));
            rounded(dc, shadow, z(12).max(2), c.shadow, c.shadow);
            rounded(dc, bounds, z(12).max(2), c.card, shade);
            match &card.content {
                Content::NoteLink { note_id, name } => {
                    let note = self
                        .library
                        .entries
                        .iter()
                        .find(|item| item.id == *note_id && item.kind == Kind::Note);
                    let x = bounds.left + z(14);
                    let y = bounds.top + z(10);
                    let width = (bounds.right - x - z(12)).max(0);
                    if self.board.zoom >= 40 {
                        icon(dc, Icon::Link, x, y + z(4), z(15).max(8), c.accent);
                        let head: String = note
                            .map_or(name.as_str(), |entry| entry.name())
                            .chars()
                            .take(140)
                            .collect();
                        label(
                            dc,
                            card_font,
                            rect(x + z(23), y, (width - z(23)).max(0), z(25)),
                            &head,
                            c.accent,
                            CENTER_LINE | DT_END_ELLIPSIS,
                        );
                        let body_y = y + z(30);
                        let body = rect(x, body_y, width, (bounds.bottom - body_y - z(26)).max(0));
                        if let Some(note) = note {
                            let offset = self
                                .board
                                .scroll
                                .get(&index)
                                .map_or(0, |state| state.offset);
                            let scroll = self.board.inline_previews.paint(
                                self.hwnd,
                                dc,
                                inline_preview::View {
                                    note,
                                    area: body,
                                    dpi: self.dpi,
                                    zoom: self.board.zoom,
                                    palette: c,
                                    offset,
                                },
                            );
                            if scroll.limit > 0 {
                                self.board.scroll.insert(index, scroll);
                                let height = body.bottom - body.top;
                                let thumb = ((i64::from(height) * i64::from(height))
                                    / i64::from(height + scroll.limit))
                                .max(i64::from(z(10)))
                                .min(i64::from(height))
                                    as i32;
                                let top = (i64::from(height - thumb) * i64::from(scroll.offset)
                                    / i64::from(scroll.limit))
                                    as i32;
                                let bar = z(3).max(2);
                                fill(dc, rect(body.right - bar, body.top, bar, height), c.border);
                                rounded(
                                    dc,
                                    rect(body.right - bar, body.top + top, bar, thumb),
                                    bar,
                                    c.muted,
                                    c.muted,
                                );
                            } else {
                                self.board.scroll.remove(&index);
                            }
                        } else {
                            self.board.scroll.remove(&index);
                            label(
                                dc,
                                card_font,
                                body,
                                "Note unavailable",
                                c.muted,
                                DT_WORDBREAK,
                            );
                        }
                        if note.is_some() && self.board.zoom >= 65 {
                            label(
                                dc,
                                card_font,
                                rect(x, bounds.bottom - z(23), width, z(19)),
                                "Double-click to expand",
                                c.muted,
                                CENTER_LINE | DT_END_ELLIPSIS,
                            );
                        }
                    }
                }
                Content::Text(text) => {
                    fill(
                        dc,
                        rect(bounds.left + z(14), bounds.top + z(10), z(29), z(3).max(1)),
                        c.badge,
                    );
                    if self.board.editing != Some(index) {
                        let empty = text.is_empty();
                        let space = inset(bounds, z(14), z(21));
                        if empty {
                            self.board.scroll.remove(&index);
                            label(
                                dc,
                                card_font,
                                space,
                                "Double-click to edit",
                                c.muted,
                                DT_WORDBREAK,
                            );
                        } else {
                            let offset = self
                                .board
                                .scroll
                                .get(&index)
                                .map_or(0, |state| state.offset);
                            let scroll = self.paint_card_text(
                                dc,
                                space,
                                text,
                                card.direction,
                                card_font,
                                offset,
                            );
                            if scroll.limit > 0 {
                                self.board.scroll.insert(index, scroll);
                            } else {
                                self.board.scroll.remove(&index);
                            }
                        }
                    }
                }
                Content::Image { asset, name } => {
                    if self.board.images.len() >= 48 && !self.board.images.contains_key(asset) {
                        self.board.images.retain(|key, _| entry.cards.iter().zip(&visible).any(|(card, (_, visible))|
                            *visible && matches!(&card.content, Content::Image { asset, .. } if asset == key)));
                    }
                    let load = || {
                        store::read_limited(
                            &self.library.root.join("images").join(asset),
                            80 * 1024 * 1024,
                        )
                        .ok()
                        .and_then(|bytes| board::Thumbnail::decode(&bytes, c.card).ok())
                    };
                    let temporary;
                    let image =
                        if self.board.images.len() < 48 || self.board.images.contains_key(asset) {
                            self.board
                                .images
                                .entry(asset.clone())
                                .or_insert_with(load)
                                .as_ref()
                        } else {
                            temporary = load();
                            temporary.as_ref()
                        };
                    let image_area = RECT {
                        left: bounds.left + z(9),
                        right: bounds.right - z(9),
                        top: bounds.top + z(8),
                        bottom: bounds.bottom - z(26),
                    };
                    if let Some(image) = image {
                        image.draw(dc, image_area);
                    } else {
                        label(
                            dc,
                            self.fonts.small,
                            image_area,
                            "Image unavailable",
                            c.muted,
                            CENTER_LINE | DT_CENTER,
                        );
                    }
                    if self.board.zoom >= 50 {
                        label(
                            dc,
                            card_font,
                            rect(
                                bounds.left + z(10),
                                bounds.bottom - z(24),
                                bounds.right - bounds.left - z(20),
                                z(21),
                            ),
                            name,
                            c.muted,
                            CENTER_LINE | DT_END_ELLIPSIS,
                        );
                    }
                }
            }
            if selected && self.board.editing != Some(index) {
                let x = bounds.right - z(7).max(2);
                let y = bounds.bottom - z(7).max(2);
                line(
                    dc,
                    c.accent,
                    1,
                    &[(x - z(9).max(3), y), (x, y - z(9).max(3))],
                );
                line(
                    dc,
                    c.accent,
                    1,
                    &[(x - z(5).max(2), y), (x, y - z(5).max(2))],
                );
            }
        }
        RestoreDC(dc, saved);
    }

    pub(super) unsafe fn draw_item(&self, item: &DRAWITEMSTRUCT) {
        let c = self.palette;
        if item.CtlID as u16 == LIST {
            self.draw_row(item);
            return;
        }
        let Some(button) = self
            .buttons
            .iter()
            .find(|button| u32::from(button.id) == item.CtlID)
        else {
            return;
        };
        let s = |n| self.px(n);
        let dc = item.hDC;
        let area = item.rcItem;
        let id = button.id;
        let regions = self.regions();
        let library_open = id == LIBRARY_TOGGLE && self.narrow_library && regions.compact;
        let side_toggle = id == LIBRARY_TOGGLE && !regions.compact && regions.sidebar_visible;
        let slim_icon = regions.slim_sidebar && matches!(id, NEW_NOTE | NEW_BOARD | GALLERY);
        let in_sidebar = matches!(id, NEW_NOTE | NEW_BOARD | GROUPS | QUICK_CAPTURE)
            || library_open
            || side_toggle
            || id == GALLERY && self.regions().sidebar_visible;
        let active = id == WRITE && !self.previewing
            || id == READ && self.previewing
            || id == GALLERY && self.gallery;
        let pressed = item.itemState & ODS_SELECTED != 0;
        let disabled = item.itemState & ODS_DISABLED != 0;
        let (background, edge, text_color) = if disabled {
            (c.paper, c.border, c.muted)
        } else if id == NEW_NOTE {
            (
                if pressed { c.pressed } else { c.primary },
                c.primary,
                c.on_primary,
            )
        } else if active || pressed {
            (c.selected, c.selected, c.accent)
        } else {
            (c.field, c.border, c.ink)
        };
        fill(dc, area, if in_sidebar { c.side } else { c.paper });
        rounded(dc, area, s(12), background, edge);
        if id == QUICK_CAPTURE {
            icon(
                dc,
                Icon::Bolt,
                area.left + s(9),
                (area.top + area.bottom - s(15)) / 2,
                s(15),
                c.accent,
            );
            let caption = if area.right - area.left >= s(228) && self.hotkey {
                "Quick capture   Ctrl+Alt+Space"
            } else {
                "Quick capture"
            };
            label(
                dc,
                self.fonts.small,
                RECT {
                    left: area.left + s(30),
                    right: area.right - s(7),
                    ..area
                },
                caption,
                text_color,
                CENTER_LINE | DT_END_ELLIPSIS,
            );
        } else if id == GROUPS {
            let marker = self
                .selected_group()
                .map_or_else(store::Marker::default, |group| group.marker);
            let color = marker_color(marker.color, c.accent, self.dark);
            icon(
                dc,
                marker_icon(marker.icon, Icon::Folder),
                area.left + s(8),
                (area.top + area.bottom - s(14)) / 2,
                s(14),
                color,
            );
            label(
                dc,
                self.fonts.strong,
                RECT {
                    left: area.left + s(28),
                    right: area.right - s(17),
                    ..area
                },
                self.group_caption(),
                text_color,
                CENTER_LINE | DT_END_ELLIPSIS,
            );
            let x = area.right - s(10);
            let y = (area.top + area.bottom) / 2;
            line(
                dc,
                c.muted,
                1,
                &[(x - s(3), y - s(2)), (x, y + s(1)), (x + s(3), y - s(2))],
            );
        } else if id == MORE {
            icon(
                dc,
                Icon::More,
                (area.left + area.right - s(18)) / 2,
                (area.top + area.bottom - s(18)) / 2,
                s(18),
                text_color,
            );
        } else if matches!(id, BOLD | ITALIC | GALLERY_PREVIOUS | GALLERY_NEXT)
            || side_toggle
            || slim_icon
        {
            let glyph = match id {
                BOLD => Icon::Bold,
                ITALIC => Icon::Italic,
                GALLERY_PREVIOUS => Icon::Left,
                GALLERY_NEXT => Icon::Right,
                NEW_NOTE => Icon::Note,
                NEW_BOARD => Icon::Canvas,
                GALLERY => Icon::Grid,
                _ => Icon::Sidebar,
            };
            icon(
                dc,
                glyph,
                (area.left + area.right - s(16)) / 2,
                (area.top + area.bottom - s(16)) / 2,
                s(16),
                text_color,
            );
        } else {
            let glyph = button_icon(id);
            if let Some(glyph) = glyph {
                let text_left = (area.left + area.right - button.text_width + s(20)) / 2;
                icon(
                    dc,
                    glyph,
                    text_left - s(20),
                    (area.top + area.bottom - s(14)) / 2,
                    s(14),
                    text_color,
                );
                label(
                    dc,
                    self.fonts.strong,
                    RECT {
                        left: text_left,
                        right: area.right - s(8),
                        ..area
                    },
                    button.text,
                    text_color,
                    CENTER_LINE | DT_END_ELLIPSIS,
                );
            } else {
                let zoom_caption;
                let caption = if id == DIRECTION {
                    match self.text_direction() {
                        Some(Direction::LeftToRight) => "Direction: LTR",
                        Some(Direction::RightToLeft) => "Direction: RTL",
                        _ => "Direction: Auto",
                    }
                } else if id == BOARD_ZOOM {
                    zoom_caption = format!("{}%", self.board.zoom);
                    &zoom_caption
                } else if id == FORMAT_DOCUMENT
                    && self.syntax() == Some(crate::structured::Syntax::Xml)
                {
                    "Format XML"
                } else if library_open {
                    "Back to notes"
                } else {
                    button.text
                };
                label(
                    dc,
                    self.fonts.strong,
                    inset(area, s(7), 0),
                    caption,
                    text_color,
                    CENTER_LINE | DT_CENTER | DT_END_ELLIPSIS,
                );
            }
        }
        if item.itemState & ODS_FOCUS != 0 && item.itemState & ODS_NOFOCUSRECT == 0 {
            DrawFocusRect(dc, &inset(area, s(4), s(4)));
        }
    }

    unsafe fn draw_row(&self, item: &DRAWITEMSTRUCT) {
        let c = self.palette;
        let dc = item.hDC;
        let s = |n| self.px(n);
        fill(dc, item.rcItem, c.side);
        let Some(entry) = self
            .filtered
            .get(item.itemID as usize)
            .and_then(|id| self.library.entries.iter().find(|entry| entry.id == *id))
        else {
            return;
        };
        let area = RECT {
            right: item.rcItem.right - s(3),
            ..inset(item.rcItem, 0, s(2))
        };
        let current = self.library.active == Some(entry.id);
        if current {
            rounded(dc, area, s(13), c.selected, c.selected);
        }
        let color = self.item_color(entry);
        if color != MarkColor::Default {
            let marker = marker_color(color, c.accent, self.dark);
            rounded(
                dc,
                rect(area.left + s(2), area.top + s(12), s(3), s(26)),
                s(3),
                marker,
                marker,
            );
        }
        let top = area.top;
        let x = area.left;
        rounded(
            dc,
            rect(x + s(9), top + s(9), s(32), s(32)),
            s(10),
            if current { c.badge } else { c.field },
            if current { c.badge } else { c.border },
        );
        let board = entry.kind == Kind::Canvas;
        self.paint_entry_icon(dc, entry, x + s(17), top + s(17), s(16));
        let last = area.right - s(6);
        let title: String = entry.name().chars().take(170).collect();
        label(
            dc,
            self.fonts.strong,
            rect(x + s(49), top + s(6), last - x - s(49), s(21)),
            &title,
            c.ink,
            CENTER_LINE | DT_END_ELLIPSIS,
        );
        let detail = if entry.has_password() {
            "Password-protected note".to_owned()
        } else if entry.private.is_some() {
            "Private capture".to_owned()
        } else if entry.inbox {
            "Inbox".to_owned()
        } else if board {
            plural(entry.cards.len(), "card")
        } else if let Some(source) = &entry.source {
            source
                .path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        } else {
            entry
                .body
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty() && *line != entry.name())
                .map(|line| line.chars().take(100).collect())
                .unwrap_or_else(|| "Note".to_owned())
        };
        label(
            dc,
            self.fonts.small,
            rect(x + s(49), top + s(28), last - x - s(49), s(16)),
            &detail,
            c.muted,
            CENTER_LINE | DT_END_ELLIPSIS,
        );
        if item.itemState & ODS_FOCUS != 0 && item.itemState & ODS_NOFOCUSRECT == 0 {
            DrawFocusRect(dc, &inset(area, s(3), s(3)));
        }
    }

    pub(super) unsafe fn paint_entry_icon(
        &self,
        dc: HDC,
        entry: &store::Entry,
        x: i32,
        y: i32,
        size: i32,
    ) {
        let default = if entry.kind == Kind::Canvas {
            Icon::Canvas
        } else {
            Icon::Note
        };
        let color = marker_color(self.item_color(entry), self.palette.accent, self.dark);
        icon(
            dc,
            marker_icon(entry.marker.icon, default),
            x,
            y,
            size,
            color,
        );
    }

    unsafe fn paint_card_text(
        &self,
        dc: HDC,
        area: RECT,
        text: &str,
        direction: Direction,
        font: HFONT,
        offset: i32,
    ) -> board::CardScroll {
        if area.right <= area.left || area.bottom <= area.top {
            return board::CardScroll::default();
        }
        let c = self.palette;
        let saved = SaveDC(dc);
        IntersectClipRect(dc, area.left, area.top, area.right, area.bottom);
        SelectObject(dc, font);
        SetTextColor(dc, c.ink);
        SetBkMode(dc, TRANSPARENT as i32);
        let mut content = area;
        content.right -= self.px(7).min((area.right - area.left) / 5);
        let minimum = self.board_px(19).max(10);
        let mut height = 0;
        let paragraphs: Vec<_> = text
            .split('\n')
            .map(|paragraph| {
                let rtl = direction.for_text(paragraph) == Some(Direction::RightToLeft);
                let options = DT_WORDBREAK
                    | DT_NOPREFIX
                    | if rtl {
                        DT_RTLREADING | DT_RIGHT
                    } else {
                        DT_LEFT
                    };
                let units = wide(paragraph);
                let mut measure = content;
                let line_height = DrawTextW(
                    dc,
                    units.as_ptr(),
                    units.len() as i32 - 1,
                    &mut measure,
                    options | DT_CALCRECT,
                )
                .max(minimum);
                let top = height;
                height += line_height;
                (units, options, top, height)
            })
            .collect();
        let viewport = area.bottom - area.top;
        let limit = (height - viewport).max(0);
        let offset = offset.clamp(0, limit);
        for (units, options, top, bottom) in paragraphs {
            if bottom <= offset {
                continue;
            }
            if top >= offset + viewport {
                break;
            }
            let mut line = RECT {
                top: area.top + top - offset,
                bottom: area.top + bottom - offset,
                ..content
            };
            DrawTextW(
                dc,
                units.as_ptr(),
                units.len() as i32 - 1,
                &mut line,
                options,
            );
        }
        if limit > 0 {
            let thumb_height = ((i64::from(viewport) * i64::from(viewport) / i64::from(height))
                as i32)
                .max(self.px(12))
                .min(viewport);
            let top = ((i64::from(viewport - thumb_height) * i64::from(offset)) / i64::from(limit))
                as i32;
            let bar = self.px(3);
            fill(
                dc,
                rect(area.right - bar, area.top, bar, viewport),
                c.border,
            );
            rounded(
                dc,
                rect(area.right - bar, area.top + top, bar, thumb_height),
                bar,
                c.muted,
                c.muted,
            );
        }
        RestoreDC(dc, saved);
        board::CardScroll { offset, limit }
    }
}

impl Regions {
    fn calculate(
        window: RECT,
        dpi: i32,
        width: impl Fn(u16) -> i32,
        library_open: bool,
        preferred: Option<i32>,
        sidebar_hidden: bool,
    ) -> Self {
        let s = |n| (n * dpi + 48) / 96;
        let sidebar_width = s(48) + width(NEW_NOTE) + width(NEW_BOARD);
        let minimum = s(198);
        let compact = window.right
            < if preferred.is_some() {
                minimum + s(396)
            } else {
                sidebar_width + s(396)
            };
        let sidebar_visible = if compact {
            library_open
        } else {
            !sidebar_hidden
        };
        let main_visible = !compact || !library_open;
        let sidebar = if !sidebar_visible {
            0
        } else if compact {
            if library_open { window.right } else { 0 }
        } else {
            preferred
                .map_or(sidebar_width, |width| s(width.clamp(0, 900)))
                .clamp(minimum, (window.right - s(396)).max(minimum))
        };
        let slim_sidebar = sidebar_visible && sidebar < sidebar_width;
        let note_width = if slim_sidebar {
            (sidebar - s(48)) / 2
        } else {
            width(NEW_NOTE)
        };
        let board_width = if slim_sidebar {
            sidebar - s(48) - note_width
        } else {
            width(NEW_BOARD)
        };
        let margin = s(if window.right >= s(1000) { 34 } else { 17 });
        let main_left = if compact { margin } else { sidebar + margin };
        let main_right = window.right - margin;
        let footer = window.bottom - s(46);
        let more_x = main_right - width(MORE);
        let save_x = more_x - s(8) - width(SAVE);
        let open_x = save_x - s(8) - width(OPEN);
        Self {
            window,
            sidebar,
            main_left,
            main_right,
            compact,
            sidebar_visible,
            main_visible,
            slim_sidebar,
            footer,
            content: rect(
                main_left,
                s(198),
                main_right - main_left,
                (footer - s(209)).max(0),
            ),
            search: rect(s(20), s(129), (sidebar - s(40)).max(0), s(37)),
            list: rect(
                s(13),
                s(208),
                (sidebar - s(26)).max(0),
                (footer - s(223)).max(0),
            ),
            open_x,
            save_x,
            more_x,
            zoom_x: main_right - width(BOARD_ZOOM),
            side_note: rect(s(20), s(76), note_width, s(37)),
            side_board: rect(s(28) + note_width, s(76), board_width, s(37)),
        }
    }
}

fn plural(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

#[derive(Clone, Copy)]
pub(super) enum Icon {
    Search,
    Note,
    Canvas,
    Plus,
    Photo,
    More,
    Bolt,
    Grid,
    Sidebar,
    Bold,
    Italic,
    Left,
    Right,
    Link,
    Folder,
    Tag,
    Bookmark,
    Star,
    Flag,
    Close,
    Lock,
}

fn marker_icon(style: MarkIcon, default: Icon) -> Icon {
    match style {
        MarkIcon::Default => default,
        MarkIcon::Star => Icon::Star,
        MarkIcon::Flag => Icon::Flag,
        MarkIcon::Bookmark => Icon::Bookmark,
        MarkIcon::Tag => Icon::Tag,
        MarkIcon::Folder => Icon::Folder,
    }
}

fn marker_color(style: MarkColor, default: u32, dark: bool) -> u32 {
    let (light, night) = match style {
        MarkColor::Default => return default,
        MarkColor::Red => (rgb(158, 47, 48), rgb(255, 139, 132)),
        MarkColor::Amber => (rgb(135, 80, 15), rgb(245, 194, 111)),
        MarkColor::Green => (rgb(42, 106, 59), rgb(153, 219, 169)),
        MarkColor::Blue => (rgb(40, 91, 155), rgb(149, 198, 253)),
        MarkColor::Violet => (rgb(102, 62, 149), rgb(203, 171, 252)),
        MarkColor::Rose => (rgb(152, 51, 98), rgb(247, 155, 195)),
    };
    if dark { night } else { light }
}

fn button_icon(id: u16) -> Option<Icon> {
    match id {
        NEW_NOTE | ADD_TEXT => Some(Icon::Plus),
        NEW_BOARD => Some(Icon::Canvas),
        ADD_IMAGE => Some(Icon::Photo),
        GALLERY => Some(Icon::Grid),
        LINK_NOTE => Some(Icon::Link),
        _ => None,
    }
}

pub(super) unsafe fn icon(dc: HDC, icon: Icon, x: i32, y: i32, size: i32, color: u32) {
    let coord = |n| n * size / 16;
    let path = |points: &[(i32, i32)]| {
        let points: Vec<_> = points
            .iter()
            .map(|&(a, b)| (x + coord(a), y + coord(b)))
            .collect();
        line(dc, color, (size / 12).max(1), &points);
    };
    match icon {
        Icon::Search => {
            path(&[
                (3, 3),
                (7, 2),
                (10, 4),
                (11, 7),
                (9, 10),
                (5, 11),
                (2, 8),
                (2, 5),
                (3, 3),
            ]);
            path(&[(10, 10), (14, 14)]);
        }
        Icon::Note => {
            path(&[(3, 2), (10, 2), (13, 5), (13, 14), (3, 14), (3, 2)]);
            path(&[(10, 2), (10, 5), (13, 5)]);
            path(&[(5, 8), (11, 8)]);
            path(&[(5, 11), (10, 11)]);
        }
        Icon::Canvas => {
            for (a, b) in [(2, 2), (9, 2), (2, 9), (9, 9)] {
                path(&[(a, b), (a + 5, b), (a + 5, b + 5), (a, b + 5), (a, b)]);
            }
        }
        Icon::Plus => {
            path(&[(3, 8), (13, 8)]);
            path(&[(8, 3), (8, 13)]);
        }
        Icon::Photo => {
            path(&[(1, 3), (15, 3), (15, 13), (1, 13), (1, 3)]);
            path(&[(2, 11), (6, 7), (9, 10), (11, 8), (14, 11)]);
            fill(dc, rect(x + coord(10), y + coord(5), 2, 2), color);
        }
        Icon::More => {
            for n in [3, 8, 13] {
                let d = coord(2).max(2);
                let bounds = rect(x + coord(n) - d / 2, y + coord(8) - d / 2, d, d);
                rounded(dc, bounds, d, color, color);
            }
        }
        Icon::Bolt => path(&[(9, 1), (3, 9), (7, 9), (6, 15), (13, 6), (9, 6), (9, 1)]),
        Icon::Grid => {
            for (a, b) in [(1, 2), (9, 2), (1, 9), (9, 9)] {
                path(&[(a, b), (a + 6, b), (a + 6, b + 5), (a, b + 5), (a, b)]);
            }
        }
        Icon::Sidebar => {
            path(&[(1, 3), (15, 3), (15, 13), (1, 13), (1, 3)]);
            path(&[(6, 3), (6, 13)]);
        }
        Icon::Bold => {
            path(&[
                (4, 2),
                (4, 14),
                (10, 14),
                (13, 12),
                (13, 10),
                (10, 8),
                (4, 8),
            ]);
            path(&[(4, 2), (10, 2), (12, 4), (12, 6), (10, 8)]);
            path(&[(5, 2), (5, 14)]);
        }
        Icon::Italic => {
            path(&[(7, 2), (14, 2)]);
            path(&[(2, 14), (10, 14)]);
            path(&[(10, 2), (6, 14)]);
        }
        Icon::Left => path(&[(10, 3), (5, 8), (10, 13)]),
        Icon::Right => path(&[(6, 3), (11, 8), (6, 13)]),
        Icon::Link => {
            path(&[(7, 4), (9, 2), (12, 2), (14, 4), (14, 7), (12, 9)]);
            path(&[(9, 12), (7, 14), (4, 14), (2, 12), (2, 9), (4, 7)]);
            path(&[(5, 11), (11, 5)]);
        }
        Icon::Folder => path(&[(1, 4), (6, 4), (8, 6), (15, 6), (14, 13), (2, 13), (1, 4)]),
        Icon::Tag => {
            path(&[(2, 3), (8, 3), (14, 9), (9, 14), (2, 7), (2, 3)]);
            fill(dc, rect(x + coord(4), y + coord(5), 2, 2), color);
        }
        Icon::Bookmark => path(&[(4, 2), (12, 2), (12, 14), (8, 11), (4, 14), (4, 2)]),
        Icon::Star => path(&[
            (8, 1),
            (10, 6),
            (15, 6),
            (11, 9),
            (13, 14),
            (8, 11),
            (3, 14),
            (5, 9),
            (1, 6),
            (6, 6),
            (8, 1),
        ]),
        Icon::Flag => path(&[(4, 15), (4, 2), (13, 2), (10, 5), (13, 8), (4, 8)]),
        Icon::Close => {
            path(&[(4, 4), (12, 12)]);
            path(&[(12, 4), (4, 12)]);
        }
        Icon::Lock => {
            path(&[(4, 7), (4, 4), (6, 2), (10, 2), (12, 4), (12, 7)]);
            path(&[(3, 7), (13, 7), (13, 14), (3, 14), (3, 7)]);
            path(&[(8, 10), (8, 12)]);
        }
    }
}

pub(super) unsafe fn panel_label(
    dc: HDC,
    area: RECT,
    text: &str,
    size: i32,
    weight: i32,
    color: u32,
    flags: u32,
) {
    let font = font(size, weight, "Segoe UI");
    label(dc, font, area, text, color, CENTER_LINE | flags);
    DeleteObject(font);
}

pub(super) unsafe fn panel_button(
    hwnd: HWND,
    item: &DRAWITEMSTRUCT,
    caption: &str,
    glyph: Option<Icon>,
    primary: bool,
) {
    let c = theme::colors();
    let s = |n| n * GetDpiForWindow(hwnd).max(96) as i32 / 96;
    let dc = item.hDC;
    let area = item.rcItem;
    let pressed = item.itemState & ODS_SELECTED != 0;
    let focused = item.itemState & ODS_FOCUS != 0;
    let (background, edge, ink) = if primary {
        (
            if pressed { c.pressed } else { c.primary },
            c.primary,
            c.on_primary,
        )
    } else if pressed {
        (c.selected, c.selected, c.accent)
    } else {
        (c.field, c.border, c.ink)
    };
    fill(dc, area, c.paper);
    rounded(
        dc,
        area,
        s(12),
        background,
        if focused { c.accent } else { edge },
    );
    if let Some(glyph) = glyph {
        let x = if caption.is_empty() {
            (area.left + area.right - s(16)) / 2
        } else {
            area.left + s(10)
        };
        icon(
            dc,
            glyph,
            x,
            (area.top + area.bottom - s(16)) / 2,
            s(16),
            ink,
        );
        if !caption.is_empty() {
            panel_label(
                dc,
                RECT {
                    left: x + s(22),
                    ..area
                },
                caption,
                s(13),
                600,
                ink,
                DT_END_ELLIPSIS,
            );
        }
    } else {
        panel_label(
            dc,
            area,
            caption,
            s(13),
            600,
            ink,
            DT_CENTER | DT_END_ELLIPSIS,
        );
    }
    if focused && primary {
        DrawFocusRect(dc, &inset(area, s(4), s(4)));
    }
}

pub(super) unsafe fn logo(dc: HDC, x: i32, y: i32, size: i32, color: u32) {
    let scale = |n| n * size / 20;
    let p = |points: &[(i32, i32)]| {
        let points: Vec<_> = points
            .iter()
            .map(|&(a, b)| (x + scale(a), y + scale(b)))
            .collect();
        line(dc, color, (size / 11).max(1), &points);
    };
    p(&[(3, 16), (7, 11), (11, 7), (17, 3)]);
    p(&[
        (6, 13),
        (5, 8),
        (7, 5),
        (11, 4),
        (17, 3),
        (16, 9),
        (13, 13),
        (9, 14),
        (6, 13),
    ]);
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn controls_and_sidebar_keep_their_bounds_across_dpi_and_window_sizes() {
        for dpi in [96, 120, 144, 192] {
            let s = |n| (n * dpi + 48) / 96;
            let width = |id| {
                s(match id {
                    NEW_NOTE => 113,
                    NEW_BOARD => 132,
                    MORE => 38,
                    BOARD_ZOOM => 61,
                    _ => 76,
                })
            };
            for logical_width in [400, 590, 695, 800, 1160, 1920] {
                for library_open in [false, true] {
                    let window = rect(0, 0, s(logical_width), s(390));
                    let r = Regions::calculate(window, dpi, width, library_open, None, false);
                    if r.sidebar_visible {
                        assert!(r.side_note.right < r.side_board.left);
                        assert!(r.side_board.right + s(18) <= r.sidebar);
                        assert!(r.list.right < r.sidebar && r.list.bottom < r.footer);
                    }
                    if r.main_visible {
                        assert!(r.content.right <= window.right);
                        assert!(r.content.bottom < r.footer);
                        assert!(r.open_x + width(OPEN) < r.save_x);
                        assert!(r.save_x + width(SAVE) < r.more_x);
                        assert!(r.main_left + s(106) < r.open_x);
                    }
                    if r.compact {
                        assert_ne!(r.sidebar_visible, r.main_visible);
                    }
                }
            }
        }
    }

    #[test]
    fn native_library_repaint_keeps_its_theme_during_resize() {
        unsafe {
            assert!(!LoadLibraryW(wide("Msftedit.dll").as_ptr()).is_null());
            let class = wide("StillNotes.LayoutTest");
            let module = GetModuleHandleW(null());
            let wc = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: module,
                lpszClassName: class.as_ptr(),
                ..Default::default()
            };
            assert_ne!(RegisterClassW(&wc), 0);
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                null(),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                0,
                0,
                1160,
                700,
                null_mut(),
                null_mut(),
                module,
                null(),
            );
            assert!(!hwnd.is_null());
            let mut library = Library {
                entries: Vec::new(),
                active: None,
                next_id: 1,
                theme: store::Theme::Light,
                sidebar_width: None,
                sidebar_hidden: false,
                line_numbers: false,
                widget_visible: false,
                widget_position: None,
                groups: Vec::new(),
                group_filter: store::GroupFilter::All,
                root: PathBuf::new(),
            };
            let entry = library.create(Kind::Note);
            entry.title = "Quick capture".into();
            entry.body = "Remember the train times.\n\nفارسی و English".into();
            let mut app = App::new(hwnd, library, 96).unwrap();
            app.rebuild_list();
            app.load_entry(false);
            STATE.with_borrow_mut(|state| *state = Some(app));

            STATE.with_borrow_mut(|state| {
                let app = state.as_mut().unwrap();
                app.command(TOGGLE_LINE_NUMBERS, 0);
                let style = || GetWindowLongW(app.line_number_gutter, GWL_STYLE) as u32;
                assert_ne!(style() & WS_VISIBLE, 0);
            });
            if let Some(dir) = std::env::var_os("STILL_TEST_RENDER") {
                render(hwnd, &PathBuf::from(dir), "light-line-numbers");
            }
            STATE.with_borrow_mut(|state| {
                let app = state.as_mut().unwrap();
                app.toggle_preview(true);
                assert_eq!(
                    GetWindowLongW(app.line_number_gutter, GWL_STYLE) as u32 & WS_VISIBLE,
                    0
                );
                app.toggle_preview(false);
                assert_ne!(
                    GetWindowLongW(app.line_number_gutter, GWL_STYLE) as u32 & WS_VISIBLE,
                    0
                );
                app.command(TOGGLE_LINE_NUMBERS, 0);
            });

            for (width, height, dark, output) in [
                (1160, 720, false, "light-wide"),
                (465, 640, true, "dark-narrow"),
                (1600, 840, true, "dark-wide"),
            ] {
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    0,
                    0,
                    width,
                    height,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                STATE.with_borrow_mut(|state| {
                    let app = state.as_mut().unwrap();
                    app.library.theme = if dark {
                        store::Theme::Dark
                    } else {
                        store::Theme::Light
                    };
                    app.apply_theme();
                    let dc = GetDC(hwnd);
                    let brush =
                        SendMessageW(hwnd, WM_CTLCOLORLISTBOX, dc as usize, app.list as isize)
                            as HBRUSH;
                    let mut style = LOGBRUSH::default();
                    assert_ne!(
                        GetObjectW(
                            brush,
                            size_of::<LOGBRUSH>() as i32,
                            (&mut style as *mut LOGBRUSH).cast()
                        ),
                        0
                    );
                    assert_eq!(style.lbColor, app.palette.side);
                    ReleaseDC(hwnd, dc);
                });
                if let Some(dir) = std::env::var_os("STILL_TEST_RENDER") {
                    render(hwnd, &PathBuf::from(dir), output);
                }
            }
            STATE.with_borrow_mut(|state| {
                let app = state.as_mut().unwrap();
                let board = app.library.create(Kind::Canvas);
                board.title = "Ideas board".into();
                board.cards.push(store::Card {
                    x: 35,
                    y: 35,
                    width: 300,
                    height: 220,
                    content: Content::Text(
                        "Notes for the next version\n\nفارسی و English\n\n".repeat(12),
                    ),
                    direction: Direction::Auto,
                });
                app.load_entry(false);
                app.rebuild_list();
                app.fit_board();
                let r = app.regions();
                let card = app.board_card_rect(r.content, &app.library.current().unwrap().cards[0]);
                assert!(card.left > r.content.left && card.right < r.content.right);
                assert!(card.top > r.content.top && card.bottom < r.content.bottom);
                app.reset_board();
            });
            if let Some(dir) = std::env::var_os("STILL_TEST_RENDER") {
                render(hwnd, &PathBuf::from(dir), "dark-canvas");
            }
            STATE.with_borrow_mut(|state| {
                let app = state.as_mut().unwrap();
                let dc = GetDC(hwnd);
                let card = app.board_card_rect(
                    app.regions().content,
                    &app.library.current().unwrap().cards[0],
                );
                let scroll = app.paint_card_text(
                    dc,
                    inset(card, 14, 21),
                    &"one line\n".repeat(30),
                    Direction::Auto,
                    app.fonts.ui,
                    400,
                );
                assert!(scroll.limit > 0 && scroll.offset > 0);
                ReleaseDC(hwnd, dc);
            });
            STATE.with_borrow_mut(|state| {
                let app = state.as_mut().unwrap();
                let note = app.library.create(Kind::Note);
                note.title = "Application settings".into();
                note.body = format!("{{\n  \"title\": \"Still Notes\",\n  \"features\": [\n{}\n  ],\n  \"darkMode\": true\n}}",
                    std::iter::repeat_n("    \"Local notes and canvases\"", 45).collect::<Vec<_>>().join(",\n"));
                note.source = Some(Source { path: PathBuf::from("settings.json"), fingerprint: 0, format: TextFormat::default() });
                app.library.sidebar_width = Some(214);
                app.load_entry(false);
                app.rebuild_list();
                assert!(app.regions().slim_sidebar);
            });
            if let Some(dir) = std::env::var_os("STILL_TEST_RENDER") {
                render(hwnd, &PathBuf::from(dir), "dark-json-scrollbar");
            }
            STATE.with_borrow_mut(|state| {
                let app = state.as_mut().unwrap();
                app.open_gallery();
                assert_eq!(app.filtered.len(), 3);
                assert_eq!(app.gallery_grid(&app.regions()).pages, 1);
            });
            if let Some(dir) = std::env::var_os("STILL_TEST_RENDER") {
                render(hwnd, &PathBuf::from(dir), "dark-overview");
            }
            let (canvas, note, original_pan, original_zoom, last_line) = STATE.with_borrow_mut(|state| {
                let app = state.as_mut().unwrap();
                let area = app.regions();
                app.gallery_click(POINT {
                    x: area.main_left + 12,
                    y: 163,
                });
                assert!(!app.gallery);
                assert_eq!(app.syntax(), Some(crate::structured::Syntax::Json));

                let compact = r#"{"name":"فارسی","enabled":true}"#;
                set_editor_text(app.editor, compact);
                app.format_document();
                assert_eq!(
                    normalized(&get_text(app.editor)),
                    "{\n  \"name\": \"فارسی\",\n  \"enabled\": true\n}"
                );
                assert_ne!(SendMessageW(app.editor, EM_UNDO, 0, 0), 0);
                assert_eq!(normalized(&get_text(app.editor)), compact);

                app.command(LIBRARY_TOGGLE, 0);
                assert!(!app.regions().sidebar_visible);
                assert!(app.regions().content.left < area.content.left);
                app.command(LIBRARY_TOGGLE, 0);
                assert_eq!(app.regions().sidebar, area.sidebar);

                let canvas = app
                    .library
                    .entries
                    .iter()
                    .find(|entry| entry.kind == Kind::Canvas)
                    .unwrap()
                    .id;
                let note = app.library.entries[0].id;
                app.select(canvas);
                let area = app.regions().content;
                let mut inside = POINT {
                    x: area.right - 20,
                    y: area.bottom - 20,
                };
                ClientToScreen(hwnd, &mut inside);
                let position =
                    (u32::from(inside.x as u16) | (u32::from(inside.y as u16) << 16)) as LPARAM;
                let start = app.board.pan.x;
                app.dispatch(WM_MOUSEHWHEEL, 120 << 16, position);
                assert!(app.board.pan.x < start);
                app.dispatch(
                    WM_MOUSEHWHEEL,
                    usize::from((-120i16) as u16) << 16,
                    position,
                );
                assert_eq!(app.board.pan.x, start);
                app.dispatch(WM_MOUSEWHEEL, (120 << 16) | 4, position);
                assert!(app.board.pan.x > start);
                app.start_note_link();
                assert_eq!(app.filtered.len(), 2);
                app.select(note);
                assert_eq!(app.library.active, Some(canvas));
                assert!(
                    matches!(app.library.current().unwrap().cards.last().unwrap().content,
                    Content::NoteLink { note_id, .. } if note_id == note)
                );
                let last_line = "The final line is present";
                let original_pan = app.board.pan;
                let original_zoom = app.board.zoom;
                app.library.entries[0].body = format!(
                    "# Linked note\n\n**Bold** and *italic* render on the card.\n\n- [x] Markdown preview\n- [ ] Read the rest below\n\n{}\n\n**{last_line}**",
                    "Example paragraph.\n\n".repeat(60)
                );
                let bounds = app.board_card_rect(app.regions().content, app.library.current().unwrap().cards.last().unwrap());
                let index = app.board.selected.unwrap();
                let dc = GetDC(hwnd);
                app.paint_board(dc, &app.regions());
                assert!(app.board.scroll.get(&index).is_some_and(|scroll| scroll.limit > 0));
                app.board_scroll(POINT { x: bounds.left + 25, y: bounds.top + 60 }, -120, false, false);
                app.paint_board(dc, &app.regions());
                assert!(app.board.inline_previews.first_visible_line() > 0);
                app.board.scroll.get_mut(&index).unwrap().offset = 0;
                ReleaseDC(hwnd, dc);
                (canvas, note, original_pan, original_zoom, last_line)
            });
            if let Some(dir) = std::env::var_os("STILL_TEST_RENDER") {
                render(hwnd, &PathBuf::from(dir), "dark-inline-markdown");
            }
            STATE.with_borrow_mut(|state| {
                let app = state.as_mut().unwrap();
                app.open_card_note();
                assert_eq!(app.library.active, Some(canvas));
                assert_eq!(app.board.preview_note, Some(note));
                let rendered = get_text(app.preview);
                assert!(rendered.contains(last_line) && !rendered.contains("**"));
                app.close_canvas_preview();
                assert!(app.board.preview_note.is_none());
                assert_eq!(
                    (app.board.pan.x, app.board.pan.y, app.board.zoom),
                    (original_pan.x, original_pan.y, original_zoom)
                );
                app.edit_card_note();
                assert_eq!(app.library.active, Some(note));

                let previous = app.palette.paper;
                app.library.theme = store::Theme::Dracula;
                app.apply_theme();
                assert!(app.dark);
                assert_ne!(app.palette.paper, previous);

                let group = app.library.add_group("Reference".into());
                app.library.groups[0].marker = store::Marker {
                    color: MarkColor::Blue,
                    icon: MarkIcon::Folder,
                };
                app.library.current_mut().unwrap().group = Some(group);
                app.library.current_mut().unwrap().marker.icon = MarkIcon::Star;
                app.library.group_filter = store::GroupFilter::Only(group);
                app.rebuild_list();
                assert_eq!(app.filtered, vec![note]);
                assert_eq!(app.group_caption(), "Reference");
                assert_eq!(
                    app.item_color(app.library.current().unwrap()),
                    MarkColor::Blue
                );
            });
            if let Some(dir) = std::env::var_os("STILL_TEST_RENDER") {
                render(hwnd, &PathBuf::from(dir), "library-group");
            }
            DestroyWindow(hwnd);
            STATE.with_borrow_mut(|state| *state = None);
        }
    }

    unsafe fn render(hwnd: HWND, dir: &Path, name: &str) {
        render_client(hwnd, dir, name, |dc| {
            STATE.with_borrow_mut(|state| {
                let app = state.as_mut().unwrap();
                app.paint_frame(dc, &app.regions());
            });
        });
    }

    pub(in crate::ui) unsafe fn render_popup(hwnd: HWND, dir: &Path, name: &str) {
        render_client(hwnd, dir, name, |dc| {
            SendMessageW(hwnd, WM_PRINTCLIENT, dc as usize, PRF_CLIENT as isize);
        });
    }

    unsafe fn render_client(hwnd: HWND, dir: &Path, name: &str, paint: impl FnOnce(HDC)) {
        let mut client = RECT::default();
        GetClientRect(hwnd, &mut client);
        let source = GetDC(hwnd);
        let dc = CreateCompatibleDC(source);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: client.right,
                biHeight: -client.bottom,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut data = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut data, null_mut(), 0);
        assert!(!bitmap.is_null());
        let old = SelectObject(dc, bitmap);
        paint(dc);
        let first_child = GetWindow(hwnd, GW_CHILD);
        let mut child = if first_child.is_null() {
            first_child
        } else {
            GetWindow(first_child, GW_HWNDLAST)
        };
        while !child.is_null() {
            if GetWindowLongW(child, GWL_STYLE) as u32 & WS_VISIBLE != 0 {
                let mut bounds = RECT::default();
                GetWindowRect(child, &mut bounds);
                let mut top_left = POINT {
                    x: bounds.left,
                    y: bounds.top,
                };
                ScreenToClient(hwnd, &mut top_left);
                let saved = SaveDC(dc);
                SetViewportOrgEx(dc, top_left.x, top_left.y, null_mut());
                IntersectClipRect(
                    dc,
                    0,
                    0,
                    bounds.right - bounds.left,
                    bounds.bottom - bounds.top,
                );
                SendMessageW(
                    child,
                    WM_PRINT,
                    dc as usize,
                    (PRF_CLIENT | PRF_ERASEBKGND | PRF_NONCLIENT) as isize,
                );
                RestoreDC(dc, saved);
            }
            child = GetWindow(child, GW_HWNDPREV);
        }
        GdiFlush();
        let raw = std::slice::from_raw_parts(
            data.cast::<u8>(),
            (client.right * client.bottom * 4) as usize,
        );
        let pixels: Vec<_> = raw
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[2], p[1], p[0]])
            .collect();
        fs::create_dir_all(dir).unwrap();
        image::save_buffer(
            dir.join(format!("{name}.png")),
            &pixels,
            client.right as u32,
            client.bottom as u32,
            image::ColorType::Rgb8,
        )
        .unwrap();
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        ReleaseDC(hwnd, source);
    }
}

use super::*;
use std::collections::VecDeque;

// Store wheel motion between whole display lines, including small touchpad deltas.
const LINE_UNIT: i32 = 20;
const MAX_CACHED_PIXELS: usize = 1_500_000;

#[derive(Default)]
pub(super) struct InlinePreviews {
    renderer: HWND,
    loaded: Option<Layout>,
    cache: VecDeque<Snapshot>,
    pixels: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Layout {
    note: u64,
    modified: u64,
    width: i32,
    height: i32,
    zoom: i32,
    dpi: i32,
    palette: theme::Palette,
}

struct Snapshot {
    layout: Layout,
    line: i32,
    limit: i32,
    bitmap: HBITMAP,
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.bitmap);
        }
    }
}

impl Drop for InlinePreviews {
    fn drop(&mut self) {
        unsafe {
            if !self.renderer.is_null() && IsWindow(self.renderer) != 0 {
                DestroyWindow(self.renderer);
            }
        }
    }
}

pub(super) struct View<'a> {
    pub note: &'a store::Entry,
    pub area: RECT,
    pub dpi: i32,
    pub zoom: i32,
    pub palette: theme::Palette,
    pub offset: i32,
}

impl InlinePreviews {
    #[cfg(test)]
    pub(super) unsafe fn first_visible_line(&self) -> isize {
        SendMessageW(self.renderer, EM_GETFIRSTVISIBLELINE, 0, 0)
    }

    pub(super) unsafe fn paint(
        &mut self,
        parent: HWND,
        dc: HDC,
        view: View<'_>,
    ) -> board::CardScroll {
        let View {
            note,
            area,
            dpi,
            zoom,
            palette,
            offset,
        } = view;
        let width = area.right - area.left;
        let height = area.bottom - area.top;
        if width <= 0 || height <= 0 {
            return board::CardScroll::default();
        }
        let layout = Layout {
            note: note.id,
            modified: note.modified,
            width,
            height,
            zoom,
            dpi,
            palette,
        };
        let wanted = offset / LINE_UNIT;
        if let Some(index) = self
            .cache
            .iter()
            .position(|item| item.layout == layout && item.line == wanted.min(item.limit))
        {
            let item = self.cache.remove(index).unwrap();
            draw_snapshot(dc, area, item.bitmap);
            let limit = item.limit.saturating_mul(LINE_UNIT);
            self.cache.push_front(item);
            return board::CardScroll {
                offset: offset.min(limit),
                limit,
            };
        }

        if self.renderer.is_null() {
            self.renderer = rich(parent, 0, palette.card, false);
            if self.renderer.is_null() {
                return board::CardScroll::default();
            }
            let style = GetWindowLongW(self.renderer, GWL_STYLE) as u32 & !WS_VSCROLL;
            SetWindowLongW(self.renderer, GWL_STYLE, style as i32);
        }
        let view = self.renderer;
        if self.loaded != Some(layout) {
            SetWindowPos(
                view,
                null_mut(),
                0,
                0,
                width,
                height,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED,
            );
            SendMessageW(view, EM_SETBKGNDCOLOR, 0, palette.card as isize);
            SendMessageW(view, WM_USER + 225, zoom.max(10) as usize, 100);
            stream_rtf(
                view,
                &markdown::note_preview(
                    note,
                    "_This note is empty._",
                    [palette.ink, palette.accent, palette.muted],
                ),
            );
            let content = rect(0, 0, (width - 8 * dpi / 96).max(1), height);
            SendMessageW(view, EM_SETRECT, 0, &content as *const RECT as isize);
            self.loaded = Some(layout);
        }
        let lines = SendMessageW(view, EM_GETLINECOUNT, 0, 0).max(1) as i32;
        let first = SendMessageW(view, EM_GETFIRSTVISIBLELINE, 0, 0) as i32;
        SendMessageW(view, EM_LINESCROLL, 0, (wanted - first) as isize);
        let first = SendMessageW(view, EM_GETFIRSTVISIBLELINE, 0, 0).max(0) as i32;
        let bottom = POINT {
            x: 1,
            y: height - 1,
        };
        let last_char = SendMessageW(view, EM_CHARFROMPOS, 0, &bottom as *const POINT as isize);
        let last = SendMessageW(view, WM_USER + 54, 0, last_char).max(0) as i32;
        let limit = (lines - (last - first + 1).max(1)).max(first);
        let pixels = width as usize * height as usize;
        let bitmap = if pixels <= MAX_CACHED_PIXELS {
            CreateCompatibleBitmap(dc, width, height)
        } else {
            null_mut()
        };
        let buffer = if bitmap.is_null() {
            null_mut()
        } else {
            CreateCompatibleDC(dc)
        };
        if !buffer.is_null() {
            let old = SelectObject(buffer, bitmap);
            print_view(view, buffer, rect(0, 0, width, height), palette.card);
            SelectObject(buffer, old);
            DeleteDC(buffer);
            draw_snapshot(dc, area, bitmap);
            while self.pixels + pixels > MAX_CACHED_PIXELS {
                let Some(old) = self.cache.pop_back() else {
                    break;
                };
                self.pixels -= old.layout.width as usize * old.layout.height as usize;
            }
            self.cache.push_front(Snapshot {
                layout,
                line: wanted.min(limit),
                limit,
                bitmap,
            });
            self.pixels += pixels;
        } else {
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            print_view(view, dc, area, palette.card);
        }
        let limit = limit.saturating_mul(LINE_UNIT);
        board::CardScroll {
            offset: offset.min(limit),
            limit,
        }
    }
}

unsafe fn print_view(view: HWND, dc: HDC, area: RECT, background: u32) {
    let saved = SaveDC(dc);
    fill(dc, area, background);
    IntersectClipRect(dc, area.left, area.top, area.right, area.bottom);
    let mut origin = POINT::default();
    GetViewportOrgEx(dc, &mut origin);
    SetViewportOrgEx(dc, origin.x + area.left, origin.y + area.top, null_mut());
    SendMessageW(
        view,
        WM_PRINTCLIENT,
        dc as usize,
        (PRF_CLIENT | PRF_ERASEBKGND) as isize,
    );
    RestoreDC(dc, saved);
}

unsafe fn draw_snapshot(dc: HDC, area: RECT, bitmap: HBITMAP) {
    let source = CreateCompatibleDC(dc);
    if source.is_null() {
        return;
    }
    let old = SelectObject(source, bitmap);
    BitBlt(
        dc,
        area.left,
        area.top,
        area.right - area.left,
        area.bottom - area.top,
        source,
        0,
        0,
        SRCCOPY,
    );
    SelectObject(source, old);
    DeleteDC(source);
}

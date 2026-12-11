use super::*;
use std::cell::Cell;

const SYNC: u32 = WM_APP + 20;
const SOURCE_SUBCLASS: usize = 51;

struct Scrollbar {
    source: HWND,
    is_list: bool,
    drag: Cell<Option<i32>>,
}

pub(super) unsafe fn attach(parent: HWND, source: HWND, is_list: bool) -> HWND {
    let window = control(parent, "STATIC", "", 0, WS_CLIPSIBLINGS);
    if window.is_null() {
        return window;
    }
    let state = Box::into_raw(Box::new(Scrollbar {
        source,
        is_list,
        drag: Cell::new(None),
    }));
    if SetWindowSubclass(window, Some(paint_scrollbar), 1, state as usize) == 0 {
        drop(Box::from_raw(state));
        DestroyWindow(window);
        return null_mut();
    }
    if SetWindowSubclass(
        source,
        Some(observe_source),
        SOURCE_SUBCLASS,
        window as usize,
    ) == 0
    {
        DestroyWindow(window);
        return null_mut();
    }
    window
}

pub(super) unsafe fn sync(window: HWND) {
    if !window.is_null() {
        SendMessageW(window, SYNC, 0, 0);
    }
}

unsafe extern "system" fn observe_source(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    bar: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(hwnd, Some(observe_source), id);
    }
    let result = DefSubclassProc(hwnd, msg, w, l);
    if msg == WM_PAINT && GetDlgCtrlID(hwnd) == i32::from(EDITOR) {
        let gutter = GetDlgItem(GetParent(hwnd), i32::from(LINE_NUMBER_GUTTER));
        if IsWindowVisible(gutter) != 0 {
            InvalidateRect(gutter, null(), 0);
        }
    }
    if matches!(
        msg,
        WM_PAINT
            | WM_VSCROLL
            | WM_MOUSEWHEEL
            | WM_WINDOWPOSCHANGED
            | WM_SHOWWINDOW
            | WM_KEYDOWN
            | WM_CHAR
            | WM_SETTEXT
            | EM_REPLACESEL
            | LB_RESETCONTENT
            | LB_SETTOPINDEX
            | LB_SETCURSEL
    ) || msg == WM_USER + 73
        || msg == WM_USER + 222
    {
        PostMessageW(bar as HWND, SYNC, 0, 0);
    }
    result
}

unsafe fn native_bounds(source: HWND) -> Option<RECT> {
    if GetWindowLongW(source, GWL_STYLE) as u32 & WS_VISIBLE == 0 {
        return None;
    }
    let mut info = SCROLLBARINFO {
        cbSize: size_of::<SCROLLBARINFO>() as u32,
        ..Default::default()
    };
    if GetScrollBarInfo(source, OBJID_VSCROLL, &mut info) == 0
        || info.rgstate[0] & 0x8000 != 0
        || info.rcScrollBar.right <= info.rcScrollBar.left
    {
        return None;
    }
    Some(info.rcScrollBar)
}

struct Track {
    top: i32,
    travel: i32,
    size: i32,
    position: i32,
    min: i32,
    max: i32,
}

impl Track {
    fn from_info(height: i32, dpi: i32, info: SCROLLINFO) -> Option<Self> {
        let count = i64::from(info.nMax) - i64::from(info.nMin) + 1;
        let page = i64::from(info.nPage);
        let max = info.nMax - (info.nPage as i32 - 1).max(0);
        let top = (3 * dpi / 96).max(2);
        let available = height - 2 * top;
        if max <= info.nMin || available < 8 || count <= 0 {
            return None;
        }
        let size = ((i64::from(available) * page / count) as i32)
            .clamp((21 * dpi / 96).min(available), available);
        Some(Self {
            top,
            travel: available - size,
            size,
            position: info.nPos,
            min: info.nMin,
            max,
        })
    }

    fn thumb(&self) -> i32 {
        self.top
            + (i64::from(self.travel)
                * i64::from(self.position.clamp(self.min, self.max) - self.min)
                / i64::from(self.max - self.min)) as i32
    }

    fn position_at(&self, y: i32, grab: i32) -> i32 {
        if self.travel == 0 {
            return self.position;
        }
        let progress = (y - grab - self.top).clamp(0, self.travel);
        self.min
            + ((i64::from(progress) * i64::from(self.max - self.min) + i64::from(self.travel / 2))
                / i64::from(self.travel)) as i32
    }
}

unsafe fn track(window: HWND, bar: &Scrollbar) -> Option<Track> {
    let mut info = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_ALL,
        ..Default::default()
    };
    let mut bounds = RECT::default();
    GetClientRect(window, &mut bounds);
    if bar.is_list && GetScrollInfo(bar.source, SB_VERT, &mut info) == 0 {
        return None;
    }
    if !bar.is_list {
        let mut viewport = RECT::default();
        GetClientRect(bar.source, &mut viewport);
        let bottom = POINT {
            x: 1,
            y: (viewport.bottom - 2).max(0),
        };
        let last_char = SendMessageW(
            bar.source,
            EM_CHARFROMPOS,
            0,
            &bottom as *const POINT as isize,
        );
        let last = SendMessageW(bar.source, WM_USER + 54, 0, last_char).max(0) as i32;
        let first = SendMessageW(bar.source, EM_GETFIRSTVISIBLELINE, 0, 0).max(0) as i32;
        let count = SendMessageW(bar.source, EM_GETLINECOUNT, 0, 0).max(1) as i32;
        info.nMax = count - 1;
        info.nPage = (last - first + 1).max(1) as u32;
        info.nPos = first;
    }
    Track::from_info(bounds.bottom, GetDpiForWindow(window).max(96) as i32, info)
}

unsafe fn scroll_to(bar: &Scrollbar, position: i32) {
    if bar.is_list {
        SendMessageW(bar.source, LB_SETTOPINDEX, position.max(0) as usize, 0);
    } else {
        let first = SendMessageW(bar.source, EM_GETFIRSTVISIBLELINE, 0, 0);
        SendMessageW(bar.source, EM_LINESCROLL, 0, position as isize - first);
    }
}

unsafe fn draw(window: HWND, dc: HDC, bar: &Scrollbar) {
    let colors = theme::colors();
    let mut bounds = RECT::default();
    GetClientRect(window, &mut bounds);
    let background = if bar.is_list {
        colors.side
    } else if GetDlgCtrlID(bar.source) == i32::from(CARD_EDIT) {
        colors.card
    } else {
        colors.field
    };
    fill(dc, bounds, background);
    let Some(track) = track(window, bar) else {
        return;
    };
    let width = (bounds.right * 2 / 5).max(4);
    let left = (bounds.right - width) / 2;
    rounded(
        dc,
        rect(left, track.top, width, track.travel + track.size),
        width,
        colors.border,
        colors.border,
    );
    let color = if bar.drag.get().is_some() {
        colors.accent
    } else {
        colors.muted
    };
    rounded(
        dc,
        rect(left, track.thumb(), width, track.size),
        width,
        color,
        color,
    );
}

unsafe extern "system" fn paint_scrollbar(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    let bar = &*(data as *const Scrollbar);
    match msg {
        WM_NCHITTEST => HTCLIENT as isize,
        SYNC => {
            if let Some(mut rect) = native_bounds(bar.source) {
                let parent = GetParent(hwnd);
                MapWindowPoints(null_mut(), parent, (&mut rect as *mut RECT).cast(), 2);
                let mut current = RECT::default();
                GetWindowRect(hwnd, &mut current);
                MapWindowPoints(null_mut(), parent, (&mut current as *mut RECT).cast(), 2);
                if current.left != rect.left
                    || current.top != rect.top
                    || current.right != rect.right
                    || current.bottom != rect.bottom
                    || GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_VISIBLE == 0
                {
                    SetWindowPos(
                        hwnd,
                        HWND_TOP,
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_SHOWWINDOW | SWP_NOACTIVATE,
                    );
                }
                InvalidateRect(hwnd, null(), 0);
            } else if GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_VISIBLE != 0 {
                ShowWindow(hwnd, SW_HIDE);
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            draw(hwnd, dc, bar);
            EndPaint(hwnd, &ps);
            0
        }
        WM_PRINTCLIENT => {
            draw(hwnd, w as HDC, bar);
            0
        }
        WM_LBUTTONDOWN => {
            if let Some(track) = track(hwnd, bar) {
                let y = point(l).y;
                let grab = if (track.thumb()..track.thumb() + track.size).contains(&y) {
                    y - track.thumb()
                } else {
                    track.size / 2
                };
                bar.drag.set(Some(grab));
                SetCapture(hwnd);
                scroll_to(bar, track.position_at(y, grab));
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_MOUSEMOVE => {
            if let Some(grab) = bar.drag.get()
                && let Some(track) = track(hwnd, bar)
            {
                scroll_to(bar, track.position_at(point(l).y, grab));
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            bar.drag.set(None);
            if msg == WM_LBUTTONUP {
                ReleaseCapture();
            }
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_MOUSEWHEEL => SendMessageW(bar.source, msg, w, l),
        WM_NCDESTROY => {
            RemoveWindowSubclass(bar.source, Some(observe_source), SOURCE_SUBCLASS);
            RemoveWindowSubclass(hwnd, Some(paint_scrollbar), id);
            drop(Box::from_raw(data as *mut Scrollbar));
            DefSubclassProc(hwnd, msg, w, l)
        }
        _ => DefSubclassProc(hwnd, msg, w, l),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_the_editor_thumb_reaches_the_native_scroll_range() {
        unsafe {
            assert!(!LoadLibraryW(wide("Msftedit.dll").as_ptr()).is_null());
            let parent = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                null(),
                WS_OVERLAPPED,
                -12000,
                -12000,
                520,
                400,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            assert!(!parent.is_null());
            let editor = rich(parent, 1, theme::Palette::DARK.field, true);
            let overlay = attach(parent, editor, false);
            assert!(!overlay.is_null());
            place(editor, rect(0, 0, 490, 300), true);
            let format = rect(0, 0, 465, 300);
            SendMessageW(editor, EM_SETRECT, 0, &format as *const RECT as isize);
            set_editor_text(editor, &"A line to scroll past.\n".repeat(160));
            sync(overlay);
            let scrollbar = Scrollbar {
                source: editor,
                is_list: false,
                drag: Cell::new(None),
            };
            let original = track(overlay, &scrollbar).expect("expected a drawn editor scrollbar");
            let high = original.position_at(original.top + original.travel, 0);
            scroll_to(&scrollbar, high);
            let end = track(overlay, &scrollbar).unwrap();
            assert!(
                end.position > end.max * 9 / 10,
                "scroll ended at {} of {}",
                end.position,
                end.max
            );
            DestroyWindow(parent);
        }
    }
}

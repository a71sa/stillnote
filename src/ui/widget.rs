use super::*;
use paint::{Icon, logo, panel_button, panel_label};

const CLASS: &str = "StillNotes.DesktopWidget";
const STYLE: u32 = WS_POPUP | WS_CLIPCHILDREN;
const EX_STYLE: u32 = WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
const WIDTH: i32 = 322;
const HEIGHT: i32 = 108;
const ACTIONS: [(u16, &str, i32, Icon); 3] = [
    (QUICK_CAPTURE, "Quick capture", 130, Icon::Bolt),
    (OPEN_INBOX, "Inbox", 74, Icon::Folder),
    (SHOW, "Open", 74, Icon::Sidebar),
];

pub(super) unsafe fn create(main: HWND, position: Option<[i32; 2]>) -> HWND {
    let instance = GetModuleHandleW(null());
    let class = wide(CLASS);
    let wc = WNDCLASSW {
        lpfnWndProc: Some(widget_proc),
        hInstance: instance,
        hIcon: LoadIconW(instance, std::ptr::without_provenance::<u16>(1)),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: class.as_ptr(),
        ..Default::default()
    };
    if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
        return null_mut();
    }
    let monitor = position.map_or_else(
        || MonitorFromWindow(main, MONITOR_DEFAULTTONEAREST),
        |[x, y]| MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST),
    );
    let mut monitor_info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(monitor, &mut monitor_info) == 0 {
        return null_mut();
    }
    let work = monitor_info.rcWork;
    let widget = CreateWindowExW(
        EX_STYLE,
        class.as_ptr(),
        wide("Still Notes").as_ptr(),
        STYLE,
        work.left,
        work.top,
        WIDTH,
        HEIGHT,
        null_mut(),
        null_mut(),
        instance,
        main.cast(),
    );
    if widget.is_null() {
        return widget;
    }
    let dpi = GetDpiForWindow(widget).max(96);
    let s = |px| px * dpi as i32 / 96;
    let (width, height) = (s(WIDTH), s(HEIGHT));
    let [x, y] = position.unwrap_or([work.right - width - s(16), work.bottom - height - s(16)]);
    SetWindowPos(
        widget,
        null_mut(),
        x.clamp(work.left, (work.right - width).max(work.left)),
        y.clamp(work.top, (work.bottom - height).max(work.top)),
        width,
        height,
        SWP_NOACTIVATE | SWP_NOZORDER,
    );
    widget
}

pub(super) unsafe fn position(window: HWND) -> Option<[i32; 2]> {
    let mut bounds = RECT::default();
    (GetWindowRect(window, &mut bounds) != 0).then_some([bounds.left, bounds.top])
}

unsafe fn layout(hwnd: HWND, dpi: i32) {
    let px = |n| n * dpi / 96;
    let mut x = 14;
    for (id, _, width, _) in ACTIONS {
        place(
            GetDlgItem(hwnd, i32::from(id)),
            rect(px(x), px(59), px(width), px(35)),
            true,
        );
        x += width + 8;
    }
    place(
        GetDlgItem(hwnd, i32::from(HIDE_WIDGET)),
        rect(px(WIDTH - 42), px(13), px(28), px(28)),
        true,
    );
}

unsafe fn paint_panel(hwnd: HWND, dc: HDC) {
    let c = theme::colors();
    let s = |n| n * GetDpiForWindow(hwnd).max(96) as i32 / 96;
    let mut area = RECT::default();
    GetClientRect(hwnd, &mut area);
    fill(dc, area, c.border);
    fill(dc, inset(area, 1, 1), c.paper);
    rounded(
        dc,
        rect(s(14), s(12), s(31), s(31)),
        s(11),
        c.primary,
        c.primary,
    );
    logo(dc, s(20), s(18), s(19), c.on_primary);
    panel_label(
        dc,
        rect(s(54), s(12), s(200), s(31)),
        "Still Notes",
        s(17),
        600,
        c.ink,
        0,
    );
    fill(dc, rect(s(14), s(50), area.right - s(28), 1), c.border);
}

unsafe extern "system" fn widget_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_NCCREATE => {
            let args = &*(l as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, args.lpCreateParams as isize);
            return 1;
        }
        WM_CREATE => {
            for (id, caption) in ACTIONS
                .map(|(id, caption, _, _)| (id, caption))
                .into_iter()
                .chain([(HIDE_WIDGET, "Hide desktop widget")])
            {
                if control(
                    hwnd,
                    "BUTTON",
                    caption,
                    id,
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                )
                .is_null()
                {
                    return -1;
                }
            }
            layout(hwnd, GetDpiForWindow(hwnd).max(96) as i32);
            return 0;
        }
        WM_DPICHANGED => {
            let suggested = &*(l as *const RECT);
            SetWindowPos(
                hwnd,
                null_mut(),
                suggested.left,
                suggested.top,
                WIDTH * i32::from(w as u16) / 96,
                HEIGHT * i32::from(w as u16) / 96,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            layout(hwnd, i32::from(w as u16));
            return 0;
        }
        WM_NCHITTEST => {
            let mut pt = POINT {
                x: i32::from(l as i16),
                y: i32::from((l >> 16) as i16),
            };
            ScreenToClient(hwnd, &mut pt);
            let s = |n| n * GetDpiForWindow(hwnd).max(96) as i32 / 96;
            if pt.y >= 0 && pt.y < s(51) && pt.x >= 0 && pt.x < s(WIDTH - 46) {
                return HTCAPTION as isize;
            }
        }
        WM_NCLBUTTONDOWN if w == HTCAPTION as usize => {
            SendMessageW(hwnd, WM_SYSCOMMAND, (SC_MOVE | HTCAPTION) as usize, l);
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            paint_panel(hwnd, dc);
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_PRINTCLIENT => {
            paint_panel(hwnd, w as HDC);
            return 0;
        }
        WM_DRAWITEM => {
            let item = &*(l as *const DRAWITEMSTRUCT);
            if item.CtlID == u32::from(HIDE_WIDGET) {
                panel_button(hwnd, item, "", Some(Icon::Close), false);
            } else if let Some((id, caption, _, glyph)) = ACTIONS
                .into_iter()
                .find(|(id, _, _, _)| u32::from(*id) == item.CtlID)
            {
                panel_button(hwnd, item, caption, Some(glyph), id == QUICK_CAPTURE);
            }
            return 1;
        }
        WM_EXITSIZEMOVE | WM_CLOSE | WM_COMMAND => {
            let main = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as HWND;
            match msg {
                WM_EXITSIZEMOVE => {
                    PostMessageW(main, WIDGET_MOVED, 0, hwnd as isize);
                }
                WM_CLOSE => {
                    PostMessageW(main, WM_COMMAND, HIDE_WIDGET as usize, 0);
                }
                WM_COMMAND
                    if w as u16 == HIDE_WIDGET
                        || ACTIONS.iter().any(|(id, _, _, _)| *id == w as u16) =>
                {
                    PostMessageW(main, WM_COMMAND, usize::from(w as u16), 0);
                }
                _ => {}
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, w, l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widget_buttons_and_close_forward_to_main_window() {
        unsafe {
            let main = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                null(),
                WS_OVERLAPPED,
                0,
                0,
                100,
                100,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!main.is_null());
            let widget = create(main, None);
            assert!(!widget.is_null());
            let mut header = POINT { x: 5, y: 5 };
            ClientToScreen(widget, &mut header);
            let header_point = i32::from(header.x as u16) | (header.y << 16);
            assert_eq!(
                SendMessageW(widget, WM_NCHITTEST, 0, header_point as isize),
                HTCAPTION as isize
            );
            if let Some(dir) = std::env::var_os("STILL_TEST_RENDER") {
                paint::tests::render_popup(widget, &PathBuf::from(&dir), "widget-light");
                theme::install(
                    widget,
                    theme::Palette::for_theme(store::Theme::Graphite, true),
                    true,
                );
                paint::tests::render_popup(widget, &PathBuf::from(&dir), "widget-graphite");
                theme::clear();
            }
            let mut message = MSG::default();
            for id in ACTIONS
                .map(|(id, _, _, _)| id)
                .into_iter()
                .chain([HIDE_WIDGET])
            {
                let button = GetDlgItem(widget, i32::from(id));
                assert!(!button.is_null());
                SendMessageW(button, BM_CLICK, 0, 0);
                assert_ne!(
                    PeekMessageW(&mut message, main, WM_COMMAND, WM_COMMAND, PM_REMOVE),
                    0
                );
                assert_eq!(message.wParam, usize::from(id));
            }
            SendMessageW(widget, WM_CLOSE, 0, 0);
            assert_ne!(
                PeekMessageW(&mut message, main, WM_COMMAND, WM_COMMAND, PM_REMOVE),
                0
            );
            assert_eq!(message.wParam, usize::from(HIDE_WIDGET));
            DestroyWindow(widget);
            DestroyWindow(main);
        }
    }
}

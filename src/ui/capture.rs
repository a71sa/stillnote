use super::*;
use paint::{Icon, icon, panel_button, panel_label};

const TEXT: u16 = 311;
const PRIVATE: u16 = 312;
const LIMIT: usize = 4096;
const WIDTH: i32 = 440;
const HEIGHT: i32 = 200;

struct Capture {
    text: String,
    private: bool,
    reveal: bool,
    dark: bool,
    edit_font: HFONT,
}

impl App {
    pub(super) unsafe fn quick_capture(&mut self) {
        let mut data = Capture {
            text: String::new(),
            private: false,
            reveal: false,
            dark: self.dark,
            edit_font: null_mut(),
        };
        loop {
            if organize::run_dialog(
                self.hwnd,
                220,
                100,
                &mut data as *mut _ as isize,
                Some(capture_proc),
            ) != IDOK as isize
            {
                return;
            }
            match self.save_capture(&data.text, data.private) {
                Ok(()) => return,
                Err(error) => {
                    message(
                        self.hwnd,
                        &format!("Could not save the capture.\n\n{error}"),
                        MB_ICONERROR,
                    );
                }
            }
        }
    }

    pub(super) unsafe fn save_capture(&mut self, text: &str, private: bool) -> std::io::Result<()> {
        let encrypted = private
            .then(|| crate::private_note::protect(text))
            .transpose()?;
        self.sync_editor();
        let active = self.library.active;
        let entry = self.library.create(Kind::Note);
        entry.inbox = true;
        if let Some(encrypted) = encrypted {
            entry.title = "Private capture".into();
            entry.private = Some(encrypted);
        } else {
            entry.body = text.to_owned();
        }
        self.library.active = active;
        if let Err(error) = self.library.save() {
            self.library.entries.pop();
            return Err(error);
        }
        self.notice = "Saved to Inbox".into();
        self.rebuild_list();
        self.refresh();
        Ok(())
    }

    pub(super) fn is_private_note(&self) -> bool {
        self.library
            .current()
            .is_some_and(|entry| entry.private.is_some())
    }

    pub(super) unsafe fn reveal_capture(&self) {
        let Some(blob) = self
            .library
            .current()
            .and_then(|entry| entry.private.as_deref())
        else {
            return;
        };
        match crate::private_note::reveal(blob) {
            Ok(text) => {
                let mut data = Capture {
                    text,
                    private: false,
                    reveal: true,
                    dark: self.dark,
                    edit_font: null_mut(),
                };
                organize::run_dialog(
                    self.hwnd,
                    220,
                    100,
                    &mut data as *mut _ as isize,
                    Some(capture_proc),
                );
            }
            Err(error) => {
                message(
                    self.hwnd,
                    &format!("Windows could not decrypt this capture.\n\n{error}"),
                    MB_ICONERROR,
                );
            }
        }
    }
}

unsafe fn size_dialog(hwnd: HWND) {
    let dpi = GetDpiForWindow(hwnd).max(96);
    let style = GetWindowLongW(hwnd, GWL_STYLE) as u32 | WS_CLIPCHILDREN;
    SetWindowLongW(hwnd, GWL_STYLE, style as i32);
    let mut bounds = rect(0, 0, WIDTH * dpi as i32 / 96, HEIGHT * dpi as i32 / 96);
    AdjustWindowRectExForDpi(
        &mut bounds,
        style,
        0,
        GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
        dpi,
    );
    let mut current = RECT::default();
    GetWindowRect(hwnd, &mut current);
    let (width, height) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
    SetWindowPos(
        hwnd,
        null_mut(),
        (current.left + current.right - width) / 2,
        (current.top + current.bottom - height) / 2,
        width,
        height,
        SWP_NOACTIVATE | SWP_NOZORDER,
    );
}

unsafe fn layout(hwnd: HWND, update_font: bool) {
    let edit = GetDlgItem(hwnd, i32::from(TEXT));
    if edit.is_null() {
        return;
    }
    let data = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Capture;
    let reveal = (*data).reveal;
    let mut area = RECT::default();
    GetClientRect(hwnd, &mut area);
    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
    let s = |n| n * dpi / 96;
    if update_font {
        let new_font = font(s(17), 400, "Segoe UI");
        SendMessageW(edit, WM_SETFONT, new_font as usize, 1);
        if !(*data).edit_font.is_null() {
            DeleteObject((*data).edit_font);
        }
        (*data).edit_font = new_font;
    }
    let footer = area.bottom - s(57);
    place(edit, rect(s(31), s(83), area.right - s(62), s(25)), true);
    place(
        GetDlgItem(hwnd, IDOK),
        rect(area.right - s(156), footer, s(136), s(37)),
        true,
    );
    if !reveal {
        place(
            GetDlgItem(hwnd, i32::from(PRIVATE)),
            rect(s(20), footer, s(135), s(37)),
            true,
        );
    }
}

unsafe fn paint_panel(hwnd: HWND, dc: HDC, reveal: bool) {
    let c = theme::colors();
    let s = |n| n * GetDpiForWindow(hwnd).max(96) as i32 / 96;
    let mut area = RECT::default();
    GetClientRect(hwnd, &mut area);
    fill(dc, area, c.paper);
    rounded(
        dc,
        rect(s(20), s(16), s(38), s(38)),
        s(12),
        c.selected,
        c.selected,
    );
    icon(
        dc,
        if reveal { Icon::Lock } else { Icon::Bolt },
        s(28),
        s(24),
        s(22),
        c.accent,
    );
    let (title, detail) = if reveal {
        ("Private capture", "Select the text to copy it")
    } else {
        ("Quick capture", "Press Enter to save to Inbox")
    };
    panel_label(
        dc,
        rect(s(69), s(12), area.right - s(89), s(28)),
        title,
        s(21),
        600,
        c.ink,
        DT_END_ELLIPSIS,
    );
    panel_label(
        dc,
        rect(s(69), s(37), area.right - s(89), s(22)),
        detail,
        s(13),
        400,
        c.muted,
        DT_END_ELLIPSIS,
    );
    rounded(
        dc,
        rect(s(20), s(74), area.right - s(40), s(43)),
        s(12),
        c.field,
        c.border,
    );
    fill(
        dc,
        rect(s(20), area.bottom - s(69), area.right - s(40), 1),
        c.border,
    );
}

unsafe fn update_privacy(hwnd: HWND, private: bool) {
    let edit = GetDlgItem(hwnd, i32::from(TEXT));
    let button = GetDlgItem(hwnd, i32::from(PRIVATE));
    SendMessageW(
        edit,
        EM_SETPASSWORDCHAR,
        if private { '●' as usize } else { 0 },
        0,
    );
    set_text(button, if private { "Private on" } else { "Private off" });
    InvalidateRect(button, null(), 0);
    InvalidateRect(edit, null(), 1);
}

unsafe extern "system" fn capture_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
    if msg == WM_INITDIALOG {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, l);
        let data = &*(l as *const Capture);
        set_text(hwnd, "Still Notes");
        theme::apply_frame(hwnd, theme::colors(), data.dark);
        size_dialog(hwnd);
        let mut style = WS_TABSTOP | ES_AUTOHSCROLL as u32;
        if data.reveal {
            style |= ES_READONLY as u32;
        }
        if data.private {
            style |= ES_PASSWORD as u32;
        }
        let edit = control(hwnd, "EDIT", &data.text, TEXT, style);
        if !data.reveal {
            SendMessageW(
                edit,
                EM_SETCUEBANNER,
                1,
                wide("Type or paste a note…").as_ptr() as isize,
            );
            control(
                hwnd,
                "BUTTON",
                "",
                PRIVATE,
                WS_TABSTOP | BS_OWNERDRAW as u32,
            );
            update_privacy(hwnd, data.private);
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        control(
            hwnd,
            "BUTTON",
            if data.reveal {
                "Close"
            } else {
                "Save to Inbox"
            },
            IDOK as u16,
            WS_TABSTOP | BS_OWNERDRAW as u32,
        );
        layout(hwnd, true);
        SendMessageW(edit, EM_SETLIMITTEXT, LIMIT, 0);
        SendMessageW(edit, EM_SETSEL, -1isize as usize, -1);
        SendMessageW(hwnd, DM_SETDEFID, IDOK as usize, 0);
        SetForegroundWindow(hwnd);
        SetFocus(edit);
        return 0;
    }

    let data = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Capture;
    if data.is_null() {
        return 0;
    }
    match msg {
        WM_SIZE => {
            layout(hwnd, false);
            0
        }
        WM_DPICHANGED => {
            layout(hwnd, true);
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            paint_panel(hwnd, dc, (*data).reveal);
            EndPaint(hwnd, &ps);
            1
        }
        WM_PRINTCLIENT => {
            paint_panel(hwnd, w as HDC, (*data).reveal);
            1
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC if GetDlgCtrlID(l as HWND) == i32::from(TEXT) => {
            theme::control_color(WM_CTLCOLOREDIT, w as HDC, l as HWND, 0).unwrap_or_default()
        }
        WM_DRAWITEM => {
            let item = &*(l as *const DRAWITEMSTRUCT);
            if item.CtlID == u32::from(PRIVATE) {
                let caption = if (*data).private {
                    "Private on"
                } else {
                    "Private off"
                };
                panel_button(hwnd, item, caption, Some(Icon::Lock), (*data).private);
            } else if item.CtlID == IDOK as u32 {
                let caption = if (*data).reveal {
                    "Close"
                } else {
                    "Save to Inbox"
                };
                panel_button(hwnd, item, caption, None, true);
            }
            1
        }
        WM_COMMAND if w as u16 == PRIVATE => {
            (*data).private = !(*data).private;
            update_privacy(hwnd, (*data).private);
            SetFocus(GetDlgItem(hwnd, i32::from(TEXT)));
            1
        }
        WM_COMMAND if w as u16 == IDOK as u16 => {
            if !(*data).reveal {
                let edit = GetDlgItem(hwnd, i32::from(TEXT));
                let text = get_text(edit);
                if text.trim().is_empty() {
                    SetFocus(edit);
                    return 1;
                }
                (*data).text = text;
                set_text(edit, "");
            }
            EndDialog(hwnd, IDOK as isize);
            1
        }
        WM_CLOSE => {
            EndDialog(hwnd, IDCANCEL as isize);
            1
        }
        WM_COMMAND if w as u16 == IDCANCEL as u16 => {
            EndDialog(hwnd, IDCANCEL as isize);
            1
        }
        WM_NCDESTROY => {
            if !(*data).edit_font.is_null() {
                DeleteObject((*data).edit_font);
                (*data).edit_font = null_mut();
            }
            0
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_keeps_keyboard_submit_and_private_mask() {
        unsafe extern "system" fn exercise(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
            let result = capture_proc(hwnd, msg, w, l);
            if msg == WM_INITDIALOG {
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    -16000,
                    -16000,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
                let edit = GetDlgItem(hwnd, i32::from(TEXT));
                let private = GetDlgItem(hwnd, i32::from(PRIVATE));
                set_text(edit, "یادداشت · example.com");
                if let Some(dir) = std::env::var_os("STILL_TEST_RENDER") {
                    paint::tests::render_popup(hwnd, &PathBuf::from(&dir), "capture-light");
                    theme::install(
                        hwnd,
                        theme::Palette::for_theme(store::Theme::Graphite, true),
                        true,
                    );
                    paint::tests::render_popup(hwnd, &PathBuf::from(&dir), "capture-graphite");
                }
                SendMessageW(private, BM_CLICK, 0, 0);
                assert_ne!(SendMessageW(edit, EM_GETPASSWORDCHAR, 0, 0), 0);
                PostMessageW(edit, WM_KEYDOWN, VK_RETURN as usize, 0);
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            result
        }
        unsafe {
            let mut data = Capture {
                text: String::new(),
                private: false,
                reveal: false,
                dark: false,
                edit_font: null_mut(),
            };
            theme::install(
                null_mut(),
                theme::Palette::for_theme(store::Theme::Light, false),
                false,
            );
            assert_eq!(
                organize::run_dialog(
                    null_mut(),
                    220,
                    100,
                    &mut data as *mut _ as isize,
                    Some(exercise)
                ),
                IDOK as isize
            );
            assert!(data.private);
            assert_eq!(data.text, "یادداشت · example.com");
            theme::clear();
        }
    }
}

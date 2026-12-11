use super::*;
use crate::password_note::Session;
use zeroize::Zeroizing;

const FIELD: u16 = 390;
const CONFIRM: u16 = 391;
const PASSWORD_LIMIT: usize = 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    SetPassword,
    Unlock,
    Edit,
}

struct Dialog {
    form: Form,
    dark: bool,
    value: Zeroizing<String>,
    font: HFONT,
}

impl App {
    pub(super) unsafe fn password_note(&mut self, create: bool) {
        let existing = if create {
            None
        } else {
            let Some(entry) = self.library.current().filter(|entry| entry.has_password()) else {
                return;
            };
            Some(entry)
        };
        let (session, mut body) = loop {
            let form = if create {
                Form::SetPassword
            } else {
                Form::Unlock
            };
            let mut password = Zeroizing::new(String::new());
            if !edit_dialog(self.hwnd, self.dark, form, &mut password) {
                return;
            }
            let result = match existing {
                Some(entry) => Session::unlock(&password, entry.private.as_deref().unwrap()),
                None => {
                    Session::new(&password).map(|session| (session, Zeroizing::new(String::new())))
                }
            };
            match result {
                Ok(unlocked) => break unlocked,
                Err(error) => message(self.hwnd, &error.to_string(), MB_ICONERROR),
            };
        };
        while edit_dialog(self.hwnd, self.dark, Form::Edit, &mut body) {
            match session
                .seal(&body)
                .and_then(|blob| self.save_password_note(create, blob))
            {
                Ok(()) => return,
                Err(error) => {
                    message(
                        self.hwnd,
                        &format!("Could not save the password-protected note.\n\n{error}"),
                        MB_ICONERROR,
                    );
                }
            }
        }
    }

    unsafe fn save_password_note(&mut self, create: bool, blob: Vec<u8>) -> std::io::Result<()> {
        self.sync_editor();
        if create {
            let previous = self.library.active;
            let group = self.selected_group().map(|group| group.id);
            let inbox = self.library.group_filter == store::GroupFilter::Inbox;
            let entry = self.library.create(Kind::Note);
            entry.title = "Password-protected note".into();
            entry.group = group;
            entry.inbox = inbox;
            entry.private = Some(blob);
            if let Err(error) = self.library.save() {
                self.library.entries.pop();
                self.library.active = previous;
                return Err(error);
            }
            self.gallery = false;
            self.linking_note = false;
            self.narrow_library = false;
            set_text(self.search, "");
            self.load_entry(true);
        } else {
            let entry = self.library.current_mut().unwrap();
            let previous = entry.private.replace(blob);
            let modified = std::mem::replace(&mut entry.modified, store::now());
            if let Err(error) = self.library.save() {
                let entry = self.library.current_mut().unwrap();
                entry.private = previous;
                entry.modified = modified;
                return Err(error);
            }
        }
        self.notice = "Saved and locked".into();
        self.rebuild_list();
        self.refresh();
        Ok(())
    }
}

unsafe fn edit_dialog(parent: HWND, dark: bool, form: Form, value: &mut Zeroizing<String>) -> bool {
    let mut data = Dialog {
        form,
        dark,
        value: std::mem::take(value),
        font: null_mut(),
    };
    let (width, height) = match form {
        Form::SetPassword => (235, 112),
        Form::Unlock => (235, 91),
        Form::Edit => (340, 225),
    };
    let result = organize::run_dialog(
        parent,
        width,
        height,
        &mut data as *mut _ as isize,
        Some(dialog_proc),
    );
    *value = data.value;
    result == IDOK as isize
}

unsafe fn read_secret(hwnd: HWND) -> Zeroizing<String> {
    let length = GetWindowTextLengthW(hwnd);
    let mut units = Zeroizing::new(vec![0u16; length as usize + 1]);
    let written = GetWindowTextW(hwnd, units.as_mut_ptr(), length + 1);
    Zeroizing::new(String::from_utf16_lossy(&units[..written as usize]))
}

unsafe fn init_dialog(hwnd: HWND, data: &mut Dialog) -> bool {
    let form = data.form;
    let (title, heading, action) = match form {
        Form::SetPassword => (
            "New password-protected note",
            "Choose and confirm a password.",
            "Continue",
        ),
        Form::Unlock => ("Unlock note", "Enter the password for this note.", "Unlock"),
        Form::Edit => (
            "Password-protected note",
            "Closing this editor locks the note.",
            "Save and lock",
        ),
    };
    set_text(hwnd, title);
    theme::apply_frame(hwnd, theme::colors(), data.dark);
    let mut area = RECT::default();
    GetClientRect(hwnd, &mut area);
    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
    let px = |size| size * dpi / 96;
    data.font = font(px(16), 400, "Segoe UI");
    let width = area.right - px(40);
    let footer = area.bottom - px(52);
    let label = control(hwnd, "STATIC", heading, 0, 0);
    SendMessageW(label, WM_SETFONT, data.font as usize, 0);
    place(label, rect(px(20), px(16), width, px(26)), true);
    let is_body = form == Form::Edit;
    let style = WS_TABSTOP
        | if is_body {
            WS_VSCROLL | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32
        } else {
            (ES_PASSWORD | ES_AUTOHSCROLL) as u32
        };
    let field = control(hwnd, "EDIT", "", FIELD, style | WS_BORDER);
    if field.is_null() {
        return false;
    }
    SendMessageW(field, WM_SETFONT, data.font as usize, 0);
    SendMessageW(
        field,
        EM_SETLIMITTEXT,
        if is_body { MAX_TEXT } else { PASSWORD_LIMIT },
        0,
    );
    let height = if is_body { footer - px(58) } else { px(29) };
    place(field, rect(px(20), px(44), width, height), true);
    if is_body {
        let text = Zeroizing::new(data.value.replace('\n', "\r\n"));
        let units = Zeroizing::new(wide(&text));
        SendMessageW(field, WM_SETTEXT, 0, units.as_ptr() as isize);
        SendMessageW(field, EM_EMPTYUNDOBUFFER, 0, 0);
    } else {
        SendMessageW(field, EM_SETPASSWORDCHAR, '●' as usize, 0);
        SendMessageW(
            field,
            EM_SETCUEBANNER,
            1,
            wide("Password").as_ptr() as isize,
        );
    }
    if form == Form::SetPassword {
        let confirm = control(
            hwnd,
            "EDIT",
            "",
            CONFIRM,
            WS_BORDER | WS_TABSTOP | (ES_PASSWORD | ES_AUTOHSCROLL) as u32,
        );
        if confirm.is_null() {
            return false;
        }
        SendMessageW(confirm, WM_SETFONT, data.font as usize, 0);
        SendMessageW(confirm, EM_SETLIMITTEXT, PASSWORD_LIMIT, 0);
        SendMessageW(confirm, EM_SETPASSWORDCHAR, '●' as usize, 0);
        SendMessageW(
            confirm,
            EM_SETCUEBANNER,
            1,
            wide("Confirm password").as_ptr() as isize,
        );
        place(confirm, rect(px(20), px(83), width, px(29)), true);
    }
    let cancel = control(
        hwnd,
        "BUTTON",
        "Cancel",
        IDCANCEL as u16,
        WS_TABSTOP | BS_OWNERDRAW as u32,
    );
    let ok = control(
        hwnd,
        "BUTTON",
        action,
        IDOK as u16,
        WS_TABSTOP | BS_OWNERDRAW as u32,
    );
    if cancel.is_null() || ok.is_null() {
        return false;
    }
    place(
        cancel,
        rect(area.right - px(257), footer, px(89), px(34)),
        true,
    );
    place(
        ok,
        rect(area.right - px(156), footer, px(136), px(34)),
        true,
    );
    SendMessageW(hwnd, DM_SETDEFID, IDOK as usize, 0);
    SetFocus(field);
    true
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
    if msg == WM_INITDIALOG {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, l);
        if !init_dialog(hwnd, &mut *(l as *mut Dialog)) {
            EndDialog(hwnd, IDCANCEL as isize);
        }
        return 0;
    }
    let data = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Dialog;
    if data.is_null() {
        return 0;
    }
    match msg {
        WM_CTLCOLORSTATIC | WM_CTLCOLORDLG => theme::dialog_color(w as HDC),
        WM_CTLCOLOREDIT => theme::control_color(msg, w as HDC, l as HWND, 0).unwrap_or_default(),
        WM_DRAWITEM => {
            let item = &*(l as *const DRAWITEMSTRUCT);
            let primary = item.CtlID == IDOK as u32;
            paint::panel_button(hwnd, item, &get_text(item.hwndItem), None, primary);
            1
        }
        WM_COMMAND if w as u16 == IDOK as u16 => {
            let field = GetDlgItem(hwnd, i32::from(FIELD));
            let value = read_secret(field);
            let form = (*data).form;
            if form != Form::Edit && value.is_empty() {
                message(hwnd, "Enter a password.", MB_ICONINFORMATION);
                SetFocus(field);
                return 1;
            }
            if form == Form::SetPassword {
                let confirm = GetDlgItem(hwnd, i32::from(CONFIRM));
                if *value != *read_secret(confirm) {
                    message(hwnd, "The passwords do not match.", MB_ICONINFORMATION);
                    SetFocus(confirm);
                    return 1;
                }
            }
            (*data).value = if form == Form::Edit {
                Zeroizing::new(normalized(&value))
            } else {
                value
            };
            EndDialog(hwnd, IDOK as isize);
            1
        }
        WM_CLOSE | WM_COMMAND if msg == WM_CLOSE || w as u16 == IDCANCEL as u16 => {
            EndDialog(hwnd, IDCANCEL as isize);
            1
        }
        WM_DESTROY => {
            for id in [FIELD, CONFIRM] {
                let field = GetDlgItem(hwnd, i32::from(id));
                set_text(field, "");
                SendMessageW(field, EM_EMPTYUNDOBUFFER, 0, 0);
            }
            0
        }
        WM_NCDESTROY => {
            DeleteObject((*data).font);
            0
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_controls_are_masked_and_editor_roundtrips_multiple_lines() {
        unsafe extern "system" fn exercise(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
            let result = dialog_proc(hwnd, msg, w, l);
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
                let data = &*(l as *const Dialog);
                let field = GetDlgItem(hwnd, i32::from(FIELD));
                if data.form == Form::SetPassword {
                    let confirm = GetDlgItem(hwnd, i32::from(CONFIRM));
                    assert_ne!(SendMessageW(field, EM_GETPASSWORDCHAR, 0, 0), 0);
                    assert_ne!(SendMessageW(confirm, EM_GETPASSWORDCHAR, 0, 0), 0);
                    set_text(field, "Password فارسی");
                    set_text(confirm, "Password فارسی");
                } else {
                    assert_eq!(&*read_secret(field), "first\r\n\r\nفارسی");
                    set_text(field, "first\r\n\r\nفارسی 🌱");
                }
                PostMessageW(hwnd, WM_COMMAND, IDOK as usize, 0);
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            result
        }
        unsafe {
            let palette = theme::Palette::for_theme(store::Theme::Graphite, true);
            theme::install(null_mut(), palette, true);
            let mut data = Dialog {
                form: Form::SetPassword,
                dark: true,
                value: Zeroizing::default(),
                font: null_mut(),
            };
            assert_eq!(
                organize::run_dialog(
                    null_mut(),
                    235,
                    112,
                    &mut data as *mut _ as isize,
                    Some(exercise)
                ),
                IDOK as isize
            );
            assert_eq!(&*data.value, "Password فارسی");
            data.form = Form::Edit;
            data.value = Zeroizing::new("first\n\nفارسی".into());
            assert_eq!(
                organize::run_dialog(
                    null_mut(),
                    340,
                    225,
                    &mut data as *mut _ as isize,
                    Some(exercise)
                ),
                IDOK as isize
            );
            assert_eq!(&*data.value, "first\n\nفارسی 🌱");
            theme::clear();
        }
    }
}

use super::*;
use std::ops::Range;
use windows::Win32::UI::Controls::RichEdit::{
    CHARRANGE, EM_FINDTEXTEXW, EM_GETTEXTLENGTHEX, EM_STOPGROUPTYPING, FINDTEXTEXW,
    GETTEXTLENGTHEX, GTL_NUMCHARS, GTL_PRECISE,
};
use windows::core::PCWSTR;
use windows_sys::Win32::UI::Controls::Dialogs::{FR_DOWN, FR_MATCHCASE, FR_WHOLEWORD};

const QUERY: u16 = 400;
const REPLACEMENT: u16 = 401;
const MATCH_CASE: u16 = 402;
const WHOLE_WORD: u16 = 403;
const PREVIOUS: u16 = 404;
const REPLACE: u16 = 405;
const REPLACE_ALL: u16 = 406;
const STATUS: u16 = 407;
const DIALOG_WIDTH: i16 = 315;
const DIALOG_HEIGHT: i16 = 128;

#[derive(Default)]
pub(super) struct Search {
    query: String,
    replacement: String,
    match_case: bool,
    whole_word: bool,
}

struct Matcher {
    needle: Vec<u16>,
    flags: u32,
}

impl Search {
    fn matcher(&self) -> Option<Matcher> {
        (!self.query.is_empty()).then(|| Matcher {
            needle: wide(&self.query),
            flags: if self.match_case { FR_MATCHCASE } else { 0 }
                | if self.whole_word { FR_WHOLEWORD } else { 0 },
        })
    }
}

impl Matcher {
    unsafe fn search(
        &self,
        editor: HWND,
        from: i32,
        to: i32,
        backwards: bool,
    ) -> Option<Range<i32>> {
        let mut result = FINDTEXTEXW {
            chrg: CHARRANGE {
                cpMin: from,
                cpMax: to,
            },
            lpstrText: PCWSTR(self.needle.as_ptr()),
            chrgText: CHARRANGE {
                cpMin: -1,
                cpMax: -1,
            },
        };
        let flags = self.flags | if backwards { 0 } else { FR_DOWN };
        let found = SendMessageW(
            editor,
            EM_FINDTEXTEXW,
            flags as usize,
            &mut result as *mut _ as isize,
        );
        (found >= 0 && result.chrgText.cpMax > result.chrgText.cpMin)
            .then_some(result.chrgText.cpMin..result.chrgText.cpMax)
    }

    unsafe fn select_match(&self, editor: HWND, backwards: bool) -> Option<bool> {
        let selection = selection(editor);
        let (from, to, wrap) = if backwards {
            (selection.start, 0, length(editor))
        } else {
            (selection.end, -1, 0)
        };
        if let Some(found) = self.search(editor, from, to, backwards) {
            show_match(editor, found);
            Some(false)
        } else {
            let found = self.search(editor, wrap, to, backwards)?;
            show_match(editor, found);
            Some(true)
        }
    }

    unsafe fn replace_all(&self, editor: HWND, replacement: &str) -> Result<usize, &'static str> {
        let Some(first) = self.search(editor, 0, -1, false) else {
            return Ok(0);
        };
        let text: Vec<_> = normalized(&get_text(editor)).encode_utf16().collect();
        let replacement_units: Vec<_> = replacement.encode_utf16().collect();
        let start = first.start;
        let mut end = start as usize;
        let mut found = Some(first);
        let mut output = Vec::new();
        let mut remaining = text.len() as i64;
        let mut count = 0;
        while let Some(range) = found {
            let position = range.start as usize;
            let next = range.end as usize;
            let Some(unchanged) = text.get(end..position) else {
                return Err("The editor could not map a match to the text.");
            };
            if next > text.len() {
                return Err("The editor could not map a match to the text.");
            }
            remaining += replacement_units.len() as i64 - (next - position) as i64;
            if remaining > MAX_TEXT as i64 {
                return Err("The result would exceed the editor’s text limit.");
            }
            output.extend_from_slice(unchanged);
            output.extend_from_slice(&replacement_units);
            end = next;
            count += 1;
            found = self.search(editor, range.end, -1, false);
        }
        let changed =
            String::from_utf16(&output).map_err(|_| "The result contains invalid Unicode.")?;
        replace_range(editor, start..end as i32, &changed);
        show_match(editor, start..start);
        Ok(count)
    }
}

unsafe fn length(editor: HWND) -> i32 {
    let params = GETTEXTLENGTHEX {
        flags: GTL_PRECISE | GTL_NUMCHARS,
        codepage: 1200,
    };
    SendMessageW(editor, EM_GETTEXTLENGTHEX, &params as *const _ as usize, 0).max(0) as i32
}

unsafe fn show_match(editor: HWND, range: Range<i32>) {
    select_text(editor, range);
    SendMessageW(editor, EM_SCROLLCARET, 0, 0);
}

unsafe fn replace_range(editor: HWND, range: Range<i32>, value: &str) {
    SendMessageW(editor, EM_STOPGROUPTYPING, 0, 0);
    replace_text(editor, range, value);
    SendMessageW(editor, EM_STOPGROUPTYPING, 0, 0);
}

fn match_status(result: Option<bool>, backwards: bool) -> &'static str {
    match result {
        None => "No matches",
        Some(false) => "Match selected",
        Some(true) if backwards => "Wrapped to the end",
        Some(true) => "Wrapped to the start",
    }
}

impl App {
    pub(super) fn can_find_in_note(&self) -> bool {
        !self.gallery
            && self
                .library
                .current()
                .is_some_and(|entry| entry.kind == Kind::Note && entry.private.is_none())
    }

    pub(super) unsafe fn find_in_note(&mut self, replace_focus: bool) {
        if !self.can_find_in_note() {
            return;
        }
        self.dismiss_narrow_library();
        self.toggle_preview(false);
        let chosen = selection(self.editor);
        if chosen.end > chosen.start
            && chosen.end - chosen.start <= 1024
            && let Some(range) =
                text_document(self.editor).and_then(|doc| doc.Range(chosen.start, chosen.end).ok())
            && let Ok(text) = range.GetText()
        {
            let query = text.to_string();
            if !query.contains(['\r', '\n', '\0']) {
                self.find.query = query;
            }
        }
        let mut dialog = Dialog {
            editor: self.editor,
            search: std::mem::take(&mut self.find),
            changed: false,
            replace_focus,
            dark: self.dark,
            font: null_mut(),
        };
        organize::run_dialog(
            self.hwnd,
            DIALOG_WIDTH,
            DIALOG_HEIGHT,
            &mut dialog as *mut _ as isize,
            Some(dialog_proc),
        );
        self.find = dialog.search;
        if dialog.changed {
            self.changed(PendingChange::Body);
            self.sync_editor();
        }
        self.focus_document();
    }

    pub(super) unsafe fn repeat_find(&mut self, backwards: bool) {
        let Some(matcher) = self.find.matcher() else {
            self.find_in_note(false);
            return;
        };
        self.dismiss_narrow_library();
        self.toggle_preview(false);
        self.notice = match_status(matcher.select_match(self.editor, backwards), backwards).into();
        self.refresh();
        self.focus_document();
    }
}

struct Dialog {
    editor: HWND,
    search: Search,
    changed: bool,
    replace_focus: bool,
    dark: bool,
    font: HFONT,
}

impl Dialog {
    unsafe fn read(&mut self, hwnd: HWND) {
        self.search.query = get_text(GetDlgItem(hwnd, i32::from(QUERY)));
        self.search.replacement = get_text(GetDlgItem(hwnd, i32::from(REPLACEMENT)));
        self.search.match_case = checked(hwnd, MATCH_CASE);
        self.search.whole_word = checked(hwnd, WHOLE_WORD);
    }

    unsafe fn run(&mut self, command: u16) -> String {
        let Some(matcher) = self.search.matcher() else {
            return "Enter text to find".into();
        };
        match command {
            REPLACE => {
                let chosen = selection(self.editor);
                if chosen.is_empty()
                    || matcher
                        .search(self.editor, chosen.start, chosen.end, false)
                        .as_ref()
                        != Some(&chosen)
                {
                    return match_status(matcher.select_match(self.editor, false), false).into();
                }
                let start = chosen.start;
                let after = start + self.search.replacement.encode_utf16().count() as i32;
                if i64::from(length(self.editor)) - i64::from(chosen.end) + i64::from(after)
                    > MAX_TEXT as i64
                {
                    return "The result would exceed the editor’s text limit.".into();
                }
                replace_range(self.editor, chosen, &self.search.replacement);
                let next = matcher
                    .search(self.editor, after, -1, false)
                    .or_else(|| matcher.search(self.editor, 0, start, false));
                show_match(self.editor, next.unwrap_or(after..after));
                self.changed = true;
                "Replaced 1 match".into()
            }
            REPLACE_ALL => match matcher.replace_all(self.editor, &self.search.replacement) {
                Ok(0) => "No matches".into(),
                Ok(count) => {
                    self.changed = true;
                    format!(
                        "Replaced {count} {}",
                        if count == 1 { "match" } else { "matches" }
                    )
                }
                Err(error) => error.into(),
            },
            _ => {
                let backwards = command == PREVIOUS;
                match_status(matcher.select_match(self.editor, backwards), backwards).into()
            }
        }
    }
}

unsafe fn checked(hwnd: HWND, id: u16) -> bool {
    SendDlgItemMessageW(hwnd, i32::from(id), BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}

unsafe fn init_dialog(hwnd: HWND, data: &mut Dialog) {
    set_text(hwnd, "Find and replace in note");
    theme::apply_frame(hwnd, theme::colors(), data.dark);
    let mut area = RECT::default();
    GetClientRect(hwnd, &mut area);
    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
    let px = |size| size * dpi / 96;
    data.font = font(px(14), 400, "Segoe UI");
    for (id, label, text, top) in [
        (QUERY, "Find what", data.search.query.as_str(), 14),
        (
            REPLACEMENT,
            "Replace with",
            data.search.replacement.as_str(),
            50,
        ),
    ] {
        let caption = control(hwnd, "STATIC", label, 0, 0);
        let edit = control(
            hwnd,
            "EDIT",
            text,
            id,
            WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
        );
        for handle in [caption, edit] {
            SendMessageW(handle, WM_SETFONT, data.font as usize, 0);
        }
        SendMessageW(edit, EM_SETLIMITTEXT, MAX_TEXT, 0);
        place(caption, rect(px(18), px(top + 4), px(102), px(22)), true);
        place(
            edit,
            rect(px(121), px(top), area.right - px(139), px(26)),
            true,
        );
    }
    for (id, title, left, checked) in [
        (MATCH_CASE, "Match case", 18, data.search.match_case),
        (WHOLE_WORD, "Whole words", 145, data.search.whole_word),
    ] {
        let checkbox = control(
            hwnd,
            "BUTTON",
            title,
            id,
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
        );
        SendMessageW(checkbox, WM_SETFONT, data.font as usize, 0);
        SendMessageW(checkbox, BM_SETCHECK, usize::from(checked), 0);
        place(checkbox, rect(px(left), px(87), px(125), px(24)), true);
    }
    let status = control(hwnd, "STATIC", "", STATUS, 0);
    SendMessageW(status, WM_SETFONT, data.font as usize, 0);
    place(
        status,
        rect(px(18), px(120), area.right - px(36), px(34)),
        true,
    );
    let width = (area.right - px(68)) / 5;
    for (index, (id, title)) in [
        (PREVIOUS, "Previous"),
        (IDOK as u16, "Find next"),
        (REPLACE, "Replace"),
        (REPLACE_ALL, "Replace all"),
        (IDCANCEL as u16, "Close"),
    ]
    .into_iter()
    .enumerate()
    {
        let button = control(hwnd, "BUTTON", title, id, WS_TABSTOP | BS_OWNERDRAW as u32);
        place(
            button,
            rect(
                px(18) + index as i32 * (width + px(8)),
                area.bottom - px(52),
                width,
                px(34),
            ),
            true,
        );
    }
    SendMessageW(hwnd, DM_SETDEFID, IDOK as usize, 0);
    let field = if data.replace_focus && !data.search.query.is_empty() {
        REPLACEMENT
    } else {
        QUERY
    };
    let edit = GetDlgItem(hwnd, i32::from(field));
    SetFocus(edit);
    SendMessageW(edit, EM_SETSEL, 0, -1);
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
    if msg == WM_INITDIALOG {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, l);
        init_dialog(hwnd, &mut *(l as *mut Dialog));
        return 0;
    }
    let data = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Dialog;
    if data.is_null() {
        return 0;
    }
    let command = w as u16;
    match msg {
        WM_CTLCOLORSTATIC | WM_CTLCOLORDLG | WM_CTLCOLORBTN => theme::dialog_color(w as HDC),
        WM_CTLCOLOREDIT => theme::control_color(msg, w as HDC, l as HWND, 0).unwrap_or_default(),
        WM_DRAWITEM => {
            let item = &*(l as *const DRAWITEMSTRUCT);
            paint::panel_button(
                hwnd,
                item,
                &get_text(item.hwndItem),
                None,
                item.CtlID == IDOK as u32,
            );
            1
        }
        WM_COMMAND
            if command == IDOK as u16 || matches!(command, PREVIOUS | REPLACE | REPLACE_ALL) =>
        {
            (*data).read(hwnd);
            let status = (*data).run(command);
            set_text(GetDlgItem(hwnd, i32::from(STATUS)), &status);
            1
        }
        WM_CLOSE | WM_COMMAND if msg == WM_CLOSE || command == IDCANCEL as u16 => {
            (*data).read(hwnd);
            EndDialog(hwnd, IDCANCEL as isize);
            1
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
    fn native_search_wraps_and_replace_all_is_one_undo() {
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
                let editor = data.editor;
                SendMessageW(hwnd, WM_COMMAND, IDOK as usize, 0);
                assert_eq!(selection(editor), 3..6);
                SendMessageW(hwnd, WM_COMMAND, PREVIOUS as usize, 0);
                assert_eq!(selection(editor), 19..22);
                SendMessageW(hwnd, WM_COMMAND, REPLACE as usize, 0);
                assert_eq!(
                    normalized(&get_text(editor)),
                    "🌱 cat CAT\nscatter سگ\nفارسی"
                );
                SendMessageW(hwnd, WM_COMMAND, REPLACE_ALL as usize, 0);
                assert_eq!(normalized(&get_text(editor)), "🌱 سگ سگ\nscatter سگ\nفارسی");
                assert_eq!(
                    get_text(GetDlgItem(hwnd, i32::from(STATUS))),
                    "Replaced 2 matches"
                );
                SendMessageW(editor, EM_UNDO, 0, 0);
                assert_eq!(
                    normalized(&get_text(editor)),
                    "🌱 cat CAT\nscatter سگ\nفارسی"
                );
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            result
        }
        unsafe {
            assert!(!LoadLibraryW(wide("Msftedit.dll").as_ptr()).is_null());
            let parent = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                null(),
                WS_OVERLAPPED,
                -16000,
                -16000,
                560,
                420,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!parent.is_null());
            let palette = theme::Palette::for_theme(store::Theme::Graphite, true);
            theme::install(parent, palette, true);
            let editor = rich(parent, EDITOR, palette.field, true);
            place(editor, rect(0, 0, 540, 380), true);
            set_editor_text(editor, "🌱 cat CAT\nscatter cat\nفارسی");
            select_text(editor, 0..0);
            let mut data = Dialog {
                editor,
                search: Search {
                    query: "cat".into(),
                    replacement: "سگ".into(),
                    match_case: false,
                    whole_word: true,
                },
                changed: false,
                replace_focus: false,
                dark: true,
                font: null_mut(),
            };
            assert_eq!(
                organize::run_dialog(
                    parent,
                    DIALOG_WIDTH,
                    DIALOG_HEIGHT,
                    &mut data as *mut _ as isize,
                    Some(exercise)
                ),
                IDCANCEL as isize
            );
            assert!(data.changed);
            data.search.match_case = true;
            let matcher = data.search.matcher().unwrap();
            assert_eq!(matcher.search(editor, 0, -1, false), Some(3..6));
            assert_eq!(matcher.search(editor, 6, -1, false), None);
            DestroyWindow(parent);
            theme::clear();
        }
    }
}

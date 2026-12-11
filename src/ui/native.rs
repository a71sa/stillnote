use crate::direction::Direction;
use std::{
    ffi::OsString,
    mem::size_of,
    ops::Range,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows::{
    Win32::UI::Controls::RichEdit::{
        CFM_COLOR, CHARFORMATW, ITextDocument, ITextPara2, SCF_ALL, SCF_DEFAULT, tomAlignLeft,
        tomAlignRight, tomParaEffectRTL, tomResume, tomSuspend,
    },
    core::{IUnknown, Interface},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{
        Controls::{Dialogs::*, *},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

pub const EM_SETBKGNDCOLOR: u32 = WM_USER + 67;
pub const EM_SETEVENTMASK: u32 = WM_USER + 69;
pub const EM_EXLIMITTEXT: u32 = WM_USER + 53;
pub const EM_SETTEXTMODE: u32 = WM_USER + 89;
pub const EM_SETTYPOGRAPHYOPTIONS: u32 = WM_USER + 202;

pub const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}

pub fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}

pub fn rect(x: i32, y: i32, width: i32, height: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    }
}

pub fn inset(rect: RECT, x: i32, y: i32) -> RECT {
    RECT {
        left: rect.left + x,
        top: rect.top + y,
        right: rect.right - x,
        bottom: rect.bottom - y,
    }
}

pub fn point(value: LPARAM) -> POINT {
    POINT {
        x: value as i16 as i32,
        y: (value >> 16) as i16 as i32,
    }
}

pub fn contains(rect: RECT, p: POINT) -> bool {
    p.x >= rect.left && p.x < rect.right && p.y >= rect.top && p.y < rect.bottom
}

pub unsafe fn control(parent: HWND, class: &str, caption: &str, id: u16, style: u32) -> HWND {
    unsafe {
        CreateWindowExW(
            0,
            wide(class).as_ptr(),
            wide(caption).as_ptr(),
            WS_CHILD | style,
            0,
            0,
            0,
            0,
            parent,
            id as usize as HMENU,
            null_mut(),
            null(),
        )
    }
}

pub unsafe fn rich(parent: HWND, id: u16, color: u32, editable: bool) -> HWND {
    unsafe {
        let edit = control(
            parent,
            "RICHEDIT50W",
            "",
            id,
            WS_TABSTOP
                | WS_VSCROLL
                | WS_CLIPSIBLINGS
                | ES_MULTILINE as u32
                | ES_AUTOVSCROLL as u32
                | ES_NOHIDESEL as u32
                | 0x0008, // ES_NOOLEDRAGDROP
        );
        if editable {
            // Rich-text mode gives each paragraph its own direction. Input and file I/O use plain text.
            SendMessageW(edit, EM_SETTEXTMODE, 2 | 8 | 32, 0);
            SendMessageW(edit, EM_SETEVENTMASK, 0, 1);
            SetWindowSubclass(edit, Some(editor_subclass), 1, 0);
        }
        SendMessageW(edit, EM_SETTYPOGRAPHYOPTIONS, 1, 1);
        SendMessageW(edit, EM_EXLIMITTEXT, 0, 32 * 1024 * 1024);
        SendMessageW(edit, EM_SETBKGNDCOLOR, 0, color as isize);
        SendMessageW(edit, EM_SETMARGINS, 3, 0);
        edit
    }
}

unsafe extern "system" fn editor_subclass(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_PASTE {
        return SendMessageW(hwnd, WM_USER + 64, 13, 0); // EM_PASTESPECIAL, CF_UNICODETEXT
    }
    if msg == WM_MOUSEWHEEL
        && w as u16 & 8 != 0
        && GetDlgCtrlID(hwnd) == i32::from(super::CARD_EDIT)
    {
        PostMessageW(GetParent(hwnd), msg, w, l);
        return 0;
    }
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(hwnd, Some(editor_subclass), id);
    }
    DefSubclassProc(hwnd, msg, w, l)
}

pub(super) unsafe fn text_document(hwnd: HWND) -> Option<ITextDocument> {
    let mut ole: *mut std::ffi::c_void = null_mut();
    SendMessageW(hwnd, WM_USER + 60, 0, &mut ole as *mut _ as isize);
    if ole.is_null() {
        return None;
    }
    IUnknown::from_raw(ole).cast::<ITextDocument>().ok()
}

pub(super) unsafe fn selection(hwnd: HWND) -> Range<i32> {
    let mut bounds = [0i32; 2];
    SendMessageW(hwnd, WM_USER + 52, 0, bounds.as_mut_ptr() as isize);
    bounds[0]..bounds[1]
}

pub(super) unsafe fn select_text(hwnd: HWND, bounds: Range<i32>) {
    let units = [bounds.start, bounds.end];
    SendMessageW(hwnd, WM_USER + 55, 0, units.as_ptr() as isize);
}

pub(super) unsafe fn replace_text(hwnd: HWND, bounds: Range<i32>, text: &str) {
    select_text(hwnd, bounds);
    SendMessageW(hwnd, EM_REPLACESEL, 1, wide(text).as_ptr() as isize);
}

pub(super) unsafe fn syntax_colors(
    hwnd: HWND,
    text: &str,
    syntax: crate::structured::Syntax,
    basic: u32,
    colors: [u32; 5],
) {
    let Some(document) = text_document(hwnd) else {
        return;
    };
    let _ = document.Freeze();
    let _ = document.Undo(tomSuspend.0);
    let set_color = |start, end, color| {
        if let Ok(range) = document.Range(start, end)
            && let Ok(font) = range.GetFont()
        {
            let _ = font.SetForeColor(color as i32);
        }
    };
    set_color(0, i32::MAX, basic);
    if text.len() <= 256 * 1024 {
        let mut byte = 0;
        let mut unit = 0;
        for span in syntax.spans(text) {
            unit += text[byte..span.bytes.start].encode_utf16().count() as i32;
            let end = unit + text[span.bytes.clone()].encode_utf16().count() as i32;
            set_color(unit, end, colors[span.token as usize]);
            byte = span.bytes.end;
            unit = end;
        }
    }
    let _ = document.Undo(tomResume.0);
    let _ = document.Unfreeze();
}

pub unsafe fn editor_colors(hwnd: HWND, foreground: u32, background: u32) {
    SendMessageW(hwnd, EM_SETBKGNDCOLOR, 0, background as isize);
    let doc = text_document(hwnd);
    if let Some(doc) = &doc {
        let _ = doc.Undo(tomSuspend.0);
    }
    let format = CHARFORMATW {
        cbSize: size_of::<CHARFORMATW>() as u32,
        dwMask: CFM_COLOR,
        crTextColor: windows::Win32::Foundation::COLORREF(foreground),
        ..Default::default()
    };
    for scope in [SCF_ALL, SCF_DEFAULT] {
        SendMessageW(
            hwnd,
            WM_USER + 68,
            scope as usize,
            &format as *const _ as isize,
        );
    }
    if let Some(doc) = &doc {
        let _ = doc.Undo(tomResume.0);
    }
}

pub unsafe fn edit_direction(hwnd: HWND, direction: Direction, text: &str) {
    let Some(document) = text_document(hwnd) else {
        return;
    };
    // Use detached ranges so reflow changes neither the selection nor the text undo history.
    let _ = document.Freeze();
    let _ = document.Undo(tomSuspend.0);
    let set_range = |from, to, rtl| {
        let Ok(range) = document.Range(from, to) else {
            return;
        };
        let Ok(para) = range.GetPara() else {
            return;
        };
        let alignment = if rtl { tomAlignRight.0 } else { tomAlignLeft.0 };
        if para.GetAlignment().ok() != Some(alignment) {
            let _ = para.SetAlignment(alignment);
        }
        if let Ok(para) = para.cast::<ITextPara2>() {
            let rtl_bit = tomParaEffectRTL.0;
            let wanted = if rtl { rtl_bit } else { 0 };
            let (mut effects, mut mask) = (0, rtl_bit);
            if para.GetEffects(&mut effects, &mut mask).is_err()
                || mask & rtl_bit == 0
                || effects & rtl_bit != wanted
            {
                let _ = para.SetEffects(wanted, rtl_bit);
            }
        }
    };
    if direction == Direction::Auto {
        let mut start = 0;
        let mut offset = 0;
        let mut previous = None;
        for paragraph in text.split('\n') {
            // An empty paragraph inherits the previous direction until it gets a strong character.
            let rtl = direction
                .for_text(paragraph)
                .map_or(previous.unwrap_or(false), |value| {
                    value == Direction::RightToLeft
                });
            if let Some(prior) = previous
                && prior != rtl
            {
                set_range(start, offset, prior);
                start = offset;
            }
            previous = Some(rtl);
            offset += paragraph.encode_utf16().count() as i32 + 1;
        }
        set_range(start, offset, previous.unwrap_or(false));
    } else {
        set_range(0, i32::MAX, direction == Direction::RightToLeft);
    }
    let _ = document.Undo(tomResume.0);
    let _ = document.Unfreeze();
}

pub unsafe fn get_text(hwnd: HWND) -> String {
    unsafe {
        let length = GetWindowTextLengthW(hwnd);
        let mut data = vec![0; length as usize + 1];
        let count = GetWindowTextW(hwnd, data.as_mut_ptr(), length + 1);
        String::from_utf16_lossy(&data[..count as usize])
    }
}

pub fn normalized(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

pub unsafe fn set_text(hwnd: HWND, text: &str) {
    unsafe {
        SetWindowTextW(hwnd, wide(text).as_ptr());
    }
}

pub unsafe fn set_cue(hwnd: HWND, cue: usize) {
    SetWindowSubclass(hwnd, Some(draw_cue), 2, cue);
    InvalidateRect(hwnd, null(), 0);
}

unsafe extern "system" fn draw_cue(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    cue: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(hwnd, Some(draw_cue), id);
    }
    let result = DefSubclassProc(hwnd, msg, w, l);
    if matches!(msg, WM_SETFOCUS | WM_KILLFOCUS) {
        InvalidateRect(hwnd, null(), 0);
    }
    if matches!(msg, WM_PAINT | WM_PRINTCLIENT)
        && GetWindowTextLengthW(hwnd) == 0
        && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus() != hwnd
    {
        let dc = if msg == WM_PAINT {
            GetDC(hwnd)
        } else {
            w as HDC
        };
        if !dc.is_null() {
            let mut area = RECT::default();
            GetClientRect(hwnd, &mut area);
            area.left += (SendMessageW(hwnd, EM_GETMARGINS, 0, 0) as u16) as i32;
            let text = match cue {
                1 => "Search library",
                2 => "Untitled note",
                _ => "Untitled canvas",
            };
            let font = SendMessageW(hwnd, WM_GETFONT, 0, 0) as HFONT;
            label(
                dc,
                font,
                area,
                text,
                super::theme::colors().muted,
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
            );
            if msg == WM_PAINT {
                ReleaseDC(hwnd, dc);
            }
        }
    }
    result
}

pub unsafe fn place(hwnd: HWND, rect: RECT, show: bool) {
    unsafe {
        if show {
            SetWindowPos(
                hwnd,
                null_mut(),
                rect.left,
                rect.top,
                (rect.right - rect.left).max(0),
                (rect.bottom - rect.top).max(0),
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        } else if GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_VISIBLE != 0 {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

pub unsafe fn font(size: i32, weight: i32, face: &str) -> HFONT {
    unsafe {
        CreateFontW(
            -size,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            wide(face).as_ptr(),
        )
    }
}

pub unsafe fn fill(dc: HDC, area: RECT, color: u32) {
    unsafe {
        let brush = CreateSolidBrush(color);
        FillRect(dc, &area, brush);
        DeleteObject(brush);
    }
}

pub unsafe fn rounded(dc: HDC, area: RECT, radius: i32, color: u32, outline: u32) {
    unsafe {
        let pen = CreatePen(PS_SOLID, 1, outline);
        let brush = CreateSolidBrush(color);
        let old_brush = SelectObject(dc, brush);
        let old_pen = SelectObject(dc, pen);
        RoundRect(
            dc,
            area.left,
            area.top,
            area.right,
            area.bottom,
            radius,
            radius,
        );
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
        DeleteObject(pen);
        DeleteObject(brush);
    }
}

pub unsafe fn label(dc: HDC, font: HFONT, area: RECT, text: &str, color: u32, format: u32) {
    unsafe {
        let mut area = area;
        let units = wide(text);
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, color);
        DrawTextW(
            dc,
            units.as_ptr(),
            units.len() as i32 - 1,
            &mut area,
            format | DT_NOPREFIX,
        );
        SelectObject(dc, old);
    }
}

pub unsafe fn line(dc: HDC, color: u32, width: i32, points: &[(i32, i32)]) {
    unsafe {
        let pen = CreatePen(PS_SOLID, width, color);
        let old = SelectObject(dc, pen);
        let points: Vec<_> = points.iter().map(|&(x, y)| POINT { x, y }).collect();
        Polyline(dc, points.as_ptr(), points.len() as i32);
        SelectObject(dc, old);
        DeleteObject(pen);
    }
}

pub unsafe fn message(hwnd: HWND, text: &str, flags: u32) -> i32 {
    unsafe {
        MessageBoxW(
            hwnd,
            wide(text).as_ptr(),
            wide("Still Notes").as_ptr(),
            flags,
        )
    }
}

pub unsafe fn choose_file(
    hwnd: HWND,
    save: bool,
    filter: &str,
    default: Option<&Path>,
    ext: &str,
) -> Option<PathBuf> {
    unsafe {
        let filter = wide(filter);
        let extension = wide(ext);
        let mut buffer = vec![0u16; 32768];
        if let Some(path) = default {
            for (out, unit) in buffer
                .iter_mut()
                .take(32767)
                .zip(path.as_os_str().encode_wide())
            {
                *out = unit;
            }
        }
        let mut dialog = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: hwnd,
            lpstrFilter: filter.as_ptr(),
            lpstrFile: buffer.as_mut_ptr(),
            nMaxFile: buffer.len() as u32,
            lpstrDefExt: if ext.is_empty() {
                null()
            } else {
                extension.as_ptr()
            },
            Flags: OFN_EXPLORER
                | OFN_NOCHANGEDIR
                | OFN_PATHMUSTEXIST
                | OFN_HIDEREADONLY
                | if save {
                    OFN_OVERWRITEPROMPT
                } else {
                    OFN_FILEMUSTEXIST
                },
            ..Default::default()
        };
        let success = if save {
            GetSaveFileNameW(&mut dialog)
        } else {
            GetOpenFileNameW(&mut dialog)
        };
        if success == 0 {
            let error = CommDlgExtendedError();
            if error != 0 {
                message(
                    hwnd,
                    &format!("The file dialog could not open ({error:#x})."),
                    MB_ICONERROR,
                );
            }
            return None;
        }
        let length = buffer.iter().position(|&unit| unit == 0)?;
        Some(PathBuf::from(OsString::from_wide(&buffer[..length])))
    }
}

#[repr(C, packed(4))]
struct EditStream {
    cookie: usize,
    error: u32,
    callback: unsafe extern "system" fn(usize, *mut u8, i32, *mut i32) -> u32,
}

pub unsafe fn stream_rtf(hwnd: HWND, rtf: &str) {
    unsafe {
        SendMessageW(hwnd, EM_SETREADONLY, 0, 0);
        stream_in(hwnd, rtf.as_bytes(), 2);
        SendMessageW(hwnd, EM_SETREADONLY, 1, 0);
    }
}

pub unsafe fn set_editor_text(hwnd: HWND, text: &str) {
    let units: Vec<_> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    stream_in(hwnd, &units, 1 | 0x0010); // SF_TEXT | SF_UNICODE
}

unsafe fn stream_in(hwnd: HWND, bytes: &[u8], format: usize) {
    unsafe extern "system" fn read(
        cookie: usize,
        output: *mut u8,
        capacity: i32,
        written: *mut i32,
    ) -> u32 {
        unsafe {
            let input = &mut *(cookie as *mut &[u8]);
            let count = input.len().min(capacity.max(0) as usize);
            std::ptr::copy_nonoverlapping(input.as_ptr(), output, count);
            *input = &input[count..];
            *written = count as i32;
            0
        }
    }
    let mut input = bytes;
    let mut stream = EditStream {
        cookie: &mut input as *mut _ as usize,
        error: 0,
        callback: read,
    };
    SendMessageW(hwnd, WM_USER + 73, format, &mut stream as *mut _ as isize);
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;

    #[test]
    fn rich_edit_lays_out_mixed_direction_paragraphs_and_streams_preview() {
        unsafe {
            assert!(!LoadLibraryW(wide("Msftedit.dll").as_ptr()).is_null());
            let parent = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                null(),
                WS_OVERLAPPED,
                0,
                0,
                540,
                300,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            assert!(!parent.is_null());
            let editor = rich(parent, 1, super::super::theme::Palette::LIGHT.field, true);
            let preview = rich(parent, 2, super::super::theme::Palette::LIGHT.field, false);
            assert!(!editor.is_null() && !preview.is_null());
            SetWindowPos(
                editor,
                null_mut(),
                0,
                0,
                500,
                240,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let body = "English text\nفارسی و English";
            set_editor_text(editor, body);
            let mut edit_rect = RECT::default();
            GetClientRect(editor, &mut edit_rect);
            SendMessageW(editor, EM_SETRECT, 0, &edit_rect as *const _ as isize);

            let position = |index| {
                let mut position = POINT { x: -999, y: -999 };
                let result = SendMessageW(
                    editor,
                    EM_POSFROMCHAR,
                    &mut position as *mut _ as usize,
                    index,
                );
                assert_eq!(result, 0, "EM_POSFROMCHAR for {index}");
                position
            };
            let before = position(13);
            edit_direction(editor, Direction::Auto, body);
            assert_eq!(normalized(&get_text(editor)), normalized(body));
            let english = position(0);
            // RichEdit counts CRLF as one paragraph terminator in character positions.
            let persian = position(13);
            assert!(english.x < 30, "English text started at {}", english.x);
            assert!(
                persian.x > 350,
                "English at ({}, {}), Persian at ({}, {}), before ({}, {}), width {}",
                english.x,
                english.y,
                persian.x,
                persian.y,
                before.x,
                before.y,
                edit_rect.right
            );
            assert!(persian.y > english.y);

            edit_direction(editor, Direction::RightToLeft, body);
            assert!(position(0).x > 350);
            edit_direction(editor, Direction::LeftToRight, body);
            assert!(position(0).x < 30);
            assert_eq!(normalized(&get_text(editor)), normalized(body));

            SendMessageW(editor, EM_SETSEL, 0, 0);
            SendMessageW(editor, EM_REPLACESEL, 1, wide("Hello ").as_ptr() as isize);
            let edited = normalized(&get_text(editor));
            edit_direction(editor, Direction::Auto, &edited);
            assert!(edited.starts_with("Hello "));
            assert_ne!(SendMessageW(editor, EM_UNDO, 0, 0), 0);
            assert_eq!(normalized(&get_text(editor)), body);

            let literal = r"{\rtf1 should remain plain text}";
            set_editor_text(editor, literal);
            assert_eq!(get_text(editor), literal);

            stream_rtf(
                preview,
                &crate::markdown::preview(
                    "# فارسی 🌱\n\n**English**",
                    Direction::Auto,
                    [0xffffff, 0xccffbb, 0xaaaaaa],
                ),
            );
            let rendered = get_text(preview);
            assert!(rendered.contains("فارسی 🌱") && rendered.contains("English"));
            assert!(!rendered.contains("**"));
            DestroyWindow(parent);
        }
    }
}

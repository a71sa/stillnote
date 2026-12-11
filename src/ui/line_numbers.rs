use super::*;
use windows::Win32::UI::Controls::RichEdit::{tomMove, tomParagraph};

pub(super) unsafe fn attach(parent: HWND, editor: HWND) -> HWND {
    if editor.is_null() {
        return null_mut();
    }
    let gutter = control(parent, "STATIC", "", LINE_NUMBER_GUTTER, WS_CLIPSIBLINGS);
    if !gutter.is_null() && SetWindowSubclass(gutter, Some(gutter_proc), 1, editor as usize) == 0 {
        DestroyWindow(gutter);
        return null_mut();
    }
    if !gutter.is_null() {
        SetWindowPos(
            gutter,
            HWND_TOP,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
    gutter
}

unsafe fn visible_lines(editor: HWND, height: i32, mut draw: impl FnMut(i32, i32)) {
    let first = SendMessageW(editor, EM_GETFIRSTVISIBLELINE, 0, 0).max(0) as usize;
    let count = SendMessageW(editor, EM_GETLINECOUNT, 0, 0).max(0) as usize;
    let first_char = SendMessageW(editor, EM_LINEINDEX, first, 0) as i32;
    let Some(document) = text_document(editor) else {
        return;
    };
    let Ok(range) = document.Range(first_char, first_char) else {
        return;
    };
    let Ok(mut number) = range.GetIndex(tomParagraph.0) else {
        return;
    };
    number = number.max(1);
    for visual_line in first..count {
        let offset = SendMessageW(editor, EM_LINEINDEX, visual_line, 0) as i32;
        let mut position = POINT { x: 0, y: i32::MAX };
        SendMessageW(
            editor,
            EM_POSFROMCHAR,
            &mut position as *mut POINT as usize,
            offset as isize,
        );
        if position.y >= height {
            break;
        }
        // The native visual line index includes soft wraps. TOM identifies real paragraph starts.
        if range.SetRange(offset, offset).is_ok()
            && range
                .StartOf(tomParagraph.0, tomMove.0)
                .is_ok_and(|moved| moved == 0)
        {
            if visual_line != first {
                number += 1;
            }
            draw(number, position.y);
        }
    }
}

unsafe fn paint_gutter(hwnd: HWND, editor: HWND, dc: HDC) {
    let colors = theme::colors();
    let mut area = RECT::default();
    GetClientRect(hwnd, &mut area);
    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
    let px = |size| (size * dpi + 48) / 96;
    fill(dc, area, colors.field);
    fill(
        dc,
        rect(area.right - px(5), 0, 1, area.bottom),
        colors.border,
    );
    let digits = font(px(11), 400, "Consolas");
    visible_lines(editor, area.bottom, |number, y| {
        label(
            dc,
            digits,
            rect(0, y, area.right - px(10), px(19)),
            &number.to_string(),
            colors.muted,
            DT_RIGHT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );
    });
    DeleteObject(digits);
}

unsafe extern "system" fn gutter_proc(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    editor: usize,
) -> LRESULT {
    match message {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            paint_gutter(hwnd, editor as HWND, dc);
            EndPaint(hwnd, &ps);
            0
        }
        WM_PRINTCLIENT => {
            paint_gutter(hwnd, editor as HWND, w as HDC);
            0
        }
        WM_MOUSEWHEEL => SendMessageW(editor as HWND, message, w, l),
        WM_NCDESTROY => {
            RemoveWindowSubclass(hwnd, Some(gutter_proc), id);
            DefSubclassProc(hwnd, message, w, l)
        }
        _ => DefSubclassProc(hwnd, message, w, l),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_numbers_follow_logical_lines_after_wrapping_and_scrolling() {
        unsafe {
            assert!(!LoadLibraryW(wide("Msftedit.dll").as_ptr()).is_null());
            let parent = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                null(),
                WS_OVERLAPPED,
                0,
                0,
                400,
                420,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!parent.is_null());
            let editor = rich(parent, EDITOR, rgb(255, 255, 255), true);
            place(editor, rect(56, 0, 150, 350), true);
            let format = rect(0, 0, 130, 350);
            SendMessageW(editor, EM_SETRECT, 0, &format as *const RECT as isize);
            let text = format!("{}\n\nفارسی 🌱\nend\n", "wrapped words ".repeat(8));
            set_editor_text(editor, &text);
            edit_direction(editor, Direction::default(), &text);
            let read = || {
                let mut positions = Vec::new();
                visible_lines(editor, 350, |number, y| positions.push((number, y)));
                positions
            };
            let lines = read();
            assert_eq!(
                lines.iter().map(|&(line, _)| line).collect::<Vec<_>>(),
                [1, 2, 3, 4, 5]
            );
            assert!(lines[1].1 - lines[0].1 > lines[2].1 - lines[1].1);
            place(editor, rect(56, 0, 150, 120), true);
            let format = rect(0, 0, 130, 120);
            SendMessageW(editor, EM_SETRECT, 0, &format as *const RECT as isize);
            SendMessageW(editor, EM_LINESCROLL, 0, 3);
            let mut after_scroll = Vec::new();
            visible_lines(editor, 120, |number, y| after_scroll.push((number, y)));
            assert!(!after_scroll.is_empty());
            assert_eq!(after_scroll[0].0, 2);
            DestroyWindow(parent);
        }
    }
}

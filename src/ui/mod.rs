// Win32 owns the GUI thread. Handles are used only on that thread and thin
// wrappers in native.rs keep the message and GDI calls at the UI boundary.
#![allow(unsafe_op_in_unsafe_fn)]

mod board;
mod capture;
mod document;
mod find;
mod gallery;
mod inline_preview;
mod line_numbers;
mod native;
mod organize;
mod paint;
mod protected_note;
mod scrollbar;
mod theme;
mod widget;

use crate::{
    direction::Direction,
    markdown,
    store::{self, Kind, Library, Source, TextFormat},
};
use native::*;
use std::{
    cell::RefCell,
    ffi::OsString,
    fs,
    mem::size_of,
    os::windows::ffi::{OsStrExt, OsStringExt},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{DataExchange::COPYDATASTRUCT, LibraryLoader::*},
    UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

const NEW_NOTE: u16 = 101;
const NEW_BOARD: u16 = 102;
const SEARCH: u16 = 103;
const LIST: u16 = 104;
const TITLE: u16 = 105;
const EDITOR: u16 = 106;
const PREVIEW: u16 = 107;
const CARD_EDIT: u16 = 108;
const OPEN: u16 = 109;
const SAVE: u16 = 110;
const MORE: u16 = 111;
const WRITE: u16 = 112;
const READ: u16 = 113;
const ADD_TEXT: u16 = 114;
const ADD_IMAGE: u16 = 115;
const BOARD_HOME: u16 = 116;
const SAVE_AS: u16 = 117;
const DELETE: u16 = 118;
const EXIT: u16 = 119;
const SHOW: u16 = 120;
const DATA_FOLDER: u16 = 121;
const DELETE_CARD: u16 = 122;
const EDIT_CARD: u16 = 123;
const PASTE_IMAGE: u16 = 124;
const DIRECTION: u16 = 125;
const AUTO_DIRECTION: u16 = 126;
const LTR_DIRECTION: u16 = 127;
const RTL_DIRECTION: u16 = 128;
const LIBRARY_TOGGLE: u16 = 129;
const THEME_SYSTEM: u16 = 130;
const THEME_LIGHT: u16 = 131;
const THEME_DARK: u16 = 132;
const BOARD_ZOOM: u16 = 133;
const BOARD_FIT: u16 = 134;
const ZOOM_FIRST: u16 = 135;
const ZOOM_LEVELS: [i32; 9] = [25, 40, 50, 65, 80, 100, 125, 160, 200];
const BOLD: u16 = 145;
const ITALIC: u16 = 146;
const FORMAT_DOCUMENT: u16 = 147;
const GALLERY: u16 = 148;
const GALLERY_PREVIOUS: u16 = 149;
const GALLERY_NEXT: u16 = 150;
const THEME_GRAPHITE: u16 = 151;
const THEME_NORD: u16 = 152;
const THEME_DRACULA: u16 = 153;
const THEME_SOLARIZED: u16 = 154;
const LINK_NOTE: u16 = 155;
const LINK_FILE: u16 = 156;
const OPEN_CARD_NOTE: u16 = 157;
const CANCEL_LINK: u16 = 158;
const CLOSE_CANVAS_PREVIEW: u16 = 159;
const EDIT_LINKED_NOTE: u16 = 160;
const GROUPS: u16 = 161;
const ORGANIZE_ITEM: u16 = 162;
const QUICK_CAPTURE: u16 = 163;
const OPEN_INBOX: u16 = 164;
const REVEAL_CAPTURE: u16 = 165;
const TOGGLE_WIDGET: u16 = 166;
const HIDE_WIDGET: u16 = 167;
const TOGGLE_LINE_NUMBERS: u16 = 168;
const LINE_NUMBER_GUTTER: u16 = 169;
const NEW_PASSWORD_NOTE: u16 = 170;
const UNLOCK_NOTE: u16 = 171;
const FIND_IN_NOTE: u16 = 172;
const REPLACE_IN_NOTE: u16 = 173;
const SAVE_TIMER: usize = 1;
const CAPTURE_HOTKEY: i32 = 1;
const MAIN_HOTKEY: i32 = 2;
const TRAY: u32 = WM_APP + 1;
const ACTIVATE: u32 = WM_APP + 2;
const WIDGET_MOVED: u32 = WM_APP + 3;
const MAX_TEXT: usize = 32 * 1024 * 1024;
const TEXT_FILTER: &str = concat!(
    "Supported text files\0*.md;*.markdown;*.txt;*.text;*.log;*.csv;*.tsv;*.ini;*.cfg;*.conf;*.yaml;*.yml;*.toml;*.json;*.xml;*.svg;*.xsl;*.xslt;*.xaml\0",
    "Markdown files (*.md;*.markdown)\0*.md;*.markdown\0JSON files (*.json)\0*.json\0",
    "XML files (*.xml;*.svg;*.xsl;*.xaml)\0*.xml;*.svg;*.xsl;*.xslt;*.xaml\0",
    "Plain text files (*.txt;*.log;*.csv)\0*.txt;*.text;*.log;*.csv;*.tsv\0All files (*.*)\0*.*\0",
);

thread_local! { static STATE: RefCell<Option<App>> = const { RefCell::new(None) }; }

#[derive(Clone, Copy)]
struct Button {
    id: u16,
    window: HWND,
    text: &'static str,
    text_width: i32,
}

const ACTIONS: &[(u16, &str)] = &[
    (NEW_NOTE, "New note"),
    (NEW_BOARD, "New canvas"),
    (OPEN, "Open"),
    (SAVE, "Save"),
    (MORE, "More options"),
    (WRITE, "Write"),
    (READ, "Preview"),
    (ADD_TEXT, "Add text"),
    (ADD_IMAGE, "Add image"),
    (BOARD_HOME, "Reset view"),
    (DIRECTION, "Text direction"),
    (LIBRARY_TOGGLE, "Library"),
    (BOARD_ZOOM, "Canvas zoom"),
    (BOLD, "Bold"),
    (ITALIC, "Italic"),
    (FORMAT_DOCUMENT, "Format JSON"),
    (GALLERY, "Overview"),
    (GALLERY_PREVIOUS, "Previous page"),
    (GALLERY_NEXT, "Next page"),
    (LINK_NOTE, "Link note"),
    (CANCEL_LINK, "Cancel"),
    (CLOSE_CANVAS_PREVIEW, "Close preview"),
    (GROUPS, "Library groups"),
    (QUICK_CAPTURE, "Quick capture"),
    (REVEAL_CAPTURE, "Reveal private capture"),
    (UNLOCK_NOTE, "Unlock note"),
];

struct Fonts {
    ui: HFONT,
    small: HFONT,
    strong: HFONT,
    brand: HFONT,
    title: HFONT,
    editor: HFONT,
    code: HFONT,
}

impl Fonts {
    unsafe fn new(dpi: i32) -> Self {
        let px = |size| (size * dpi + 48) / 96;
        Self {
            ui: font(px(15), 400, "Segoe UI"),
            small: font(px(13), 400, "Segoe UI"),
            strong: font(px(14), 600, "Segoe UI"),
            brand: font(px(28), 600, "Segoe UI"),
            title: font(px(34), 600, "Segoe UI"),
            editor: font(px(18), 400, "Segoe UI"),
            code: font(px(16), 400, "Consolas"),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for handle in [
            self.ui,
            self.small,
            self.strong,
            self.brand,
            self.title,
            self.editor,
            self.code,
        ] {
            unsafe {
                DeleteObject(handle);
            }
        }
    }
}

struct App {
    hwnd: HWND,
    dpi: i32,
    fonts: Fonts,
    palette: theme::Palette,
    dark: bool,
    narrow_library: bool,
    sidebar_drag: Option<(i32, i32)>,
    gallery: bool,
    linking_note: bool,
    gallery_page: usize,
    gallery_cursor: usize,
    scrollbars: [HWND; 4],
    buttons: Vec<Button>,
    search: HWND,
    list: HWND,
    title: HWND,
    editor: HWND,
    find: find::Search,
    line_number_gutter: HWND,
    preview: HWND,
    card_editor: HWND,
    library: Library,
    filtered: Vec<u64>,
    previewing: bool,
    dirty: bool,
    editor_changed: bool,
    save_error: Option<String>,
    notice: String,
    body_changed: bool,
    tray: bool,
    hotkey: bool,
    main_hotkey: bool,
    widget: HWND,
    board: board::Board,
}

#[derive(PartialEq, Eq)]
enum PendingChange {
    Title,
    Body,
    Card,
}

pub fn run() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null());
        let Some(root) = std::env::var_os("STILL_DATA_DIR")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("LOCALAPPDATA").map(|path| PathBuf::from(path).join("Still Notes"))
            })
        else {
            message(
                null_mut(),
                "Windows did not provide a local app data directory.",
                MB_ICONERROR,
            );
            return;
        };
        let lock = fs::create_dir_all(&root).and_then(|()| {
            fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .share_mode(0)
                .open(root.join("session.lock"))
        });
        let initial_path = std::env::args_os().nth(1).map(PathBuf::from);
        let normalized_root = fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
        let key = store::fingerprint(normalized_root.to_string_lossy().to_lowercase().as_bytes());
        let class = wide(&format!("StillNotes.{key}"));
        let _lock = match lock {
            Ok(lock) => lock,
            Err(error) if error.raw_os_error() == Some(32) => {
                for _ in 0..20 {
                    let existing = FindWindowW(class.as_ptr(), null());
                    if !existing.is_null() {
                        if let Some(path) = initial_path {
                            let payload: Vec<u16> = path.as_os_str().encode_wide().collect();
                            let data = COPYDATASTRUCT {
                                dwData: 1,
                                cbData: (payload.len() * 2) as u32,
                                lpData: payload.as_ptr() as *mut _,
                            };
                            SendMessageTimeoutW(
                                existing,
                                WM_COPYDATA,
                                0,
                                &data as *const _ as isize,
                                SMTO_ABORTIFHUNG,
                                1500,
                                null_mut(),
                            );
                        }
                        if IsIconic(existing) != 0 {
                            ShowWindow(existing, SW_RESTORE);
                        }
                        ShowWindow(existing, SW_SHOW);
                        SetForegroundWindow(existing);
                        PostMessageW(existing, ACTIVATE, 0, 0);
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                message(null_mut(), "Still is already open.", MB_ICONINFORMATION);
                return;
            }
            Err(error) => {
                message(
                    null_mut(),
                    &format!("The notes folder could not be opened.\n\n{error}"),
                    MB_ICONERROR,
                );
                return;
            }
        };
        let library = match Library::load(root) {
            Ok(library) => library,
            Err(error) => {
                message(
                    null_mut(),
                    &format!("The notes library could not be read.\n\n{error}"),
                    MB_ICONERROR,
                );
                return;
            }
        };
        if LoadLibraryW(wide("Msftedit.dll").as_ptr()).is_null() {
            message(
                null_mut(),
                "The Windows Rich Edit control could not be loaded.",
                MB_ICONERROR,
            );
            return;
        }
        let resource_id = std::ptr::without_provenance::<u16>(1);
        let icon = LoadIconW(instance, resource_id);
        let icon = if icon.is_null() {
            LoadIconW(null_mut(), IDI_APPLICATION)
        } else {
            icon
        };
        let small_icon = LoadImageW(
            instance,
            resource_id,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_SHARED,
        ) as HICON;
        let window_class = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..Default::default()
        };
        if RegisterClassW(&window_class) == 0 {
            message(
                null_mut(),
                "The application window could not be registered.",
                MB_ICONERROR,
            );
            return;
        }
        let dpi = GetDpiForSystem() as i32;
        let mut work = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut _ as *mut _, 0);
        let width = (1160 * dpi / 96).min(work.right - work.left - 32).max(420);
        let height = (790 * dpi / 96).min(work.bottom - work.top - 32).max(390);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            wide("Still Notes").as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            work.left + (work.right - work.left - width) / 2,
            work.top + (work.bottom - work.top - height) / 2,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            message(
                null_mut(),
                "The application window could not be created.",
                MB_ICONERROR,
            );
            return;
        }
        let Some(mut app) = App::new(hwnd, library, GetDpiForWindow(hwnd).max(96) as i32) else {
            DestroyWindow(hwnd);
            message(
                null_mut(),
                "The editor controls could not be created.",
                MB_ICONERROR,
            );
            return;
        };
        DragAcceptFiles(hwnd, 1);
        if !small_icon.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, small_icon as isize);
        }
        app.tray = tray_icon(
            hwnd,
            NIM_ADD,
            if small_icon.is_null() {
                icon
            } else {
                small_icon
            },
        );
        app.hotkey = RegisterHotKey(
            hwnd,
            CAPTURE_HOTKEY,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_SPACE as u32,
        ) != 0;
        app.main_hotkey = RegisterHotKey(
            hwnd,
            MAIN_HOTKEY,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_F9 as u32,
        ) != 0;
        if let Some(path) = initial_path {
            app.open_path(path);
        }
        app.rebuild_list();
        app.load_entry(true);
        if app.library.widget_visible {
            app.show_widget();
        }
        STATE.with_borrow_mut(|state| *state = Some(app));
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            let handled = STATE.with(|state| {
                let Ok(mut state) = state.try_borrow_mut() else {
                    return false;
                };
                let Some(app) = state.as_mut() else {
                    return false;
                };
                if !app.widget.is_null()
                    && (msg.hwnd == app.widget || IsChild(app.widget, msg.hwnd) != 0)
                {
                    return IsDialogMessageW(app.widget, &msg) != 0;
                }
                app.shortcut(&msg)
            });
            if !handled {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        STATE.with_borrow_mut(|state| *state = None);
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_GETMINMAXINFO {
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        let limits = &mut *(l as *mut MINMAXINFO);
        limits.ptMinTrackSize = POINT {
            x: 420 * dpi / 96,
            y: 390 * dpi / 96,
        };
        return 0;
    }
    if msg == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    if let Some(result) = theme::control_color(msg, w as HDC, l as HWND, TITLE) {
        return result;
    }
    let result = STATE.with(|state| {
        let mut state = state.try_borrow_mut().ok()?;
        state.as_mut()?.dispatch(msg, w, l)
    });
    result.unwrap_or_else(|| DefWindowProcW(hwnd, msg, w, l))
}

unsafe fn tray_icon(hwnd: HWND, method: u32, icon: HICON) -> bool {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: TRAY,
        hIcon: icon,
        ..Default::default()
    };
    for (slot, unit) in data.szTip.iter_mut().zip(wide("Still Notes")) {
        *slot = unit;
    }
    Shell_NotifyIconW(method, &data) != 0
}

impl App {
    unsafe fn new(hwnd: HWND, library: Library, dpi: i32) -> Option<Self> {
        let dark = theme::wants_dark(library.theme);
        let palette = theme::Palette::for_theme(library.theme, dark);
        let search = control(hwnd, "EDIT", "", SEARCH, WS_TABSTOP | ES_AUTOHSCROLL as u32);
        let list = control(
            hwnd,
            "LISTBOX",
            "",
            LIST,
            WS_TABSTOP
                | LBS_OWNERDRAWFIXED as u32
                | LBS_HASSTRINGS as u32
                | LBS_NOTIFY as u32
                | LBS_NOINTEGRALHEIGHT as u32
                | WS_VSCROLL
                | WS_CLIPSIBLINGS,
        );
        let title = control(hwnd, "EDIT", "", TITLE, WS_TABSTOP | ES_AUTOHSCROLL as u32);
        let editor = rich(hwnd, EDITOR, palette.field, true);
        let preview = rich(hwnd, PREVIEW, palette.field, false);
        let card_editor = rich(hwnd, CARD_EDIT, palette.card, true);
        let line_number_gutter = line_numbers::attach(hwnd, editor);
        let scrollbars = [
            scrollbar::attach(hwnd, list, true),
            scrollbar::attach(hwnd, editor, false),
            scrollbar::attach(hwnd, preview, false),
            scrollbar::attach(hwnd, card_editor, false),
        ];
        let buttons: Vec<_> = ACTIONS
            .iter()
            .map(|&(id, text)| Button {
                id,
                text,
                text_width: 0,
                window: control(hwnd, "BUTTON", text, id, WS_TABSTOP | BS_OWNERDRAW as u32),
            })
            .collect();
        if [search, list, title, editor, preview, card_editor]
            .iter()
            .any(|handle| handle.is_null())
            || buttons.iter().any(|button| button.window.is_null())
        {
            return None;
        }
        theme::install(hwnd, palette, dark);
        SetWindowSubclass(list, Some(organize::list_context), 60, 0);
        SendMessageW(title, EM_SETLIMITTEXT, 300, 0);
        SendMessageW(search, EM_SETLIMITTEXT, 300, 0);
        SendMessageW(search, EM_SETMARGINS, 3, 0);
        set_cue(search, 1);
        let mut app = Self {
            hwnd,
            dpi,
            fonts: Fonts::new(dpi),
            palette,
            dark,
            narrow_library: false,
            sidebar_drag: None,
            gallery: false,
            linking_note: false,
            gallery_page: 0,
            gallery_cursor: 0,
            scrollbars,
            buttons,
            search,
            list,
            title,
            editor,
            find: find::Search::default(),
            line_number_gutter,
            preview,
            card_editor,
            library,
            filtered: Vec::new(),
            previewing: false,
            dirty: false,
            editor_changed: false,
            save_error: None,
            notice: String::new(),
            body_changed: false,
            tray: false,
            hotkey: false,
            main_hotkey: false,
            widget: null_mut(),
            board: board::Board::default(),
        };
        app.apply_fonts();
        app.color_editors();
        Some(app)
    }

    unsafe fn dispatch(&mut self, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_ERASEBKGND => return Some(1),
            WM_SIZE => {
                if w != SIZE_MINIMIZED as usize {
                    self.layout();
                }
            }
            WM_PAINT => self.paint(),
            WM_DRAWITEM => {
                if l != 0 {
                    self.draw_item(&*(l as *const DRAWITEMSTRUCT));
                }
                return Some(1);
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED => self.apply_theme(),
            WM_DPICHANGED if l != 0 => {
                self.dpi = w as u16 as i32;
                let old_fonts = std::mem::replace(&mut self.fonts, Fonts::new(self.dpi));
                self.apply_fonts();
                drop(old_fonts);
                let area = &*(l as *const RECT);
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    area.left,
                    area.top,
                    area.right - area.left,
                    area.bottom - area.top,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
                self.layout();
            }
            WM_COMMAND => self.command(w as u16, (w >> 16) as u16),
            WM_TIMER if w == SAVE_TIMER => {
                KillTimer(self.hwnd, SAVE_TIMER);
                self.flush(false);
            }
            WM_CLOSE => {
                if self.tray {
                    self.hide();
                } else {
                    self.exit();
                }
            }
            WM_QUERYENDSESSION => return Some(self.flush(false) as isize),
            WM_ENDSESSION => {
                if w != 0 {
                    self.cleanup();
                }
            }
            WM_HOTKEY if w == CAPTURE_HOTKEY as usize => {
                self.quick_capture();
            }
            WM_HOTKEY if w == MAIN_HOTKEY as usize => self.show(),
            WIDGET_MOVED if l as HWND == self.widget && !self.widget.is_null() => {
                if let Some(position) = widget::position(self.widget) {
                    self.library.widget_position = Some(position);
                    self.mark_dirty();
                }
            }
            TRAY => match l as u32 {
                WM_LBUTTONDBLCLK | WM_LBUTTONUP => self.show(),
                WM_RBUTTONUP | WM_CONTEXTMENU => self.tray_menu(),
                _ => {}
            },
            ACTIVATE => self.show(),
            WM_COPYDATA if l != 0 => {
                let data = &*(l as *const COPYDATASTRUCT);
                if data.dwData != 1
                    || data.lpData.is_null()
                    || data.cbData == 0
                    || data.cbData > 65536
                    || !data.cbData.is_multiple_of(2)
                    || !(data.lpData as usize).is_multiple_of(2)
                {
                    return Some(0);
                }
                let units =
                    std::slice::from_raw_parts(data.lpData.cast::<u16>(), data.cbData as usize / 2);
                self.show();
                self.open_path(PathBuf::from(OsString::from_wide(units)));
                return Some(1);
            }
            WM_DROPFILES => self.drop_files(w as HDROP),
            WM_LBUTTONDOWN if self.sidebar_hit(point(l)) => self.start_sidebar_drag(point(l)),
            WM_LBUTTONDOWN if self.gallery => self.gallery_click(point(l)),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN if !self.gallery => {
                self.board_press(msg, point(l))
            }
            WM_MOUSEMOVE if self.sidebar_drag.is_some() => self.move_sidebar(point(l)),
            WM_MOUSEMOVE if !self.gallery => self.board_move(point(l)),
            WM_LBUTTONUP if self.sidebar_drag.is_some() => {
                self.end_sidebar_drag();
                ReleaseCapture();
            }
            WM_LBUTTONUP => self.board_release(),
            WM_RBUTTONUP => {
                self.board_release();
                return None;
            }
            WM_CAPTURECHANGED => {
                self.end_sidebar_drag();
                self.board_end_drag();
            }
            WM_SETCURSOR if w as HWND == self.hwnd => {
                let mut p = POINT::default();
                GetCursorPos(&mut p);
                ScreenToClient(self.hwnd, &mut p);
                if self.sidebar_hit(p) {
                    SetCursor(LoadCursorW(null_mut(), IDC_SIZEWE));
                    return Some(1);
                }
                return None;
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let mut p = point(l);
                ScreenToClient(self.hwnd, &mut p);
                if self.gallery && self.regions().main_visible {
                    self.gallery_turn(if (w >> 16) as i16 > 0 { -1 } else { 1 });
                    return Some(0);
                }
                let delta = i32::from((w >> 16) as i16);
                self.board_scroll(
                    p,
                    if msg == WM_MOUSEHWHEEL { -delta } else { delta },
                    msg == WM_MOUSEHWHEEL || w as u16 & 4 != 0,
                    msg == WM_MOUSEWHEEL && w as u16 & 8 != 0,
                );
                return Some(0);
            }
            WM_CONTEXTMENU => {
                if w as HWND == self.list {
                    self.library_context(point(l));
                } else if w as HWND == self.hwnd && self.gallery {
                    self.gallery_context(point(l));
                } else if w as HWND == self.hwnd {
                    self.board_menu(point(l));
                } else {
                    return None;
                }
            }
            _ => return None,
        }
        Some(0)
    }

    unsafe fn apply_fonts(&mut self) {
        for (window, font) in [
            (self.search, self.fonts.ui),
            (self.list, self.fonts.ui),
            (self.title, self.fonts.title),
            (self.editor, self.fonts.editor),
            (self.preview, self.fonts.editor),
            (self.card_editor, self.fonts.ui),
        ] {
            SendMessageW(window, WM_SETFONT, font as usize, 0);
        }
        let dc = GetDC(self.hwnd);
        if !dc.is_null() {
            let old = SelectObject(dc, self.fonts.strong);
            for button in &mut self.buttons {
                SendMessageW(button.window, WM_SETFONT, self.fonts.strong as usize, 0);
                let longest = match button.id {
                    LIBRARY_TOGGLE => "Back to notes",
                    DIRECTION => "Direction: Auto",
                    BOARD_ZOOM => "200%",
                    FORMAT_DOCUMENT => "Format JSON",
                    _ => button.text,
                };
                let text = wide(longest);
                let mut extent = SIZE::default();
                GetTextExtentPoint32W(dc, text.as_ptr(), (text.len() - 1) as i32, &mut extent);
                button.text_width = extent.cx;
            }
            SelectObject(dc, old);
            ReleaseDC(self.hwnd, dc);
        }
        SendMessageW(self.list, LB_SETITEMHEIGHT, 0, self.px(54) as isize);
        self.update_document_font();
    }

    unsafe fn color_editors(&self) {
        let colors = self.palette;
        editor_colors(self.editor, colors.ink, colors.field);
        editor_colors(self.card_editor, colors.ink, colors.card);
        SendMessageW(self.preview, EM_SETBKGNDCOLOR, 0, colors.field as isize);
    }

    unsafe fn apply_theme(&mut self) {
        let dark = theme::wants_dark(self.library.theme);
        let palette = theme::Palette::for_theme(self.library.theme, dark);
        if self.palette == palette {
            return;
        }
        self.dark = dark;
        self.palette = palette;
        self.board.images.clear();
        theme::install(self.hwnd, self.palette, dark);
        if !self.widget.is_null() {
            RedrawWindow(
                self.widget,
                null(),
                null_mut(),
                RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
            );
        }
        self.color_editors();
        if let Some(syntax) = self.syntax() {
            let body = normalized(&get_text(self.editor));
            document::highlight(self.editor, syntax, &body, self.palette, self.dark);
        }
        if self.previewing || self.board.preview_note.is_some() {
            self.recreate_preview();
        }
        RedrawWindow(
            self.hwnd,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME,
        );
    }

    unsafe fn set_theme(&mut self, choice: store::Theme) {
        if self.library.theme != choice {
            self.library.theme = choice;
            self.mark_dirty();
            self.apply_theme();
            self.flush(false);
        }
    }

    unsafe fn command(&mut self, id: u16, event: u16) {
        match id {
            SEARCH if event == EN_CHANGE as u16 => {
                self.gallery_page = 0;
                self.gallery_cursor = 0;
                self.rebuild_list();
            }
            TITLE if event == EN_CHANGE as u16 => self.changed(PendingChange::Title),
            EDITOR if event == EN_CHANGE as u16 => self.changed(PendingChange::Body),
            CARD_EDIT if event == EN_CHANGE as u16 => self.changed(PendingChange::Card),
            CARD_EDIT if event == EN_KILLFOCUS as u16 => self.finish_card(),
            LIST if event == LBN_SELCHANGE as u16 => {
                let index = SendMessageW(self.list, LB_GETCURSEL, 0, 0);
                if let Some(&id) = self.filtered.get(index as usize) {
                    self.select(id);
                    if self.regions().compact && GetKeyState(VK_LBUTTON as i32) < 0 {
                        self.dismiss_narrow_library();
                        self.focus_document();
                    }
                }
            }
            NEW_NOTE => {
                if IsWindowVisible(self.hwnd) == 0 {
                    self.show();
                }
                self.create(Kind::Note);
            }
            NEW_BOARD => self.create(Kind::Canvas),
            OPEN => {
                if let Some(path) = choose_file(self.hwnd, false, TEXT_FILTER, None, "") {
                    self.open_path(path);
                }
            }
            SAVE => self.save_current(false),
            SAVE_AS => self.save_current(true),
            MORE => self.more_menu(),
            FIND_IN_NOTE => self.find_in_note(false),
            REPLACE_IN_NOTE => self.find_in_note(true),
            TOGGLE_LINE_NUMBERS => {
                self.library.line_numbers = !self.library.line_numbers;
                self.mark_dirty();
                self.layout();
                self.focus_document();
            }
            WRITE => self.toggle_preview(false),
            READ => self.toggle_preview(true),
            ADD_TEXT => self.add_text_card(),
            ADD_IMAGE => self.choose_image(),
            BOARD_HOME => self.reset_board(),
            BOARD_ZOOM => self.zoom_menu(),
            BOARD_FIT => self.fit_board(),
            LIBRARY_TOGGLE => {
                self.finish_card();
                if self.regions().compact {
                    self.narrow_library = !self.narrow_library;
                } else {
                    self.library.sidebar_hidden = !self.library.sidebar_hidden;
                    self.mark_dirty();
                }
                self.layout();
                if self.narrow_library {
                    SetFocus(self.search);
                } else {
                    self.focus_document();
                }
            }
            GALLERY => self.open_gallery(),
            GALLERY_PREVIOUS => self.gallery_turn(-1),
            GALLERY_NEXT => self.gallery_turn(1),
            LINK_NOTE => self.start_note_link(),
            LINK_FILE => self.choose_note_file(),
            OPEN_CARD_NOTE => self.open_card_note(),
            CLOSE_CANVAS_PREVIEW => self.close_canvas_preview(),
            EDIT_LINKED_NOTE => self.edit_card_note(),
            GROUPS => self.groups_menu(),
            QUICK_CAPTURE => self.quick_capture(),
            OPEN_INBOX => {
                self.show();
                set_text(self.search, "");
                self.set_group_filter(store::GroupFilter::Inbox);
                self.open_gallery();
            }
            REVEAL_CAPTURE => self.reveal_capture(),
            NEW_PASSWORD_NOTE => self.password_note(true),
            UNLOCK_NOTE => self.password_note(false),
            TOGGLE_WIDGET => {
                if self.widget.is_null() {
                    if self.show_widget() {
                        self.library.widget_visible = true;
                        self.mark_dirty();
                    } else {
                        message(
                            self.hwnd,
                            "Could not open the desktop widget.",
                            MB_ICONERROR,
                        );
                    }
                } else {
                    self.hide_widget();
                }
            }
            HIDE_WIDGET => self.hide_widget(),
            ORGANIZE_ITEM => {
                if let Some(id) = self.library.active {
                    self.item_menu(id, self.organize_anchor(self.button(MORE)));
                }
            }
            CANCEL_LINK => self.cancel_note_link(),
            BOLD => self.emphasize(true),
            ITALIC => self.emphasize(false),
            FORMAT_DOCUMENT => self.format_document(),
            THEME_SYSTEM => self.set_theme(store::Theme::System),
            THEME_LIGHT => self.set_theme(store::Theme::Light),
            THEME_DARK => self.set_theme(store::Theme::Dark),
            THEME_GRAPHITE => self.set_theme(store::Theme::Graphite),
            THEME_NORD => self.set_theme(store::Theme::Nord),
            THEME_DRACULA => self.set_theme(store::Theme::Dracula),
            THEME_SOLARIZED => self.set_theme(store::Theme::Solarized),
            id if (ZOOM_FIRST..ZOOM_FIRST + ZOOM_LEVELS.len() as u16).contains(&id) => {
                self.center_zoom(ZOOM_LEVELS[(id - ZOOM_FIRST) as usize]);
            }
            EDIT_CARD => self.edit_selected(),
            DELETE_CARD => self.delete_card(),
            PASTE_IMAGE => self.paste_image(true),
            DIRECTION => self.direction_menu(),
            AUTO_DIRECTION => self.set_direction(Direction::Auto),
            LTR_DIRECTION => self.set_direction(Direction::LeftToRight),
            RTL_DIRECTION => self.set_direction(Direction::RightToLeft),
            DELETE => self.delete_entry(),
            EXIT => self.exit(),
            SHOW => self.show(),
            DATA_FOLDER => {
                let path: Vec<_> = self
                    .library
                    .root
                    .as_os_str()
                    .encode_wide()
                    .chain([0])
                    .collect();
                ShellExecuteW(
                    self.hwnd,
                    wide("open").as_ptr(),
                    path.as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                );
            }
            _ => {}
        }
    }

    unsafe fn shortcut(&mut self, msg: &MSG) -> bool {
        if msg.message != WM_KEYDOWN {
            return false;
        }
        let key = msg.wParam as u16;
        let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
        let shift = GetKeyState(VK_SHIFT as i32) < 0;
        let alt = GetKeyState(VK_MENU as i32) < 0;
        if alt {
            return false;
        }
        let focused = GetFocus();
        if focused == self.editor || focused == self.card_editor {
            if !shift && ctrl && key == 0x56 || !ctrl && shift && key == VK_INSERT {
                let old_length = GetWindowTextLengthW(focused);
                let mut selection = [0i32; 2];
                SendMessageW(focused, WM_USER + 52, 0, selection.as_mut_ptr() as isize);
                SendMessageW(focused, WM_PASTE, 0, 0);
                if selection[0] != selection[1] || GetWindowTextLengthW(focused) != old_length {
                    self.changed(if focused == self.editor {
                        PendingChange::Body
                    } else {
                        PendingChange::Card
                    });
                }
                return true;
            }
            if ctrl && !shift && matches!(key, 0x42 | 0x49 | 0x55) {
                if focused == self.editor && key != 0x55 {
                    self.emphasize(key == 0x42);
                }
                return true;
            }
        }
        if self.gallery && focused == self.hwnd && !ctrl && self.gallery_key(key) {
            return true;
        }
        let command = if ctrl {
            match key {
                VK_SPACE if shift => QUICK_CAPTURE,
                0x4e => {
                    if shift {
                        NEW_BOARD
                    } else {
                        NEW_NOTE
                    }
                }
                0x4f => OPEN,
                0x53 if self.is_board() && shift => return false,
                0x53 => {
                    if shift {
                        SAVE_AS
                    } else {
                        SAVE
                    }
                }
                0x4b => {
                    if self.regions().compact && !self.narrow_library {
                        self.finish_card();
                        self.narrow_library = true;
                        self.layout();
                    } else if self.library.sidebar_hidden {
                        self.library.sidebar_hidden = false;
                        self.layout();
                    }
                    SetFocus(self.search);
                    SendMessageW(self.search, EM_SETSEL, 0, -1);
                    return true;
                }
                0x47 if shift => GALLERY,
                0x46 if shift && self.syntax().is_some() => FORMAT_DOCUMENT,
                0x46 if !shift && self.can_find_in_note() => FIND_IN_NOTE,
                0x48 if !shift && self.can_find_in_note() => REPLACE_IN_NOTE,
                0x50 if !self.is_board() && self.syntax().is_none() && !self.gallery => {
                    if self.previewing { WRITE } else { READ }
                }
                0x41 if shift => AUTO_DIRECTION,
                0x4c if shift => LTR_DIRECTION,
                0x52 if shift => RTL_DIRECTION,
                0x56 if self.is_board()
                    && self.board.preview_note.is_none()
                    && GetFocus() != self.title
                    && GetFocus() != self.search
                    && GetFocus() != self.card_editor =>
                {
                    PASTE_IMAGE
                }
                _ => return false,
            }
        } else {
            match key {
                VK_F3 if self.can_find_in_note() => {
                    self.repeat_find(shift);
                    return true;
                }
                VK_ESCAPE
                    if self.board.preview_note.is_some()
                        && !self.gallery
                        && self.regions().main_visible =>
                {
                    CLOSE_CANVAS_PREVIEW
                }
                VK_ESCAPE if self.board.editing.is_some() => {
                    self.finish_card();
                    SetFocus(self.hwnd);
                    return true;
                }
                VK_ESCAPE if GetFocus() == self.search => {
                    set_text(self.search, "");
                    self.rebuild_list();
                    return true;
                }
                VK_RETURN if GetFocus() == self.search => {
                    if let Some(&id) = self.filtered.first() {
                        self.select(id);
                        self.dismiss_narrow_library();
                        self.focus_document();
                    }
                    return true;
                }
                VK_RETURN if GetFocus() == self.list && self.regions().compact => {
                    if self.gallery
                        && let Some(&id) =
                            self.filtered
                                .get(SendMessageW(self.list, LB_GETCURSEL, 0, 0) as usize)
                    {
                        self.select(id);
                    }
                    self.dismiss_narrow_library();
                    self.focus_document();
                    return true;
                }
                VK_ESCAPE if self.narrow_library && self.regions().compact => {
                    self.dismiss_narrow_library();
                    self.focus_document();
                    return true;
                }
                VK_RETURN if GetFocus() == self.title => {
                    self.focus_document();
                    return true;
                }
                VK_RETURN if self.is_board() && GetFocus() == self.hwnd => OPEN_CARD_NOTE,
                VK_DELETE if self.is_board() && GetFocus() == self.hwnd => DELETE_CARD,
                VK_DELETE if GetFocus() == self.list && !self.linking_note => {
                    if let Some(&id) = self
                        .filtered
                        .get(SendMessageW(self.list, LB_GETCURSEL, 0, 0) as usize)
                    {
                        self.delete_entry_by_id(id);
                    }
                    return true;
                }
                VK_TAB if GetFocus() != self.editor && GetFocus() != self.card_editor => {
                    self.tab(shift);
                    return true;
                }
                _ => return false,
            }
        };
        self.command(command, 0);
        true
    }

    unsafe fn tab(&self, backwards: bool) {
        let mut order = vec![
            self.button(LIBRARY_TOGGLE),
            self.button(GALLERY),
            self.button(GROUPS),
            self.button(QUICK_CAPTURE),
            self.button(NEW_NOTE),
            self.button(NEW_BOARD),
            self.search,
            self.list,
            self.button(OPEN),
            self.button(SAVE),
            self.button(MORE),
            self.title,
        ];
        if self.gallery {
            order.extend([self.button(GALLERY_PREVIOUS), self.button(GALLERY_NEXT)]);
            if self.linking_note {
                order.push(self.button(CANCEL_LINK));
            }
        } else if self.is_board() {
            order.extend([
                self.button(ADD_TEXT),
                self.button(ADD_IMAGE),
                self.button(LINK_NOTE),
                self.button(BOARD_HOME),
                self.button(BOARD_ZOOM),
                self.button(CLOSE_CANVAS_PREVIEW),
                self.preview,
            ]);
        } else {
            order.extend([
                self.button(WRITE),
                self.button(REVEAL_CAPTURE),
                self.button(UNLOCK_NOTE),
                self.button(READ),
                self.button(DIRECTION),
                self.button(BOLD),
                self.button(ITALIC),
                self.button(FORMAT_DOCUMENT),
                self.editor,
                self.preview,
            ]);
        }
        order.retain(|&window| IsWindowVisible(window) != 0 && IsWindowEnabled(window) != 0);
        if order.is_empty() {
            return;
        }
        let index = order.iter().position(|&window| window == GetFocus());
        let next = match (index, backwards) {
            (Some(index), false) => (index + 1) % order.len(),
            (Some(index), true) => (index + order.len() - 1) % order.len(),
            (None, false) => 0,
            (None, true) => order.len() - 1,
        };
        SetFocus(order[next]);
    }

    fn button(&self, id: u16) -> HWND {
        self.buttons
            .iter()
            .find(|button| button.id == id)
            .map_or(null_mut(), |button| button.window)
    }

    fn is_board(&self) -> bool {
        self.library
            .current()
            .is_some_and(|entry| entry.kind == Kind::Canvas)
    }

    fn px(&self, number: i32) -> i32 {
        (number * self.dpi + 48) / 96
    }

    unsafe fn refresh(&self) {
        InvalidateRect(self.hwnd, null(), 0);
    }

    unsafe fn recreate_preview(&self) {
        let canvas = self.board.preview_note.is_some();
        let entry = if canvas {
            self.canvas_preview_entry()
        } else {
            self.library.current()
        };
        let Some(entry) = entry else {
            return;
        };
        let empty = if canvas {
            "_This note is empty._"
        } else {
            "_Nothing to preview yet. Switch to Write to start typing._"
        };
        let c = self.palette;
        stream_rtf(
            self.preview,
            &markdown::note_preview(entry, empty, [c.ink, c.accent, c.muted]),
        );
    }

    unsafe fn toggle_preview(&mut self, preview: bool) {
        if self.is_board()
            || self.is_private_note()
            || self.library.current().is_none()
            || preview == self.previewing
        {
            return;
        }
        self.sync_editor();
        self.previewing = preview;
        if preview {
            self.recreate_preview();
        }
        self.layout();
        self.focus_document();
    }

    unsafe fn focus_document(&self) {
        if self.gallery {
            SetFocus(self.hwnd);
        } else if self.previewing || self.board.preview_note.is_some() {
            SetFocus(self.preview);
        } else if self.is_board() {
            SetFocus(self.hwnd);
        } else if self.is_private_note() {
            let password = self
                .library
                .current()
                .is_some_and(store::Entry::has_password);
            SetFocus(self.button(if password {
                UNLOCK_NOTE
            } else {
                REVEAL_CAPTURE
            }));
        } else if self.library.current().is_some() {
            SetFocus(self.editor);
        }
    }

    unsafe fn dismiss_narrow_library(&mut self) {
        if self.narrow_library {
            self.narrow_library = false;
            self.layout();
        }
    }

    unsafe fn load_entry(&mut self, focus: bool) {
        self.body_changed = false;
        self.editor_changed = false;
        self.previewing = false;
        let retired = std::mem::take(&mut self.board.retired);
        self.board = board::Board::default();
        self.board.retired = retired;
        ShowWindow(self.card_editor, SW_HIDE);
        self.update_document_font();
        let syntax = self.syntax();
        if let Some(entry) = self.library.current() {
            set_cue(self.title, if entry.kind == Kind::Canvas { 3 } else { 2 });
            set_text(self.title, &entry.title);
            if entry.kind == Kind::Note && entry.private.is_none() {
                set_editor_text(self.editor, &entry.body);
                if let Some(syntax) = syntax {
                    edit_direction(self.editor, Direction::LeftToRight, &entry.body);
                    document::highlight(self.editor, syntax, &entry.body, self.palette, self.dark);
                } else {
                    edit_direction(self.editor, entry.direction, &entry.body);
                    editor_colors(self.editor, self.palette.ink, self.palette.field);
                }
                SendMessageW(self.editor, EM_SETSEL, 0, 0);
                SendMessageW(self.editor, EM_EMPTYUNDOBUFFER, 0, 0);
            } else {
                set_editor_text(self.editor, "");
            }
            if let Some(card) = entry.cards.first() {
                self.board.pan = POINT {
                    x: (32 - card.x).max(0),
                    y: (32 - card.y).max(0),
                };
            }
        } else {
            set_text(self.title, "");
            set_editor_text(self.editor, "");
        }
        self.layout();
        if focus {
            self.focus_document();
        }
    }

    unsafe fn select(&mut self, id: u64) {
        if self.linking_note {
            self.linking_note = false;
            self.gallery = false;
            self.dismiss_narrow_library();
            set_text(self.search, "");
            self.rebuild_list();
            self.link_note_card(id, None);
            self.layout();
            self.focus_document();
            return;
        }
        let gallery = std::mem::take(&mut self.gallery);
        if self.library.active == Some(id) {
            if gallery {
                self.layout();
            }
            return;
        }
        self.finish_card();
        self.sync_editor();
        self.library.active = Some(id);
        self.notice.clear();
        self.mark_dirty();
        self.load_entry(false);
        InvalidateRect(self.list, null(), 0);
    }

    unsafe fn create(&mut self, kind: Kind) {
        self.linking_note = false;
        self.gallery = false;
        self.finish_card();
        self.sync_editor();
        let group = self.selected_group().map(|group| group.id);
        self.library.create(kind).group = group;
        self.narrow_library = false;
        self.notice.clear();
        set_text(self.search, "");
        self.rebuild_list();
        self.load_entry(true);
        if kind == Kind::Canvas {
            SetFocus(self.title);
        }
        self.mark_dirty();
    }

    unsafe fn rebuild_list(&mut self) {
        self.sync_editor();
        let query = get_text(self.search).trim().to_lowercase();
        let top = SendMessageW(self.list, LB_GETTOPINDEX, 0, 0);
        SendMessageW(self.list, WM_SETREDRAW, 0, 0);
        SendMessageW(self.list, LB_RESETCONTENT, 0, 0);
        self.filtered.clear();
        for entry in self.library.entries.iter().rev().filter(|entry| {
            let visible = if self.linking_note {
                entry.kind == Kind::Note && entry.private.is_none()
            } else {
                self.library.group_filter.matches(entry)
            };
            visible && entry.matches(&query)
        }) {
            let name: String = entry.name().chars().take(170).collect();
            SendMessageW(self.list, LB_ADDSTRING, 0, wide(&name).as_ptr() as isize);
            self.filtered.push(entry.id);
        }
        let selected = self
            .filtered
            .iter()
            .position(|id| Some(*id) == self.library.active);
        if let Some(index) = selected {
            SendMessageW(self.list, LB_SETCURSEL, index, 0);
        }
        if top > 0 && (top as usize) < self.filtered.len() {
            SendMessageW(self.list, LB_SETTOPINDEX, top as usize, 0);
        }
        SendMessageW(self.list, WM_SETREDRAW, 1, 0);
        let area = self.regions();
        place(
            self.list,
            area.list,
            area.sidebar_visible && !self.filtered.is_empty(),
        );
        InvalidateRect(self.list, null(), 1);
        self.refresh();
        if self.gallery {
            self.layout();
        }
    }

    unsafe fn changed(&mut self, change: PendingChange) {
        if self.library.current().is_none() {
            return;
        }
        match change {
            PendingChange::Title => self.sync_change(change),
            PendingChange::Body => self.body_changed = true,
            PendingChange::Card if self.board.editing.is_none() => return,
            PendingChange::Card => {}
        }
        self.editor_changed = true;
        self.notice.clear();
        self.mark_dirty();
    }

    unsafe fn sync_change(&mut self, change: PendingChange) {
        let syntax = self.syntax();
        let Some(entry) = self.library.current_mut() else {
            return;
        };
        match change {
            PendingChange::Title => entry.title = get_text(self.title),
            PendingChange::Body if entry.private.is_none() => {
                entry.body = normalized(&get_text(self.editor));
                if let Some(syntax) = syntax {
                    document::highlight(self.editor, syntax, &entry.body, self.palette, self.dark);
                } else if entry.direction == Direction::Auto {
                    edit_direction(self.editor, Direction::Auto, &entry.body);
                }
            }
            PendingChange::Body => return,
            PendingChange::Card => {
                if let Some(index) = self.board.editing
                    && let Some(card) = entry.cards.get_mut(index)
                    && let store::Content::Text(value) = &mut card.content
                {
                    *value = normalized(&get_text(self.card_editor));
                    if card.direction == Direction::Auto {
                        edit_direction(self.card_editor, Direction::Auto, value);
                    }
                }
            }
        }
        entry.modified = store::now();
    }

    unsafe fn sync_editor(&mut self) {
        if self.body_changed {
            self.body_changed = false;
            self.sync_change(PendingChange::Body);
        }
        if self.board.editing.is_some() && self.editor_changed {
            self.sync_change(PendingChange::Card);
        }
    }

    unsafe fn mark_dirty(&mut self) {
        let was_dirty = self.dirty;
        self.dirty = true;
        SetTimer(self.hwnd, SAVE_TIMER, 550, None);
        if !was_dirty {
            self.refresh();
        }
    }

    unsafe fn flush(&mut self, show_error: bool) -> bool {
        self.sync_editor();
        if !self.dirty {
            return true;
        }
        match self.library.save() {
            Ok(()) => {
                self.dirty = false;
                self.save_error = None;
                self.board.remove_retired_assets(&self.library.root);
                if self.editor_changed {
                    self.editor_changed = false;
                    self.rebuild_list();
                }
                self.refresh();
                true
            }
            Err(error) => {
                self.save_error = Some(error.to_string());
                self.refresh();
                if show_error {
                    message(
                        self.hwnd,
                        &format!("The notes library could not be saved.\n\n{error}"),
                        MB_ICONERROR,
                    );
                }
                false
            }
        }
    }

    unsafe fn open_path(&mut self, path: PathBuf) {
        let Some(id) = self.import_note(path) else {
            return;
        };
        // Opening an explicit file leaves any active picker and opens the note.
        self.linking_note = false;
        set_text(self.search, "");
        self.select(id);
        self.rebuild_list();
        self.focus_document();
    }

    unsafe fn import_note(&mut self, path: PathBuf) -> Option<u64> {
        let path = fs::canonicalize(&path).unwrap_or(path);
        if let Some(id) = self
            .library
            .entries
            .iter()
            .find(|entry| {
                entry.source.as_ref().is_some_and(|source| {
                    source.path == path
                        || source
                            .path
                            .to_string_lossy()
                            .eq_ignore_ascii_case(&path.to_string_lossy())
                })
            })
            .map(|entry| entry.id)
        {
            return Some(id);
        }
        let result = store::read_limited(&path, MAX_TEXT).and_then(|bytes| {
            let (body, format) = TextFormat::decode(&bytes)?;
            Ok((
                normalized(&body),
                Source {
                    path: path.clone(),
                    fingerprint: store::fingerprint(&bytes),
                    format,
                },
            ))
        });
        match result {
            Ok((body, source)) => {
                let active = self.library.active;
                let entry = self.library.create(Kind::Note);
                entry.title = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                entry.body = body;
                entry.source = Some(source);
                let id = entry.id;
                self.library.active = active;
                self.mark_dirty();
                Some(id)
            }
            Err(error) => {
                message(
                    self.hwnd,
                    &format!("Could not open {}.\n\n{error}", path.display()),
                    MB_ICONERROR,
                );
                None
            }
        }
    }

    unsafe fn save_current(&mut self, save_as: bool) {
        self.sync_editor();
        if self.is_private_note() {
            if !save_as {
                self.flush(true);
            }
            return;
        }
        let Some(entry) = self.library.current() else {
            return;
        };
        if entry.kind == Kind::Canvas {
            self.flush(true);
            return;
        }
        if entry.source.is_none() && !save_as {
            if self.flush(true) {
                self.notice = "Saved to library".to_owned();
                self.refresh();
            }
            return;
        }
        let format = entry
            .source
            .as_ref()
            .map_or_else(TextFormat::default, |source| source.format);
        let path = if !save_as {
            let source = entry.source.as_ref().unwrap();
            let current =
                store::read_limited(&source.path, MAX_TEXT).map(|bytes| store::fingerprint(&bytes));
            if !current.is_ok_and(|hash| hash == source.fingerprint)
                && message(
                    self.hwnd,
                    "This file changed or was moved since it was opened. Write the current note to that path?",
                    MB_ICONWARNING | MB_YESNO | MB_DEFBUTTON2,
                ) != IDYES
            {
                return;
            }
            source.path.clone()
        } else {
            let name = entry
                .source
                .as_ref()
                .and_then(|source| source.path.file_name())
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    let stem: String = entry
                        .name()
                        .chars()
                        .take(65)
                        .map(|ch| {
                            if ch.is_control() || "\\/:*?\"<>|".contains(ch) {
                                '-'
                            } else {
                                ch
                            }
                        })
                        .collect();
                    PathBuf::from(format!("{stem}.md"))
                });
            let ext = name
                .extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or("md");
            let Some(path) = choose_file(self.hwnd, true, TEXT_FILTER, Some(&name), ext) else {
                return;
            };
            path
        };
        let format = if save_as { format.for_copy() } else { format };
        let result = format.encode(&entry.body).and_then(|bytes| {
            store::atomic_write(&path, &bytes)?;
            Ok(store::fingerprint(&bytes))
        });
        match result {
            Ok(fingerprint) => {
                let previous_syntax = self.syntax();
                let path = fs::canonicalize(&path).unwrap_or(path);
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                self.library.current_mut().unwrap().source = Some(Source {
                    path,
                    fingerprint,
                    format,
                });
                if previous_syntax != self.syntax() {
                    self.load_entry(true);
                }
                self.mark_dirty();
                self.notice = format!("Saved {name}");
                self.flush(true);
            }
            Err(error) => {
                message(
                    self.hwnd,
                    &format!("Could not save {}.\n\n{error}", path.display()),
                    MB_ICONERROR,
                );
            }
        }
    }

    fn text_direction(&self) -> Option<Direction> {
        let entry = self.library.current()?;
        if entry.kind == Kind::Note {
            Some(entry.direction)
        } else {
            let card = entry.cards.get(self.board.selected?)?;
            matches!(card.content, store::Content::Text(_)).then_some(card.direction)
        }
    }

    unsafe fn set_direction(&mut self, direction: Direction) {
        let Some(old_direction) = self.text_direction() else {
            return;
        };
        if old_direction == direction {
            return;
        }
        self.sync_editor();
        let entry = self.library.current_mut().unwrap();
        if entry.kind == Kind::Note {
            entry.direction = direction;
            edit_direction(self.editor, direction, &entry.body);
            if self.previewing {
                self.recreate_preview();
            }
            self.focus_document();
        } else {
            let index = self.board.selected.unwrap();
            let card = &mut entry.cards[index];
            card.direction = direction;
            if self.board.editing == Some(index)
                && let store::Content::Text(value) = &card.content
            {
                edit_direction(self.card_editor, direction, value);
            }
        }
        self.mark_dirty();
        InvalidateRect(self.button(DIRECTION), null(), 0);
        self.refresh();
    }

    fn direction_options(&self) -> [(u16, &'static str, bool); 3] {
        let direction = self.text_direction();
        [
            (
                AUTO_DIRECTION,
                if direction == Some(Direction::Auto) {
                    "✓  Automatic direction\tCtrl+Shift+A"
                } else {
                    "Automatic direction\tCtrl+Shift+A"
                },
                direction.is_some(),
            ),
            (
                LTR_DIRECTION,
                if direction == Some(Direction::LeftToRight) {
                    "✓  Left to right\tCtrl+Shift+L"
                } else {
                    "Left to right\tCtrl+Shift+L"
                },
                direction.is_some(),
            ),
            (
                RTL_DIRECTION,
                if direction == Some(Direction::RightToLeft) {
                    "✓  Right to left\tCtrl+Shift+R"
                } else {
                    "Right to left\tCtrl+Shift+R"
                },
                direction.is_some(),
            ),
        ]
    }

    unsafe fn direction_menu(&mut self) {
        let mut bounds = RECT::default();
        GetWindowRect(self.button(DIRECTION), &mut bounds);
        self.popup(
            POINT {
                x: bounds.left,
                y: bounds.bottom + self.px(4),
            },
            &self.direction_options(),
        );
    }

    unsafe fn delete_entry(&mut self) {
        if let Some(id) = self.library.active {
            self.delete_entry_by_id(id);
        }
    }

    unsafe fn delete_entry_by_id(&mut self, id: u64) {
        let Some(index) = self.library.entries.iter().position(|entry| entry.id == id) else {
            return;
        };
        let entry = &self.library.entries[index];
        let name: String = entry.name().chars().take(90).collect();
        if message(
            self.hwnd,
            &format!("Delete “{name}” from the library? Linked files will stay on disk."),
            MB_ICONWARNING | MB_YESNO | MB_DEFBUTTON2,
        ) != IDYES
        {
            return;
        }
        let active = self.library.active == Some(id);
        if active {
            self.finish_card();
        } else {
            self.sync_editor();
        }
        let removed = self.library.entries.remove(index);
        if active {
            self.library.active = self.library.entries[index..]
                .iter()
                .chain(self.library.entries[..index].iter().rev())
                .find(|entry| self.library.group_filter.matches(entry))
                .map(|entry| entry.id);
        } else if self.board.preview_note == Some(id) {
            self.close_canvas_preview();
        }
        self.notice.clear();
        let assets = removed
            .cards
            .into_iter()
            .filter_map(|card| match card.content {
                store::Content::Image { asset, .. } => Some(asset),
                _ => None,
            });
        if active {
            self.load_entry(false);
        }
        self.board.retired.extend(assets);
        self.rebuild_list();
        self.mark_dirty();
        self.flush(true);
    }

    unsafe fn popup(&mut self, location: POINT, items: &[(u16, &str, bool)]) {
        let selected = self.popup_choice(location, items);
        if selected != 0 {
            self.command(selected, 0);
        }
    }

    unsafe fn popup_choice(&self, location: POINT, items: &[(u16, &str, bool)]) -> u16 {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return 0;
        }
        for &(id, title, enabled) in items {
            if id == 0 {
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            } else {
                AppendMenuW(
                    menu,
                    MF_STRING | if enabled { MF_ENABLED } else { MF_GRAYED },
                    id as usize,
                    wide(title).as_ptr(),
                );
            }
        }
        let selected = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            location.x,
            location.y,
            0,
            self.hwnd,
            null(),
        );
        DestroyMenu(menu);
        PostMessageW(self.hwnd, WM_NULL, 0, 0);
        selected as u16
    }

    unsafe fn more_menu(&mut self) {
        let button = self.button(MORE);
        let mut location = RECT::default();
        GetWindowRect(button, &mut location);
        let has_current = self.library.current().is_some();
        let has_note = has_current && !self.is_board();
        let theme = self.library.theme;
        let check = |choice, label, selected| if theme == choice { selected } else { label };
        self.popup(
            POINT {
                x: location.left,
                y: location.bottom + self.px(4),
            },
            &[
                (GALLERY, "Library overview\tCtrl+Shift+G", true),
                (QUICK_CAPTURE, "Quick capture…\tCtrl+Shift+Space", true),
                (NEW_PASSWORD_NOTE, "New password-protected note…", true),
                (
                    TOGGLE_WIDGET,
                    if self.widget.is_null() {
                        "Show desktop widget"
                    } else {
                        "Hide desktop widget"
                    },
                    true,
                ),
                (OPEN_INBOX, "Open Inbox", true),
                (GROUPS, "Library groups…", !self.linking_note),
                (
                    ORGANIZE_ITEM,
                    "Organize current item…",
                    has_current && !self.linking_note,
                ),
                (LIBRARY_TOGGLE, "Toggle library sidebar", true),
                (
                    TOGGLE_LINE_NUMBERS,
                    if self.library.line_numbers {
                        "Hide line numbers"
                    } else {
                        "Show line numbers"
                    },
                    has_note
                        && !self.gallery
                        && !self.previewing
                        && !self.is_private_note()
                        && !self.line_number_gutter.is_null(),
                ),
                (0, "", true),
                (
                    FIND_IN_NOTE,
                    "Find in note…\tCtrl+F",
                    self.can_find_in_note(),
                ),
                (
                    REPLACE_IN_NOTE,
                    "Replace in note…\tCtrl+H",
                    self.can_find_in_note(),
                ),
                (
                    BOLD,
                    "Bold\tCtrl+B",
                    has_note && self.syntax().is_none() && !self.gallery,
                ),
                (
                    ITALIC,
                    "Italic\tCtrl+I",
                    has_note && self.syntax().is_none() && !self.gallery,
                ),
                (
                    FORMAT_DOCUMENT,
                    "Format document\tCtrl+Shift+F",
                    has_note && self.syntax().is_some() && !self.gallery,
                ),
                (0, "", true),
                (
                    SAVE_AS,
                    "Save file as…\tCtrl+Shift+S",
                    has_note && !self.gallery && !self.is_private_note(),
                ),
                (DELETE, "Delete from library…", has_current),
                (0, "", true),
                (
                    THEME_SYSTEM,
                    if self.library.theme == store::Theme::System {
                        "✓  Theme: System"
                    } else {
                        "Theme: System"
                    },
                    true,
                ),
                (
                    THEME_LIGHT,
                    if self.library.theme == store::Theme::Light {
                        "✓  Theme: Light"
                    } else {
                        "Theme: Light"
                    },
                    true,
                ),
                (
                    THEME_DARK,
                    if self.library.theme == store::Theme::Dark {
                        "✓  Theme: Dark"
                    } else {
                        "Theme: Dark"
                    },
                    true,
                ),
                (
                    THEME_GRAPHITE,
                    check(
                        store::Theme::Graphite,
                        "Theme: Graphite",
                        "✓  Theme: Graphite",
                    ),
                    true,
                ),
                (
                    THEME_NORD,
                    check(store::Theme::Nord, "Theme: Nord", "✓  Theme: Nord"),
                    true,
                ),
                (
                    THEME_DRACULA,
                    check(store::Theme::Dracula, "Theme: Dracula", "✓  Theme: Dracula"),
                    true,
                ),
                (
                    THEME_SOLARIZED,
                    check(
                        store::Theme::Solarized,
                        "Theme: Solarized Light",
                        "✓  Theme: Solarized Light",
                    ),
                    true,
                ),
                (0, "", true),
                (DATA_FOLDER, "Open notes folder", true),
                (EXIT, "Exit Still", true),
            ],
        );
    }

    unsafe fn tray_menu(&mut self) {
        let mut location = POINT::default();
        GetCursorPos(&mut location);
        SetForegroundWindow(self.hwnd);
        self.popup(
            location,
            &[
                (
                    SHOW,
                    if self.main_hotkey {
                        "Open Still\tCtrl+Alt+F9"
                    } else {
                        "Open Still"
                    },
                    true,
                ),
                (QUICK_CAPTURE, "Quick capture…", true),
                (OPEN_INBOX, "Open Inbox", true),
                (
                    TOGGLE_WIDGET,
                    if self.widget.is_null() {
                        "Show desktop widget"
                    } else {
                        "Hide desktop widget"
                    },
                    true,
                ),
                (0, "", true),
                (EXIT, "Exit Still", true),
            ],
        );
    }

    unsafe fn show(&mut self) {
        self.apply_theme();
        if IsIconic(self.hwnd) != 0 {
            ShowWindow(self.hwnd, SW_RESTORE);
        }
        ShowWindow(self.hwnd, SW_SHOW);
        SetForegroundWindow(self.hwnd);
        self.layout();
    }

    unsafe fn show_widget(&mut self) -> bool {
        if self.widget.is_null() {
            self.widget = widget::create(self.hwnd, self.library.widget_position);
            if self.widget.is_null() {
                return false;
            }
            ShowWindow(self.widget, SW_SHOWNOACTIVATE);
        }
        true
    }

    unsafe fn hide_widget(&mut self) {
        if self.widget.is_null() {
            return;
        }
        self.library.widget_position = widget::position(self.widget);
        DestroyWindow(self.widget);
        self.widget = null_mut();
        self.library.widget_visible = false;
        self.mark_dirty();
    }

    unsafe fn hide(&mut self) {
        self.finish_card();
        if !self.flush(true) {
            return;
        }
        self.board.images.clear();
        self.board.inline_previews = inline_preview::InlinePreviews::default();
        ShowWindow(self.hwnd, SW_HIDE);
    }

    unsafe fn exit(&mut self) {
        self.finish_card();
        if !self.flush(true) {
            return;
        }
        self.cleanup();
        DestroyWindow(self.hwnd);
    }

    unsafe fn cleanup(&mut self) {
        if !self.widget.is_null() {
            DestroyWindow(self.widget);
            self.widget = null_mut();
        }
        if self.tray {
            tray_icon(self.hwnd, NIM_DELETE, null_mut());
            self.tray = false;
        }
        if self.hotkey {
            UnregisterHotKey(self.hwnd, CAPTURE_HOTKEY);
            self.hotkey = false;
        }
        if self.main_hotkey {
            UnregisterHotKey(self.hwnd, MAIN_HOTKEY);
            self.main_hotkey = false;
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        unsafe {
            theme::clear();
        }
    }
}

use super::native::{rgb, wide};
use crate::store::Theme;
use std::{cell::Cell, mem::size_of, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{
        Dwm::{
            DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
            DwmSetWindowAttribute,
        },
        Gdi::*,
    },
    System::Registry::*,
    UI::WindowsAndMessaging::*,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Palette {
    pub paper: u32,
    pub side: u32,
    pub field: u32,
    pub card: u32,
    pub board: u32,
    pub ink: u32,
    pub muted: u32,
    pub border: u32,
    pub accent: u32,
    pub selected: u32,
    pub badge: u32,
    pub primary: u32,
    pub pressed: u32,
    pub on_primary: u32,
    pub shadow: u32,
    pub dot: u32,
    pub warning: u32,
}

impl Palette {
    pub fn for_theme(theme: Theme, dark: bool) -> Self {
        match theme {
            Theme::Graphite => Self::GRAPHITE,
            Theme::Nord => Self::NORD,
            Theme::Dracula => Self::DRACULA,
            Theme::Solarized => Self::SOLARIZED,
            _ if dark => Self::DARK,
            _ => Self::LIGHT,
        }
    }

    const GRAPHITE: Self = Self {
        paper: hex(0x191a1d),
        side: hex(0x222327),
        field: hex(0x25262b),
        card: hex(0x303138),
        board: hex(0x1e1f23),
        ink: hex(0xededf1),
        muted: hex(0xacadb7),
        border: hex(0x42444d),
        accent: hex(0xb5c9ed),
        selected: hex(0x343b4b),
        badge: hex(0x41495c),
        primary: hex(0xb5c9ed),
        pressed: hex(0x95add9),
        on_primary: hex(0x222b3d),
        shadow: hex(0x141519),
        dot: hex(0x3c3e47),
        warning: hex(0xff9e9e),
    };

    const NORD: Self = Self {
        paper: hex(0x2e3440),
        side: hex(0x353d4c),
        field: hex(0x3b4252),
        card: hex(0x434c5e),
        board: hex(0x313848),
        ink: hex(0xeceff4),
        muted: hex(0xb8c4d7),
        border: hex(0x515d73),
        accent: hex(0x88c0d0),
        selected: hex(0x455b71),
        badge: hex(0x4b6580),
        primary: hex(0x88c0d0),
        pressed: hex(0x76aabc),
        on_primary: hex(0x223340),
        shadow: hex(0x242a34),
        dot: hex(0x49566a),
        warning: hex(0xf0a0a7),
    };

    const DRACULA: Self = Self {
        paper: hex(0x242530),
        side: hex(0x2a2b39),
        field: hex(0x282a36),
        card: hex(0x353648),
        board: hex(0x232430),
        ink: hex(0xf8f8f2),
        muted: hex(0xb9b8d1),
        border: hex(0x4e5068),
        accent: hex(0xbd93f9),
        selected: hex(0x403554),
        badge: hex(0x51426a),
        primary: hex(0xbd93f9),
        pressed: hex(0xaa7de8),
        on_primary: hex(0x29183c),
        shadow: hex(0x1b1b26),
        dot: hex(0x42445a),
        warning: hex(0xff8a96),
    };

    const SOLARIZED: Self = Self {
        paper: hex(0xfdf6e3),
        side: hex(0xeee8d5),
        field: hex(0xfff9e9),
        card: hex(0xfffbf0),
        board: hex(0xf2eacf),
        ink: hex(0x234650),
        muted: hex(0x526c70),
        border: hex(0xdad2b9),
        accent: hex(0x126b70),
        selected: hex(0xd9e5d8),
        badge: hex(0xc8dbd0),
        primary: hex(0x126b70),
        pressed: hex(0x0e575c),
        on_primary: hex(0xffffff),
        shadow: hex(0xe5dbc1),
        dot: hex(0xcabf9d),
        warning: hex(0xa03430),
    };

    pub const LIGHT: Self = Self {
        paper: rgb(250, 250, 245),
        side: rgb(238, 240, 231),
        field: rgb(253, 253, 249),
        card: rgb(255, 255, 255),
        board: rgb(241, 243, 234),
        ink: rgb(35, 49, 39),
        muted: rgb(83, 99, 86),
        border: rgb(216, 223, 211),
        accent: rgb(45, 84, 58),
        selected: rgb(223, 234, 218),
        badge: rgb(206, 225, 202),
        primary: rgb(45, 84, 58),
        pressed: rgb(33, 66, 44),
        on_primary: rgb(255, 255, 255),
        shadow: rgb(227, 232, 220),
        dot: rgb(188, 202, 179),
        warning: rgb(156, 53, 44),
    };

    pub const DARK: Self = Self {
        paper: rgb(26, 31, 28),
        side: rgb(31, 38, 34),
        field: rgb(32, 40, 35),
        card: rgb(41, 50, 44),
        board: rgb(28, 35, 31),
        ink: rgb(231, 239, 232),
        muted: rgb(164, 183, 171),
        border: rgb(58, 73, 65),
        accent: rgb(166, 218, 173),
        selected: rgb(49, 69, 57),
        badge: rgb(59, 84, 68),
        primary: rgb(174, 222, 178),
        pressed: rgb(150, 205, 156),
        on_primary: rgb(28, 54, 34),
        shadow: rgb(20, 27, 23),
        dot: rgb(59, 76, 66),
        warning: rgb(255, 158, 145),
    };
}

const fn hex(value: u32) -> u32 {
    rgb((value >> 16) & 255, (value >> 8) & 255, value & 255)
}

pub(super) fn wants_dark(theme: Theme) -> bool {
    match theme {
        Theme::Light | Theme::Solarized => false,
        Theme::Dark | Theme::Graphite | Theme::Nord | Theme::Dracula => true,
        Theme::System => {
            let mut light = 1u32;
            let mut len = size_of::<u32>() as u32;
            unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
                    wide("AppsUseLightTheme").as_ptr(),
                    RRF_RT_REG_DWORD,
                    null_mut(),
                    (&mut light as *mut u32).cast(),
                    &mut len,
                ) == ERROR_SUCCESS
                    && light == 0
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Brushes {
    paper: HBRUSH,
    field: HBRUSH,
    side: HBRUSH,
}

thread_local! {
    static BRUSHES: Cell<Brushes> = Cell::new(Brushes::default());
    static COLORS: Cell<Palette> = const { Cell::new(Palette::LIGHT) };
}

unsafe fn delete(brushes: Brushes) {
    for brush in [brushes.paper, brushes.field, brushes.side] {
        if !brush.is_null() {
            DeleteObject(brush);
        }
    }
}

pub(super) unsafe fn install(hwnd: HWND, colors: Palette, dark: bool) {
    COLORS.set(colors);
    delete(BRUSHES.replace(Brushes {
        paper: CreateSolidBrush(colors.paper),
        field: CreateSolidBrush(colors.field),
        side: CreateSolidBrush(colors.side),
    }));
    apply_frame(hwnd, colors, dark);
}

pub(super) unsafe fn apply_frame(hwnd: HWND, colors: Palette, dark: bool) {
    let enable = i32::from(dark);
    DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
        (&enable as *const i32).cast(),
        size_of::<i32>() as u32,
    );
    for (attribute, color) in [
        (DWMWA_CAPTION_COLOR, colors.side),
        (DWMWA_TEXT_COLOR, colors.ink),
    ] {
        DwmSetWindowAttribute(
            hwnd,
            attribute as u32,
            (&color as *const u32).cast(),
            size_of::<u32>() as u32,
        );
    }
    RedrawWindow(
        hwnd,
        std::ptr::null(),
        null_mut(),
        RDW_FRAME | RDW_INVALIDATE,
    );
}

pub(super) fn colors() -> Palette {
    COLORS.get()
}

pub(super) unsafe fn clear() {
    delete(BRUSHES.take());
}

pub(super) unsafe fn dialog_color(dc: HDC) -> LRESULT {
    let colors = colors();
    SetTextColor(dc, colors.ink);
    SetBkColor(dc, colors.paper);
    BRUSHES.get().paper as isize
}

// A native child can ask for its brush inside SetWindowPos or WM_SETREDRAW,
// while the parent already holds a mutable borrow of the application state.
pub(super) unsafe fn control_color(
    msg: u32,
    dc: HDC,
    child: HWND,
    title_id: u16,
) -> Option<LRESULT> {
    let brushes = BRUSHES.get();
    let colors = colors();
    let (background, brush) = match msg {
        WM_CTLCOLORLISTBOX => (colors.side, brushes.side),
        WM_CTLCOLOREDIT if GetDlgCtrlID(child) == i32::from(title_id) => {
            (colors.paper, brushes.paper)
        }
        WM_CTLCOLOREDIT => (colors.field, brushes.field),
        _ => return None,
    };
    if brush.is_null() {
        return None;
    }
    SetTextColor(dc, colors.ink);
    SetBkColor(dc, background);
    Some(brush as isize)
}

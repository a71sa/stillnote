use super::*;
use crate::store::{Card, Content};
use image::{DynamicImage, ImageFormat, ImageReader, Limits, RgbaImage};
use std::{
    collections::HashMap,
    io::{self, Cursor},
    os::windows::ffi::OsStringExt,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
};

const IMAGE_FILTER: &str = "Images (*.png;*.jpg;*.jpeg;*.gif;*.bmp;*.webp)\0*.png;*.jpg;*.jpeg;*.gif;*.bmp;*.webp\0All files (*.*)\0*.*\0";
const MAX_IMAGE: usize = 40 * 1024 * 1024;
const IMAGE_EDGE: u32 = 8192;
const CF_BITMAP: u32 = 2;

pub(super) struct Board {
    pub pan: POINT,
    pub zoom: i32,
    pub scroll: HashMap<usize, CardScroll>,
    pub selected: Option<usize>,
    pub editing: Option<usize>,
    pub preview_note: Option<u64>,
    pub images: HashMap<String, Option<Thumbnail>>,
    pub inline_previews: inline_preview::InlinePreviews,
    pub retired: Vec<String>,
    drag: Option<Drag>,
    suppress_context: bool,
    zoom_wheel_delta: i32,
    scaled_font: Option<(i32, HFONT)>,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            pan: POINT::default(),
            zoom: 100,
            scroll: HashMap::new(),
            selected: None,
            editing: None,
            preview_note: None,
            images: HashMap::new(),
            inline_previews: inline_preview::InlinePreviews::default(),
            retired: Vec::new(),
            drag: None,
            suppress_context: false,
            zoom_wheel_delta: 0,
            scaled_font: None,
        }
    }
}

impl Drop for Board {
    fn drop(&mut self) {
        if let Some((_, font)) = self.scaled_font {
            unsafe {
                DeleteObject(font);
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct CardScroll {
    pub offset: i32,
    pub limit: i32,
}

#[derive(Clone, Copy)]
enum Target {
    Move(usize),
    Resize(usize),
    Pan,
}

struct Drag {
    target: Target,
    start: POINT,
    origin: POINT,
    moved: bool,
}

pub(super) struct Thumbnail {
    width: i32,
    height: i32,
    bgra: Vec<u8>,
    aspect: f32,
}

impl Thumbnail {
    pub(super) fn decode(bytes: &[u8], matte: u32) -> Result<Self, String> {
        let mut reader = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|error| error.to_string())?;
        let mut limits = Limits::default();
        limits.max_image_width = Some(IMAGE_EDGE);
        limits.max_image_height = Some(IMAGE_EDGE);
        limits.max_alloc = Some(128 * 1024 * 1024);
        reader.limits(limits);
        let image = reader.decode().map_err(|error| error.to_string())?;
        let aspect = image.width() as f32 / image.height().max(1) as f32;
        let rgba = image.thumbnail(480, 480).into_rgba8();
        let (width, height) = rgba.dimensions();
        let mut bgra = rgba.into_raw();
        // GDI's DIB path uses BGRX. Composite alpha against the card.
        for pixel in bgra.as_chunks_mut::<4>().0 {
            let alpha = u32::from(pixel[3]);
            for (index, channel) in pixel[..3].iter_mut().enumerate() {
                let background = (matte >> (8 * index)) & 255;
                *channel = ((u32::from(*channel) * alpha + background * (255 - alpha)) / 255) as u8;
            }
            pixel.swap(0, 2);
            pixel[3] = 0;
        }
        Ok(Self {
            width: width as i32,
            height: height as i32,
            bgra,
            aspect,
        })
    }

    pub(super) unsafe fn draw(&self, dc: HDC, area: RECT) {
        let width = area.right - area.left;
        let height = area.bottom - area.top;
        if width <= 0 || height <= 0 {
            return;
        }
        let scale =
            (width as f64 / f64::from(self.width)).min(height as f64 / f64::from(self.height));
        let w = (f64::from(self.width) * scale).round() as i32;
        let h = (f64::from(self.height) * scale).round() as i32;
        let x = area.left + (width - w) / 2;
        let y = area.top + (height - h) / 2;
        let info = bitmap_info(self.width, self.height);
        SetStretchBltMode(dc, HALFTONE);
        StretchDIBits(
            dc,
            x,
            y,
            w,
            h,
            0,
            0,
            self.width,
            self.height,
            self.bgra.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
}

fn bitmap_info(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    }
}

impl Board {
    pub(super) unsafe fn card_font(&mut self, size: i32) -> HFONT {
        if let Some((old_size, handle)) = self.scaled_font {
            if old_size == size {
                return handle;
            }
            DeleteObject(handle);
        }
        let handle = font(size, 400, "Segoe UI");
        self.scaled_font = Some((size, handle));
        handle
    }

    pub(super) fn remove_retired_assets(&mut self, root: &Path) {
        self.retired.retain(
            |asset| match fs::remove_file(root.join("images").join(asset)) {
                Ok(()) => false,
                Err(error) => error.kind() != io::ErrorKind::NotFound,
            },
        );
    }
}

impl App {
    pub(super) fn board_scale(&self) -> f64 {
        f64::from(self.dpi) * f64::from(self.board.zoom) / 9600.0
    }

    pub(super) fn board_px(&self, world: i32) -> i32 {
        (f64::from(world) * self.board_scale()).round() as i32
    }

    pub(super) fn board_card_rect(&self, area: RECT, card: &Card) -> RECT {
        rect(
            area.left + self.board_px(card.x + self.board.pan.x),
            area.top + self.board_px(card.y + self.board.pan.y),
            self.board_px(card.width),
            self.board_px(card.height),
        )
    }

    pub(super) fn resize_rect(&self, card: RECT) -> RECT {
        let size = self.board_px(18).max(self.px(11));
        rect(card.right - size, card.bottom - size, size, size)
    }

    pub(super) unsafe fn place_card_editor(&self) {
        let area = self.regions().content;
        let Some(card) = self
            .board
            .editing
            .and_then(|index| self.library.current()?.cards.get(index))
        else {
            ShowWindow(self.card_editor, SW_HIDE);
            return;
        };
        let bounds = inset(
            self.board_card_rect(area, card),
            self.board_px(14),
            self.board_px(21),
        );
        SendMessageW(
            self.card_editor,
            WM_USER + 225,
            self.board.zoom as usize,
            100,
        );
        let mut field = RECT::default();
        IntersectRect(&mut field, &bounds, &inset(area, 2, 2));
        place(
            self.card_editor,
            field,
            field.right > field.left && field.bottom > field.top,
        );
    }

    pub(super) unsafe fn finish_card(&mut self) {
        if let Some(index) = self.board.editing.take() {
            let value = normalized(&get_text(self.card_editor));
            if let Some(entry) = self.library.current_mut()
                && let Some(card) = entry.cards.get_mut(index)
                && let Content::Text(text) = &mut card.content
                && *text != value
            {
                *text = value;
                entry.modified = store::now();
                self.editor_changed = true;
                self.mark_dirty();
            }
            ShowWindow(self.card_editor, SW_HIDE);
            self.refresh();
        }
    }

    pub(super) unsafe fn edit_selected(&mut self) {
        let Some(index) = self.board.selected else {
            return;
        };
        if self.board.editing == Some(index) {
            return;
        }
        self.finish_card();
        let Some(card) = self
            .library
            .current()
            .and_then(|entry| entry.cards.get(index))
        else {
            return;
        };
        let Content::Text(text) = &card.content else {
            return;
        };
        set_editor_text(self.card_editor, text);
        edit_direction(self.card_editor, card.direction, text);
        self.board.editing = Some(index);
        self.place_card_editor();
        SendMessageW(self.card_editor, EM_SETSEL, 0, 0);
        SendMessageW(self.card_editor, EM_EMPTYUNDOBUFFER, 0, 0);
        SetFocus(self.card_editor);
        self.refresh();
    }

    pub(super) unsafe fn add_text_card(&mut self) {
        if !self.is_board() {
            return;
        }
        self.add_card(Content::Text(String::new()), 240, 152, None);
        self.edit_selected();
    }

    pub(super) unsafe fn start_note_link(&mut self) {
        if !self.is_board() || self.gallery {
            return;
        }
        self.open_gallery();
        self.linking_note = true;
        set_text(self.search, "");
        self.rebuild_list();
    }

    pub(super) unsafe fn cancel_note_link(&mut self) {
        if !std::mem::take(&mut self.linking_note) {
            return;
        }
        self.gallery = false;
        self.dismiss_narrow_library();
        set_text(self.search, "");
        self.rebuild_list();
        self.layout();
        self.focus_document();
    }

    pub(super) unsafe fn choose_note_file(&mut self) {
        if !self.is_board() {
            return;
        }
        if let Some(path) = choose_file(self.hwnd, false, TEXT_FILTER, None, "")
            && let Some(id) = self.import_note(path)
        {
            self.link_note_card(id, None);
        }
    }

    pub(super) unsafe fn link_note_card(&mut self, id: u64, point: Option<POINT>) {
        if !self.is_board() {
            return;
        }
        let Some(note) =
            self.library.entries.iter().find(|entry| {
                entry.id == id && entry.kind == Kind::Note && entry.private.is_none()
            })
        else {
            return;
        };
        let name = note.name().chars().take(140).collect();
        self.add_card(Content::NoteLink { note_id: id, name }, 320, 242, point);
    }

    fn selected_note_id(&self) -> Option<u64> {
        let index = self.board.selected?;
        match &self.library.current()?.cards.get(index)?.content {
            Content::NoteLink { note_id, .. } => Some(*note_id),
            _ => None,
        }
    }

    pub(super) fn canvas_preview_entry(&self) -> Option<&store::Entry> {
        self.library
            .entries
            .iter()
            .find(|entry| Some(entry.id) == self.board.preview_note && entry.kind == Kind::Note)
    }

    unsafe fn resolve_card_note(&self) -> Option<u64> {
        let id = self.selected_note_id()?;
        if self
            .library
            .entries
            .iter()
            .any(|entry| entry.id == id && entry.kind == Kind::Note)
        {
            Some(id)
        } else {
            message(
                self.hwnd,
                "This note is no longer in the library.",
                MB_ICONINFORMATION,
            );
            None
        }
    }

    pub(super) unsafe fn open_card_note(&mut self) {
        let Some(id) = self.resolve_card_note() else {
            return;
        };
        self.finish_card();
        self.board.preview_note = Some(id);
        self.layout();
        self.recreate_preview();
        scrollbar::sync(self.scrollbars[2]);
        SetFocus(self.preview);
    }

    pub(super) unsafe fn close_canvas_preview(&mut self) {
        if self.board.preview_note.take().is_some() {
            self.layout();
            SetFocus(self.hwnd);
        }
    }

    pub(super) unsafe fn edit_card_note(&mut self) {
        if let Some(id) = self.resolve_card_note() {
            self.select(id);
            self.rebuild_list();
            self.focus_document();
        }
    }

    pub(super) unsafe fn choose_image(&mut self) {
        if !self.is_board() {
            return;
        }
        if let Some(path) = choose_file(self.hwnd, false, IMAGE_FILTER, None, "") {
            self.add_image_file(&path, None);
        }
    }

    unsafe fn add_image_file(&mut self, path: &Path, point: Option<POINT>) {
        let result = store::read_limited(path, MAX_IMAGE)
            .map_err(|error| error.to_string())
            .and_then(|bytes| {
                self.add_image(
                    &bytes,
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    point,
                )
            });
        if let Err(error) = result {
            message(
                self.hwnd,
                &format!("Could not add {}.\n\n{error}", path.display()),
                MB_ICONERROR,
            );
        }
    }

    unsafe fn add_image(
        &mut self,
        bytes: &[u8],
        name: String,
        p: Option<POINT>,
    ) -> Result<(), String> {
        let image = Thumbnail::decode(bytes, self.palette.card)?;
        let asset = self
            .library
            .add_asset(bytes)
            .map_err(|error| error.to_string())?;
        let width = (image.aspect * 190.0).clamp(136.0, 325.0).round() as i32;
        let height = ((width - 22) as f32 / image.aspect)
            .clamp(105.0, 240.0)
            .round() as i32
            + 34;
        if self.board.images.len() < 48 {
            self.board.images.insert(asset.clone(), Some(image));
        }
        self.add_card(Content::Image { asset, name }, width, height, p);
        Ok(())
    }

    unsafe fn add_card(&mut self, content: Content, width: i32, height: i32, p: Option<POINT>) {
        self.finish_card();
        let area = self.regions().content;
        let scale = self.board_scale();
        let Some(entry) = self.library.current_mut() else {
            return;
        };
        let offset = (entry.cards.len() % 7) as i32 * 28;
        let default_x = 38 + offset * 2;
        let default_y = 38 + offset;
        let count = entry.cards.len();
        let x = (f64::from(p.map_or(default_x, |p| p.x - area.left)) / scale).round() as i32;
        let y = (f64::from(p.map_or(default_y, |p| p.y - area.top)) / scale).round() as i32;
        entry.cards.push(Card {
            x: x - self.board.pan.x,
            y: y - self.board.pan.y,
            width,
            height,
            content,
            direction: Direction::Auto,
        });
        entry.modified = store::now();
        self.board.selected = Some(count);
        self.editor_changed = true;
        SetFocus(self.hwnd);
        self.mark_dirty();
        self.refresh();
    }

    pub(super) unsafe fn drop_files(&mut self, drop: HDROP) {
        let mut target = POINT::default();
        DragQueryPoint(drop, &mut target);
        let count = DragQueryFileW(drop, u32::MAX, null_mut(), 0);
        let mut paths = Vec::new();
        for index in 0..count {
            let length = DragQueryFileW(drop, index, null_mut(), 0);
            let mut buffer = vec![0; length as usize + 1];
            if DragQueryFileW(drop, index, buffer.as_mut_ptr(), length + 1) != 0 {
                paths.push(PathBuf::from(OsString::from_wide(
                    &buffer[..length as usize],
                )));
            }
        }
        DragFinish(drop);
        for path in paths {
            let extension = path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase();
            if matches!(
                extension.as_str(),
                "md" | "markdown"
                    | "txt"
                    | "text"
                    | "log"
                    | "csv"
                    | "tsv"
                    | "ini"
                    | "cfg"
                    | "conf"
                    | "yaml"
                    | "yml"
                    | "toml"
            ) || crate::structured::Syntax::from_path(&path).is_some()
            {
                let area = self.regions();
                if self.is_board()
                    && !self.gallery
                    && area.main_visible
                    && contains(area.content, target)
                {
                    if let Some(id) = self.import_note(path) {
                        self.link_note_card(id, Some(target));
                        target.x += self.px(24);
                        target.y += self.px(24);
                    }
                } else {
                    self.open_path(path);
                }
            } else if self.is_board() {
                let area = self.regions().content;
                self.add_image_file(&path, contains(area, target).then_some(target));
                target.x += self.px(24);
                target.y += self.px(24);
            } else if matches!(
                extension.as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp"
            ) {
                self.create(Kind::Canvas);
                self.add_image_file(&path, None);
            }
        }
    }

    pub(super) unsafe fn paste_image(&mut self, show_error: bool) {
        if !self.is_board() {
            return;
        }
        let result = clipboard_image(self.hwnd).and_then(|image| {
            let mut bytes = Cursor::new(Vec::new());
            DynamicImage::ImageRgba8(image)
                .write_to(&mut bytes, ImageFormat::Png)
                .map_err(|error| error.to_string())?;
            self.add_image(bytes.get_ref(), "Clipboard image.png".into(), None)
        });
        if let Err(error) = result
            && show_error
        {
            message(self.hwnd, &error, MB_ICONINFORMATION);
        }
    }

    pub(super) unsafe fn delete_card(&mut self) {
        if !self.is_board() {
            return;
        }
        self.finish_card();
        let Some(index) = self.board.selected.take() else {
            return;
        };
        let Some(entry) = self.library.current_mut() else {
            return;
        };
        if index >= entry.cards.len() {
            return;
        }
        let card = entry.cards.remove(index);
        self.board.scroll.clear();
        if let Content::Image { asset, .. } = card.content {
            self.board.images.remove(&asset);
            self.board.retired.push(asset);
        }
        entry.modified = store::now();
        self.editor_changed = true;
        self.mark_dirty();
        self.refresh();
    }

    pub(super) unsafe fn reset_board(&mut self) {
        self.finish_card();
        self.board.pan = self
            .library
            .current()
            .and_then(|entry| entry.cards.first())
            .map_or(POINT::default(), |card| POINT {
                x: 38 - card.x,
                y: 38 - card.y,
            });
        self.board.zoom = 100;
        self.board.zoom_wheel_delta = 0;
        self.board.scroll.clear();
        self.refresh_board();
    }

    pub(super) unsafe fn board_press(&mut self, message: u32, p: POINT) {
        let area = self.regions().content;
        if !self.is_board() || self.board.preview_note.is_some() || !contains(area, p) {
            return;
        }
        self.finish_card();
        SetFocus(self.hwnd);
        self.board.suppress_context = false;
        if message == WM_RBUTTONDOWN {
            self.board.drag = Some(Drag {
                target: Target::Pan,
                start: p,
                origin: self.board.pan,
                moved: false,
            });
            SetCapture(self.hwnd);
            return;
        }
        let entry = self.library.current().unwrap();
        let hit = entry
            .cards
            .iter()
            .enumerate()
            .rev()
            .find(|(_, card)| contains(self.board_card_rect(area, card), p));
        let Some((index, card)) = hit else {
            self.board.selected = None;
            self.refresh();
            return;
        };
        let selected = self.board.selected == Some(index);
        self.board.selected = Some(index);
        if message == WM_LBUTTONDBLCLK {
            if matches!(card.content, Content::NoteLink { .. }) {
                self.open_card_note();
            } else {
                self.edit_selected();
            }
            return;
        }
        let card_rect = self.board_card_rect(area, card);
        let (target, origin) = if selected && contains(self.resize_rect(card_rect), p) {
            (
                Target::Resize(index),
                POINT {
                    x: card.width,
                    y: card.height,
                },
            )
        } else {
            (
                Target::Move(index),
                POINT {
                    x: card.x,
                    y: card.y,
                },
            )
        };
        self.board.drag = Some(Drag {
            target,
            start: p,
            origin,
            moved: false,
        });
        SetCapture(self.hwnd);
        self.refresh();
    }

    pub(super) unsafe fn board_move(&mut self, p: POINT) {
        let scale = self.board_scale();
        let Some(drag) = &mut self.board.drag else {
            return;
        };
        let x = (f64::from(p.x - drag.start.x) / scale).round() as i32;
        let y = (f64::from(p.y - drag.start.y) / scale).round() as i32;
        if !drag.moved && x.abs().max(y.abs()) < 3 {
            return;
        }
        drag.moved = true;
        let (x, y) = (drag.origin.x + x, drag.origin.y + y);
        match drag.target {
            Target::Pan => {
                self.board.pan = POINT {
                    x: x.clamp(-200_000, 200_000),
                    y: y.clamp(-200_000, 200_000),
                };
                self.board.suppress_context = true;
            }
            Target::Move(index) | Target::Resize(index) => {
                if let Some(card) = self
                    .library
                    .current_mut()
                    .and_then(|entry| entry.cards.get_mut(index))
                {
                    if matches!(drag.target, Target::Move(_)) {
                        (card.x, card.y) = (x.clamp(-200_000, 200_000), y.clamp(-200_000, 200_000));
                    } else {
                        (card.width, card.height) = (x.clamp(126, 1200), y.clamp(100, 1000));
                    }
                }
            }
        }
        self.refresh_board();
    }

    pub(super) unsafe fn board_end_drag(&mut self) {
        if let Some(drag) = self.board.drag.take()
            && drag.moved
            && !matches!(drag.target, Target::Pan)
        {
            if let Some(entry) = self.library.current_mut() {
                entry.modified = store::now();
            }
            self.mark_dirty();
        }
    }

    pub(super) unsafe fn board_release(&mut self) {
        if self.board.drag.is_some() {
            self.board_end_drag();
            ReleaseCapture();
        }
    }

    pub(super) unsafe fn board_scroll(
        &mut self,
        p: POINT,
        delta: i32,
        horizontal: bool,
        zoom: bool,
    ) {
        let regions = self.regions();
        let area = regions.content;
        if !self.is_board()
            || self.board.preview_note.is_some()
            || !regions.main_visible
            || !contains(area, p)
            || delta == 0
        {
            return;
        }
        self.finish_card();
        if zoom {
            self.board.zoom_wheel_delta += delta;
            let steps = self.board.zoom_wheel_delta / WHEEL_DELTA as i32;
            self.board.zoom_wheel_delta %= WHEEL_DELTA as i32;
            let mut next = self.board.zoom;
            for _ in 0..steps.unsigned_abs() {
                next = if steps > 0 {
                    ZOOM_LEVELS.iter().copied().find(|&level| level > next)
                } else {
                    ZOOM_LEVELS
                        .iter()
                        .copied()
                        .rev()
                        .find(|&level| level < next)
                }
                .unwrap_or(next);
            }
            self.zoom_at(next, p);
            return;
        }
        if !horizontal
            && let Some(index) = self.library.current().and_then(|entry| {
                entry
                    .cards
                    .iter()
                    .rposition(|card| contains(self.board_card_rect(area, card), p))
            })
            && let Some(scroll) = self.board.scroll.get_mut(&index)
            && scroll.limit > 0
        {
            scroll.offset = (scroll.offset - delta / 2).clamp(0, scroll.limit);
            self.refresh_board();
            return;
        }
        let step = (f64::from(delta) / (2.0 * self.board_scale())).round() as i32;
        let axis = if horizontal {
            &mut self.board.pan.x
        } else {
            &mut self.board.pan.y
        };
        *axis = (*axis + step).clamp(-200_000, 200_000);
        self.refresh_board();
    }

    pub(super) unsafe fn refresh_board(&self) {
        InvalidateRect(self.hwnd, &self.regions().content, 0);
        InvalidateRect(self.button(BOARD_ZOOM), null(), 0);
    }

    pub(super) unsafe fn center_zoom(&mut self, level: i32) {
        self.board.zoom_wheel_delta = 0;
        let area = self.regions().content;
        self.zoom_at(
            level,
            POINT {
                x: (area.left + area.right) / 2,
                y: (area.top + area.bottom) / 2,
            },
        );
    }

    unsafe fn zoom_at(&mut self, level: i32, anchor: POINT) {
        if !self.is_board() || self.board.zoom == level {
            return;
        }
        self.finish_card();
        let area = self.regions().content;
        let old = self.board_scale();
        self.board.zoom = level;
        let new = self.board_scale();
        let adjust = |pixels: i32, pan: i32| {
            (pan + (f64::from(pixels) * (1.0 / new - 1.0 / old)).round() as i32)
                .clamp(-200_000, 200_000)
        };
        self.board.pan.x = adjust(anchor.x - area.left, self.board.pan.x);
        self.board.pan.y = adjust(anchor.y - area.top, self.board.pan.y);
        self.board.scroll.clear();
        self.refresh_board();
    }

    pub(super) unsafe fn fit_board(&mut self) {
        self.finish_card();
        self.board.zoom_wheel_delta = 0;
        let Some(cards) = self.library.current().map(|entry| entry.cards.as_slice()) else {
            return;
        };
        let Some(first) = cards.first() else {
            self.reset_board();
            return;
        };
        let bounds = cards.iter().skip(1).fold(
            rect(first.x, first.y, first.width, first.height),
            |bounds, card| RECT {
                left: bounds.left.min(card.x),
                top: bounds.top.min(card.y),
                right: bounds.right.max(card.x + card.width),
                bottom: bounds.bottom.max(card.y + card.height),
            },
        );
        let area = self.regions().content;
        let scale = f64::from(self.dpi) / 96.0;
        let width = f64::from((area.right - area.left - self.px(38)).max(1)) / scale;
        let height = f64::from((area.bottom - area.top - self.px(38)).max(1)) / scale;
        self.board.zoom = (100.0
            * (width / f64::from(bounds.right - bounds.left))
                .min(height / f64::from(bounds.bottom - bounds.top)))
        .floor()
        .clamp(10.0, 150.0) as i32;
        self.board.pan = POINT {
            x: (f64::from(area.right - area.left) / self.board_scale() / 2.0).round() as i32
                - (bounds.left + bounds.right) / 2,
            y: (f64::from(area.bottom - area.top) / self.board_scale() / 2.0).round() as i32
                - (bounds.top + bounds.bottom) / 2,
        };
        self.board.scroll.clear();
        self.refresh_board();
    }

    pub(super) unsafe fn zoom_menu(&mut self) {
        let mut bounds = RECT::default();
        GetWindowRect(self.button(BOARD_ZOOM), &mut bounds);
        let labels: Vec<_> = ZOOM_LEVELS
            .iter()
            .map(|level| {
                format!(
                    "{}{level}%",
                    if *level == self.board.zoom {
                        "✓  "
                    } else {
                        ""
                    }
                )
            })
            .collect();
        let mut options = vec![
            (BOARD_FIT, "Fit canvas", true),
            (BOARD_HOME, "Reset view", true),
            (0, "", true),
        ];
        options.extend(
            labels
                .iter()
                .enumerate()
                .map(|(index, label)| (ZOOM_FIRST + index as u16, label.as_str(), true)),
        );
        self.popup(
            POINT {
                x: bounds.left,
                y: bounds.bottom,
            },
            &options,
        );
    }

    pub(super) unsafe fn board_menu(&mut self, location: POINT) {
        if self.board.preview_note.is_some() {
            return;
        }
        if self.board.suppress_context {
            self.board.suppress_context = false;
            return;
        }
        let area = self.regions().content;
        let mut client = location;
        ScreenToClient(self.hwnd, &mut client);
        if !self.is_board() || !contains(area, client) {
            return;
        }
        let entry = self.library.current().unwrap();
        self.board.selected = entry
            .cards
            .iter()
            .rposition(|card| contains(self.board_card_rect(area, card), client));
        let editable = self
            .board
            .selected
            .is_some_and(|index| matches!(entry.cards[index].content, Content::Text(_)));
        let linked = self
            .board
            .selected
            .is_some_and(|index| matches!(entry.cards[index].content, Content::NoteLink { .. }));
        self.refresh();
        let mut options = vec![
            (ADD_TEXT, "Add text card", true),
            (ADD_IMAGE, "Add image…", true),
            (LINK_NOTE, "Link existing note…", true),
            (LINK_FILE, "Link text or Markdown file…", true),
            (
                PASTE_IMAGE,
                "Paste image\tCtrl+V",
                IsClipboardFormatAvailable(CF_BITMAP) != 0,
            ),
            (0, "", true),
            (EDIT_CARD, "Edit text card", editable),
            (OPEN_CARD_NOTE, "Preview linked note on canvas", linked),
            (EDIT_LINKED_NOTE, "Edit linked note", linked),
            (
                DELETE_CARD,
                "Remove card\tDelete",
                self.board.selected.is_some(),
            ),
            (BOARD_HOME, "Reset view", true),
        ];
        if editable {
            options.extend([(0, "", true)]);
            options.extend(self.direction_options());
        }
        self.popup(location, &options);
    }
}

unsafe fn clipboard_image(hwnd: HWND) -> Result<RgbaImage, String> {
    if OpenClipboard(hwnd) == 0 {
        return Err("The clipboard is busy. Try pasting again.".into());
    }
    let result = (|| -> Result<RgbaImage, io::Error> {
        let bitmap = GetClipboardData(CF_BITMAP) as HBITMAP;
        if bitmap.is_null() {
            return Err(io::Error::other("Copy an image to the clipboard first."));
        }
        let mut metadata = BITMAP::default();
        if GetObjectW(
            bitmap,
            size_of::<BITMAP>() as i32,
            (&mut metadata as *mut BITMAP).cast(),
        ) == 0
        {
            return Err(io::Error::other(
                "Windows could not read the clipboard image.",
            ));
        }
        let (width, height) = (metadata.bmWidth, metadata.bmHeight);
        if width <= 0
            || height <= 0
            || width > IMAGE_EDGE as i32
            || height > IMAGE_EDGE as i32
            || i64::from(width) * i64::from(height) > 25_000_000
        {
            return Err(io::Error::other("The clipboard image is too large."));
        }
        let mut info = bitmap_info(width, height);
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let dc = GetDC(hwnd);
        let rows = GetDIBits(
            dc,
            bitmap,
            0,
            height as u32,
            pixels.as_mut_ptr().cast(),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(hwnd, dc);
        if rows != height {
            return Err(io::Error::other(
                "Windows could not convert the clipboard image.",
            ));
        }
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        RgbaImage::from_raw(width as u32, height as u32, pixels)
            .ok_or_else(|| io::Error::other("Invalid clipboard image."))
    })();
    CloseClipboard();
    result.map_err(|error| error.to_string())
}

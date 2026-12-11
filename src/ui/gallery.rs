use super::*;
use crate::store::Content;

pub(super) struct Grid {
    bounds: RECT,
    gap: i32,
    tile_width: i32,
    tile_height: i32,
    columns: usize,
    per_page: usize,
    pub page: usize,
    pub pages: usize,
}

impl Grid {
    fn tile(&self, index: usize) -> RECT {
        let x = self.bounds.left + (index % self.columns) as i32 * (self.tile_width + self.gap);
        let y = self.bounds.top + (index / self.columns) as i32 * (self.tile_height + self.gap);
        rect(x, y, self.tile_width, self.tile_height)
    }
}

impl App {
    pub(super) fn gallery_grid(&self, area: &paint::Regions) -> Grid {
        let gap = self.px(14);
        let width = (area.main_right - area.main_left).max(1);
        let height = (area.footer - self.px(150) - gap).max(1);
        let columns = ((width + gap) / (self.px(185) + gap)).clamp(1, 5) as usize;
        let tile_width = (width - (columns - 1) as i32 * gap) / columns as i32;
        let tile_height = self.px(151).min(height);
        let rows = ((height + gap) / (tile_height + gap)).max(1) as usize;
        let per_page = columns * rows;
        let pages = self.filtered.len().div_ceil(per_page).max(1);
        Grid {
            bounds: rect(area.main_left, self.px(150), width, height),
            gap,
            tile_width,
            tile_height,
            columns,
            per_page,
            page: self.gallery_page.min(pages - 1),
            pages,
        }
    }

    pub(super) unsafe fn open_gallery(&mut self) {
        self.finish_card();
        self.sync_editor();
        self.gallery = true;
        let restore_list = std::mem::take(&mut self.linking_note);
        self.gallery_page = 0;
        self.gallery_cursor = 0;
        self.narrow_library = false;
        if restore_list {
            self.rebuild_list();
        }
        self.layout();
        SetFocus(self.hwnd);
    }

    pub(super) unsafe fn gallery_click(&mut self, p: POINT) {
        if !self.regions().main_visible {
            return;
        }
        let grid = self.gallery_grid(&self.regions());
        if let Some(index) = (0..grid.per_page).find(|&index| contains(grid.tile(index), p)) {
            self.gallery_open_index(grid.page * grid.per_page + index);
        }
    }

    pub(super) unsafe fn gallery_context(&mut self, mut location: POINT) {
        if self.linking_note || !self.regions().main_visible {
            return;
        }
        let index = if location.x == -1 && location.y == -1 {
            location = self.organize_anchor(self.button(MORE));
            self.gallery_cursor
        } else {
            let grid = self.gallery_grid(&self.regions());
            let mut point = location;
            ScreenToClient(self.hwnd, &mut point);
            let Some(index) = (0..grid.per_page).find(|&index| contains(grid.tile(index), point))
            else {
                return;
            };
            grid.page * grid.per_page + index
        };
        if let Some(&id) = self.filtered.get(index) {
            self.gallery_cursor = index;
            self.refresh();
            self.item_menu(id, location);
        }
    }

    unsafe fn gallery_open_index(&mut self, index: usize) {
        if let Some(&id) = self.filtered.get(index) {
            self.select(id);
            self.dismiss_narrow_library();
            self.focus_document();
        }
    }

    pub(super) unsafe fn gallery_turn(&mut self, delta: isize) {
        let grid = self.gallery_grid(&self.regions());
        let page = grid.page.saturating_add_signed(delta).min(grid.pages - 1);
        if page == grid.page {
            return;
        }
        self.gallery_page = page;
        self.gallery_cursor = page * grid.per_page;
        self.layout();
        SetFocus(self.hwnd);
    }

    pub(super) unsafe fn gallery_key(&mut self, key: u16) -> bool {
        let grid = self.gallery_grid(&self.regions());
        let delta = match key {
            VK_ESCAPE => {
                if self.linking_note {
                    self.cancel_note_link();
                } else {
                    self.gallery = false;
                    self.layout();
                    self.focus_document();
                }
                return true;
            }
            VK_RETURN => {
                self.gallery_open_index(self.gallery_cursor);
                return true;
            }
            VK_DELETE if !self.linking_note => {
                if let Some(&id) = self.filtered.get(self.gallery_cursor) {
                    self.delete_entry_by_id(id);
                }
                return true;
            }
            VK_PRIOR => {
                self.gallery_turn(-1);
                return true;
            }
            VK_NEXT => {
                self.gallery_turn(1);
                return true;
            }
            VK_LEFT => -1,
            VK_RIGHT => 1,
            VK_UP => -(grid.columns as isize),
            VK_DOWN => grid.columns as isize,
            _ => return false,
        };
        self.gallery_cursor = self
            .gallery_cursor
            .saturating_add_signed(delta)
            .min(self.filtered.len().saturating_sub(1));
        self.gallery_page = self.gallery_cursor / grid.per_page;
        self.layout();
        true
    }

    pub(super) unsafe fn sidebar_hit(&self, p: POINT) -> bool {
        let area = self.regions();
        area.sidebar_visible
            && !area.compact
            && (p.x - area.sidebar).abs() <= self.px(6)
            && (0..area.window.bottom).contains(&p.y)
    }

    pub(super) unsafe fn start_sidebar_drag(&mut self, p: POINT) {
        self.finish_card();
        self.sidebar_drag = Some((p.x, self.regions().sidebar));
        SetCapture(self.hwnd);
        self.refresh();
    }

    pub(super) unsafe fn move_sidebar(&mut self, p: POINT) {
        let Some((start, width)) = self.sidebar_drag else {
            return;
        };
        let wanted = (width + p.x - start) * 96 / self.dpi.max(1);
        let previous = self.regions().sidebar;
        self.library.sidebar_width = Some(wanted.clamp(180, 900));
        if self.regions().sidebar != previous {
            self.layout();
        }
    }

    pub(super) unsafe fn end_sidebar_drag(&mut self) {
        if self.sidebar_drag.take().is_some() {
            self.library.sidebar_width =
                Some((self.regions().sidebar * 96 / self.dpi.max(1)).clamp(180, 900));
            self.mark_dirty();
            self.refresh();
        }
    }

    pub(super) unsafe fn paint_gallery(&mut self, dc: HDC, area: &paint::Regions) {
        let c = self.palette;
        let grid = self.gallery_grid(area);
        let p = |n| (n * self.dpi + 48) / 96;
        let line = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;
        let full_width = area.main_right - area.main_left;
        label(
            dc,
            self.fonts.title,
            rect(area.main_left, p(77), full_width, p(45)),
            if self.linking_note {
                "Choose a note to link"
            } else {
                "Library overview"
            },
            c.ink,
            line,
        );
        let count = self.filtered.len();
        let mut summary = if count == 1 {
            "1 item".into()
        } else {
            format!("{count} items")
        };
        if !self.linking_note && self.library.group_filter != store::GroupFilter::All {
            summary = format!("{} · {summary}", self.group_caption());
        }
        label(
            dc,
            self.fonts.small,
            rect(area.main_left, p(117), full_width, p(24)),
            &summary,
            c.muted,
            line,
        );
        if count == 0 {
            label(
                dc,
                self.fonts.ui,
                rect(area.main_left, p(163), full_width, p(34)),
                "No notes or canvases to show.",
                c.muted,
                line,
            );
        }
        let start = grid.page * grid.per_page;
        for (index, &id) in self
            .filtered
            .iter()
            .skip(start)
            .take(grid.per_page)
            .enumerate()
        {
            let Some(entry) = self.library.entries.iter().find(|entry| entry.id == id) else {
                continue;
            };
            let frame = grid.tile(index);
            let edge = if start + index == self.gallery_cursor {
                c.accent
            } else {
                c.border
            };
            rounded(dc, frame, p(14), c.field, edge);
            let width = frame.right - frame.left;
            let inner = rect(
                frame.left + p(10),
                frame.top + p(9),
                width - p(20),
                (frame.bottom - frame.top - p(64)).max(10),
            );
            rounded(dc, inner, p(9), c.board, c.board);
            let title: String = entry.name().chars().take(160).collect();
            self.paint_entry_icon(dc, entry, inner.left, frame.bottom - p(45), p(15));
            label(
                dc,
                self.fonts.strong,
                rect(
                    inner.left + p(22),
                    frame.bottom - p(49),
                    width - p(42),
                    p(23),
                ),
                &title,
                c.ink,
                line,
            );
            let subtitle = if entry.has_password() {
                "Password-protected note".into()
            } else if entry.private.is_some() {
                "Private capture".into()
            } else if entry.inbox {
                "Inbox".into()
            } else if entry.kind == Kind::Canvas {
                format!(
                    "Canvas · {} {}",
                    entry.cards.len(),
                    if entry.cards.len() == 1 {
                        "card"
                    } else {
                        "cards"
                    }
                )
            } else if let Some(source) = &entry.source {
                source
                    .path
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_ascii_uppercase()
            } else {
                "Note".into()
            };
            label(
                dc,
                self.fonts.small,
                rect(inner.left, frame.bottom - p(27), width - p(20), p(18)),
                &subtitle,
                c.muted,
                line,
            );
            if entry.kind == Kind::Canvas {
                let first_image = entry.cards.iter().find_map(|card| match &card.content {
                    Content::Image { asset, .. } => Some(asset),
                    _ => None,
                });
                let thumbnail = first_image.and_then(|asset| {
                    if self.board.images.len() >= 48 && !self.board.images.contains_key(asset) {
                        return None;
                    }
                    self.board
                        .images
                        .entry(asset.clone())
                        .or_insert_with(|| {
                            store::read_limited(
                                &self.library.root.join("images").join(asset),
                                16 * 1024 * 1024,
                            )
                            .ok()
                            .and_then(|bytes| board::Thumbnail::decode(&bytes, c.board).ok())
                        })
                        .as_ref()
                });
                if let Some(image) = thumbnail {
                    image.draw(dc, inset(inner, p(5), p(3)));
                } else {
                    let x = inner.left + p(13);
                    let y = inner.top + p(12);
                    for (dx, dy, width, height) in
                        [(0, 0, 54, 21), (64, 7, 53, 32), (9, 30, 42, 20)]
                    {
                        if y + p(dy + height) <= inner.bottom {
                            rounded(
                                dc,
                                rect(x + p(dx), y + p(dy), p(width), p(height)),
                                p(7),
                                c.selected,
                                c.border,
                            );
                        }
                    }
                }
            } else if entry.private.is_none() {
                let excerpt: String = entry.body.trim().chars().take(350).collect();
                let rtl = if entry.direction.for_text(&excerpt) == Some(Direction::RightToLeft) {
                    DT_RTLREADING | DT_RIGHT
                } else {
                    DT_LEFT
                };
                label(
                    dc,
                    self.fonts.small,
                    inset(inner, p(9), p(5)),
                    &excerpt,
                    c.muted,
                    DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS | rtl,
                );
            }
        }
        if grid.pages > 1 {
            label(
                dc,
                self.fonts.small,
                rect(area.main_left, area.footer, full_width - p(90), p(39)),
                &format!("Page {} of {}", grid.page + 1, grid.pages),
                c.muted,
                line | DT_RIGHT,
            );
        }
    }
}

use super::*;
use crate::store::{Group, GroupFilter, MarkColor, MarkIcon, Marker};

const FILTER_ALL: u16 = 201;
const FILTER_INBOX: u16 = 212;
const FILTER_UNGROUPED: u16 = 202;
const NEW_GROUP: u16 = 203;
const RENAME_GROUP: u16 = 204;
const GROUP_COLOR: u16 = 205;
const GROUP_ICON: u16 = 206;
const DELETE_GROUP: u16 = 207;
const MOVE_TO_GROUP: u16 = 208;
const ITEM_COLOR: u16 = 209;
const ITEM_ICON: u16 = 210;
const RENAME_ITEM: u16 = 211;
const CHOICE_BASE: u16 = 1000;
const NAME_FIELD: u16 = 301;

const COLORS: &[(MarkColor, &str)] = &[
    (MarkColor::Default, "Default"),
    (MarkColor::Red, "Red"),
    (MarkColor::Amber, "Amber"),
    (MarkColor::Green, "Green"),
    (MarkColor::Blue, "Blue"),
    (MarkColor::Violet, "Violet"),
    (MarkColor::Rose, "Rose"),
];
const ICONS: &[(MarkIcon, &str)] = &[
    (MarkIcon::Default, "Default"),
    (MarkIcon::Star, "Star"),
    (MarkIcon::Flag, "Flag"),
    (MarkIcon::Bookmark, "Bookmark"),
    (MarkIcon::Tag, "Tag"),
    (MarkIcon::Folder, "Folder"),
];

impl App {
    pub(super) fn selected_group(&self) -> Option<&Group> {
        match self.library.group_filter {
            GroupFilter::Only(id) => self.library.group(id),
            _ => None,
        }
    }

    pub(super) fn group_caption(&self) -> &str {
        match self.library.group_filter {
            GroupFilter::Inbox => "Inbox",
            GroupFilter::Ungrouped => "Ungrouped",
            _ => self
                .selected_group()
                .map_or("All items", |group| group.name.as_str()),
        }
    }

    pub(super) fn item_color(&self, entry: &store::Entry) -> MarkColor {
        if entry.marker.color == MarkColor::Default {
            entry
                .group
                .and_then(|id| self.library.group(id))
                .map_or(MarkColor::Default, |group| group.marker.color)
        } else {
            entry.marker.color
        }
    }

    pub(super) unsafe fn organize_anchor(&self, anchor: HWND) -> POINT {
        let mut bounds = RECT::default();
        GetWindowRect(anchor, &mut bounds);
        POINT {
            x: bounds.left,
            y: bounds.bottom + self.px(4),
        }
    }

    pub(super) unsafe fn groups_menu(&mut self) {
        let button = self.button(GROUPS);
        let anchor = self.organize_anchor(if IsWindowVisible(button) != 0 {
            button
        } else {
            self.button(MORE)
        });
        let filter = self.library.group_filter;
        let current = self.selected_group().map(|group| group.id);
        let groups = group_labels(&self.library, current);
        let mut items = vec![
            (
                FILTER_INBOX,
                if filter == GroupFilter::Inbox {
                    "✓  Inbox"
                } else {
                    "Inbox"
                },
                true,
            ),
            (
                FILTER_ALL,
                if filter == GroupFilter::All {
                    "✓  All items"
                } else {
                    "All items"
                },
                true,
            ),
            (
                FILTER_UNGROUPED,
                if filter == GroupFilter::Ungrouped {
                    "✓  Ungrouped"
                } else {
                    "Ungrouped"
                },
                true,
            ),
        ];
        items.extend(
            groups
                .iter()
                .enumerate()
                .map(|(index, (_, title))| (CHOICE_BASE + index as u16, title.as_str(), true)),
        );
        items.extend([(0, "", true), (NEW_GROUP, "New group…", true)]);
        if current.is_some() {
            items.extend([
                (RENAME_GROUP, "Rename current group…", true),
                (GROUP_COLOR, "Current group color…", true),
                (GROUP_ICON, "Current group icon…", true),
                (DELETE_GROUP, "Delete current group…", true),
            ]);
        }
        let action = self.popup_choice(anchor, &items);
        match action {
            FILTER_INBOX => self.set_group_filter(GroupFilter::Inbox),
            FILTER_ALL => self.set_group_filter(GroupFilter::All),
            FILTER_UNGROUPED => self.set_group_filter(GroupFilter::Ungrouped),
            NEW_GROUP => self.change_group_name(None),
            RENAME_GROUP => self.change_group_name(current),
            GROUP_COLOR | GROUP_ICON => {
                if let Some(id) = current {
                    let marker = self.library.group(id).unwrap().marker;
                    if let Some(marker) = self.choose_marker(anchor, marker, action == GROUP_COLOR)
                        && let Some(group) =
                            self.library.groups.iter_mut().find(|group| group.id == id)
                    {
                        group.marker = marker;
                        self.refresh_organization();
                    }
                }
            }
            DELETE_GROUP => {
                if let Some(group) = self.selected_group()
                    && message(
                        self.hwnd,
                        &format!(
                            "Delete the group “{}” and move its items to Ungrouped?",
                            group.name
                        ),
                        MB_ICONWARNING | MB_YESNO | MB_DEFBUTTON2,
                    ) == IDYES
                {
                    let id = group.id;
                    self.library.remove_group(id);
                    self.refresh_organization();
                }
            }
            choice if choice >= CHOICE_BASE => {
                if let Some((id, _)) = groups.get((choice - CHOICE_BASE) as usize) {
                    self.set_group_filter(GroupFilter::Only(*id));
                }
            }
            _ => {}
        }
    }

    pub(super) unsafe fn set_group_filter(&mut self, filter: GroupFilter) {
        self.library.group_filter = filter;
        self.refresh_organization();
    }

    unsafe fn change_group_name(&mut self, id: Option<u64>) {
        let old = id
            .and_then(|id| self.library.group(id))
            .map_or("", |group| group.name.as_str());
        let title = if id.is_some() {
            "Rename group"
        } else {
            "New group"
        };
        let Some(name) = name_dialog(self.hwnd, title, "Group name", old) else {
            return;
        };
        if self
            .library
            .groups
            .iter()
            .any(|group| Some(group.id) != id && group.name.to_lowercase() == name.to_lowercase())
        {
            message(
                self.hwnd,
                "A group with this name already exists.",
                MB_ICONINFORMATION,
            );
            return;
        }
        if let Some(id) = id {
            if let Some(group) = self.library.groups.iter_mut().find(|group| group.id == id) {
                group.name = name;
            }
            self.refresh_organization();
        } else {
            let id = self.library.add_group(name);
            self.set_group_filter(GroupFilter::Only(id));
        }
    }

    pub(super) unsafe fn item_menu(&mut self, id: u64, at: POINT) {
        self.sync_editor();
        let Some(entry) = self.library.entries.iter().find(|entry| entry.id == id) else {
            return;
        };
        let selected = self.popup_choice(
            at,
            &[
                (RENAME_ITEM, "Rename…", true),
                (MOVE_TO_GROUP, "Move to group…", true),
                (ITEM_COLOR, "Item color…", true),
                (ITEM_ICON, "Item icon…", true),
                (0, "", true),
                (DELETE, "Delete from library…", true),
            ],
        );
        match selected {
            DELETE => self.delete_entry_by_id(id),
            RENAME_ITEM => {
                let name: String = entry.name().chars().take(80).collect();
                if let Some(title) = name_dialog(self.hwnd, "Rename item", "Name", &name)
                    && let Some(entry) =
                        self.library.entries.iter_mut().find(|entry| entry.id == id)
                {
                    entry.title = title;
                    if self.library.active == Some(id) {
                        set_text(self.title, &entry.title);
                    }
                    self.refresh_organization();
                }
            }
            MOVE_TO_GROUP => self.choose_group_for_item(id, at),
            ITEM_COLOR | ITEM_ICON => {
                if let Some(marker) = self.choose_marker(at, entry.marker, selected == ITEM_COLOR)
                    && let Some(entry) =
                        self.library.entries.iter_mut().find(|entry| entry.id == id)
                {
                    entry.marker = marker;
                    self.refresh_organization();
                }
            }
            _ => {}
        }
    }

    unsafe fn choose_group_for_item(&mut self, id: u64, at: POINT) {
        let membership = self
            .library
            .entries
            .iter()
            .find(|entry| entry.id == id)
            .and_then(|entry| entry.group);
        let groups = group_labels(&self.library, membership);
        let mut items = vec![
            (
                FILTER_UNGROUPED,
                if membership.is_none() {
                    "✓  Ungrouped"
                } else {
                    "Ungrouped"
                },
                true,
            ),
            (NEW_GROUP, "New group…", true),
        ];
        items.extend(
            groups
                .iter()
                .enumerate()
                .map(|(index, (_, title))| (CHOICE_BASE + index as u16, title.as_str(), true)),
        );
        let action = self.popup_choice(at, &items);
        let group = match action {
            FILTER_UNGROUPED => None,
            NEW_GROUP => {
                let Some(name) = name_dialog(self.hwnd, "New group", "Group name", "") else {
                    return;
                };
                let lower = name.to_lowercase();
                let id = self
                    .library
                    .groups
                    .iter()
                    .find(|group| group.name.to_lowercase() == lower)
                    .map(|group| group.id);
                Some(id.unwrap_or_else(|| self.library.add_group(name)))
            }
            choice if choice >= CHOICE_BASE => {
                let Some((id, _)) = groups.get((choice - CHOICE_BASE) as usize) else {
                    return;
                };
                Some(*id)
            }
            _ => return,
        };
        if let Some(entry) = self.library.entries.iter_mut().find(|entry| entry.id == id) {
            entry.group = group;
            entry.inbox = false;
            self.refresh_organization();
        }
    }

    unsafe fn choose_marker(&self, at: POINT, mut marker: Marker, color: bool) -> Option<Marker> {
        if color {
            marker.color = self.choose_style(at, COLORS, marker.color)?;
        } else {
            marker.icon = self.choose_style(at, ICONS, marker.icon)?;
        }
        Some(marker)
    }

    unsafe fn choose_style<T: Copy + PartialEq>(
        &self,
        at: POINT,
        choices: &[(T, &str)],
        current: T,
    ) -> Option<T> {
        let labels: Vec<_> = choices
            .iter()
            .map(|(value, label)| format!("{}{label}", if *value == current { "✓  " } else { "" }))
            .collect();
        let items: Vec<_> = labels
            .iter()
            .enumerate()
            .map(|(index, title)| (index as u16 + 1, title.as_str(), true))
            .collect();
        choices
            .get(usize::from(self.popup_choice(at, &items).checked_sub(1)?))
            .map(|(value, _)| *value)
    }

    unsafe fn refresh_organization(&mut self) {
        self.gallery_page = 0;
        self.gallery_cursor = 0;
        self.rebuild_list();
        self.layout();
        self.mark_dirty();
    }

    pub(super) unsafe fn library_context(&mut self, mut at: POINT) {
        if self.linking_note {
            return;
        }
        let index = if at.x == -1 && at.y == -1 {
            at = self.organize_anchor(self.list);
            SendMessageW(self.list, LB_GETCURSEL, 0, 0) as usize
        } else {
            let mut local = at;
            ScreenToClient(self.list, &mut local);
            let position = u32::from(local.x as u16) | (u32::from(local.y as u16) << 16);
            let result = SendMessageW(self.list, LB_ITEMFROMPOINT, 0, position as LPARAM);
            if result >> 16 != 0 {
                return;
            }
            let index = result as u16 as usize;
            let mut item = RECT::default();
            if SendMessageW(
                self.list,
                LB_GETITEMRECT,
                index,
                &mut item as *mut RECT as isize,
            ) < 0
                || !contains(item, local)
            {
                return;
            }
            index
        };
        if let Some(&id) = self.filtered.get(index) {
            self.item_menu(id, at);
        }
    }
}

fn group_labels(library: &Library, current: Option<u64>) -> Vec<(u64, String)> {
    let mut groups: Vec<_> = library.groups.iter().collect();
    groups.sort_by_cached_key(|group| group.name.to_lowercase());
    groups
        .into_iter()
        .take(usize::from(u16::MAX - CHOICE_BASE) + 1)
        .map(|group| {
            let icon = match group.marker.icon {
                MarkIcon::Star => "★  ",
                MarkIcon::Flag => "⚑  ",
                MarkIcon::Bookmark => "♦  ",
                MarkIcon::Tag => "◆  ",
                _ => "",
            };
            let name: String = group.name.chars().take(50).collect();
            (
                group.id,
                format!(
                    "{}{icon}{}",
                    if current == Some(group.id) {
                        "✓  "
                    } else {
                        ""
                    },
                    name.replace('&', "&&")
                ),
            )
        })
        .collect()
}

pub(super) unsafe extern "system" fn list_context(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_CONTEXTMENU {
        PostMessageW(GetParent(hwnd), msg, hwnd as usize, l);
        return 0;
    }
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(hwnd, Some(list_context), id);
    }
    DefSubclassProc(hwnd, msg, w, l)
}

struct NameDialog<'a> {
    title: &'a str,
    label: &'a str,
    initial: &'a str,
    result: Option<String>,
}

unsafe fn name_dialog(parent: HWND, title: &str, label: &str, initial: &str) -> Option<String> {
    let mut data = NameDialog {
        title,
        label,
        initial,
        result: None,
    };
    show_name_dialog(parent, &mut data, Some(name_dialog_proc));
    data.result
}

unsafe fn show_name_dialog(parent: HWND, data: &mut NameDialog<'_>, proc: DLGPROC) -> isize {
    run_dialog(parent, 200, 75, data as *mut _ as isize, proc)
}

pub(super) unsafe fn run_dialog(
    parent: HWND,
    width: i16,
    height: i16,
    data: LPARAM,
    proc: DLGPROC,
) -> isize {
    #[repr(C, align(4))]
    struct Template {
        heading: DLGTEMPLATE,
        // The variable menu, window class, and caption strings are all empty.
        words: [u16; 3],
    }
    let template = Template {
        heading: DLGTEMPLATE {
            style: WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_CENTER as u32 | DS_MODALFRAME as u32,
            dwExtendedStyle: 0,
            cdit: 0,
            x: 0,
            y: 0,
            cx: width,
            cy: height,
        },
        words: [0; 3],
    };
    DialogBoxIndirectParamW(
        GetModuleHandleW(null()),
        &template.heading,
        parent,
        proc,
        data,
    )
}

unsafe extern "system" fn name_dialog_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
    match msg {
        WM_INITDIALOG => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, l);
            let data = &*(l as *const NameDialog);
            set_text(hwnd, data.title);
            let mut area = RECT::default();
            GetClientRect(hwnd, &mut area);
            let dpi = GetDpiForWindow(hwnd).max(96) as i32;
            let px = |n| n * dpi / 96;
            let font = GetStockObject(DEFAULT_GUI_FONT) as usize;
            let label = control(hwnd, "STATIC", data.label, 0, 0);
            let edit = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                wide("EDIT").as_ptr(),
                wide(data.initial).as_ptr(),
                WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                0,
                0,
                0,
                0,
                hwnd,
                NAME_FIELD as usize as HMENU,
                null_mut(),
                null(),
            );
            let ok = control(
                hwnd,
                "BUTTON",
                "OK",
                IDOK as u16,
                WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
            );
            let cancel = control(hwnd, "BUTTON", "Cancel", IDCANCEL as u16, WS_TABSTOP);
            if [label, edit, ok, cancel]
                .iter()
                .any(|handle| handle.is_null())
            {
                EndDialog(hwnd, IDCANCEL as isize);
                return 1;
            }
            for window in [label, edit, ok, cancel] {
                SendMessageW(window, WM_SETFONT, font, 0);
            }
            place(
                label,
                rect(px(12), px(10), area.right - px(24), px(18)),
                true,
            );
            place(
                edit,
                rect(px(12), px(31), area.right - px(24), px(24)),
                true,
            );
            place(
                ok,
                rect(area.right - px(169), area.bottom - px(34), px(74), px(24)),
                true,
            );
            place(
                cancel,
                rect(area.right - px(86), area.bottom - px(34), px(74), px(24)),
                true,
            );
            SendMessageW(edit, EM_SETLIMITTEXT, 80, 0);
            SendMessageW(edit, EM_SETSEL, 0, -1);
            SendMessageW(hwnd, DM_SETDEFID, IDOK as usize, 0);
            SetFocus(edit);
            0
        }
        WM_COMMAND if w as u16 == IDOK as u16 => {
            let name = get_text(GetDlgItem(hwnd, i32::from(NAME_FIELD)))
                .trim()
                .to_owned();
            if name.is_empty() {
                SetFocus(GetDlgItem(hwnd, i32::from(NAME_FIELD)));
            } else {
                let Some(data) =
                    (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut NameDialog).as_mut()
                else {
                    return 0;
                };
                data.result = Some(name);
                EndDialog(hwnd, IDOK as isize);
            }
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
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_name_dialog_accepts_unicode() {
        unsafe extern "system" fn submit(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
            let result = name_dialog_proc(hwnd, msg, w, l);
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
                set_text(
                    GetDlgItem(hwnd, i32::from(NAME_FIELD)),
                    "  فارسی · Projects  ",
                );
                PostMessageW(hwnd, WM_COMMAND, IDOK as usize, 0);
            }
            result
        }
        unsafe {
            let mut data = NameDialog {
                title: "New group",
                label: "Group name",
                initial: "",
                result: None,
            };
            assert_eq!(
                show_name_dialog(null_mut(), &mut data, Some(submit)),
                IDOK as isize
            );
            assert_eq!(data.result.as_deref(), Some("فارسی · Projects"));
        }
    }
}

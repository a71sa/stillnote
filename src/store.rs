use crate::direction::Direction;
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::Globalization::{
    CP_UTF8, GetACP, MB_ERR_INVALID_CHARS, MultiByteToWideChar, WC_NO_BEST_FIT_CHARS,
    WideCharToMultiByte,
};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Note,
    Canvas,
}

#[derive(Serialize, Deserialize)]
pub struct Entry {
    pub id: u64,
    pub kind: Kind,
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub cards: Vec<Card>,
    #[serde(default)]
    pub modified: u64,
    #[serde(default)]
    pub source: Option<Source>,
    #[serde(default)]
    pub direction: Direction,
    #[serde(default)]
    pub group: Option<u64>,
    #[serde(default)]
    pub marker: Marker,
    #[serde(default, skip_serializing_if = "is_false")]
    pub inbox: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private: Option<Vec<u8>>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marker {
    pub color: MarkColor,
    pub icon: MarkIcon,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MarkColor {
    #[default]
    Default,
    Red,
    Amber,
    Green,
    Blue,
    Violet,
    Rose,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MarkIcon {
    #[default]
    Default,
    Star,
    Flag,
    Bookmark,
    Tag,
    Folder,
}

#[derive(Serialize, Deserialize)]
pub struct Group {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub marker: Marker,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GroupFilter {
    #[default]
    All,
    Inbox,
    Ungrouped,
    Only(u64),
}

impl GroupFilter {
    pub fn matches(self, entry: &Entry) -> bool {
        match self {
            Self::All => true,
            Self::Inbox => entry.inbox,
            Self::Ungrouped => entry.group.is_none(),
            Self::Only(id) => entry.group == Some(id),
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Source {
    pub path: PathBuf,
    pub fingerprint: u64,
    pub format: TextFormat,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub struct TextFormat {
    encoding: Encoding,
    newline: Newline,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
enum Encoding {
    #[default]
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Utf16LeNoBom,
    Utf16BeNoBom,
    Windows(u32),
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
enum Newline {
    #[default]
    Lf,
    CrLf,
    Cr,
}

impl TextFormat {
    pub fn decode(bytes: &[u8]) -> io::Result<(String, Self)> {
        let (text, encoding) = match bytes {
            [0xff, 0xfe, rest @ ..] => (decode_utf16(rest, u16::from_le_bytes)?, Encoding::Utf16Le),
            [0xfe, 0xff, rest @ ..] => (decode_utf16(rest, u16::from_be_bytes)?, Encoding::Utf16Be),
            [0xef, 0xbb, 0xbf, rest @ ..] => (
                std::str::from_utf8(rest)
                    .map_err(io::Error::other)?
                    .to_owned(),
                Encoding::Utf8Bom,
            ),
            _ if bytes.contains(&0) => decode_unmarked_utf16(bytes)?,
            _ => match std::str::from_utf8(bytes) {
                Ok(text) => (text.to_owned(), Encoding::Utf8),
                Err(_) => {
                    let system_page = unsafe { GetACP() };
                    let code_page = if system_page == CP_UTF8 {
                        1252
                    } else {
                        system_page
                    };
                    (
                        decode_windows(bytes, code_page)?,
                        Encoding::Windows(code_page),
                    )
                }
            },
        };
        if text.contains('\0') {
            return Err(binary_text_error());
        }
        let newline = match text
            .find(['\r', '\n'])
            .map(|index| &text.as_bytes()[index..])
        {
            Some([b'\r', b'\n', ..]) => Newline::CrLf,
            Some([b'\r', ..]) => Newline::Cr,
            _ => Newline::Lf,
        };
        Ok((text, Self { encoding, newline }))
    }

    pub fn for_copy(mut self) -> Self {
        if matches!(self.encoding, Encoding::Windows(_)) {
            self.encoding = Encoding::Utf8;
        }
        self
    }

    pub fn encode(self, body: &str) -> io::Result<Vec<u8>> {
        let converted;
        let body = match self.newline {
            Newline::Lf => body,
            Newline::CrLf => {
                converted = body.replace('\n', "\r\n");
                &converted
            }
            Newline::Cr => {
                converted = body.replace('\n', "\r");
                &converted
            }
        };
        Ok(match self.encoding {
            Encoding::Utf8 => body.as_bytes().to_vec(),
            Encoding::Utf8Bom => [b"\xef\xbb\xbf", body.as_bytes()].concat(),
            Encoding::Utf16Le => [0xff, 0xfe]
                .into_iter()
                .chain(body.encode_utf16().flat_map(u16::to_le_bytes))
                .collect(),
            Encoding::Utf16Be => [0xfe, 0xff]
                .into_iter()
                .chain(body.encode_utf16().flat_map(u16::to_be_bytes))
                .collect(),
            Encoding::Utf16LeNoBom => body.encode_utf16().flat_map(u16::to_le_bytes).collect(),
            Encoding::Utf16BeNoBom => body.encode_utf16().flat_map(u16::to_be_bytes).collect(),
            Encoding::Windows(code_page) => return encode_windows(body, code_page),
        })
    }
}

pub fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    })
}

pub fn read_limited(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    use std::io::Read;
    let mut file = fs::File::open(path)?.take(limit as u64 + 1);
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("The file exceeds {} MB.", limit / (1024 * 1024)),
        ));
    }
    Ok(bytes)
}

impl Entry {
    pub fn has_password(&self) -> bool {
        self.private
            .as_deref()
            .is_some_and(crate::password_note::is_password_note)
    }

    pub fn name(&self) -> &str {
        let title = self.title.trim();
        if !title.is_empty() {
            return title;
        }
        if self.private.is_some() {
            return if self.has_password() {
                "Password-protected note"
            } else {
                "Private capture"
            };
        }
        match self.kind {
            Kind::Note => self
                .body
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .unwrap_or("Untitled note"),
            Kind::Canvas => "Untitled canvas",
        }
    }

    pub fn matches(&self, query: &str) -> bool {
        query.is_empty()
            || self.name().to_lowercase().contains(query)
            || self.private.is_none()
                && (self.body.to_lowercase().contains(query)
                    || self.cards.iter().any(|card| match &card.content {
                        Content::Text(text) => text.to_lowercase().contains(query),
                        Content::Image { name, .. } => name.to_lowercase().contains(query),
                        Content::NoteLink { name, .. } => name.to_lowercase().contains(query),
                    }))
    }
}

#[derive(Serialize, Deserialize)]
pub struct Card {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub content: Content,
    #[serde(default)]
    pub direction: Direction,
}

#[derive(Serialize, Deserialize)]
pub enum Content {
    Text(String),
    Image { asset: String, name: String },
    NoteLink { note_id: u64, name: String },
}

#[derive(Serialize, Deserialize)]
pub struct Library {
    pub entries: Vec<Entry>,
    pub active: Option<u64>,
    pub next_id: u64,
    #[serde(default)]
    pub theme: Theme,
    #[serde(default)]
    pub sidebar_width: Option<i32>,
    #[serde(default)]
    pub sidebar_hidden: bool,
    #[serde(default)]
    pub line_numbers: bool,
    #[serde(default)]
    pub widget_visible: bool,
    #[serde(default)]
    pub widget_position: Option<[i32; 2]>,
    #[serde(default)]
    pub groups: Vec<Group>,
    #[serde(default)]
    pub group_filter: GroupFilter,
    #[serde(skip)]
    pub root: PathBuf,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
    Graphite,
    Nord,
    Dracula,
    Solarized,
}

impl Library {
    pub fn load(root: PathBuf) -> io::Result<Self> {
        let path = root.join("library.json");
        let mut library = match fs::read(path) {
            Ok(bytes) => serde_json::from_slice::<Self>(&bytes).map_err(io::Error::other)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let mut library = Self {
                    entries: Vec::new(),
                    active: None,
                    next_id: 1,
                    theme: Theme::System,
                    sidebar_width: None,
                    sidebar_hidden: false,
                    line_numbers: false,
                    widget_visible: false,
                    widget_position: None,
                    groups: Vec::new(),
                    group_filter: GroupFilter::All,
                    root: PathBuf::new(),
                };
                let entry = library.create(Kind::Note);
                entry.title = "Quick capture".into();
                library
            }
            Err(error) => return Err(error),
        };
        library.root = root;
        if let GroupFilter::Only(id) = library.group_filter
            && library.group(id).is_none()
        {
            library.group_filter = GroupFilter::All;
        }
        Ok(library)
    }

    pub fn save(&self) -> io::Result<()> {
        fs::create_dir_all(&self.root)?;
        let data = serde_json::to_vec(self).map_err(io::Error::other)?;
        atomic_write(&self.root.join("library.json"), &data)
    }

    pub fn create(&mut self, kind: Kind) -> &mut Entry {
        let id = self.allocate();
        self.active = Some(id);
        self.entries.push(Entry {
            id,
            kind,
            title: String::new(),
            body: String::new(),
            cards: Vec::new(),
            modified: now(),
            source: None,
            direction: Direction::default(),
            group: None,
            marker: Marker::default(),
            inbox: false,
            private: None,
        });
        self.entries.last_mut().unwrap()
    }

    pub fn allocate(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn current(&self) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|entry| Some(entry.id) == self.active)
    }

    pub fn current_mut(&mut self) -> Option<&mut Entry> {
        self.entries
            .iter_mut()
            .find(|entry| Some(entry.id) == self.active)
    }

    pub fn group(&self, id: u64) -> Option<&Group> {
        self.groups.iter().find(|group| group.id == id)
    }

    pub fn add_group(&mut self, name: String) -> u64 {
        let id = self.allocate();
        self.groups.push(Group {
            id,
            name,
            marker: Marker::default(),
        });
        id
    }

    pub fn remove_group(&mut self, id: u64) {
        self.groups.retain(|group| group.id != id);
        for entry in &mut self.entries {
            if entry.group == Some(id) {
                entry.group = None;
            }
        }
        if self.group_filter == GroupFilter::Only(id) {
            self.group_filter = GroupFilter::All;
        }
    }

    pub fn add_asset(&mut self, bytes: &[u8]) -> io::Result<String> {
        let name = format!("{}.image", self.allocate());
        let directory = self.root.join("images");
        fs::create_dir_all(&directory)?;
        atomic_write(&directory.join(&name), bytes)?;
        Ok(name)
    }
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let directory = path.parent().unwrap_or_else(|| Path::new("."));
    for attempt in 0..32 {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temporary = directory.join(format!(
            ".still-{}-{nonce}-{attempt}.tmp",
            std::process::id()
        ));
        let mut file = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        let written = file.write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        let result = written.and_then(|()| fs::rename(&temporary, path));
        if result.is_err() {
            let _ = fs::remove_file(temporary);
        }
        return result;
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not allocate a temporary file",
    ))
}

fn binary_text_error() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "The file contains binary data or an unrecognized text encoding.",
    )
}

fn decode_utf16(bytes: &[u8], decode: fn([u8; 2]) -> u16) -> io::Result<String> {
    let (pairs, rest) = bytes.as_chunks::<2>();
    if !rest.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Incomplete UTF-16 text.",
        ));
    }
    let units: Vec<_> = pairs.iter().copied().map(decode).collect();
    String::from_utf16(&units).map_err(io::Error::other)
}

fn decode_unmarked_utf16(bytes: &[u8]) -> io::Result<(String, Encoding)> {
    let (pairs, rest) = bytes.as_chunks::<2>();
    if !rest.is_empty() {
        return Err(binary_text_error());
    }
    // ASCII and Latin text in UTF-16 place zero bytes mainly on one side.
    let (even, odd) = pairs.iter().fold((0, 0), |(even, odd), &[a, b]| {
        (even + usize::from(a == 0), odd + usize::from(b == 0))
    });
    let threshold = pairs.len().div_ceil(4);
    let (text, encoding) = if odd >= threshold && odd > even * 4 {
        (
            decode_utf16(bytes, u16::from_le_bytes)?,
            Encoding::Utf16LeNoBom,
        )
    } else if even >= threshold && even > odd * 4 {
        (
            decode_utf16(bytes, u16::from_be_bytes)?,
            Encoding::Utf16BeNoBom,
        )
    } else {
        return Err(binary_text_error());
    };
    if text
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\t' | '\r' | '\n' | '\x0c'))
    {
        return Err(binary_text_error());
    }
    Ok((text, encoding))
}

fn decode_windows(bytes: &[u8], code_page: u32) -> io::Result<String> {
    let len = i32::try_from(bytes.len()).map_err(io::Error::other)?;
    // The output cannot contain more UTF-16 units than the legacy byte count.
    let mut units = vec![0u16; bytes.len()];
    let written = unsafe {
        MultiByteToWideChar(
            code_page,
            MB_ERR_INVALID_CHARS,
            bytes.as_ptr(),
            len,
            units.as_mut_ptr(),
            len,
        )
    };
    if written == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("The file could not be decoded as UTF-8 or Windows code page {code_page}."),
        ));
    }
    String::from_utf16(&units[..written as usize]).map_err(io::Error::other)
}

fn encode_windows(body: &str, code_page: u32) -> io::Result<Vec<u8>> {
    if body.is_empty() {
        return Ok(Vec::new());
    }
    let units: Vec<_> = body.encode_utf16().collect();
    let len = i32::try_from(units.len()).map_err(io::Error::other)?;
    let size = unsafe {
        WideCharToMultiByte(
            code_page,
            WC_NO_BEST_FIT_CHARS,
            units.as_ptr(),
            len,
            null_mut(),
            0,
            null(),
            null_mut(),
        )
    };
    if size == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut bytes = vec![0; size as usize];
    let mut substituted = 0;
    let written = unsafe {
        WideCharToMultiByte(
            code_page,
            WC_NO_BEST_FIT_CHARS,
            units.as_ptr(),
            len,
            bytes.as_mut_ptr(),
            size,
            null(),
            &mut substituted,
        )
    };
    if written == 0 {
        return Err(io::Error::last_os_error());
    }
    if substituted != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "The original encoding cannot store some characters. Use Save As to write a UTF-8 copy.",
        ));
    }
    bytes.truncate(written as usize);
    Ok(bytes)
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_replace_library_with_unicode_and_board() {
        let root =
            std::env::temp_dir().join(format!("still-test-{}-{}", std::process::id(), now()));
        let mut library = Library::load(root.clone()).unwrap();
        library.current_mut().unwrap().body = "سلام 世界 🌱".into();
        assert!(!library.widget_visible);
        library.widget_visible = true;
        library.line_numbers = true;
        library.widget_position = Some([-160, 80]);
        library.save().unwrap();
        let group = library.add_group("Projects".into());
        library.groups[0].marker.color = MarkColor::Blue;
        library.group_filter = GroupFilter::Only(group);
        library.current_mut().unwrap().group = Some(group);
        library.current_mut().unwrap().marker.icon = MarkIcon::Star;
        let asset = library.add_asset(b"original").unwrap();
        library.create(Kind::Canvas).cards.push(Card {
            x: -20,
            y: 35,
            width: 120,
            height: 80,
            content: Content::Image {
                asset: asset.clone(),
                name: "عکس.png".into(),
            },
            direction: Direction::default(),
        });
        library.save().unwrap();
        let mut restored = Library::load(root.clone()).unwrap();
        assert!(restored.widget_visible);
        assert!(restored.line_numbers);
        assert_eq!(restored.widget_position, Some([-160, 80]));
        assert!(restored.entries[0].matches("世界"));
        assert!(restored.current().unwrap().matches("عکس"));
        assert_eq!(restored.current().unwrap().cards[0].x, -20);
        assert_eq!(restored.group(group).unwrap().marker.color, MarkColor::Blue);
        assert_eq!(restored.entries[0].marker.icon, MarkIcon::Star);
        assert!(restored.group_filter.matches(&restored.entries[0]));
        assert!(!restored.group_filter.matches(&restored.entries[1]));
        restored.remove_group(group);
        assert_eq!(restored.group_filter, GroupFilter::All);
        assert_eq!(restored.entries.len(), 2);
        assert!(restored.entries[0].group.is_none());
        assert_eq!(
            fs::read(root.join("images").join(asset)).unwrap(),
            b"original"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn decode_unicode_text() {
        for (bytes, expected) in [
            (&b"\xef\xbb\xbfhello"[..], "hello"),
            (&[0xff, 0xfe, 0x33, 0x06], "س"),
            (&[0xfe, 0xff, 0x06, 0x33], "س"),
            (&b"h\0i\0"[..], "hi"),
            (&b"\0h\0i"[..], "hi"),
        ] {
            let (text, format) = TextFormat::decode(bytes).unwrap();
            assert_eq!(text, expected);
            assert_eq!(format.encode(&text).unwrap(), bytes);
        }
        assert!(TextFormat::decode(&[0xff, 0xfe, 0x33]).is_err());
        assert!(TextFormat::decode(b"\xef\xbb\xbf\xff").is_err());
        assert!(TextFormat::decode(b"\0\x01\0\x02\0\x03").is_err());
    }

    #[test]
    fn legacy_text_roundtrips_without_substituting_characters() {
        let bytes = b"caf\xe9\rprice: \x80\x01";
        let text = decode_windows(bytes, 1252).unwrap();
        assert_eq!(text, "café\rprice: €\u{1}");
        let format = TextFormat {
            encoding: Encoding::Windows(1252),
            newline: Newline::Cr,
        };
        assert_eq!(format.encode("café\nprice: €\u{1}").unwrap(), bytes);
        assert!(format.encode("تازه").is_err());
        assert_eq!(
            format.for_copy().encode("تازه\ncafé").unwrap(),
            "تازه\rcafé".as_bytes()
        );
        if matches!(unsafe { GetACP() }, 1252 | CP_UTF8) {
            let (decoded, detected) = TextFormat::decode(bytes).unwrap();
            assert_eq!(decoded, text);
            assert_eq!(detected.encode("café\nprice: €\u{1}").unwrap(), bytes);
        }
    }
}

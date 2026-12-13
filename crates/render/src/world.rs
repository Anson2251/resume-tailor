use chrono::{Datelike, Timelike, Utc};
use std::collections::HashMap;
use std::sync::OnceLock;
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime};
use typst::syntax::{FileId, Source, VirtualPath};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};

struct BundledFonts {
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
}

fn bundled_fonts() -> &'static BundledFonts {
    static FONTS: OnceLock<BundledFonts> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut book = FontBook::new();
        let mut fonts = Vec::new();
        for data in typst_assets::fonts() {
            let buffer = Bytes::new(data);
            for font in Font::iter(buffer) {
                book.push(font.info().clone());
                fonts.push(font);
            }
        }
        BundledFonts {
            book: LazyHash::new(book),
            fonts,
        }
    })
}

fn shared_library() -> &'static LazyHash<Library> {
    static LIB: OnceLock<LazyHash<Library>> = OnceLock::new();
    LIB.get_or_init(|| LazyHash::new(Library::default()))
}

/// Sandboxed in-memory Typst `World`.
///
/// Only sees the explicitly provided virtual files (`/main.typ`, `/lib.typ`, `/template.typ`,
/// `/data.json`) and bundled fonts — never touches the real filesystem or network.
pub struct VirtualWorld {
    main: FileId,
    sources: HashMap<FileId, Source>,
    files: HashMap<FileId, Bytes>,
    now: chrono::DateTime<Utc>,
}

impl VirtualWorld {
    pub fn new(main_source: String) -> Self {
        let main = FileId::new(None, VirtualPath::new("/main.typ"));
        let mut sources = HashMap::new();
        sources.insert(main, Source::new(main, main_source));
        Self {
            main,
            sources,
            files: HashMap::new(),
            now: Utc::now(),
        }
    }

    pub fn with_source(mut self, virtual_path: &str, text: String) -> Self {
        let id = FileId::new(None, VirtualPath::new(virtual_path));
        self.sources.insert(id, Source::new(id, text));
        self
    }

    pub fn with_bytes(mut self, virtual_path: &str, bytes: Vec<u8>) -> Self {
        let id = FileId::new(None, VirtualPath::new(virtual_path));
        self.files.insert(id, Bytes::new(bytes));
        self
    }

    pub fn resolve_line(&self, id: FileId, byte_offset: usize) -> Option<usize> {
        self.sources
            .get(&id)
            .and_then(|s| s.lines().byte_to_line(byte_offset))
            .map(|l| l + 1)
    }
}

impl World for VirtualWorld {
    fn library(&self) -> &LazyHash<Library> {
        shared_library()
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &bundled_fonts().book
    }

    fn main(&self) -> FileId {
        self.main
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        self.sources
            .get(&id)
            .cloned()
            .ok_or_else(|| FileError::NotFound(id.vpath().as_rootless_path().to_path_buf()))
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if let Some(bytes) = self.files.get(&id) {
            return Ok(bytes.clone());
        }
        if let Some(src) = self.sources.get(&id) {
            return Ok(Bytes::from_string(src.text().to_string()));
        }
        Err(FileError::NotFound(
            id.vpath().as_rootless_path().to_path_buf(),
        ))
    }

    fn font(&self, index: usize) -> Option<Font> {
        bundled_fonts().fonts.get(index).cloned()
    }

    fn today(&self, _offset: Option<i64>) -> Option<Datetime> {
        Datetime::from_ymd_hms(
            self.now.year(),
            self.now.month() as u8,
            self.now.day() as u8,
            self.now.hour() as u8,
            self.now.minute() as u8,
            self.now.second() as u8,
        )
    }
}

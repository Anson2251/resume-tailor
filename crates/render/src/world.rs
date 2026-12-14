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

const EXTRA_FONTS: &[&[u8]] = &[
    // Sans-serif
    include_bytes!("../assets/fonts/sans/atkinson-hyperlegible-next/AtkinsonHyperlegibleNext-Regular.otf"),
    include_bytes!("../assets/fonts/sans/atkinson-hyperlegible-next/AtkinsonHyperlegibleNext-Italic.otf"),
    include_bytes!("../assets/fonts/sans/atkinson-hyperlegible-next/AtkinsonHyperlegibleNext-Medium.otf"),
    include_bytes!("../assets/fonts/sans/atkinson-hyperlegible-next/AtkinsonHyperlegibleNext-SemiBold.otf"),
    include_bytes!("../assets/fonts/sans/atkinson-hyperlegible-next/AtkinsonHyperlegibleNext-Bold.otf"),
    include_bytes!("../assets/fonts/sans/atkinson-hyperlegible-next/AtkinsonHyperlegibleNext-BoldItalic.otf"),
    include_bytes!("../assets/fonts/sans/libertinus-sans/LibertinusSans-Regular.otf"),
    include_bytes!("../assets/fonts/sans/libertinus-sans/LibertinusSans-Italic.otf"),
    include_bytes!("../assets/fonts/sans/libertinus-sans/LibertinusSans-Bold.otf"),
    include_bytes!("../assets/fonts/sans/source-sans-3/SourceSans3-Regular.otf"),
    include_bytes!("../assets/fonts/sans/source-sans-3/SourceSans3-It.otf"),
    include_bytes!("../assets/fonts/sans/source-sans-3/SourceSans3-Semibold.otf"),
    include_bytes!("../assets/fonts/sans/source-sans-3/SourceSans3-Bold.otf"),
    include_bytes!("../assets/fonts/sans/source-sans-3/SourceSans3-BoldIt.otf"),
    include_bytes!("../assets/fonts/sans/lato/Lato-Regular.ttf"),
    include_bytes!("../assets/fonts/sans/lato/Lato-Italic.ttf"),
    include_bytes!("../assets/fonts/sans/lato/Lato-Bold.ttf"),
    include_bytes!("../assets/fonts/sans/lato/Lato-BoldItalic.ttf"),
    // Serif (Libertinus Serif + New Computer Modern already come from typst-assets)
    include_bytes!("../assets/fonts/serif/eb-garamond/EBGaramond-Regular.otf"),
    include_bytes!("../assets/fonts/serif/eb-garamond/EBGaramond-Italic.otf"),
    include_bytes!("../assets/fonts/serif/eb-garamond/EBGaramond-SemiBold.otf"),
    include_bytes!("../assets/fonts/serif/eb-garamond/EBGaramond-Bold.otf"),
    include_bytes!("../assets/fonts/serif/eb-garamond/EBGaramond-BoldItalic.otf"),
    include_bytes!("../assets/fonts/serif/cmu-serif/CMUSerif-Regular.otf"),
    include_bytes!("../assets/fonts/serif/cmu-serif/CMUSerif-Italic.otf"),
    include_bytes!("../assets/fonts/serif/cmu-serif/CMUSerif-Bold.otf"),
    include_bytes!("../assets/fonts/serif/cmu-serif/CMUSerif-BoldItalic.otf"),
    include_bytes!("../assets/fonts/serif/tex-gyre-termes/texgyretermes-regular.otf"),
    include_bytes!("../assets/fonts/serif/tex-gyre-termes/texgyretermes-italic.otf"),
    include_bytes!("../assets/fonts/serif/tex-gyre-termes/texgyretermes-bold.otf"),
    include_bytes!("../assets/fonts/serif/tex-gyre-termes/texgyretermes-bolditalic.otf"),
    // Monospace (DejaVu Sans Mono already comes from typst-assets)
    include_bytes!("../assets/fonts/mono/ibm-plex-mono/IBMPlexMono-Regular.ttf"),
    include_bytes!("../assets/fonts/mono/ibm-plex-mono/IBMPlexMono-Italic.ttf"),
    include_bytes!("../assets/fonts/mono/ibm-plex-mono/IBMPlexMono-Bold.ttf"),
    include_bytes!("../assets/fonts/mono/ibm-plex-mono/IBMPlexMono-BoldItalic.ttf"),
];

fn bundled_fonts() -> &'static BundledFonts {
    static FONTS: OnceLock<BundledFonts> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut book = FontBook::new();
        let mut fonts = Vec::new();
        for data in typst_assets::fonts().chain(EXTRA_FONTS.iter().copied()) {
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

/// Lowercased set of all font family names bundled with the renderer.
pub fn bundled_font_families() -> std::collections::HashSet<String> {
    bundled_fonts()
        .book
        .families()
        .map(|(name, _)| name.to_lowercase())
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_bundled_font_families_are_registered() {
        use typst::text::{FontStyle, FontVariant, FontWeight};

        let book = &bundled_fonts().book;
        let families: Vec<String> = book.families().map(|(name, _)| name.to_string()).collect();
        for expected in [
            "Libertinus Sans",
            "Source Sans 3",
            "Lato",
            "Atkinson Hyperlegible Next",
            "Libertinus Serif",
            "EB Garamond",
            "CMU Serif",
            "TeX Gyre Termes",
            "DejaVu Sans Mono",
            "IBM Plex Mono",
        ] {
            let key = expected.to_lowercase();
            assert!(
                families.iter().any(|f| f.eq_ignore_ascii_case(expected)),
                "missing font family '{expected}'; available: {families:?}"
            );
            let reg = book.select(&key, FontVariant::new(FontStyle::Normal, FontWeight::REGULAR, Default::default()));
            let bold = book.select(&key, FontVariant::new(FontStyle::Normal, FontWeight::BOLD, Default::default()));
            assert!(reg.is_some(), "missing Regular weight for '{expected}'");
            assert!(bold.is_some(), "missing Bold weight for '{expected}'");
            assert_ne!(
                reg, bold,
                "Regular and Bold resolved to the same face for '{expected}' (variable font trap!)"
            );
        }
    }
}

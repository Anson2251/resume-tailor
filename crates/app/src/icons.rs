use gpui_kit::*;
use std::borrow::Cow;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FluentIcon {
    Add,
    ArrowUp,
    ArrowDown,
    ArrowUndo,
    ArrowUpload,
    ArrowDownload,
    CheckmarkCircle,
    Copy,
    Delete,
    Dismiss,
    Document,
    DocumentPdf,
    Edit,
    History,
    ReorderDots,
    Search,
    Shapes,
    List,
    Plug,
    Mail,
    MailRead,
    Briefcase,
    Subtract,
    GitHub,
}

impl FluentIcon {
    pub const fn path(self) -> &'static str {
        match self {
            Self::Add => "fluent/add.svg",
            Self::ArrowUp => "fluent/arrow_up.svg",
            Self::ArrowDown => "fluent/arrow_down.svg",
            Self::ArrowUndo => "fluent/arrow_undo.svg",
            Self::ArrowUpload => "fluent/arrow_upload.svg",
            Self::ArrowDownload => "fluent/arrow_download.svg",
            Self::CheckmarkCircle => "fluent/checkmark_circle.svg",
            Self::Copy => "fluent/copy.svg",
            Self::Delete => "fluent/delete.svg",
            Self::Dismiss => "fluent/dismiss.svg",
            Self::Document => "fluent/document.svg",
            Self::DocumentPdf => "fluent/document_pdf.svg",
            Self::Edit => "fluent/edit.svg",
            Self::History => "fluent/history.svg",
            Self::ReorderDots => "fluent/reorder_dots.svg",
            Self::Search => "fluent/search.svg",
            Self::Shapes => "fluent/shapes.svg",
            Self::List => "fluent/list.svg",
            Self::Plug => "fluent/plug.svg",
            Self::Mail => "fluent/mail.svg",
            Self::MailRead => "fluent/mail_read.svg",
            Self::Briefcase => "fluent/briefcase.svg",
            Self::Subtract => "fluent/subtract.svg",
            Self::GitHub => "fluent/github.svg",
        }
    }

    const fn bytes(self) -> &'static [u8] {
        match self {
            Self::Add => include_bytes!("../assets/icons/add.svg"),
            Self::ArrowUp => include_bytes!("../assets/icons/arrow_up.svg"),
            Self::ArrowDown => include_bytes!("../assets/icons/arrow_down.svg"),
            Self::ArrowUndo => include_bytes!("../assets/icons/arrow_undo.svg"),
            Self::ArrowUpload => include_bytes!("../assets/icons/arrow_upload.svg"),
            Self::ArrowDownload => include_bytes!("../assets/icons/arrow_download.svg"),
            Self::CheckmarkCircle => include_bytes!("../assets/icons/checkmark_circle.svg"),
            Self::Copy => include_bytes!("../assets/icons/copy.svg"),
            Self::Delete => include_bytes!("../assets/icons/delete.svg"),
            Self::Dismiss => include_bytes!("../assets/icons/dismiss.svg"),
            Self::Document => include_bytes!("../assets/icons/document.svg"),
            Self::DocumentPdf => include_bytes!("../assets/icons/document_pdf.svg"),
            Self::Edit => include_bytes!("../assets/icons/edit.svg"),
            Self::History => include_bytes!("../assets/icons/history.svg"),
            Self::ReorderDots => include_bytes!("../assets/icons/reorder_dots.svg"),
            Self::Search => include_bytes!("../assets/icons/search.svg"),
            Self::Shapes => include_bytes!("../assets/icons/shapes.svg"),
            Self::List => include_bytes!("../assets/icons/list.svg"),
            Self::Plug => include_bytes!("../assets/icons/plug.svg"),
            Self::Mail => include_bytes!("../assets/icons/mail.svg"),
            Self::MailRead => include_bytes!("../assets/icons/mail_read.svg"),
            Self::Briefcase => include_bytes!("../assets/icons/briefcase.svg"),
            Self::Subtract => include_bytes!("../assets/icons/subtract.svg"),
            Self::GitHub => include_bytes!("../assets/icons/github.svg"),
        }
    }

    const ALL: [Self; 24] = [
        Self::Add,
        Self::ArrowUp,
        Self::ArrowDown,
        Self::ArrowUndo,
        Self::ArrowUpload,
        Self::ArrowDownload,
        Self::CheckmarkCircle,
        Self::Copy,
        Self::Delete,
        Self::Dismiss,
        Self::Document,
        Self::DocumentPdf,
        Self::Edit,
        Self::History,
        Self::ReorderDots,
        Self::Search,
        Self::Shapes,
        Self::List,
        Self::Plug,
        Self::Mail,
        Self::MailRead,
        Self::Briefcase,
        Self::Subtract,
        Self::GitHub,
    ];
}

/// Render a 16px Microsoft Fluent Design SVG icon at its native 16 logical pixels.
pub fn fluent_icon(icon: FluentIcon, color: impl Into<Hsla>) -> Svg {
    svg()
        .path(icon.path())
        .size(px(16.0))
        .flex_shrink_0()
        .text_color(color.into())
}

pub const APP_ICON_ASSET_PATH: &str = "app/icon-192.png";
const APP_ICON_BYTES: &[u8] = include_bytes!("../../../public/icons/icon-192.png");

/// Combined asset source: embedded Fluent icons + app icon + `gpui_kit::assets::Assets` fallback.
#[derive(Clone, Copy, Debug, Default)]
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == APP_ICON_ASSET_PATH {
            return Ok(Some(Cow::Borrowed(APP_ICON_BYTES)));
        }
        for icon in FluentIcon::ALL {
            if path == icon.path() {
                return Ok(Some(Cow::Borrowed(icon.bytes())));
            }
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut out = gpui_kit::assets::Assets.list(path)?;
        if path.is_empty() || path == "fluent" {
            for icon in FluentIcon::ALL {
                out.push(icon.path().into());
            }
        }
        Ok(out)
    }
}

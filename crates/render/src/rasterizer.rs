use crate::error::RenderError;
use mupdf::{Colorspace, Document, Matrix};

/// A single rasterized page in RGBA8 format together with its true typographic dimensions in points
/// (1 pt = 1/72 inch, e.g. 612×792 for US Letter or 595.28×841.89 for A4).
#[derive(Debug, Clone)]
pub struct RenderedPage {
    pub page_index: usize,
    pub width: u32,
    pub height: u32,
    /// True page width in typographic points (read from Typst or PDF).
    pub width_pt: f32,
    /// True page height in typographic points (read from Typst or PDF).
    pub height_pt: f32,
    /// Tightly packed RGBA8 pixel buffer (`width * height * 4` bytes).
    pub rgba: Vec<u8>,
}

/// A cropped sub-rectangle of a page in typographic points (origin at top-left of page).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageCrop {
    pub page_index: usize,
    pub x_pt: f32,
    pub y_pt: f32,
    pub w_pt: f32,
    pub h_pt: f32,
}

/// A rasterized high-resolution tile covering a `PageCrop` region of a page.
#[derive(Debug, Clone)]
pub struct RenderedTile {
    pub crop: PageCrop,
    pub width: u32,
    pub height: u32,
    /// Tightly packed RGBA8 pixel buffer (`width * height * 4` bytes).
    pub rgba: Vec<u8>,
}

/// Pluggable PDF rasterizer backend (implemented by `MuPdfRasterizer` by default).
pub trait PdfRasterizer: Send + Sync {
    fn page_count(&self, pdf_bytes: &[u8]) -> Result<usize, RenderError>;

    fn render_page_at_scale(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        pixel_per_pt: f32,
    ) -> Result<RenderedPage, RenderError>;

    fn render_page_crop(
        &self,
        pdf_bytes: &[u8],
        crop: PageCrop,
        pixel_per_pt: f32,
    ) -> Result<RenderedTile, RenderError>;

    fn render_page(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        target_width_px: u32,
    ) -> Result<RenderedPage, RenderError>;
}

/// Extract plain text from every page of a PDF using MuPDF.
pub fn extract_pdf_text(pdf_bytes: &[u8]) -> Result<String, RenderError> {
    let doc = Document::from_bytes(pdf_bytes, "pdf")
        .map_err(|e| RenderError::Rasterize(format!("mupdf open failed: {e}")))?;
    let count = doc
        .page_count()
        .map_err(|e| RenderError::Rasterize(format!("mupdf page_count failed: {e}")))?;
    let mut pages = Vec::with_capacity(count.max(0) as usize);
    for idx in 0..count {
        let page = doc
            .load_page(idx)
            .map_err(|e| RenderError::Rasterize(format!("mupdf load_page({idx}) failed: {e}")))?;
        let text = page
            .text(mupdf::TextExtractOptions::default())
            .map_err(|e| RenderError::Rasterize(format!("mupdf text({idx}) failed: {e}")))?;
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            pages.push(trimmed.to_string());
        }
    }
    Ok(pages.join("\n\n"))
}

/// High-fidelity PDF rasterizer backed by MuPDF (`mupdf`).
#[derive(Debug, Default, Clone)]
pub struct MuPdfRasterizer;

impl PdfRasterizer for MuPdfRasterizer {
    fn page_count(&self, pdf_bytes: &[u8]) -> Result<usize, RenderError> {
        let doc = Document::from_bytes(pdf_bytes, "pdf")
            .map_err(|e| RenderError::Rasterize(format!("mupdf open failed: {e}")))?;
        let count = doc
            .page_count()
            .map_err(|e| RenderError::Rasterize(format!("mupdf page_count failed: {e}")))?;
        Ok(count.max(0) as usize)
    }

    fn render_page_at_scale(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        pixel_per_pt: f32,
    ) -> Result<RenderedPage, RenderError> {
        let doc = Document::from_bytes(pdf_bytes, "pdf")
            .map_err(|e| RenderError::Rasterize(format!("mupdf open failed: {e}")))?;
        let page = doc
            .load_page(page_index as i32)
            .map_err(|e| RenderError::Rasterize(format!("mupdf load_page({page_index}) failed: {e}")))?;

        let bounds = page
            .bounds()
            .map_err(|e| RenderError::Rasterize(format!("mupdf bounds failed: {e}")))?;
        let width_pt = (bounds.x1 - bounds.x0).abs();
        let height_pt = (bounds.y1 - bounds.y0).abs();
        let scale = pixel_per_pt.clamp(0.5, 8.0);

        rasterize_mupdf_page(&page, page_index, width_pt, height_pt, scale)
    }

    fn render_page_crop(
        &self,
        pdf_bytes: &[u8],
        crop: PageCrop,
        pixel_per_pt: f32,
    ) -> Result<RenderedTile, RenderError> {
        let doc = Document::from_bytes(pdf_bytes, "pdf")
            .map_err(|e| RenderError::Rasterize(format!("mupdf open failed: {e}")))?;
        let page = doc.load_page(crop.page_index as i32).map_err(|e| {
            RenderError::Rasterize(format!("mupdf load_page({}) failed: {e}", crop.page_index))
        })?;
        let bounds = page
            .bounds()
            .map_err(|e| RenderError::Rasterize(format!("mupdf bounds failed: {e}")))?;

        let scale = pixel_per_pt.clamp(0.5, 8.0);
        let w_px = (crop.w_pt * scale).ceil().max(1.0) as i32;
        let h_px = (crop.h_pt * scale).ceil().max(1.0) as i32;

        let mut pixmap = mupdf::Pixmap::new_with_w_h(&Colorspace::device_rgb(), w_px, h_px, false)
            .map_err(|e| RenderError::Rasterize(format!("mupdf pixmap alloc failed: {e}")))?;
        pixmap
            .clear_with(255)
            .map_err(|e| RenderError::Rasterize(format!("mupdf pixmap clear failed: {e}")))?;

        let device = mupdf::Device::from_pixmap(&pixmap)
            .map_err(|e| RenderError::Rasterize(format!("mupdf device failed: {e}")))?;
        let ctm = Matrix {
            a: scale,
            b: 0.0,
            c: 0.0,
            d: scale,
            e: -(bounds.x0 + crop.x_pt) * scale,
            f: -(bounds.y0 + crop.y_pt) * scale,
        };
        page.run(&device, &ctm)
            .map_err(|e| RenderError::Rasterize(format!("mupdf page.run failed: {e}")))?;
        drop(device);

        let width = pixmap.width();
        let height = pixmap.height();
        let stride = pixmap.stride() as usize;
        let n = pixmap.n() as usize;
        let samples = pixmap.samples();

        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..(height as usize) {
            let row = &samples[y * stride..];
            for x in 0..(width as usize) {
                let px = x * n;
                rgba.push(row[px]);
                rgba.push(row[px + 1]);
                rgba.push(row[px + 2]);
                rgba.push(255);
            }
        }

        Ok(RenderedTile {
            crop,
            width,
            height,
            rgba,
        })
    }

    fn render_page(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        target_width_px: u32,
    ) -> Result<RenderedPage, RenderError> {
        let doc = Document::from_bytes(pdf_bytes, "pdf")
            .map_err(|e| RenderError::Rasterize(format!("mupdf open failed: {e}")))?;
        let page = doc
            .load_page(page_index as i32)
            .map_err(|e| RenderError::Rasterize(format!("mupdf load_page({page_index}) failed: {e}")))?;

        let bounds = page
            .bounds()
            .map_err(|e| RenderError::Rasterize(format!("mupdf bounds failed: {e}")))?;
        let width_pt = (bounds.x1 - bounds.x0).abs();
        let height_pt = (bounds.y1 - bounds.y0).abs();
        let scale = if width_pt > 0.0 {
            (target_width_px as f32 / width_pt).clamp(0.5, 6.0)
        } else {
            1.5
        };

        rasterize_mupdf_page(&page, page_index, width_pt, height_pt, scale)
    }
}

fn rasterize_mupdf_page(
    page: &mupdf::Page,
    page_index: usize,
    width_pt: f32,
    height_pt: f32,
    scale: f32,
) -> Result<RenderedPage, RenderError> {
    let ctm = Matrix::new_scale(scale, scale);
    // Render opaque RGB (alpha = false) so pages always have a crisp white background,
    // then pack tightly into RGBA8.
    let pixmap = page
        .to_pixmap(&ctm, &Colorspace::device_rgb(), false, true)
        .map_err(|e| RenderError::Rasterize(format!("mupdf to_pixmap failed: {e}")))?;

    let width = pixmap.width();
    let height = pixmap.height();
    let stride = pixmap.stride() as usize;
    let n = pixmap.n() as usize;
    let samples = pixmap.samples();

    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..(height as usize) {
        let row = &samples[y * stride..];
        for x in 0..(width as usize) {
            let px = x * n;
            rgba.push(row[px]);
            rgba.push(row[px + 1]);
            rgba.push(row[px + 2]);
            rgba.push(255);
        }
    }

    Ok(RenderedPage {
        page_index,
        width,
        height,
        width_pt,
        height_pt,
        rgba,
    })
}

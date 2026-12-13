use super::viewport::{
    clamp_zoom, desired_pixel_per_pt, rendered_pages_to_preview, rendered_tile_to_preview,
    PageViewportState, PreviewerEvent, TileRequestKey, BASE_DPI_PIXEL_PER_PT,
};
use gpui_kit::*;
use resume_tailor_render::{MuPdfRasterizer, PageCrop, PdfRasterizer, RenderedPage, RenderedTile};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const DEBOUNCE_MS: u64 = 30;

/// Source descriptor delivered to `PdfPreviewer`.
#[derive(Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum PdfSource {
    File(PathBuf),
    Bytes { revision: u64, bytes: Arc<Vec<u8>> },
}

/// Pure, reusable PDF previewer backed by MuPDF (`MuPdfRasterizer`) on GPUI's background executor.
///
/// Two-layer rendering:
/// - **Base layer**: Loads PDF bytes once and renders every page at ~150 DPI, cached across pan/zoom.
/// - **Hi-res viewport layer**: When zoomed above 150 DPI, only the cropped rectangle visible inside
///   the viewport is rasterized on demand via `MuPdfRasterizer::render_page_crop`.
pub struct PdfPreviewer {
    viewport: PageViewportState,
    source: Option<PdfSource>,
    cached_bytes: Option<Arc<Vec<u8>>>,
    loaded_source: Option<PdfSource>,
    pending_source: Option<PdfSource>,
    pending_base_task: Option<Task<()>>,
    base_loading: bool,
    rendered_tile_key: Option<TileRequestKey>,
    pending_tile_key: Option<TileRequestKey>,
    pending_tile_task: Option<Task<()>>,
    tile_loading: bool,
    force_immediate: bool,
}

impl PdfPreviewer {
    pub fn new() -> Self {
        Self {
            viewport: PageViewportState::default(),
            source: None,
            cached_bytes: None,
            loaded_source: None,
            pending_source: None,
            pending_base_task: None,
            base_loading: false,
            rendered_tile_key: None,
            pending_tile_key: None,
            pending_tile_task: None,
            tile_loading: false,
            force_immediate: false,
        }
    }

    /// Push a new PDF file path or byte buffer into the previewer.
    pub fn set_source(&mut self, source: PdfSource, immediate: bool, cx: &mut Context<Self>) {
        if self.source.as_ref() != Some(&source) {
            self.source = Some(source);
            self.cached_bytes = None;
            self.loaded_source = None;
            self.pending_source = None;
            self.pending_base_task = None;
            self.rendered_tile_key = None;
            self.pending_tile_key = None;
            self.pending_tile_task = None;
            self.viewport.tiles.clear();
        }
        if immediate {
            self.force_immediate = true;
        }
        cx.notify();
    }

    /// Set zoom programmatically from a parent toolbar (does not re-emit `ZoomChanged`).
    pub fn set_zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        let clamped = clamp_zoom(zoom);
        if (clamped - self.viewport.zoom).abs() > f32::EPSILON {
            self.viewport.zoom = clamped;
            cx.notify();
        }
    }

    /// Reset zoom to 100% and pan to origin; emits `PreviewerEvent::ZoomChanged(1.0)`.
    pub fn reset_view(&mut self, cx: &mut Context<Self>) {
        self.viewport.zoom = 1.0;
        self.viewport.pan = point(px(0.0), px(0.0));
        cx.emit(PreviewerEvent::ZoomChanged(1.0));
        cx.notify();
    }

    pub fn zoom(&self) -> f32 {
        self.viewport.zoom
    }

    #[allow(dead_code)]
    pub fn page_count(&self) -> usize {
        self.viewport.pages.len()
    }

    pub fn is_loading(&self) -> bool {
        self.base_loading || self.tile_loading
    }

    fn schedule_base_if_needed(&mut self, cx: &mut Context<Self>) {
        let Some(src) = self.source.clone() else {
            return;
        };

        let same_source = self.loaded_source.as_ref() == Some(&src);
        let is_up_to_date =
            same_source && (!self.viewport.pages.is_empty() || self.viewport.error.is_some());
        if is_up_to_date {
            return;
        }

        if self.pending_base_task.is_some() && self.pending_source.as_ref() == Some(&src) {
            return;
        }

        let immediate = std::mem::take(&mut self.force_immediate);
        self.pending_source = Some(src.clone());
        self.base_loading = true;

        self.pending_base_task = Some(cx.spawn(async move |this, cx| {
            if !immediate {
                cx.background_executor()
                    .timer(Duration::from_millis(DEBOUNCE_MS))
                    .await;
            }
            let src_for_job = src.clone();
            let result = cx
                .background_executor()
                .spawn(async move { rasterize_pdf_base(src_for_job, BASE_DPI_PIXEL_PER_PT) })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.pending_base_task = None;
                this.pending_source = None;
                this.base_loading = false;
                this.loaded_source = Some(src);
                this.viewport.tiles.clear();
                this.rendered_tile_key = None;
                this.pending_tile_key = None;
                this.pending_tile_task = None;
                this.tile_loading = false;

                match result {
                    Ok((bytes, pages)) => {
                        this.cached_bytes = Some(bytes);
                        this.viewport.pages = rendered_pages_to_preview(pages);
                        this.viewport.error = None;
                        let count = this.viewport.pages.len();
                        cx.emit(PreviewerEvent::RenderFinished {
                            page_count: count,
                            error: None,
                        });
                    }
                    Err(err) => {
                        this.viewport.error = Some(err.clone());
                        let count = this.viewport.pages.len();
                        cx.emit(PreviewerEvent::RenderFinished {
                            page_count: count,
                            error: Some(err),
                        });
                    }
                }
                cx.notify();
            });
        }));
    }

    fn schedule_tiles_if_needed(&mut self, pixel_per_pt: f32, cx: &mut Context<Self>) {
        if self.base_loading || self.cached_bytes.is_none() {
            return;
        }
        if pixel_per_pt <= BASE_DPI_PIXEL_PER_PT + 0.05 {
            if !self.viewport.tiles.is_empty() || self.pending_tile_task.is_some() {
                self.viewport.tiles.clear();
                self.rendered_tile_key = None;
                self.pending_tile_key = None;
                self.pending_tile_task = None;
                self.tile_loading = false;
            }
            return;
        }

        let crops = self.viewport.visible_crops();
        if crops.is_empty() {
            return;
        }

        let scale_tenths = (pixel_per_pt * 10.0).round() as u32;
        let key = PageViewportState::tile_request_key(scale_tenths, &crops);
        if self.rendered_tile_key.as_ref() == Some(&key) {
            return;
        }
        if self.pending_tile_task.is_some() && self.pending_tile_key.as_ref() == Some(&key) {
            return;
        }

        let Some(bytes) = self.cached_bytes.clone() else {
            return;
        };
        let loaded_src = self.loaded_source.clone();
        self.pending_tile_key = Some(key.clone());
        self.tile_loading = true;

        self.pending_tile_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(DEBOUNCE_MS))
                .await;

            let tiles: Vec<RenderedTile> = cx
                .background_executor()
                .spawn(async move {
                    let rasterizer = MuPdfRasterizer;
                    crops
                        .into_iter()
                        .filter_map(|crop: PageCrop| {
                            rasterizer.render_page_crop(&bytes, crop, pixel_per_pt).ok()
                        })
                        .collect()
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.pending_tile_task = None;
                this.tile_loading = false;
                if this.loaded_source != loaded_src {
                    return;
                }
                this.rendered_tile_key = Some(key);
                let mut map = HashMap::with_capacity(tiles.len());
                for t in tiles {
                    let page_idx = t.crop.page_index;
                    if let Some(pt) = rendered_tile_to_preview(t) {
                        map.insert(page_idx, pt);
                    }
                }
                this.viewport.tiles = map;
                cx.notify();
            });
        }));
    }
}

fn rasterize_pdf_base(
    source: PdfSource,
    base_pixel_per_pt: f32,
) -> Result<(Arc<Vec<u8>>, Vec<RenderedPage>), String> {
    let bytes = match source {
        PdfSource::File(path) => {
            let raw = std::fs::read(&path).map_err(|e| format!("Failed to read PDF: {e}"))?;
            Arc::new(raw)
        }
        PdfSource::Bytes { bytes, .. } => bytes,
    };

    let rasterizer = MuPdfRasterizer;
    let count = rasterizer
        .page_count(&bytes)
        .map_err(|e| e.to_string())?;
    let mut pages = Vec::with_capacity(count);
    for idx in 0..count {
        if let Ok(page) = rasterizer.render_page_at_scale(&bytes, idx, base_pixel_per_pt) {
            pages.push(page);
        }
    }
    Ok((bytes, pages))
}

impl EventEmitter<PreviewerEvent> for PdfPreviewer {}

impl Render for PdfPreviewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pixel_per_pt = desired_pixel_per_pt(self.viewport.zoom, window);
        self.schedule_base_if_needed(cx);
        self.schedule_tiles_if_needed(pixel_per_pt, cx);
        self.viewport.render_body(
            "pdf-previewer",
            self.base_loading,
            cx,
            |this| &mut this.viewport,
            |_this, new_zoom, cx| {
                cx.emit(PreviewerEvent::ZoomChanged(new_zoom));
            },
        )
    }
}

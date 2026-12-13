use super::viewport::{
    clamp_zoom, desired_pixel_per_pt, rendered_pages_to_preview, rendered_tile_to_preview,
    PageViewportState, PreviewerEvent, TileRequestKey, BASE_DPI_PIXEL_PER_PT,
};
use gpui_kit::*;
use resume_tailor_render::{CompiledPreview, PageCrop, RenderedTile};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

const DEBOUNCE_MS: u64 = 30;

/// Output returned by a Typst background compile + 150 DPI base render job.
pub struct TypstRenderOutput {
    pub preview: CompiledPreview,
    pub field_errors: Vec<String>,
}

/// Source descriptor delivered to `TypstPreviewer`.
///
/// The previewer itself is completely decoupled from application state: callers push a
/// `TypstSource` whenever source/data changes, and receive `PreviewerEvent` notifications
/// (`ZoomChanged`, `RenderFinished`) back.
#[derive(Clone)]
pub struct TypstSource {
    /// Monotonic revision or content key; changing `revision` triggers a recompile + 150 DPI base render.
    pub revision: u64,
    /// Pure background compile callback invoked with the base `pixel_per_pt` (~150 DPI).
    pub render: Arc<dyn Fn(f32) -> Result<TypstRenderOutput, String> + Send + Sync>,
}

/// Pure, reusable Typst previewer backed by `typst-render` on GPUI's background executor.
///
/// Two-layer rendering:
/// - **Base layer**: Whole document rendered once per revision at ~150 DPI and cached across pan/zoom.
/// - **Hi-res viewport layer**: When zoomed above 150 DPI, only the cropped rectangle visible inside
///   the viewport is rasterized on demand from the cached `CompiledPreview` (zero Typst recompile).
pub struct TypstPreviewer {
    viewport: PageViewportState,
    source: Option<TypstSource>,
    cached_preview: Option<CompiledPreview>,
    rendered_revision: u64,
    pending_revision: u64,
    pending_base_task: Option<Task<()>>,
    base_loading: bool,
    rendered_tile_key: Option<TileRequestKey>,
    pending_tile_key: Option<TileRequestKey>,
    pending_tile_task: Option<Task<()>>,
    tile_loading: bool,
    force_immediate: bool,
}

impl TypstPreviewer {
    pub fn new() -> Self {
        Self {
            viewport: PageViewportState::default(),
            source: None,
            cached_preview: None,
            rendered_revision: u64::MAX,
            pending_revision: u64::MAX,
            pending_base_task: None,
            base_loading: false,
            rendered_tile_key: None,
            pending_tile_key: None,
            pending_tile_task: None,
            tile_loading: false,
            force_immediate: false,
        }
    }

    /// Push a new Typst source/revision into the previewer.
    pub fn set_source(&mut self, source: TypstSource, immediate: bool, cx: &mut Context<Self>) {
        self.source = Some(source);
        if immediate {
            self.force_immediate = true;
        }
        cx.notify();
    }

    /// Force a recompile on the next frame even if the revision hasn't changed.
    pub fn invalidate(&mut self, immediate: bool, cx: &mut Context<Self>) {
        self.rendered_revision = u64::MAX;
        self.pending_base_task = None;
        self.pending_tile_task = None;
        self.rendered_tile_key = None;
        self.pending_tile_key = None;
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

        let is_up_to_date = self.rendered_revision == src.revision
            && (!self.viewport.pages.is_empty() || self.viewport.error.is_some());
        if is_up_to_date {
            return;
        }

        if self.pending_base_task.is_some() && self.pending_revision == src.revision {
            return;
        }

        let immediate = std::mem::take(&mut self.force_immediate);
        self.pending_revision = src.revision;
        self.base_loading = true;

        let rev = src.revision;
        let render_fn = src.render;

        self.pending_base_task = Some(cx.spawn(async move |this, cx| {
            if !immediate {
                cx.background_executor()
                    .timer(Duration::from_millis(DEBOUNCE_MS))
                    .await;
            }
            let result = cx
                .background_executor()
                .spawn(async move { (render_fn)(BASE_DPI_PIXEL_PER_PT) })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.pending_base_task = None;
                this.base_loading = false;
                this.rendered_revision = rev;
                // Invalidate hi-res tiles since the document content changed
                this.viewport.tiles.clear();
                this.rendered_tile_key = None;
                this.pending_tile_key = None;
                this.pending_tile_task = None;
                this.tile_loading = false;

                match result {
                    Ok(out) => {
                        let base_pages = out.preview.pages.clone();
                        this.cached_preview = Some(out.preview);
                        this.viewport.pages = rendered_pages_to_preview(base_pages);
                        this.viewport.field_errors = out.field_errors;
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
        // Don't render tiles while a base recompile is pending or when 150 DPI base is already sharp enough
        if self.base_loading || self.cached_preview.is_none() {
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

        let Some(preview_handle) = self.cached_preview.clone() else {
            return;
        };
        let doc_rev = self.rendered_revision;
        self.pending_tile_key = Some(key.clone());
        self.tile_loading = true;

        self.pending_tile_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(DEBOUNCE_MS))
                .await;

            let tiles: Vec<RenderedTile> = cx
                .background_executor()
                .spawn(async move {
                    crops
                        .into_iter()
                        .filter_map(|crop: PageCrop| preview_handle.render_crop(crop, pixel_per_pt))
                        .collect()
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.pending_tile_task = None;
                this.tile_loading = false;
                // Ignore stale tiles if the document was recompiled in the meantime
                if this.rendered_revision != doc_rev {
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

impl EventEmitter<PreviewerEvent> for TypstPreviewer {}

impl Render for TypstPreviewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pixel_per_pt = desired_pixel_per_pt(self.viewport.zoom, window);
        self.schedule_base_if_needed(cx);
        self.schedule_tiles_if_needed(pixel_per_pt, cx);
        self.viewport.render_body(
            "typst-previewer",
            self.base_loading,
            cx,
            |this| &mut this.viewport,
            |_this, new_zoom, cx| {
                cx.emit(PreviewerEvent::ZoomChanged(new_zoom));
            },
        )
    }
}

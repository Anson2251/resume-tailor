use crate::icons::{fluent_icon, FluentIcon};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Sizable};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use image::{Frame, RgbaImage};
use resume_tailor_render::{PageCrop, RenderedPage, RenderedTile};
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

pub const MIN_ZOOM: f32 = 0.35;
pub const MAX_ZOOM: f32 = 2.5;
/// Standard CSS/PDF logical pixels per typographic point (96 logical px/in ÷ 72 pt/in = 4/3).
/// Matches browser/PDF-viewer & legacy Vue 100% zoom: US Letter = 816×1056px, A4 = 794×1123px.
pub const LOGICAL_PX_PER_PT: f32 = 96.0 / 72.0;
/// Whole-document low-res base cache resolution (~150 DPI = 150 / 72 ≈ 2.083 pixel_per_pt).
pub const BASE_DPI_PIXEL_PER_PT: f32 = 150.0 / 72.0;
const PAGE_STACK_PADDING_PX: f32 = 24.0;
const PAGE_STACK_GAP_BASE_PX: f32 = 16.0;

/// Events emitted by `TypstPreviewer` and `PdfPreviewer` back to parent controllers.
#[derive(Debug, Clone)]
pub enum PreviewerEvent {
    /// Emitted when zoom changes (e.g. cursor-centered scroll-to-zoom or reset).
    ZoomChanged(f32),
    /// Emitted when a background render completes (success or failure).
    RenderFinished {
        page_count: usize,
        error: Option<String>,
    },
}

pub fn clamp_zoom(z: f32) -> f32 {
    (z.clamp(MIN_ZOOM, MAX_ZOOM) * 100.0).round() / 100.0
}

/// Compute the physical rasterization scale (`pixel_per_pt`) for the current zoom and window DPI
/// scaling (e.g. `scale_factor = 2.0` on a 200% Retina Mac), quantized to 0.1 steps to avoid
/// thrashing on tiny scroll deltas while staying 1:1 Retina-sharp for any paper size.
pub fn desired_pixel_per_pt(zoom: f32, window: &Window) -> f32 {
    let raw = (LOGICAL_PX_PER_PT * zoom * window.scale_factor()).clamp(0.5, 8.0);
    (raw * 10.0).round() / 10.0
}

/// A single rendered preview page paired with its true typographic dimensions in points
/// (read directly from Typst or PDF — never hardcoded to a specific paper size).
#[derive(Clone)]
pub struct PreviewPage {
    pub image: Arc<RenderImage>,
    pub width_pt: f32,
    pub height_pt: f32,
}

/// Convert straight-RGBA `RenderedPage`s into GPUI BGRA `PreviewPage`s preserving true page size.
pub fn rendered_pages_to_preview(pages: Vec<RenderedPage>) -> Vec<PreviewPage> {
    let mut rendered = Vec::with_capacity(pages.len());
    for mut page in pages {
        for px in page.rgba.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        if let Some(bgra) = RgbaImage::from_raw(page.width, page.height, page.rgba) {
            rendered.push(PreviewPage {
                image: Arc::new(RenderImage::new(vec![Frame::new(bgra)])),
                width_pt: page.width_pt,
                height_pt: page.height_pt,
            });
        }
    }
    rendered
}

/// A single high-resolution viewport tile overlaid onto a 150 DPI base page.
#[derive(Clone)]
pub struct PreviewTile {
    pub crop: PageCrop,
    pub image: Arc<RenderImage>,
}

/// Quantized crop key used to deduplicate identical viewport tile renders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileRequestKey {
    pub scale_tenths: u32,
    /// `(page_index, x_pt_round, y_pt_round, w_pt_round, h_pt_round)`
    pub crops: Vec<(usize, i32, i32, i32, i32)>,
}

/// Convert a straight-RGBA `RenderedTile` into a GPUI BGRA `PreviewTile`.
pub fn rendered_tile_to_preview(mut tile: RenderedTile) -> Option<PreviewTile> {
    for px in tile.rgba.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    let bgra = RgbaImage::from_raw(tile.width, tile.height, tile.rgba)?;
    Some(PreviewTile {
        crop: tile.crop,
        image: Arc::new(RenderImage::new(vec![Frame::new(bgra)])),
    })
}

/// Shared pan/zoom + 2-layer page-stack state (150 DPI base + hi-res viewport crop overlay)
/// used by `TypstPreviewer` and `PdfPreviewer`.
pub struct PageViewportState {
    pub zoom: f32,
    pub pan: Point<Pixels>,
    pub drag_origin: Option<(Point<Pixels>, Point<Pixels>)>,
    pub viewport_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub pages: Vec<PreviewPage>,
    pub tiles: HashMap<usize, PreviewTile>,
    pub field_errors: Vec<String>,
    pub error: Option<String>,
}

impl Default for PageViewportState {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: point(px(0.0), px(0.0)),
            drag_origin: None,
            viewport_bounds: Rc::new(Cell::new(Bounds::default())),
            pages: Vec::new(),
            tiles: HashMap::new(),
            field_errors: Vec::new(),
            error: None,
        }
    }
}

impl PageViewportState {
    /// Compute the visible `PageCrop` (in page typographic points) for every page currently
    /// intersecting the viewport, quantized to an 8pt grid to avoid thrashing on tiny pan deltas.
    pub fn visible_crops(&self) -> Vec<PageCrop> {
        let b = self.viewport_bounds.get();
        let vw = f32::from(b.size.width);
        let vh = f32::from(b.size.height);
        if vw <= 1.0 || vh <= 1.0 || self.pages.is_empty() {
            return Vec::new();
        }

        let px_per_pt = LOGICAL_PX_PER_PT * self.zoom;
        let pan_x = f32::from(self.pan.x);
        let pan_y = f32::from(self.pan.y);
        let gap = PAGE_STACK_GAP_BASE_PX * self.zoom;
        let overscan = 16.0_f32;
        let mut y_cursor = PAGE_STACK_PADDING_PX;
        let mut out = Vec::new();

        for (idx, page) in self.pages.iter().enumerate() {
            let pw = page.width_pt * px_per_pt;
            let ph = page.height_pt * px_per_pt;
            let page_left = (vw - pw) * 0.5 + pan_x;
            let page_right = page_left + pw;
            let page_top = y_cursor + pan_y;
            let page_bottom = page_top + ph;
            y_cursor += ph + gap;

            let vis_left = (-overscan).max(page_left);
            let vis_right = (vw + overscan).min(page_right);
            let vis_top = (-overscan).max(page_top);
            let vis_bottom = (vh + overscan).min(page_bottom);

            if vis_right <= vis_left + 1.0 || vis_bottom <= vis_top + 1.0 {
                continue;
            }

            let raw_x1 = ((vis_left - page_left) / px_per_pt).clamp(0.0, page.width_pt);
            let raw_y1 = ((vis_top - page_top) / px_per_pt).clamp(0.0, page.height_pt);
            let raw_x2 = ((vis_right - page_left) / px_per_pt).clamp(raw_x1, page.width_pt);
            let raw_y2 = ((vis_bottom - page_top) / px_per_pt).clamp(raw_y1, page.height_pt);

            // Quantize to 8pt boundaries so micro-movements don't re-trigger background tile renders
            let x_pt = ((raw_x1 / 8.0).floor() * 8.0).clamp(0.0, page.width_pt);
            let y_pt = ((raw_y1 / 8.0).floor() * 8.0).clamp(0.0, page.height_pt);
            let x2_pt = ((raw_x2 / 8.0).ceil() * 8.0).clamp(x_pt, page.width_pt);
            let y2_pt = ((raw_y2 / 8.0).ceil() * 8.0).clamp(y_pt, page.height_pt);
            let w_pt = x2_pt - x_pt;
            let h_pt = y2_pt - y_pt;
            if w_pt >= 2.0 && h_pt >= 2.0 {
                out.push(PageCrop {
                    page_index: idx,
                    x_pt,
                    y_pt,
                    w_pt,
                    h_pt,
                });
            }
        }
        out
    }

    pub fn tile_request_key(scale_tenths: u32, crops: &[PageCrop]) -> TileRequestKey {
        TileRequestKey {
            scale_tenths,
            crops: crops
                .iter()
                .map(|c| {
                    (
                        c.page_index,
                        c.x_pt.round() as i32,
                        c.y_pt.round() as i32,
                        c.w_pt.round() as i32,
                        c.h_pt.round() as i32,
                    )
                })
                .collect(),
        }
    }
    /// Apply cursor-centered scroll-to-zoom; returns `Some(new_zoom)` if zoom changed.
    pub fn handle_scroll(&mut self, ev: &ScrollEvent) -> Option<f32> {
        let dy = match ev.delta {
            ScrollDelta::Lines(l) => l.y * 0.08,
            ScrollDelta::Pixels(p) => f32::from(p.y) * 0.0025,
        };
        if dy.abs() <= 0.0001 {
            return None;
        }
        let old_zoom = self.zoom;
        let new_zoom = clamp_zoom(old_zoom + dy);
        if (new_zoom - old_zoom).abs() <= f32::EPSILON {
            return None;
        }
        let ratio = new_zoom / old_zoom;
        let b = self.viewport_bounds.get();
        let anchor_x = b.origin.x + b.size.width * 0.5;
        let anchor_y = b.origin.y;
        let cx_rel = ev.position.x - anchor_x;
        let cy_rel = ev.position.y - anchor_y;
        self.pan = point(
            cx_rel - (cx_rel - self.pan.x) * ratio,
            cy_rel - (cy_rel - self.pan.y) * ratio,
        );
        self.zoom = new_zoom;
        Some(new_zoom)
    }

    pub fn render_body<V: 'static>(
        &self,
        id_prefix: &'static str,
        is_loading: bool,
        cx: &mut Context<V>,
        get_state: fn(&mut V) -> &mut PageViewportState,
        on_zoom_changed: fn(&mut V, f32, &mut Context<V>),
    ) -> Stateful<Div> {
        let theme = cx.theme().clone();

        let mut diagnostics = div().flex().flex_col().gap_1();
        if let Some(err) = &self.error {
            let err_copy = err.clone();
            let err_text = err.clone();
            diagnostics = diagnostics.child(
                div()
                    .mx_3()
                    .mt_2()
                    .p_2()
                    .rounded_md()
                    .bg(theme.danger.opacity(0.15))
                    .border_1()
                    .border_color(theme.danger)
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.danger)
                                    .child(if self.pages.is_empty() {
                                        "Typst compile error"
                                    } else {
                                        "Typst compile error (showing last good render)"
                                    }),
                            )
                            .child(
                                Button::new(ElementId::Name(
                                    format!("{id_prefix}-copy-error-btn").into(),
                                ))
                                .ghost()
                                .xsmall()
                                .tooltip("Copy error")
                                .child(fluent_icon(FluentIcon::Copy, theme.danger))
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        err_copy.clone(),
                                    ));
                                }),
                            ),
                    )
                    .child(
                        div()
                            .id(ElementId::Name(format!("{id_prefix}-error-scroll").into()))
                            .max_h(px(140.0))
                            .overflow_y_scrollbar()
                            .font_family("DejaVu Sans Mono")
                            .text_xs()
                            .text_color(theme.danger)
                            .whitespace_normal()
                            .child(err_text),
                    ),
            );
        }
        for (idx, ferr) in self.field_errors.iter().enumerate() {
            let ferr_copy = ferr.clone();
            let ferr_text = ferr.clone();
            diagnostics = diagnostics.child(
                div()
                    .mx_3()
                    .mt_2()
                    .p_2()
                    .rounded_md()
                    .bg(theme.warning.opacity(0.15))
                    .border_1()
                    .border_color(theme.warning)
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(theme.warning)
                            .child(format!("Typst field diagnostic: {ferr_text}")),
                    )
                    .child(
                        Button::new(ElementId::Name(
                            format!("{id_prefix}-copy-ferr-{idx}").into(),
                        ))
                        .ghost()
                        .xsmall()
                        .tooltip("Copy diagnostic")
                        .child(fluent_icon(FluentIcon::Copy, theme.warning))
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(ferr_copy.clone()));
                        }),
                    ),
            );
        }

        let px_per_pt = LOGICAL_PX_PER_PT * self.zoom;
        let mut pages_stack = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(PAGE_STACK_GAP_BASE_PX * self.zoom))
            .p(px(PAGE_STACK_PADDING_PX))
            .relative()
            .left(self.pan.x)
            .top(self.pan.y);

        let is_dark = theme.mode.is_dark();
        for (idx, page) in self.pages.iter().enumerate() {
            let page_width = px(page.width_pt * px_per_pt);
            let page_height = px(page.height_pt * px_per_pt);
            let mut card = div()
                .relative()
                .w(page_width)
                .h(page_height)
                .bg(if is_dark { rgb(0xdcdcdc) } else { rgb(0xffffff) })
                .border_1()
                .border_color(theme.border)
                .rounded_sm()
                .shadow_md()
                .overflow_hidden()
                .child(
                    img(page.image.clone())
                        .w(page_width)
                        .h(page_height)
                        .object_fit(ObjectFit::Fill),
                );
            if let Some(tile) = self.tiles.get(&idx) {
                card = card.child(
                    img(tile.image.clone())
                        .absolute()
                        .left(px(tile.crop.x_pt * px_per_pt))
                        .top(px(tile.crop.y_pt * px_per_pt))
                        .w(px(tile.crop.w_pt * px_per_pt))
                        .h(px(tile.crop.h_pt * px_per_pt))
                        .object_fit(ObjectFit::Fill),
                );
            }
            if is_dark {
                // Gently dim bright white paper in dark mode while keeping ink & accents crisp.
                card = card.child(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(gpui_kit::black().opacity(0.14)),
                );
            }
            pages_stack = pages_stack.child(card);
        }

        let is_dragging = self.drag_origin.is_some();
        let bounds_cell = self.viewport_bounds.clone();
        let weak_entity = cx.entity().downgrade();
        let bounds_tracker = canvas(
            move |bounds, _, _| {
                bounds_cell.set(bounds);
            },
            move |_, _, window, _| {
                if !is_dragging {
                    return;
                }
                let entity_move = weak_entity.clone();
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    let _ = entity_move.update(cx, |this, cx| {
                        let st = get_state(this);
                        if let Some((start_pos, start_pan)) = st.drag_origin {
                            if ev.pressed_button != Some(MouseButton::Left) {
                                st.drag_origin = None;
                                cx.notify();
                                return;
                            }
                            let dx = ev.position.x - start_pos.x;
                            let dy = ev.position.y - start_pos.y;
                            st.pan = point(start_pan.x + dx, start_pan.y + dy);
                            cx.notify();
                        }
                    });
                });
                let entity_up = weak_entity.clone();
                window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, cx| {
                    if phase != DispatchPhase::Bubble || ev.button != MouseButton::Left {
                        return;
                    }
                    let _ = entity_up.update(cx, |this, cx| {
                        if get_state(this).drag_origin.take().is_some() {
                            cx.notify();
                        }
                    });
                });
            },
        )
        .absolute()
        .inset_0();

        let show_initial_spinner = self.pages.is_empty() && is_loading && self.error.is_none();

        let viewport = div()
            .id(ElementId::Name(format!("{id_prefix}-viewport").into()))
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .size_full()
            .overflow_hidden()
            .bg(theme.muted)
            .when(is_dragging, |d| d.cursor_grabbing())
            .when(!is_dragging, |d| d.cursor_grab())
            .on_scroll(cx.listener(move |this, ev: &ScrollEvent, _, cx| {
                if let Some(new_zoom) = get_state(this).handle_scroll(ev) {
                    on_zoom_changed(this, new_zoom, cx);
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    let st = get_state(this);
                    st.drag_origin = Some((ev.position, st.pan));
                    cx.notify();
                }),
            )
            .child(bounds_tracker)
            .when(show_initial_spinner, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_3()
                        .child(Spinner::new().large().color(theme.muted_foreground))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child("Rendering preview…"),
                        ),
                )
            })
            .when(!show_initial_spinner, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .justify_center()
                        .items_start()
                        .child(pages_stack),
                )
            });

        div()
            .id(ElementId::Name(format!("{id_prefix}-root").into()))
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(theme.muted)
            .text_color(theme.foreground)
            .child(diagnostics)
            .child(viewport)
    }
}

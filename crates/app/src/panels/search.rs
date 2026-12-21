use crate::icons::{fluent_icon, FluentIcon};
use crate::state::SharedAppState;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{
    v_virtual_list, ActiveTheme, Sizable, VirtualListScrollHandle, WindowExt as _,
};
use gpui_kit::*;
use resume_tailor_core::{
    collect_search_documents, search_corpus, FieldHit, SearchDocKind, SearchDocument, SearchHit,
    SearchTarget, WorkspaceSearchResult,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

const SEARCH_DEBOUNCE: Duration = Duration::from_millis(120);
const MAX_FIELDS_PER_CARD: usize = 4;
const LIST_MAX_HEIGHT: f32 = 460.0;
const LIST_ITEM_WIDTH: f32 = 700.0;
const LIST_GAP: f32 = 8.0;
const LINE_HEIGHT_XS: f32 = 17.0;
const META_MAX_UNITS_PER_LINE: usize = 40;
const EXCERPT_MAX_UNITS_PER_LINE: usize = 84;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SearchTab {
    All,
    Profiles,
    Notes,
}

/// Stateful body view for the Cmd/Ctrl+K global search modal dialog.
pub struct SearchDialogBody {
    pub query_input: Entity<InputState>,
    corpus: Vec<SearchDocument>,
    applied_query: String,
    result: WorkspaceSearchResult,
    active_tab: SearchTab,
    selected_index: usize,
    item_sizes: Rc<Vec<Size<Pixels>>>,
    scroll_handle: VirtualListScrollHandle,
    pending_search: Option<Task<()>>,
    on_query_change: Rc<dyn Fn(String, &mut App) + 'static>,
    on_select: Rc<dyn Fn(SearchTarget, &mut Window, &mut App) + 'static>,
    _sub: Subscription,
}

impl SearchDialogBody {
    fn new(
        state: SharedAppState,
        initial_query: String,
        on_query_change: Rc<dyn Fn(String, &mut App) + 'static>,
        on_select: Rc<dyn Fn(SearchTarget, &mut Window, &mut App) + 'static>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let corpus = {
            let guard = state.lock().unwrap();
            collect_search_documents(&guard.workspace)
        };
        let query_input = cx.new(|cx| {
            let mut input = InputState::new(window, cx)
                .placeholder("Search profiles and notes… (e.g. Rust, Acme, cover letter)");
            if !initial_query.is_empty() {
                input = input.default_value(initial_query.clone());
            }
            input
        });
        let sub = cx.subscribe_in(
            &query_input,
            window,
            |this: &mut Self, input, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => {
                    let q = input.read(cx).value().to_string();
                    (this.on_query_change)(q.clone(), cx);
                    this.schedule_search(q, cx);
                }
                InputEvent::PressEnter { .. } => {
                    this.flush_pending_search(cx);
                    this.open_selected(window, cx);
                }
                _ => {}
            },
        );

        let mut this = Self {
            query_input,
            corpus,
            applied_query: String::new(),
            result: WorkspaceSearchResult::default(),
            active_tab: SearchTab::All,
            selected_index: 0,
            item_sizes: Rc::new(Vec::new()),
            scroll_handle: VirtualListScrollHandle::new(),
            pending_search: None,
            on_query_change,
            on_select,
            _sub: sub,
        };
        if !initial_query.trim().is_empty() {
            this.applied_query = initial_query.trim().to_string();
            this.result = search_corpus(&this.corpus, &this.applied_query);
            this.rebuild_item_sizes();
        }
        this
    }

    fn apply_search(&mut self, query: String, cx: &mut Context<Self>) {
        self.pending_search = None;
        self.applied_query = query.trim().to_string();
        self.result = search_corpus(&self.corpus, &self.applied_query);
        self.selected_index = 0;
        self.rebuild_item_sizes();
        self.scroll_handle.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    fn schedule_search(&mut self, query: String, cx: &mut Context<Self>) {
        if query.trim().is_empty() {
            self.apply_search(query, cx);
            return;
        }
        self.pending_search = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SEARCH_DEBOUNCE).await;
            let _ = this.update(cx, |view, cx| {
                view.apply_search(query, cx);
            });
        }));
    }

    fn flush_pending_search(&mut self, cx: &mut Context<Self>) {
        if self.pending_search.is_some() {
            let q = self.query_input.read(cx).value().to_string();
            self.apply_search(q, cx);
        }
    }

    pub fn query_focus_handle(&self, cx: &App) -> FocusHandle {
        self.query_input.focus_handle(cx)
    }

    fn visible_hits(&self) -> &[SearchHit] {
        match self.active_tab {
            SearchTab::All => &self.result.all,
            SearchTab::Profiles => &self.result.profiles,
            SearchTab::Notes => &self.result.notes,
        }
    }

    fn rebuild_item_sizes(&mut self) {
        let sizes = self
            .visible_hits()
            .iter()
            .map(|hit| size(px(LIST_ITEM_WIDTH), px(estimate_hit_height(hit))))
            .collect();
        self.item_sizes = Rc::new(sizes);
    }

    fn open_target(&self, target: SearchTarget, window: &mut Window, cx: &mut App) {
        let cb = self.on_select.clone();
        window.close_dialog(cx);
        cb(target, window, cx);
    }

    fn open_selected(&self, window: &mut Window, cx: &mut App) {
        let hits = self.visible_hits();
        if let Some(hit) = hits.get(self.selected_index).or_else(|| hits.first()) {
            self.open_target(hit.default_target.clone(), window, cx);
        }
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = self.visible_hits().len();
        if len == 0 {
            self.selected_index = 0;
            return;
        }
        let next = (self.selected_index as isize + delta).rem_euclid(len as isize) as usize;
        self.selected_index = next;
        self.scroll_handle.scroll_to_item(next, ScrollStrategy::Top);
        cx.notify();
    }

    fn render_highlighted(
        text: &str,
        highlights: &[std::ops::Range<usize>],
        truncated_before: bool,
        truncated_after: bool,
        highlight_style: HighlightStyle,
    ) -> StyledText {
        let mut display = String::with_capacity(text.len() + 6);
        let prefix_len = if truncated_before {
            display.push('…');
            '…'.len_utf8()
        } else {
            0
        };
        display.push_str(text);
        if truncated_after {
            display.push('…');
        }
        let ranges: Vec<_> = highlights
            .iter()
            .filter_map(|r| {
                let start = r.start + prefix_len;
                let end = r.end + prefix_len;
                if start < end
                    && end <= display.len()
                    && display.is_char_boundary(start)
                    && display.is_char_boundary(end)
                {
                    Some((start..end, highlight_style))
                } else {
                    None
                }
            })
            .collect();
        StyledText::new(display).with_highlights(ranges)
    }

    fn render_hit_card(
        &self,
        idx: usize,
        hit: &SearchHit,
        is_selected: bool,
        theme: &gpui_kit::component::Theme,
        highlight_style: HighlightStyle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let match_word = if hit.total_matches == 1 {
            "match"
        } else {
            "matches"
        };
        let (badge_label, badge_bg, badge_fg, open_label) = match hit.kind {
            SearchDocKind::Profile => (
                "Profile",
                theme.primary.opacity(0.14),
                theme.primary,
                "Open profile →",
            ),
            SearchDocKind::Note => ("Note", theme.muted, theme.muted_foreground, "Open note →"),
        };

        let open_target = hit.default_target.clone();
        let btn_target = hit.default_target.clone();
        let extra_fields = hit.fields.len().saturating_sub(MAX_FIELDS_PER_CARD);

        let mut card = div()
            .id(ElementId::Name(format!("search-hit-{idx}").into()))
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(if is_selected {
                theme.primary
            } else {
                theme.border
            })
            .bg(if is_selected {
                theme.primary.opacity(0.05)
            } else {
                theme.background
            })
            .hover(|s| s.border_color(theme.primary.opacity(0.6)))
            .child(
                div()
                    .id(ElementId::Name(format!("search-hit-hdr-{idx}").into()))
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap_2()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_target(open_target.clone(), window, cx);
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.foreground)
                                    .truncate()
                                    .child(hit.title.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(
                                        div()
                                            .px_1p5()
                                            .py_px()
                                            .rounded_full()
                                            .bg(badge_bg)
                                            .text_color(badge_fg)
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(badge_label),
                                    )
                                    .child(format!(
                                        "{} · {} {match_word}",
                                        hit.subtitle, hit.total_matches
                                    )),
                            ),
                    )
                    .child(
                        Button::new(ElementId::Name(format!("search-open-{idx}").into()))
                            .ghost()
                            .xsmall()
                            .label(open_label)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.open_target(btn_target.clone(), window, cx);
                            })),
                    ),
            );

        if hit.kind == SearchDocKind::Profile && !hit.meta.is_empty() {
            let mut rows = div().flex().flex_col().gap_1p5();
            for pair in hit.meta.chunks(2) {
                let mut row = div().flex().gap_1p5();
                for m in pair {
                    let body = if m.highlights.is_empty() {
                        div()
                            .text_xs()
                            .line_height(px(LINE_HEIGHT_XS))
                            .text_color(theme.foreground)
                            .child(m.text.clone())
                            .into_any_element()
                    } else {
                        div()
                            .text_xs()
                            .line_height(px(LINE_HEIGHT_XS))
                            .text_color(theme.foreground)
                            .child(Self::render_highlighted(
                                &m.text,
                                &m.highlights,
                                false,
                                false,
                                highlight_style,
                            ))
                            .into_any_element()
                    };
                    row = row.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px_2p5()
                            .py_1p5()
                            .rounded_sm()
                            .bg(theme.muted.opacity(0.65))
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.muted_foreground)
                                    .child(m.label.to_uppercase()),
                            )
                            .child(body),
                    );
                }
                if pair.len() == 1 {
                    row = row.child(div().flex_1());
                }
                rows = rows.child(row);
            }
            card = card.child(rows);
        }

        if !hit.fields.is_empty() {
            let mut excerpts = div().flex().flex_col().gap_1p5();
            for (f_idx, field) in hit.fields.iter().take(MAX_FIELDS_PER_CARD).enumerate() {
                excerpts = excerpts.child(self.render_field_excerpt(
                    idx,
                    f_idx,
                    field,
                    hit.default_target.clone(),
                    theme,
                    highlight_style,
                    cx,
                ));
            }
            if extra_fields > 0 {
                let sec_word = if extra_fields == 1 {
                    "section"
                } else {
                    "sections"
                };
                excerpts = excerpts.child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(format!("+ {extra_fields} more {sec_word} matched")),
                );
            }
            card = card.child(excerpts);
        }

        card.into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_field_excerpt(
        &self,
        hit_idx: usize,
        field_idx: usize,
        field: &FieldHit,
        fallback_target: SearchTarget,
        theme: &gpui_kit::component::Theme,
        highlight_style: HighlightStyle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let target = field.target.clone().unwrap_or(fallback_target);
        div()
            .id(ElementId::Name(
                format!("search-field-{hit_idx}-{field_idx}").into(),
            ))
            .px_2p5()
            .py_1p5()
            .rounded_sm()
            .bg(theme.muted.opacity(0.65))
            .cursor_pointer()
            .hover(|s| s.bg(theme.muted))
            .flex()
            .flex_col()
            .gap_0p5()
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.open_target(target.clone(), window, cx);
            }))
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted_foreground)
                    .child(field.label.to_uppercase()),
            )
            .child(
                div()
                    .text_xs()
                    .line_height(px(LINE_HEIGHT_XS))
                    .text_color(theme.foreground)
                    .child(Self::render_highlighted(
                        &field.text,
                        &field.highlights,
                        field.truncated_before,
                        field.truncated_after,
                        highlight_style,
                    )),
            )
            .into_any_element()
    }
}

impl Render for SearchDialogBody {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();

        let trimmed = self.applied_query.clone();
        let all_count = self.result.all.len();
        let profiles_count = self.result.profiles.len();
        let notes_count = self.result.notes.len();
        let visible_hits = self.visible_hits();

        let tab_btn = |id: &'static str, label: String, tab: SearchTab, active: bool| {
            div()
                .id(id)
                .px_3()
                .py_1p5()
                .rounded_t_md()
                .text_xs()
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .bg(if active {
                    theme.muted
                } else {
                    gpui_kit::transparent_black()
                })
                .text_color(if active {
                    theme.foreground
                } else {
                    theme.muted_foreground
                })
                .cursor_pointer()
                .hover(|s| s.text_color(theme.foreground))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.active_tab = tab;
                    this.selected_index = 0;
                    this.rebuild_item_sizes();
                    this.scroll_handle.scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                }))
        };

        let mut root = div()
            .id("global-search-body")
            .py_2()
            .flex()
            .flex_col()
            .gap_3()
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                match ev.keystroke.key.as_str() {
                    "down" => {
                        this.move_selection(1, cx);
                        cx.stop_propagation();
                    }
                    "up" => {
                        this.move_selection(-1, cx);
                        cx.stop_propagation();
                    }
                    "enter" => {
                        this.flush_pending_search(cx);
                        this.open_selected(window, cx);
                        cx.stop_propagation();
                    }
                    _ => {}
                }
            }))
            .child(
                Input::new(&self.query_input)
                    .cleanable(true)
                    .prefix(fluent_icon(FluentIcon::Search, theme.muted_foreground)),
            );

        if !trimmed.is_empty() && all_count > 0 {
            root = root.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(tab_btn(
                        "search-tab-all",
                        format!("All · {all_count}"),
                        SearchTab::All,
                        self.active_tab == SearchTab::All,
                    ))
                    .child(tab_btn(
                        "search-tab-profiles",
                        format!("Profiles · {profiles_count}"),
                        SearchTab::Profiles,
                        self.active_tab == SearchTab::Profiles,
                    ))
                    .child(tab_btn(
                        "search-tab-notes",
                        format!("Notes · {notes_count}"),
                        SearchTab::Notes,
                        self.active_tab == SearchTab::Notes,
                    )),
            );
        }

        if trimmed.is_empty() {
            root = root.child(
                div()
                    .px_6()
                    .py_12()
                    .rounded_md()
                    .bg(theme.muted.opacity(0.6))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(
                        div()
                            .text_center()
                            .child("Type to search across job profiles (headline, company, summary, job description, cover letter, resume content) and shared notes."),
                    )
                    .child(
                        div()
                            .text_xs()
                            .child("Use ↑ / ↓ to select, Enter to open, Esc to close."),
                    ),
            );
        } else if visible_hits.is_empty() {
            let tab_suffix = if self.active_tab != SearchTab::All {
                " in this tab"
            } else {
                ""
            };
            root = root.child(
                div()
                    .px_6()
                    .py_12()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.border)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(format!(
                        "No matches for “{trimmed}”{tab_suffix}. Try fewer words."
                    )),
            );
        } else {
            let item_sizes = self.item_sizes.clone();
            let list_height = total_list_height(&item_sizes).min(LIST_MAX_HEIGHT);
            let scroll_handle = self.scroll_handle.clone();
            let view = cx.entity();

            root = root.child(
                div()
                    .relative()
                    .w_full()
                    .h(px(list_height))
                    .overflow_hidden()
                    .child(
                        v_virtual_list(
                            view,
                            "global-search-results",
                            item_sizes,
                            move |this, visible_range, _window, cx| {
                                let t = cx.theme().clone();
                                let hl = HighlightStyle {
                                    background_color: Some(t.warning.opacity(0.32)),
                                    font_weight: Some(FontWeight::SEMIBOLD),
                                    ..Default::default()
                                };
                                let hits = this.visible_hits();
                                let selected = this.selected_index;
                                visible_range
                                    .filter_map(|idx| {
                                        let hit = hits.get(idx)?;
                                        let card = this.render_hit_card(
                                            idx,
                                            hit,
                                            idx == selected,
                                            &t,
                                            hl,
                                            cx,
                                        );
                                        Some(div().w_full().overflow_hidden().child(card))
                                    })
                                    .collect::<Vec<_>>()
                            },
                        )
                        .gap(px(LIST_GAP))
                        .pr_2()
                        .with_sizing_behavior(ListSizingBehavior::Infer)
                        .track_scroll(&scroll_handle),
                    )
                    .child(Scrollbar::vertical(&scroll_handle)),
            );
        }

        root
    }
}

fn char_visual_width(ch: char) -> usize {
    if ch as u32 >= 0x2E80 {
        2
    } else {
        1
    }
}

/// Estimate wrapped line count for `text` given a max visual column width per line.
fn estimate_wrapped_lines(text: &str, max_units: usize) -> usize {
    if max_units == 0 || text.is_empty() {
        return 1;
    }
    let mut lines = 0usize;
    for raw_line in text.split('\n') {
        if raw_line.is_empty() {
            lines += 1;
            continue;
        }
        let mut line_units = 0usize;
        let mut word_count = 0usize;
        for word in raw_line.split_whitespace() {
            let word_units: usize = word.chars().map(char_visual_width).sum();
            let space = usize::from(word_count > 0);
            if line_units + space + word_units <= max_units {
                line_units += space + word_units;
            } else if word_units > max_units {
                if line_units > 0 {
                    lines += 1;
                }
                lines += (word_units - 1) / max_units;
                line_units = word_units % max_units;
                if line_units == 0 {
                    line_units = max_units;
                }
            } else {
                lines += 1;
                line_units = word_units;
            }
            word_count += 1;
        }
        lines += 1;
    }
    lines.max(1)
}

/// Estimate the rendered height of a single search result card for `v_virtual_list`.
fn estimate_hit_height(hit: &SearchHit) -> f32 {
    // Card padding (p_3 * 2 = 24) + border (2) + header (~40) + tiny breathing room (4)
    let mut h = 70.0_f32;

    if hit.kind == SearchDocKind::Profile && !hit.meta.is_empty() {
        h += 8.0; // gap_2 before meta grid
        let chunks: Vec<_> = hit.meta.chunks(2).collect();
        for (i, pair) in chunks.iter().enumerate() {
            if i > 0 {
                h += 6.0; // gap_1p5 between meta rows
            }
            let max_lines = pair
                .iter()
                .map(|m| estimate_wrapped_lines(&m.text, META_MAX_UNITS_PER_LINE))
                .max()
                .unwrap_or(1);
            // py_1p5 (12) + uppercase label (~16) + gap_0p5 (2) + value lines
            h += 30.0 + max_lines as f32 * LINE_HEIGHT_XS;
        }
    }

    if !hit.fields.is_empty() {
        h += 8.0; // gap_2 before excerpt blocks
        let shown = hit.fields.len().min(MAX_FIELDS_PER_CARD);
        for (i, field) in hit.fields.iter().take(shown).enumerate() {
            if i > 0 {
                h += 6.0; // gap_1p5 between excerpt blocks
            }
            let extra_ellipsis = usize::from(field.truncated_before) + usize::from(field.truncated_after);
            let lines = if extra_ellipsis > 0 {
                let mut padded = String::with_capacity(field.text.len() + 6);
                if field.truncated_before {
                    padded.push('…');
                }
                padded.push_str(&field.text);
                if field.truncated_after {
                    padded.push('…');
                }
                estimate_wrapped_lines(&padded, EXCERPT_MAX_UNITS_PER_LINE)
            } else {
                estimate_wrapped_lines(&field.text, EXCERPT_MAX_UNITS_PER_LINE)
            };
            // py_1p5 (12) + uppercase label (~16) + gap_0p5 (2) + excerpt lines
            h += 30.0 + lines as f32 * LINE_HEIGHT_XS;
        }
        if hit.fields.len() > MAX_FIELDS_PER_CARD {
            h += 6.0 + 18.0; // gap_1p5 + "+ N more sections matched"
        }
    }

    h
}

fn total_list_height(item_sizes: &[Size<Pixels>]) -> f32 {
    if item_sizes.is_empty() {
        return 0.0;
    }
    let items_sum: f32 = item_sizes.iter().map(|s| f32::from(s.height)).sum();
    let gaps = item_sizes.len().saturating_sub(1) as f32 * LIST_GAP;
    items_sum + gaps
}

/// Opens the Cmd/Ctrl+K global search modal dialog across Master, Jobs, and Shared Notes.
/// Returns a weak handle to the dialog body so callers can focus it instead of stacking duplicates.
pub fn open_search_dialog(
    state: SharedAppState,
    initial_query: String,
    window: &mut Window,
    cx: &mut App,
    on_query_change: impl Fn(String, &mut App) + 'static,
    on_select: impl Fn(SearchTarget, &mut Window, &mut App) + 'static,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
) -> WeakEntity<SearchDialogBody> {
    let on_query_change = Rc::new(on_query_change);
    let on_select = Rc::new(on_select);
    let body = cx.new(|cx| {
        SearchDialogBody::new(state, initial_query, on_query_change, on_select, window, cx)
    });
    let weak = body.downgrade();
    let initial_focus = Cell::new(true);
    let on_close = Rc::new(on_close);

    window.open_dialog(cx, move |dialog, window, cx| {
        if initial_focus.replace(false) {
            let input = body.read(cx).query_input.clone();
            let fh = input.focus_handle(cx);
            fh.focus(window, cx);
            if !input.read(cx).value().is_empty() {
                input.update(cx, |st, cx| st.select_all(window, cx));
            }
        }
        let on_close_cb = on_close.clone();
        dialog
            .title("Search notes & profiles")
            .w(px(760.0))
            .overlay_closable(true)
            .keyboard(true)
            .on_close(move |_, window, cx| {
                on_close_cb(window, cx);
            })
            .child(body.clone())
    });

    weak
}

#[cfg(test)]
mod tests {
    use super::{estimate_wrapped_lines, total_list_height, LIST_GAP};
    use gpui_kit::{px, size};

    #[test]
    fn estimate_wrapped_lines_handles_newlines_wrapping_and_cjk() {
        assert_eq!(estimate_wrapped_lines("", 40), 1);
        assert_eq!(estimate_wrapped_lines("short line", 40), 1);
        assert_eq!(estimate_wrapped_lines("line 1\nline 2\nline 3", 40), 3);
        assert_eq!(estimate_wrapped_lines(&"word ".repeat(20), 20), 5);
        // 15 CJK chars = 30 visual units -> 2 lines at max 20 units
        assert_eq!(estimate_wrapped_lines("你好世界你好世界你好世界你好世", 20), 2);
    }

    #[test]
    fn total_list_height_includes_gaps() {
        assert_eq!(total_list_height(&[]), 0.0);
        let sizes = vec![size(px(700.0), px(100.0)), size(px(700.0), px(120.0))];
        assert_eq!(total_list_height(&sizes), 220.0 + LIST_GAP);
    }
}

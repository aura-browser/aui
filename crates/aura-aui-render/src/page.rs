//! Painting and interaction for AuraUI pages. Walks the widget tree and its
//! cached layout tree in lockstep, handles clicks/typing/scrolling, loads
//! images through the engine and paints everything with egui's painter.

use crate::host::{AuiHost, HostImage};
use crate::icons::paint_icon;
use crate::layout::{font_family_for, LayoutNode, LayoutTree};
use crate::motifs::{
    paint_archive_frame, paint_glass_rim, paint_paper_grain, paint_rounded_gradient,
    paint_soft_glow, paint_watermark,
};
use crate::theme::{mix, with_alpha, ChromeTheme};
use aura_aui::theme::{RegionStyle, UiStyle};
use aura_aui::widget::{CallbackArg, WidgetNode};
use egui::{
    self, Color32, CornerRadius, CursorIcon, FontId, Id, Key, Margin, Pos2, Rect, Response,
    RichText, Sense, Shape, Stroke, StrokeKind, TextureOptions, Ui, Vec2,
};
use std::collections::{HashMap, HashSet, VecDeque};

/// Cached, immutable snapshot of one rendered page + its layout.
pub struct PageCache {
    pub tab_id: u64,
    pub epoch: u64,
    pub dark: bool,
    pub style: UiStyle,
    pub region: RegionStyle,
    pub images_version: u64,
    pub viewport: Rect,
    pub tree: WidgetNode,
    pub layout: LayoutTree,
}

/// Build the immutable snapshot + layout for one rendered page tree.
///
/// The caller (host application) supplies the validated widget tree and its
/// version metadata; the renderer asks `host.lookup_image` for image
/// dimensions while laying out `Image` widgets.
#[allow(clippy::too_many_arguments)]
pub fn build_page_cache(
    ctx: &egui::Context,
    host: &mut dyn AuiHost,
    tab_id: u64,
    epoch: u64,
    images_version: u64,
    tree: WidgetNode,
    viewport: Rect,
    theme: &ChromeTheme,
) -> PageCache {
    let theme_layout = theme.layout.clone();
    let layout =
        crate::layout::layout_page(ctx, &theme_layout, &tree, viewport.size(), &mut |src| {
            host.lookup_image(src)
        });
    PageCache {
        tab_id,
        epoch,
        dark: theme.dark,
        style: theme.style,
        region: theme.region,
        images_version,
        viewport,
        tree,
        layout,
    }
}

#[derive(Default)]
pub struct PageState {
    /// Scroll offsets keyed by scroll node id (Page root and Scroll widgets).
    pub scroll: HashMap<u64, f32>,
    pub hover_scroll: Option<u64>,
    pub textures: HashMap<String, egui::TextureHandle>,
    pub texture_order: VecDeque<String>,
    pub autofocus_done: HashSet<u64>,
    /// Widget ids matching the active find-in-page query.
    pub find_matches: HashSet<u64>,
    /// The currently focused match (drawn more strongly than the rest).
    pub find_current: Option<u64>,
}

struct ScrollHit {
    id: u64,
    max_scroll: f32,
}

fn find_scroll_target(
    node: &LayoutNode,
    origin: Pos2,
    pointer: Pos2,
    scroll: &HashMap<u64, f32>,
    out: &mut Option<ScrollHit>,
) {
    let rect = Rect::from_min_size(origin + node.rect.min.to_vec2(), node.rect.size());
    if !rect.contains(pointer) {
        return;
    }
    let mut child_origin = rect.min;
    if let Some(content_h) = node.scroll_content {
        let view_h = rect.height();
        let max_scroll = (content_h - view_h).max(0.0);
        if max_scroll > 0.5 {
            *out = Some(ScrollHit {
                id: node.id,
                max_scroll,
            });
        }
        let off = scroll
            .get(&node.id)
            .copied()
            .unwrap_or(0.0)
            .clamp(0.0, max_scroll);
        child_origin.y -= off;
    }
    for child in &node.children {
        find_scroll_target(child, child_origin, pointer, scroll, out);
    }
}

fn offset_for(scroll: &HashMap<u64, f32>, node: &LayoutNode) -> f32 {
    let Some(content_h) = node.scroll_content else {
        return 0.0;
    };
    let max_scroll = (content_h - node.rect.height()).max(0.0);
    scroll
        .get(&node.id)
        .copied()
        .unwrap_or(0.0)
        .clamp(0.0, max_scroll)
}

/// Draw the page into `viewport_rect`. The cache must have been built for
/// this tab, viewport, theme and image version.
pub fn draw_page(
    ui: &mut Ui,
    host: &mut dyn AuiHost,
    theme: &ChromeTheme,
    cache: &PageCache,
    state: &mut PageState,
    viewport_rect: Rect,
) {
    let (pointer, wheel, time) =
        ui.input(|i| (i.pointer.hover_pos(), i.smooth_scroll_delta.y, i.time));
    state.hover_scroll = None;
    if let Some(p) = pointer {
        if viewport_rect.contains(p) {
            let mut hit: Option<ScrollHit> = None;
            find_scroll_target(
                &cache.layout.root,
                viewport_rect.min,
                p,
                &state.scroll,
                &mut hit,
            );
            if let Some(h) = &hit {
                state.hover_scroll = Some(h.id);
                if wheel.abs() > 0.01 && !ui.ctx().wants_keyboard_input() {
                    // egui reports wheel-down as a negative y delta; scrolling
                    // down increases the content offset.
                    let cur = state.scroll.get(&h.id).copied().unwrap_or(0.0);
                    let next = (cur - wheel).clamp(0.0, h.max_scroll);
                    state.scroll.insert(h.id, next);
                }
            }
        }
    }
    let painter = ui.painter().clone();
    let mut dc = DrawCtx {
        ui,
        painter,
        host,
        theme,
        state,
        pointer,
        time,
    };
    dc.draw_node(
        &cache.layout.root,
        &cache.tree,
        viewport_rect.min,
        viewport_rect,
        0,
        theme.canvas,
    );
}

/// Apply keyboard scrolling to the page. Returns true when a key was used.
pub fn keyboard_scroll(ui: &Ui, cache: &PageCache, state: &mut PageState) -> bool {
    if ui.ctx().wants_keyboard_input() {
        return false;
    }
    let (down, up, page_down, page_up, home, end, space, shift) = ui.input(|i| {
        (
            i.key_pressed(Key::ArrowDown),
            i.key_pressed(Key::ArrowUp),
            i.key_pressed(Key::PageDown),
            i.key_pressed(Key::PageUp),
            i.key_pressed(Key::Home) && !i.modifiers.ctrl && !i.modifiers.command,
            i.key_pressed(Key::End) && !i.modifiers.ctrl && !i.modifiers.command,
            i.key_pressed(Key::Space),
            i.modifiers.shift,
        )
    });
    if !(down || up || page_down || page_up || home || end || space) {
        return false;
    }
    let target_id = state.hover_scroll.unwrap_or(cache.layout.root.id);
    // Find the scroll node by id.
    fn find<'a>(node: &'a LayoutNode, id: u64) -> Option<&'a LayoutNode> {
        if node.id == id {
            return Some(node);
        }
        for c in &node.children {
            if let Some(f) = find(c, id) {
                return Some(f);
            }
        }
        None
    }
    let Some(target) = find(&cache.layout.root, target_id) else {
        return false;
    };
    let Some(content_h) = target.scroll_content else {
        return false;
    };
    let view_h = target.rect.height();
    let max_scroll = (content_h - view_h).max(0.0);
    if max_scroll <= 0.5 {
        return false;
    }
    let cur = state.scroll.get(&target_id).copied().unwrap_or(0.0);
    let step = 64.0;
    let page = (view_h * 0.85).max(80.0);
    let next = if down {
        cur + step
    } else if up {
        cur - step
    } else if page_down || (space && !shift) {
        cur + page
    } else if page_up || (space && shift) {
        cur - page
    } else if home {
        0.0
    } else if end {
        max_scroll
    } else {
        cur
    };
    state.scroll.insert(target_id, next.clamp(0.0, max_scroll));
    true
}

// ---------------------------------------------------------------------------
// Drawing context
// ---------------------------------------------------------------------------

struct DrawCtx<'a> {
    ui: &'a mut Ui,
    painter: egui::Painter,
    host: &'a mut dyn AuiHost,
    theme: &'a ChromeTheme,
    state: &'a mut PageState,
    pointer: Option<Pos2>,
    time: f64,
}

fn clip_painter(painter: &egui::Painter, clip: Rect) -> egui::Painter {
    painter.with_clip_rect(clip)
}

pub fn paint_soft_shadow(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    strength: f32,
    dark: bool,
) {
    // Many thin rounded-rectangle layers approximate a smooth blur without
    // needing a blur pass; enough layers avoid visible shadow rings on large
    // glass cards.
    let base_alpha = if dark { 42.0 } else { 15.0 } * strength;
    let layers = 18u32;
    for i in (0..layers).rev() {
        let t = i as f32 / layers as f32;
        let grow = 0.8 + i as f32 * 0.88;
        let alpha = (base_alpha * (1.0 - t).powf(1.9) * 0.48).round() as u8;
        if alpha == 0 {
            continue;
        }
        let r = rect
            .expand2(Vec2::new(grow, grow + 1.0))
            .translate(Vec2::new(0.0, 1.4 + grow * 0.26));
        let [cr, cg, cb, _] = Color32::from_rgb(8, 14, 11).to_srgba_unmultiplied();
        painter.rect_filled(
            r,
            CornerRadius::same(((radius + grow) as u8).min(255)),
            Color32::from_rgba_unmultiplied(cr, cg, cb, alpha),
        );
    }
}

pub fn paint_linear_gradient(
    painter: &egui::Painter,
    rect: Rect,
    colors: &[Color32],
    vertical: bool,
) {
    if colors.is_empty() {
        return;
    }
    if colors.len() == 1 {
        painter.rect_filled(rect, 0.0, colors[0]);
        return;
    }
    use egui::epaint::{Mesh, Vertex, WHITE_UV};
    let mut mesh = Mesh::default();
    let n = colors.len();
    for (i, c) in colors.iter().enumerate() {
        let t = i as f32 / (n - 1) as f32;
        if vertical {
            let y = rect.top() + rect.height() * t;
            mesh.vertices.push(Vertex {
                pos: Pos2::new(rect.left(), y),
                uv: WHITE_UV,
                color: *c,
            });
            mesh.vertices.push(Vertex {
                pos: Pos2::new(rect.right(), y),
                uv: WHITE_UV,
                color: *c,
            });
        } else {
            let x = rect.left() + rect.width() * t;
            mesh.vertices.push(Vertex {
                pos: Pos2::new(x, rect.top()),
                uv: WHITE_UV,
                color: *c,
            });
            mesh.vertices.push(Vertex {
                pos: Pos2::new(x, rect.bottom()),
                uv: WHITE_UV,
                color: *c,
            });
        }
    }
    for i in 0..(n - 1) {
        let a = (i * 2) as u32;
        mesh.indices
            .extend_from_slice(&[a, a + 1, a + 2, a + 1, a + 3, a + 2]);
    }
    painter.add(Shape::mesh(mesh));
}

impl<'a> DrawCtx<'a> {
    fn call(&mut self, widget_id: u64, prop: &str, args: &[CallbackArg], gesture: bool) {
        self.host.invoke_callback(widget_id, prop, args, gesture);
    }

    fn interact(&self, rect: Rect, clip: Rect, id: Id, sense: Sense) -> Option<Response> {
        let ir = rect.intersect(clip);
        if ir.width() <= 0.5 || ir.height() <= 0.5 {
            return None;
        }
        Some(self.ui.interact(ir, id, sense))
    }

    fn hover(&mut self, resp: &Response, id: Id) -> f32 {
        self.ui
            .ctx()
            .animate_bool_with_time(id.with("hv"), resp.hovered(), 0.1)
    }

    fn draw_node(
        &mut self,
        ln: &LayoutNode,
        widget: &WidgetNode,
        origin: Pos2,
        clip: Rect,
        depth: usize,
        behind: Color32,
    ) {
        if depth > 80 || !clip.is_positive() {
            return;
        }
        let rect = Rect::from_min_size(origin + ln.rect.min.to_vec2(), ln.rect.size());
        let visible = rect.intersects(clip);
        let tag = widget.tag.as_str();

        // Containers with custom child pairing / scrolling.
        match tag {
            "Page" => {
                let page_bg = self.paint_page_background(widget, rect, clip);
                let off = offset_for(&self.state.scroll, ln);
                let scroll = ln.scroll_content.is_some();
                let child_clip = clip.intersect(rect);
                if let Some(inner) = ln.children.first() {
                    let origin_children = Pos2::new(
                        rect.left() + inner.rect.left(),
                        rect.top() + inner.rect.top() - if scroll { off } else { 0.0 },
                    );
                    for (lc, wc) in inner.children.iter().zip(widget.children.iter()) {
                        self.draw_node(lc, wc, origin_children, child_clip, depth + 1, page_bg);
                    }
                }
                if scroll {
                    self.paint_scrollbar(ln, rect, off, clip);
                }
                return;
            }
            "Scroll" => {
                let off = offset_for(&self.state.scroll, ln);
                let child_clip = clip.intersect(rect);
                if let Some(inner) = ln.children.first() {
                    let origin_children = Pos2::new(
                        rect.left() + inner.rect.left(),
                        rect.top() + inner.rect.top() - off,
                    );
                    for (lc, wc) in inner.children.iter().zip(widget.children.iter()) {
                        self.draw_node(lc, wc, origin_children, child_clip, depth + 1, behind);
                    }
                }
                self.paint_scrollbar(ln, rect, off, clip);
                return;
            }
            "Positioned" => {
                if let (Some(lc), Some(wc)) = (ln.children.first(), widget.children.first()) {
                    self.draw_node(lc, wc, rect.min, clip, depth + 1, behind);
                }
                return;
            }
            _ => {}
        }

        // Wrapper widgets with no visuals of their own.
        match tag {
            "Column" | "Row" | "Wrap" | "Center" | "SizedBox" | "Expanded" | "Spacer" => {}
            "Card" => {
                if visible {
                    self.paint_card(widget, rect, clip, behind);
                }
            }
            "Stack" => {}
            "Text" => {
                if visible {
                    self.paint_text(widget, ln, rect, clip);
                }
            }
            "Link" => {
                if visible {
                    self.paint_link(widget, ln, rect, clip);
                }
            }
            "Code" => {
                if visible {
                    self.paint_code(widget, ln, rect, clip);
                }
            }
            "Divider" => {
                if visible {
                    let p = clip_painter(&self.painter, clip.intersect(rect));
                    if self.theme.is_vintage()
                        && widget.color_prop("color").is_none()
                        && rect.width() > 48.0
                    {
                        // A quiet brass hairlines broken by a tiny diamond.
                        let cy = rect.center().y;
                        let cx = rect.center().x;
                        let col = with_alpha(
                            mix(self.theme.warm, self.theme.border, 0.35),
                            if self.theme.dark { 200 } else { 190 },
                        );
                        let gap = 7.0_f32;
                        p.line_segment(
                            [Pos2::new(rect.left(), cy), Pos2::new(cx - gap, cy)],
                            Stroke::new(1.0_f32, col),
                        );
                        p.line_segment(
                            [Pos2::new(cx + gap, cy), Pos2::new(rect.right(), cy)],
                            Stroke::new(1.0_f32, col),
                        );
                        let d = 3.0_f32.max(rect.height() * 0.5 + 1.5);
                        p.add(Shape::convex_polygon(
                            vec![
                                Pos2::new(cx, cy - d),
                                Pos2::new(cx + d, cy),
                                Pos2::new(cx, cy + d),
                                Pos2::new(cx - d, cy),
                            ],
                            with_alpha(self.theme.warm, if self.theme.dark { 210 } else { 190 }),
                            Stroke::NONE,
                        ));
                    } else {
                        let col = widget
                            .color_prop("color")
                            .map(crate::theme::c32)
                            .unwrap_or(with_alpha(self.theme.border, 220));
                        p.rect_filled(rect, 0.0, col);
                    }
                }
            }
            "Icon" => {
                if visible {
                    let p = clip_painter(&self.painter, clip.intersect(rect));
                    let name = widget.str_prop("name").unwrap_or("info");
                    let col = widget
                        .color_prop("color")
                        .map(crate::theme::c32)
                        .unwrap_or(self.theme.text);
                    let s = rect.width().min(rect.height());
                    let sq = Rect::from_center_size(rect.center(), Vec2::splat(s));
                    paint_icon(&p, sq, name, col);
                }
            }
            "Image" => {
                if visible {
                    self.paint_image(widget, ln, rect, clip);
                }
            }
            "Button" => {
                if visible {
                    self.paint_button(widget, ln, rect, clip);
                }
            }
            "IconButton" => {
                if visible {
                    self.paint_icon_button(widget, rect, clip);
                }
            }
            "TextField" => {
                if visible {
                    self.paint_text_field(widget, rect, clip);
                }
            }
            "Checkbox" => {
                if visible {
                    self.paint_toggle(widget, ln, rect, clip, false);
                }
            }
            "Switch" => {
                if visible {
                    self.paint_toggle(widget, ln, rect, clip, true);
                }
            }
            "Spinner" => {
                if visible {
                    self.paint_spinner(widget, rect, clip);
                }
            }
            "ProgressBar" => {
                if visible {
                    self.paint_progress(widget, rect, clip);
                }
            }
            "Badge" => {
                if visible {
                    self.paint_badge(widget, ln, rect, clip);
                }
            }
            "Chip" => {
                if visible {
                    self.paint_chip(widget, ln, rect, clip);
                }
            }
            _ => {}
        }

        // Find-in-page highlight: a soft wash for every match and a stronger
        // ring for the active one. Drawn over the widget so it is visible for
        // text, buttons, chips and fields alike.
        if visible
            && (self.state.find_matches.contains(&widget.id)
                || self.state.find_current == Some(widget.id))
        {
            let p = clip_painter(&self.painter, clip.intersect(rect));
            if self.state.find_current == Some(widget.id) {
                let r = rect.expand(1.5);
                p.rect_filled(
                    r,
                    CornerRadius::same(8),
                    with_alpha(self.theme.accent, if self.theme.dark { 64 } else { 44 }),
                );
                p.rect_stroke(
                    r,
                    CornerRadius::same(8),
                    Stroke::new(1.6_f32, self.theme.accent),
                    StrokeKind::Inside,
                );
            } else {
                p.rect_filled(
                    rect,
                    CornerRadius::same(6),
                    with_alpha(self.theme.warm, if self.theme.dark { 48 } else { 42 }),
                );
                p.rect_stroke(
                    rect,
                    CornerRadius::same(6),
                    Stroke::new(1.0_f32, with_alpha(self.theme.warm, 150)),
                    StrokeKind::Inside,
                );
            }
        }

        // Generic children (layout node children pair 1:1 with widget children).
        let child_clip = if tag == "Stack" && widget.bool_prop("clip", false) {
            clip.intersect(rect)
        } else if tag == "Card" && widget.bool_prop("clip", false) {
            clip.intersect(rect)
        } else {
            clip
        };
        if !matches!(
            tag,
            "Text"
                | "Code"
                | "Divider"
                | "Icon"
                | "Image"
                | "Spinner"
                | "ProgressBar"
                | "Badge"
                | "Link"
        ) {
            let child_behind = if tag == "Card" {
                self.card_bg(widget)
            } else {
                behind
            };
            for (lc, wc) in ln.children.iter().zip(widget.children.iter()) {
                self.draw_node(lc, wc, rect.min, child_clip, depth + 1, child_behind);
            }
        }
    }

    fn paint_scrollbar(&self, ln: &LayoutNode, rect: Rect, off: f32, clip: Rect) {
        let Some(content_h) = ln.scroll_content else {
            return;
        };
        let view_h = rect.height();
        if content_h <= view_h + 1.0 || view_h < 24.0 {
            return;
        }
        let p = clip_painter(&self.painter, clip.intersect(rect));
        let (bar_w, x, alpha) = match self.theme.style {
            UiStyle::Vintage => (
                4.0,
                rect.right() - 8.0,
                if self.theme.dark { 120 } else { 92 },
            ),
            UiStyle::Material => (
                6.0,
                rect.right() - 10.0,
                if self.theme.dark { 96 } else { 66 },
            ),
            UiStyle::Glass => (
                5.0,
                rect.right() - 9.0,
                if self.theme.dark { 78 } else { 54 },
            ),
        };
        let top = rect.top() + 8.0;
        let bot = rect.bottom() - 8.0;
        let track_h = (bot - top).max(10.0);
        let thumb_h = (view_h / content_h * track_h).clamp(26.0, track_h);
        let max_scroll = (content_h - view_h).max(1.0);
        let y = top + (off / max_scroll).clamp(0.0, 1.0) * (track_h - thumb_h);
        let color = match self.theme.style {
            UiStyle::Vintage => with_alpha(mix(self.theme.warm, self.theme.text, 0.35), alpha),
            UiStyle::Glass => with_alpha(mix(self.theme.text, self.theme.accent, 0.35), alpha),
            UiStyle::Material => with_alpha(self.theme.text, alpha),
        };
        p.rect_filled(
            Rect::from_min_size(Pos2::new(x, y), Vec2::new(bar_w, thumb_h)),
            CornerRadius::same(if self.theme.is_vintage() { 2 } else { 3 }),
            color,
        );
    }

    fn paint_page_background(&self, widget: &WidgetNode, rect: Rect, clip: Rect) -> Color32 {
        let p = clip_painter(&self.painter, clip.intersect(rect));
        let base = if let Some(colors) = widget.colors_prop("gradient") {
            let cols: Vec<Color32> = colors.iter().map(|c| crate::theme::c32(*c)).collect();
            paint_linear_gradient(&p, rect, &cols, false);
            let a = cols.first().copied().unwrap_or(self.theme.bg);
            let b = cols.last().copied().unwrap_or(a);
            mix(a, b, 0.5)
        } else {
            let mut bg = widget
                .color_prop("background")
                .map(crate::theme::c32)
                .unwrap_or(self.theme.bg);
            if self.theme.style == UiStyle::Glass && bg.a() == 255 {
                // Let the ambient canvas (weather, time-of-day light) show
                // through the page glass as well as the floating panels.
                bg = with_alpha(bg, if self.theme.dark { 198 } else { 182 });
            }
            p.rect_filled(rect, 0.0, bg);
            bg
        };
        if rect.width() > 4.0 && rect.height() > 4.0 {
            let dark = self.theme.dark;
            match self.theme.style {
                UiStyle::Glass => {
                    // Luminous top wash and a warm counter-glow at the foot
                    // of the page: the page itself feels like lit glass.
                    let top_h = (rect.height() * 0.55).clamp(80.0, 520.0);
                    let top = Rect::from_min_size(rect.min, Vec2::new(rect.width(), top_h));
                    paint_linear_gradient(
                        &p,
                        top,
                        &[
                            with_alpha(self.theme.sky, if dark { 44 } else { 66 }),
                            with_alpha(self.theme.sky, 0),
                        ],
                        true,
                    );
                    let bot_h = (rect.height() * 0.45).clamp(80.0, 380.0);
                    let bot =
                        Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - bot_h), rect.max);
                    paint_linear_gradient(
                        &p,
                        bot,
                        &[
                            with_alpha(self.theme.warm, 0),
                            with_alpha(self.theme.warm, if dark { 32 } else { 40 }),
                        ],
                        true,
                    );
                    paint_soft_glow(
                        &p,
                        Pos2::new(rect.right() - 30.0, rect.top() + 22.0),
                        230.0,
                        self.theme.glow_a,
                        if dark { 52.0 } else { 34.0 },
                    );
                }
                UiStyle::Vintage => {
                    // Warm letterpress wash, soft edge vignette, paper fibre
                    // and a faint sepia vignette over the whole folio.
                    let top_h = (rect.height() * 0.50).clamp(90.0, 520.0);
                    let top = Rect::from_min_size(rect.min, Vec2::new(rect.width(), top_h));
                    paint_linear_gradient(
                        &p,
                        top,
                        &[
                            with_alpha(
                                mix(
                                    self.theme.surface,
                                    Color32::WHITE,
                                    if dark { 0.02 } else { 0.16 },
                                ),
                                if dark { 36 } else { 80 },
                            ),
                            with_alpha(self.theme.surface, 0),
                        ],
                        true,
                    );
                    let bot_h = (rect.height() * 0.36).clamp(80.0, 360.0);
                    let bot =
                        Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - bot_h), rect.max);
                    paint_linear_gradient(
                        &p,
                        bot,
                        &[
                            with_alpha(self.theme.warm, 0),
                            with_alpha(self.theme.warm, if dark { 18 } else { 30 }),
                        ],
                        true,
                    );
                    paint_soft_glow(
                        &p,
                        Pos2::new(rect.right() - 24.0, rect.top() + 26.0),
                        250.0,
                        self.theme.warm,
                        if dark { 30.0 } else { 24.0 },
                    );
                    // A soft aged vignette hugging the deckled edge of the
                    // folio, like foxed paper left in a drawer.
                    let shade = mix(self.theme.warm, self.theme.text, 0.55);
                    let edge_a = if dark { 34 } else { 22 };
                    let band = 26.0_f32;
                    if rect.height() > band * 3.0 && rect.width() > band * 3.0 {
                        let top_band = Rect::from_min_size(rect.min, Vec2::new(rect.width(), band));
                        paint_linear_gradient(
                            &p,
                            top_band,
                            &[with_alpha(shade, edge_a), with_alpha(shade, 0)],
                            true,
                        );
                        let bot_band = Rect::from_min_max(
                            Pos2::new(rect.left(), rect.bottom() - band),
                            rect.max,
                        );
                        paint_linear_gradient(
                            &p,
                            bot_band,
                            &[with_alpha(shade, 0), with_alpha(shade, edge_a)],
                            true,
                        );
                        let left_band =
                            Rect::from_min_size(rect.min, Vec2::new(band, rect.height()));
                        paint_linear_gradient(
                            &p,
                            left_band,
                            &[with_alpha(shade, edge_a), with_alpha(shade, 0)],
                            false,
                        );
                        let right_band = Rect::from_min_max(
                            Pos2::new(rect.right() - band, rect.top()),
                            rect.max,
                        );
                        paint_linear_gradient(
                            &p,
                            right_band,
                            &[with_alpha(shade, 0), with_alpha(shade, edge_a)],
                            false,
                        );
                    }
                    paint_paper_grain(&p, rect, dark, if dark { 0.78 } else { 1.0 });
                    // A hairline sepia rule just inside the page edge, as on
                    // an archival folio. Hollow corner cut-outs are added by
                    // the shell card frame.
                    if rect.width() > 96.0 && rect.height() > 96.0 {
                        let edge = with_alpha(
                            mix(self.theme.warm, self.theme.border, 0.5),
                            if dark { 64 } else { 82 },
                        );
                        p.rect_stroke(
                            rect.shrink(9.0),
                            CornerRadius::same(2),
                            Stroke::new(0.9_f32, edge),
                            StrokeKind::Inside,
                        );
                    }
                }
                UiStyle::Material => {
                    // Material keeps the page as clean tonal paper; regional
                    // motifs and content provide the character (no large
                    // decorative blobs).
                }
            }
            paint_watermark(&p, rect, self.theme, 1.0);
        }
        base
    }

    fn card_bg(&self, widget: &WidgetNode) -> Color32 {
        if let Some(colors) = widget.colors_prop("gradient") {
            let a = colors
                .first()
                .map(|c| crate::theme::c32(*c))
                .unwrap_or(self.theme.surface);
            let b = colors.last().map(|c| crate::theme::c32(*c)).unwrap_or(a);
            mix(a, b, 0.5)
        } else {
            widget
                .color_prop("background")
                .map(crate::theme::c32)
                .unwrap_or(self.theme.surface)
        }
    }

    fn paint_card(&self, widget: &WidgetNode, rect: Rect, clip: Rect, behind: Color32) {
        let raw_radius = widget.num_prop("radius").unwrap_or(16.0) as f32;
        let radius = if raw_radius >= 200.0 {
            raw_radius
        } else {
            self.theme.card_radius(raw_radius)
        };
        let radius = radius
            .clamp(0.0, 400.0)
            .min(rect.width().min(rect.height()) * 0.5 + 0.5);
        let shadow = match widget.prop("shadow") {
            Some(aura_aui::PropValue::Str(s)) => s.as_str(),
            Some(aura_aui::PropValue::Bool(true)) => "soft",
            Some(aura_aui::PropValue::Bool(false)) => "none",
            _ => "soft",
        };
        let wants_shadow = shadow != "none" && rect.width() > 4.0 && rect.height() > 4.0;
        if wants_shadow {
            let strength = match (self.theme.style, shadow) {
                (UiStyle::Vintage, "strong") => 0.95,
                (UiStyle::Vintage, _) => 0.52,
                (UiStyle::Material, "strong") => 0.55,
                (UiStyle::Material, _) => 0.26,
                (UiStyle::Glass, "strong") => 2.1,
                (UiStyle::Glass, _) => 1.15,
            };
            paint_soft_shadow(&self.painter, rect, radius, strength, self.theme.dark);
        }
        let p = clip_painter(&self.painter, clip.intersect(rect.expand(1.0)));
        let cr = CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8);
        if let Some(colors) = widget.colors_prop("gradient") {
            let cols: Vec<Color32> = colors.iter().map(|c| crate::theme::c32(*c)).collect();
            paint_linear_gradient(&p, rect, &cols, false);
            if radius > 0.5 {
                // A gradient can't be clipped to a rounded rect with a plain
                // fill, so paint the gradient square and mask the four corner
                // regions with the color that sits *behind* this card.
                mask_rounded_corners(&p, rect, radius, [behind; 4]);
            }
        } else {
            let mut bg = widget
                .color_prop("background")
                .map(crate::theme::c32)
                .unwrap_or(self.theme.surface);
            if self.theme.style == UiStyle::Glass && bg.a() == 255 {
                let tinted = if self.theme.dark {
                    mix(bg, self.theme.accent_soft, 0.06)
                } else {
                    mix(bg, Color32::WHITE, 0.10)
                };
                bg = with_alpha(tinted, if self.theme.dark { 212 } else { 216 });
            }
            if self.theme.style == UiStyle::Glass && rect.height() > 14.0 {
                let top = with_alpha(
                    mix(
                        bg,
                        Color32::WHITE,
                        if self.theme.dark { 0.12 } else { 0.24 },
                    ),
                    bg.a(),
                );
                let bottom = with_alpha(
                    mix(
                        bg,
                        self.theme.accent_soft,
                        if self.theme.dark { 0.05 } else { 0.07 },
                    ),
                    bg.a(),
                );
                paint_rounded_gradient(&p, rect, radius, top, bottom);
            } else if self.theme.is_vintage() && rect.height() > 12.0 && rect.width() > 12.0 {
                // Aged paper: a gentle top light and warm foot, never flat.
                let top = with_alpha(
                    mix(
                        bg,
                        Color32::WHITE,
                        if self.theme.dark { 0.035 } else { 0.11 },
                    ),
                    bg.a(),
                );
                let bottom = with_alpha(
                    mix(
                        bg,
                        self.theme.warm,
                        if self.theme.dark { 0.055 } else { 0.05 },
                    ),
                    bg.a(),
                );
                paint_rounded_gradient(&p, rect, radius, top, bottom);
            } else {
                p.rect_filled(rect, cr, bg);
            }
        }
        if self.theme.is_vintage() && rect.width() * rect.height() > 16_000.0 {
            paint_paper_grain(
                &p,
                rect.shrink(2.5),
                self.theme.dark,
                if self.theme.dark { 0.62 } else { 0.78 },
            );
        }
        if let Some(border) = widget.color_prop("border") {
            let bw = widget.num_prop("borderWidth").unwrap_or(1.0) as f32;
            let bcol = crate::theme::c32(border);
            let bcol = if self.theme.style == UiStyle::Glass {
                mix(bcol, self.theme.highlight, 0.28)
            } else if self.theme.is_vintage() {
                mix(bcol, self.theme.text, 0.12)
            } else {
                bcol
            };
            p.rect_stroke(rect, cr, Stroke::new(bw.max(0.5), bcol), StrokeKind::Inside);
            // Regional ruled borders on substantial cards.
            if rect.height() >= 54.0 && rect.width() >= 180.0 && radius >= 8.0 {
                let inner_radius = CornerRadius::same((radius - 3.5).max(1.0).round() as u8);
                match self.theme.region {
                    RegionStyle::Chinese => {
                        p.rect_stroke(
                            rect.shrink(3.2),
                            inner_radius,
                            Stroke::new(
                                0.9_f32,
                                with_alpha(self.theme.warm, if self.theme.dark { 86 } else { 98 }),
                            ),
                            StrokeKind::Inside,
                        );
                    }
                    RegionStyle::British => {
                        p.rect_stroke(
                            rect.shrink(3.2),
                            inner_radius,
                            Stroke::new(
                                1.0_f32,
                                with_alpha(self.theme.warm, if self.theme.dark { 96 } else { 112 }),
                            ),
                            StrokeKind::Inside,
                        );
                    }
                    _ => {}
                }
            }
        }
        if self.theme.style == UiStyle::Glass && rect.width() > 16.0 && rect.height() > 16.0 {
            paint_glass_rim(&p, rect, radius, self.theme, 0.85);
        }
        if self.theme.is_vintage() && rect.width() > 36.0 && rect.height() > 30.0 {
            paint_archive_frame(
                &p,
                rect,
                radius,
                self.theme,
                if self.theme.dark { 0.9 } else { 0.95 },
            );
        }
    }

    fn paint_text(&self, widget: &WidgetNode, ln: &LayoutNode, rect: Rect, clip: Rect) {
        let Some(g) = &ln.galley else { return };
        let p = clip_painter(&self.painter, clip.intersect(rect));
        // The galley was laid out with its own horizontal alignment: LEFT
        // anchors at x = 0, Center around x = 0, RIGHT ending at x = 0. Place
        // that anchor at the matching edge/centre of the widget rect.
        let align = widget.str_prop("align").unwrap_or("start");
        let gs = g.size();
        let x = match align {
            "center" => rect.center().x,
            "end" => rect.right(),
            _ => rect.left(),
        };
        let y = rect.top() + ((rect.height() - gs.y) * 0.5).max(0.0);
        p.galley(Pos2::new(x, y), g.clone(), Color32::PLACEHOLDER);
    }

    fn paint_link(&mut self, widget: &WidgetNode, ln: &LayoutNode, rect: Rect, clip: Rect) {
        let Some(g) = &ln.galley else { return };
        let id = Id::new(("aui-link", widget.id));
        let resp = self.interact(rect, clip, id, Sense::click());
        let hovered = resp.as_ref().map(|r| r.hovered()).unwrap_or(false);
        let p = clip_painter(&self.painter, clip.intersect(rect));
        let base = widget
            .color_prop("color")
            .map(crate::theme::c32)
            .unwrap_or(self.theme.accent);
        let color = if let Some(r) = resp.as_ref().filter(|_| hovered) {
            let t = self.hover(r, id);
            mix(base, self.theme.text, 0.25 * t)
        } else {
            base
        };
        let gs = g.size();
        let y = rect.top() + ((rect.height() - gs.y) * 0.5).max(0.0);
        p.galley_with_override_text_color(Pos2::new(rect.left(), y), g.clone(), color);
        if let Some(r) = &resp {
            if r.hovered() {
                self.ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if r.clicked() {
                let href = widget.str_prop("href").unwrap_or("").to_string();
                let new_tab = widget.str_prop("target") == Some("new");
                self.host.activate_link(&href, new_tab);
            }
        }
        let _ = hovered;
    }

    fn paint_code(&self, widget: &WidgetNode, ln: &LayoutNode, rect: Rect, clip: Rect) {
        let vintage = self.theme.is_vintage();
        let radius = if vintage {
            3.0
        } else {
            widget.num_prop("radius").unwrap_or(12.0) as f32
        };
        let bg = widget
            .color_prop("background")
            .map(crate::theme::c32)
            .unwrap_or(self.theme.layout.code_bg);
        let p = clip_painter(&self.painter, clip.intersect(rect));
        let cr = CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8);
        p.rect_filled(rect, cr, bg);
        if vintage {
            // An archival ink-block with a brass hairline and subtle depth.
            p.rect_stroke(
                rect,
                cr,
                Stroke::new(
                    1.0_f32,
                    with_alpha(self.theme.warm, if self.theme.dark { 130 } else { 118 }),
                ),
                StrokeKind::Inside,
            );
            if rect.width() > 80.0 && rect.height() > 44.0 {
                p.rect_stroke(
                    rect.shrink(3.0),
                    CornerRadius::same((radius - 1.0).max(0.0) as u8),
                    Stroke::new(0.8_f32, with_alpha(self.theme.warm, 46)),
                    StrokeKind::Inside,
                );
                // A short vermilion bookmark tab at the upper-left edge.
                p.rect_filled(
                    Rect::from_min_size(
                        Pos2::new(rect.left() + 14.0, rect.top()),
                        Vec2::new(24.0, 2.0),
                    ),
                    CornerRadius::same(1),
                    with_alpha(self.theme.accent, 210),
                );
            }
        } else {
            p.rect_stroke(
                rect,
                cr,
                Stroke::new(
                    1.0_f32,
                    with_alpha(Color32::WHITE, if self.theme.dark { 14 } else { 18 }),
                ),
                StrokeKind::Inside,
            );
        }
        if let Some(g) = &ln.galley {
            let pad = widget.num_prop("padding").unwrap_or(16.0) as f32;
            let inner_clip = clip.intersect(rect);
            let cp = clip_painter(&self.painter, inner_clip);
            cp.galley(
                Pos2::new(rect.left() + pad, rect.top() + pad),
                g.clone(),
                Color32::PLACEHOLDER,
            );
        }
    }

    fn paint_image(&mut self, widget: &WidgetNode, ln: &LayoutNode, rect: Rect, clip: Rect) {
        let radius = widget.num_prop("radius").unwrap_or(0.0) as f32;
        let radius = radius.clamp(0.0, 400.0);
        let radius_u8 = radius.round().clamp(0.0, 255.0) as u8;
        let key = ln.image_key.clone().unwrap_or_default();
        let entry = self.host.image_state(&key);
        let p = clip_painter(&self.painter, clip.intersect(rect));
        match entry {
            HostImage::Loaded(img) => {
                let tex = if let Some(t) = self.state.textures.get(&key) {
                    t.clone()
                } else {
                    let color_image = egui::ColorImage::from_rgba_unmultiplied(
                        [img.width as usize, img.height as usize],
                        &img.rgba,
                    );
                    let handle = self.ui.ctx().load_texture(
                        format!("aui-img:{key}"),
                        color_image,
                        TextureOptions::LINEAR,
                    );
                    self.state.textures.insert(key.clone(), handle.clone());
                    self.state.texture_order.push_back(key.clone());
                    while self.state.texture_order.len() > 72 {
                        if let Some(old) = self.state.texture_order.pop_front() {
                            if old != key {
                                self.state.textures.remove(&old);
                            }
                        }
                    }
                    handle
                };
                let fit = widget.str_prop("fit").unwrap_or("cover");
                let img_aspect = img.width as f32 / img.height.max(1) as f32;
                let box_aspect = (rect.width() / rect.height().max(1.0)).max(0.001);
                let (draw_rect, uv) = match fit {
                    "contain" => {
                        let (w, h) = if img_aspect > box_aspect {
                            (rect.width(), rect.width() / img_aspect)
                        } else {
                            (rect.height() * img_aspect, rect.height())
                        };
                        (
                            Rect::from_center_size(rect.center(), Vec2::new(w, h)),
                            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                        )
                    }
                    "fill" => (
                        rect,
                        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                    ),
                    _ => {
                        // cover: crop the overflowing axis via UVs.
                        let (u0, u1, v0, v1) = if img_aspect > box_aspect {
                            let frac = box_aspect / img_aspect;
                            let u0 = (1.0 - frac) * 0.5;
                            (u0, u0 + frac, 0.0, 1.0)
                        } else {
                            let frac = img_aspect / box_aspect;
                            let v0 = (1.0 - frac) * 0.5;
                            (0.0, 1.0, v0, v0 + frac)
                        };
                        (
                            rect,
                            Rect::from_min_max(Pos2::new(u0, v0), Pos2::new(u1, v1)),
                        )
                    }
                };
                let cp = clip_painter(&self.painter, clip.intersect(draw_rect));
                if radius_u8 == 0 {
                    cp.image(tex.id(), draw_rect, uv, Color32::WHITE);
                } else {
                    // Use the Image widget for rounded corners; temporarily
                    // restrict the UI clip to our scroll clip.
                    let old = self.ui.clip_rect();
                    self.ui.set_clip_rect(old.intersect(clip));
                    let img_widget =
                        egui::Image::new(egui::load::SizedTexture::new(tex.id(), draw_rect.size()))
                            .fit_to_exact_size(draw_rect.size())
                            .uv(uv)
                            .corner_radius(CornerRadius::same(radius_u8));
                    let _ = self.ui.put(draw_rect, img_widget);
                    self.ui.set_clip_rect(old);
                }
            }
            HostImage::Failed(_) => {
                p.rect_filled(rect, CornerRadius::same(radius_u8), self.theme.surface2);
                p.rect_stroke(
                    rect,
                    CornerRadius::same(radius_u8),
                    Stroke::new(1.0_f32, self.theme.border),
                    StrokeKind::Inside,
                );
                let s = rect.width().min(rect.height()).min(40.0);
                let sq = Rect::from_center_size(rect.center(), Vec2::splat(s));
                paint_icon(&p, sq, "image", with_alpha(self.theme.muted, 150));
                let alt = widget.str_prop("alt").unwrap_or("");
                if !alt.is_empty() && rect.height() > 70.0 {
                    let galley = self.ui.painter().layout(
                        alt.to_string(),
                        FontId::new(
                            12.5,
                            font_family_for(
                                self.theme.style,
                                self.theme.region,
                                "sans",
                                500.0,
                                false,
                            ),
                        ),
                        self.theme.muted,
                        (rect.width() - 20.0).max(20.0),
                    );
                    p.galley(
                        Pos2::new(rect.center().x - galley.size().x * 0.5, sq.bottom() + 8.0),
                        galley,
                        self.theme.muted,
                    );
                }
            }
            _ => {
                // Loading placeholder: calm surface with a faint image glyph.
                p.rect_filled(rect, CornerRadius::same(radius_u8), self.theme.surface2);
                let s = rect.width().min(rect.height()).min(32.0);
                let sq = Rect::from_center_size(rect.center(), Vec2::splat(s));
                paint_icon(&p, sq, "image", with_alpha(self.theme.muted, 80));
            }
        }
    }

    fn variant_colors(&self, variant: &str) -> (Color32, Color32, Option<Color32>) {
        match variant {
            "primary" => (self.theme.accent, self.theme.on_accent, None),
            "secondary" => (
                self.theme.surface2,
                self.theme.text,
                Some(self.theme.border),
            ),
            "outline" => (
                Color32::TRANSPARENT,
                self.theme.accent,
                Some(with_alpha(self.theme.accent, 150)),
            ),
            "soft" => (self.theme.accent_soft, self.theme.accent_ink, None),
            "danger" => (self.theme.danger, Color32::from_rgb(0xFF, 0xF8, 0xF5), None),
            _ => (Color32::TRANSPARENT, self.theme.text, None),
        }
    }

    fn hovered_variant_colors(
        &self,
        variant: &str,
        t: f32,
        pressed: bool,
        disabled: bool,
        selected: bool,
    ) -> (Color32, Color32, Option<Color32>) {
        let (bg, fg, border) = self.variant_colors(variant);
        let mut bg = bg;
        let mut fg = fg;
        let mut border = border;
        if selected {
            bg = self.theme.accent_soft;
            fg = self.theme.accent_ink;
            border = None;
        }
        match variant {
            "primary" => {
                bg = mix(
                    bg,
                    Color32::WHITE,
                    0.10 * t + if pressed { 0.08 } else { 0.0 },
                )
            }
            "danger" => {
                bg = mix(
                    bg,
                    Color32::WHITE,
                    0.10 * t + if pressed { 0.08 } else { 0.0 },
                )
            }
            "secondary" => {
                bg = mix(
                    bg,
                    self.theme.text,
                    0.06 * t + if pressed { 0.05 } else { 0.0 },
                )
            }
            "soft" => {
                bg = mix(
                    bg,
                    self.theme.accent,
                    0.10 * t + if pressed { 0.05 } else { 0.0 },
                )
            }
            "outline" => {
                bg = with_alpha(self.theme.accent, (0.08 * t * 255.0) as u8);
                border = Some(mix(
                    with_alpha(self.theme.accent, 150),
                    self.theme.accent,
                    t,
                ));
            }
            _ => {
                bg = with_alpha(self.theme.text, (0.07 * t * 255.0) as u8);
                fg = mix(self.theme.text, self.theme.accent, 0.35 * t);
            }
        }
        if selected && matches!(variant, "ghost" | "outline") {
            bg = mix(self.theme.accent_soft, self.theme.accent, 0.10 * t);
            fg = self.theme.accent_ink;
        }
        if disabled {
            bg = with_alpha(bg, (bg.a() as f32 * 0.45) as u8);
            fg = with_alpha(fg, 110);
            border = border.map(|b| with_alpha(b, 80));
        }
        (bg, fg, border)
    }

    fn paint_button(&mut self, widget: &WidgetNode, ln: &LayoutNode, rect: Rect, clip: Rect) {
        let disabled = widget.bool_prop("disabled", false);
        let variant = widget.str_prop("variant").unwrap_or("primary");
        let id = Id::new(("aui-button", widget.id));
        let sense = if disabled {
            Sense::hover()
        } else {
            Sense::click()
        };
        let resp = self.interact(rect, clip, id, sense);
        let hovered = resp.as_ref().map(|r| r.hovered()).unwrap_or(false);
        let pressed = resp
            .as_ref()
            .map(|r| r.is_pointer_button_down_on())
            .unwrap_or(false);
        let t = match &resp {
            Some(r) => self.hover(r, id),
            None => 0.0,
        };
        let (bg, fg, border) = self.hovered_variant_colors(variant, t, pressed, disabled, false);
        let p = clip_painter(&self.painter, clip.intersect(rect));
        let size = widget.str_prop("size").unwrap_or("md");
        let vintage = self.theme.is_vintage();
        // Vintage archive buttons are letterpress-cut rectangles; Material
        // and Glass keep their generous pill silhouettes.
        let radius = if vintage {
            3.0
        } else {
            (rect.height() * 0.5).clamp(10.0, 28.0)
        };
        let cr = CornerRadius::same(radius.round() as u8);
        let filled = variant == "primary" || variant == "danger";
        if !disabled && self.theme.style == UiStyle::Glass && filled {
            paint_soft_shadow(
                &p,
                rect,
                radius,
                if self.theme.dark { 1.2 } else { 0.75 },
                self.theme.dark,
            );
        }
        if vintage && !disabled && bg.a() > 0 {
            paint_soft_shadow(
                &p,
                rect,
                radius,
                if self.theme.dark { 0.72 } else { 0.55 },
                self.theme.dark,
            );
        }
        if bg.a() > 0 {
            let fill = if self.theme.style == UiStyle::Glass && bg.a() == 255 {
                let alpha = match variant {
                    "primary" | "danger" => 236,
                    "secondary" => 204,
                    _ => 222,
                };
                with_alpha(bg, alpha)
            } else {
                bg
            };
            if self.theme.style == UiStyle::Glass {
                let top = with_alpha(
                    mix(
                        fill,
                        Color32::WHITE,
                        if self.theme.dark { 0.14 } else { 0.26 },
                    ),
                    fill.a(),
                );
                paint_rounded_gradient(&p, rect, radius, top, fill);
            } else if vintage {
                let top = with_alpha(
                    mix(
                        fill,
                        Color32::WHITE,
                        if self.theme.dark { 0.06 } else { 0.10 },
                    ),
                    fill.a(),
                );
                let bottom = with_alpha(
                    mix(
                        fill,
                        self.theme.text,
                        if self.theme.dark { 0.06 } else { 0.035 },
                    ),
                    fill.a(),
                );
                paint_rounded_gradient(&p, rect, radius, top, bottom);
            } else {
                p.rect_filled(rect, cr, fill);
            }
        }
        if let Some(b) = border {
            p.rect_stroke(
                rect,
                cr,
                Stroke::new(if vintage { 1.15_f32 } else { 1.0_f32 }, b),
                StrokeKind::Inside,
            );
        }
        if vintage {
            // Engraved inner rule on solid primary/danger buttons and a
            // fine top highlight / bottom shadow for a letterpress edge.
            if filled && bg.a() > 0 {
                p.rect_stroke(
                    rect.shrink(3.0),
                    CornerRadius::same(1),
                    Stroke::new(0.85_f32, with_alpha(fg, 66)),
                    StrokeKind::Inside,
                );
                p.line_segment(
                    [
                        Pos2::new(rect.left() + 4.0, rect.top() + 1.2),
                        Pos2::new(rect.right() - 4.0, rect.top() + 1.2),
                    ],
                    Stroke::new(
                        1.0_f32,
                        with_alpha(Color32::WHITE, if self.theme.dark { 34 } else { 58 }),
                    ),
                );
            }
            if bg.a() > 0 || border.is_some() {
                p.line_segment(
                    [
                        Pos2::new(rect.left() + 3.0, rect.bottom() - 1.0),
                        Pos2::new(rect.right() - 3.0, rect.bottom() - 1.0),
                    ],
                    Stroke::new(
                        1.0_f32,
                        with_alpha(
                            Color32::from_rgb(0, 0, 0),
                            if self.theme.dark { 42 } else { 22 },
                        ),
                    ),
                );
            }
        }
        if !disabled && self.theme.style == UiStyle::Glass && (bg.a() > 0 || border.is_some()) {
            paint_glass_rim(&p, rect, radius, self.theme, 0.9);
        }
        let press_dy = if pressed && !disabled { 1.0 } else { 0.0 };
        let (icon_size, font_size, gap) = match size {
            "sm" => (16.0, 13.0, 6.0),
            "lg" => (20.0, 16.0, 9.0),
            _ => (18.0, 14.5, 8.0),
        };
        let icon = widget.str_prop("icon");
        let g = ln.galley.as_ref();
        let label_w = g.map(|x| x.size().x).unwrap_or(0.0);
        let content_w = (if icon.is_some() { icon_size } else { 0.0 })
            + if icon.is_some() && g.is_some() {
                gap
            } else {
                0.0
            }
            + label_w;
        let mut x = rect.center().x - content_w * 0.5;
        if let Some(name) = icon {
            let sq = Rect::from_center_size(
                Pos2::new(x + icon_size * 0.5, rect.center().y + press_dy),
                Vec2::splat(icon_size),
            );
            paint_icon(&p, sq, name, fg);
            x += icon_size + if g.is_some() { gap } else { 0.0 };
        }
        if let Some(galley) = g {
            let gs = galley.size();
            let y = rect.center().y - gs.y * 0.5 + press_dy;
            p.galley_with_override_text_color(Pos2::new(x, y), galley.clone(), fg);
        }
        if let Some(r) = resp {
            if hovered && !disabled {
                self.ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if r.clicked() && !disabled {
                self.call(widget.id, "onTap", &[], true);
            }
        }
        let _ = font_size;
    }

    fn paint_icon_button(&mut self, widget: &WidgetNode, rect: Rect, clip: Rect) {
        let disabled = widget.bool_prop("disabled", false);
        let variant = widget.str_prop("variant").unwrap_or("ghost");
        let selected = widget.bool_prop("selected", false);
        let id = Id::new(("aui-iconbutton", widget.id));
        let sense = if disabled {
            Sense::hover()
        } else {
            Sense::click()
        };
        let resp = self.interact(rect, clip, id, sense);
        let hovered = resp.as_ref().map(|r| r.hovered()).unwrap_or(false);
        let pressed = resp
            .as_ref()
            .map(|r| r.is_pointer_button_down_on())
            .unwrap_or(false);
        let t = match &resp {
            Some(r) => self.hover(r, id),
            None => 0.0,
        };
        let (bg, fg, border) = self.hovered_variant_colors(variant, t, pressed, disabled, selected);
        let p = clip_painter(&self.painter, clip.intersect(rect));
        let radius = match self.theme.style {
            UiStyle::Vintage => 4.0,
            UiStyle::Material | UiStyle::Glass => {
                (rect.width().min(rect.height()) * 0.5).clamp(8.0, 28.0)
            }
        };
        let cr = CornerRadius::same(radius.round() as u8);
        let vintage = self.theme.is_vintage();
        if bg.a() > 0 {
            let fill = if self.theme.style == UiStyle::Glass && bg.a() == 255 {
                with_alpha(bg, 225)
            } else {
                bg
            };
            if vintage {
                paint_rounded_gradient(
                    &p,
                    rect,
                    radius,
                    with_alpha(
                        mix(
                            fill,
                            Color32::WHITE,
                            if self.theme.dark { 0.05 } else { 0.09 },
                        ),
                        fill.a(),
                    ),
                    fill,
                );
            } else {
                p.rect_filled(rect, cr, fill);
            }
        }
        if let Some(b) = border {
            p.rect_stroke(
                rect,
                cr,
                Stroke::new(if vintage { 1.1_f32 } else { 1.0_f32 }, b),
                StrokeKind::Inside,
            );
        } else if vintage && bg.a() > 0 {
            p.rect_stroke(
                rect,
                cr,
                Stroke::new(1.0_f32, with_alpha(self.theme.warm, 86)),
                StrokeKind::Inside,
            );
        }
        if self.theme.style == UiStyle::Glass && (bg.a() > 0 || selected) {
            paint_glass_rim(&p, rect, radius, self.theme, 0.85);
        }
        let s = (rect.width().min(rect.height()) * 0.48).clamp(14.0, 22.0);
        let sq = Rect::from_center_size(rect.center(), Vec2::splat(s));
        paint_icon(&p, sq, widget.str_prop("icon").unwrap_or("info"), fg);
        if let Some(r) = resp {
            let mut r = r;
            if let Some(tip) = widget.str_prop("tooltip") {
                if !tip.is_empty() {
                    r = r.on_hover_text(tip);
                }
            }
            if hovered && !disabled {
                self.ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if r.clicked() && !disabled {
                self.call(widget.id, "onTap", &[], true);
            }
        }
    }

    fn paint_text_field(&mut self, widget: &WidgetNode, rect: Rect, clip: Rect) {
        let disabled = widget.bool_prop("disabled", false);
        let id = Id::new(("aui-tf", widget.id));
        let focused = self.ui.memory(|m| m.has_focus(id));
        let pointer_in = self.pointer.map(|p| rect.contains(p)).unwrap_or(false);
        let size = widget.num_prop("size").unwrap_or(15.0).clamp(11.0, 36.0) as f32;
        let vintage = self.theme.is_vintage();
        let glass = self.theme.style == UiStyle::Glass;
        let radius = if vintage {
            3.5
        } else if glass {
            (rect.height() * 0.5).clamp(10.0, 20.0)
        } else {
            12.0_f32.min(rect.height() * 0.35)
        };
        let cr = CornerRadius::same(radius.round() as u8);
        let bg = if disabled {
            with_alpha(self.theme.surface2, 190)
        } else if vintage {
            mix(self.theme.surface, self.theme.bg, 0.42)
        } else if glass {
            with_alpha(
                if self.theme.dark {
                    mix(self.theme.surface, self.theme.accent_soft, 0.12)
                } else {
                    mix(self.theme.surface, Color32::WHITE, 0.28)
                },
                if self.theme.dark { 190 } else { 196 },
            )
        } else {
            // Material 3 filled text field: tonal surface, quiet outline.
            self.theme.surface2
        };
        let border_col = if disabled {
            with_alpha(self.theme.border, 150)
        } else if focused {
            self.theme.accent
        } else if pointer_in {
            mix(self.theme.border, self.theme.accent, 0.45)
        } else if glass {
            with_alpha(self.theme.highlight, 150)
        } else if vintage {
            mix(self.theme.border, self.theme.text, 0.22)
        } else {
            with_alpha(self.theme.border, 190)
        };
        let p = clip_painter(&self.painter, clip.intersect(rect));
        if vintage && focused && !disabled {
            // A restrained letterpress focus ring.
            p.rect_stroke(
                rect.expand(2.4),
                CornerRadius::same((radius + 2.0).round() as u8),
                Stroke::new(1.0_f32, with_alpha(self.theme.accent, 90)),
                StrokeKind::Inside,
            );
        }
        if glass && focused && !disabled {
            // Soft focus halo rather than a hard outline.
            for (grow, alpha) in [(5.0_f32, 26.0_f32), (2.5, 46.0)] {
                p.rect_stroke(
                    rect.expand(grow),
                    CornerRadius::same((radius + grow).round().clamp(0.0, 255.0) as u8),
                    Stroke::new(2.0_f32, with_alpha(self.theme.accent, alpha as u8)),
                    StrokeKind::Inside,
                );
            }
        }
        if glass {
            let top = with_alpha(
                mix(
                    bg,
                    Color32::WHITE,
                    if self.theme.dark { 0.10 } else { 0.22 },
                ),
                bg.a(),
            );
            paint_rounded_gradient(&p, rect, radius, top, bg);
        } else if vintage {
            paint_rounded_gradient(
                &p,
                rect,
                radius,
                mix(
                    bg,
                    self.theme.text,
                    if self.theme.dark { 0.04 } else { 0.025 },
                ),
                bg,
            );
        } else {
            p.rect_filled(rect, cr, bg);
        }
        p.rect_stroke(
            rect,
            cr,
            Stroke::new(
                if focused {
                    if vintage {
                        1.6_f32
                    } else {
                        1.8_f32
                    }
                } else if vintage {
                    1.1_f32
                } else {
                    1.0_f32
                },
                border_col,
            ),
            StrokeKind::Inside,
        );
        if vintage {
            // Inner paper edge: one dark inset line at the top.
            p.line_segment(
                [
                    Pos2::new(rect.left() + 4.0, rect.top() + 1.6),
                    Pos2::new(rect.right() - 4.0, rect.top() + 1.6),
                ],
                Stroke::new(
                    1.0_f32,
                    with_alpha(self.theme.text, if self.theme.dark { 32 } else { 20 }),
                ),
            );
        }
        if glass && rect.height() > 16.0 {
            paint_glass_rim(
                &p,
                rect,
                radius,
                self.theme,
                if focused { 1.0 } else { 0.7 },
            );
        }
        let icon = widget.str_prop("icon");
        let left = rect.left() + if icon.is_some() { 38.0 } else { 14.0 };
        if let Some(name) = icon {
            let sq = Rect::from_center_size(
                Pos2::new(rect.left() + 22.0, rect.center().y),
                Vec2::splat(17.0),
            );
            paint_icon(
                &p,
                sq,
                name,
                if focused {
                    self.theme.accent
                } else {
                    self.theme.muted
                },
            );
        }
        let inner = Rect::from_min_max(
            Pos2::new(left, rect.top()),
            Pos2::new(rect.right() - 12.0, rect.bottom()),
        );
        if inner.width() < 16.0 || inner.height() < 10.0 {
            return;
        }
        let value = widget.str_prop("value").unwrap_or("").to_string();
        let placeholder = widget.str_prop("placeholder").unwrap_or("").to_string();
        let secure = widget.bool_prop("secure", false);
        let mut buf = value.clone();
        let autofocus = widget.bool_prop("autofocus", false);
        if autofocus && !disabled && !self.state.autofocus_done.contains(&widget.id) {
            self.state.autofocus_done.insert(widget.id);
            self.ui.memory_mut(|m| m.request_focus(id));
        }
        // Clip to the field so text doesn't spill while scrolling inside it.
        let old_clip = self.ui.clip_rect();
        self.ui
            .set_clip_rect(old_clip.intersect(clip).intersect(rect.shrink(1.0)));
        let vpad = (((inner.height() - size * 1.45) * 0.5).clamp(0.0, 24.0)).round() as i8;
        let font = FontId::new(
            if vintage { size + 1.2 } else { size },
            font_family_for(
                self.theme.style,
                self.theme.region,
                if vintage { "serif" } else { "sans" },
                if vintage { 600.0 } else { 500.0 },
                false,
            ),
        );
        let hint_font = font.clone();
        let text_color = if disabled {
            with_alpha(self.theme.text, 140)
        } else {
            self.theme.text
        };
        let hint_color = with_alpha(self.theme.muted, 190);
        let widget_out = self.ui.put(
            inner,
            egui::TextEdit::singleline(&mut buf)
                .id(id)
                .frame(false)
                .font(font)
                .text_color(text_color)
                .hint_text(RichText::new(placeholder).font(hint_font).color(hint_color))
                .password(secure)
                .margin(Margin::symmetric(0, vpad))
                .desired_width(inner.width())
                .interactive(!disabled),
        );
        self.ui.set_clip_rect(old_clip);
        if widget_out.changed() && widget.callback("onChange").is_some() {
            self.call(
                widget.id,
                "onChange",
                &[CallbackArg::Str(buf.clone())],
                true,
            );
        }
        let enter = self.ui.input(|i| i.key_pressed(Key::Enter));
        if enter && widget_out.lost_focus() && !disabled && widget.callback("onSubmit").is_some() {
            self.call(widget.id, "onSubmit", &[CallbackArg::Str(buf)], true);
            // Single-line fields keep focus after Enter so you can keep
            // typing without reaching for the mouse again.
            self.ui.memory_mut(|m| m.request_focus(id));
        }
    }

    fn paint_toggle(
        &mut self,
        widget: &WidgetNode,
        ln: &LayoutNode,
        rect: Rect,
        clip: Rect,
        is_switch: bool,
    ) {
        let checked = widget.bool_prop("checked", false);
        let disabled = widget.bool_prop("disabled", false);
        let id = Id::new(("aui-toggle", widget.id));
        let sense = if disabled {
            Sense::hover()
        } else {
            Sense::click()
        };
        let resp = self.interact(rect, clip, id, sense);
        let hovered = resp.as_ref().map(|r| r.hovered()).unwrap_or(false);
        let t = match &resp {
            Some(r) => self.hover(r, id),
            None => 0.0,
        };
        let p = clip_painter(&self.painter, clip.intersect(rect));
        let label = widget.str_prop("label").unwrap_or("");
        let has_label = ln.galley.is_some() && !label.is_empty();
        let control_h = if is_switch { 24.0 } else { 20.0 };
        let cy = rect.center().y;
        let glass = self.theme.style == UiStyle::Glass;
        if self.theme.is_vintage() {
            // Antique instrument switches and letterpress check boxes.
            let dark = self.theme.dark;
            let ink = self.theme.text;
            let interactive_t = if disabled { 0.0 } else { t };
            if is_switch {
                let track =
                    Rect::from_min_size(Pos2::new(rect.left(), cy - 11.0), Vec2::new(42.0, 22.0));
                let tr = CornerRadius::same(4);
                let (fill, stroke) = if checked {
                    (
                        mix(self.theme.accent, Color32::WHITE, 0.06 * interactive_t),
                        with_alpha(self.theme.warm, if disabled { 80 } else { 190 }),
                    )
                } else {
                    (
                        mix(
                            self.theme.surface2,
                            self.theme.bg,
                            if dark { 0.25 } else { 0.4 },
                        ),
                        mix(
                            with_alpha(self.theme.border, 210),
                            self.theme.accent,
                            0.45 * interactive_t,
                        ),
                    )
                };
                let fill = if disabled {
                    with_alpha(fill, 120)
                } else {
                    fill
                };
                p.rect_filled(track, tr, fill);
                p.rect_stroke(track, tr, Stroke::new(1.15_f32, stroke), StrokeKind::Inside);
                if checked {
                    p.rect_stroke(
                        track.shrink(2.8),
                        CornerRadius::same(2),
                        Stroke::new(0.8_f32, with_alpha(self.theme.on_accent, 70)),
                        StrokeKind::Inside,
                    );
                }
                let kx = track.left() + if checked { 29.5 } else { 12.5 };
                let knob = Rect::from_center_size(Pos2::new(kx, cy), Vec2::splat(15.0));
                let knob_fill = if disabled {
                    with_alpha(self.theme.surface2, 170)
                } else if dark {
                    Color32::from_rgb(0xEC, 0xDF, 0xC5)
                } else {
                    mix(self.theme.surface, Color32::WHITE, 0.22)
                };
                p.rect_filled(
                    knob.translate(Vec2::new(0.0, 1.2)),
                    CornerRadius::same(3),
                    with_alpha(Color32::BLACK, if dark { 60 } else { 34 }),
                );
                p.rect_filled(knob, CornerRadius::same(3), knob_fill);
                p.rect_stroke(
                    knob,
                    CornerRadius::same(3),
                    Stroke::new(1.0_f32, with_alpha(ink, if dark { 110 } else { 86 })),
                    StrokeKind::Inside,
                );
                if checked && !disabled {
                    p.circle_filled(knob.center(), 2.0, self.theme.accent);
                }
            } else {
                let b = Rect::from_min_size(Pos2::new(rect.left(), cy - 10.0), Vec2::splat(20.0));
                let br = CornerRadius::same(3);
                if checked {
                    let fill = if disabled {
                        with_alpha(self.theme.accent, 110)
                    } else {
                        mix(self.theme.accent, Color32::WHITE, 0.07 * interactive_t)
                    };
                    p.rect_filled(b, br, fill);
                    p.rect_stroke(
                        b,
                        br,
                        Stroke::new(
                            1.0_f32,
                            with_alpha(self.theme.warm, if disabled { 70 } else { 190 }),
                        ),
                        StrokeKind::Inside,
                    );
                    p.rect_stroke(
                        b.shrink(2.6),
                        CornerRadius::same(1),
                        Stroke::new(0.75_f32, with_alpha(self.theme.on_accent, 70)),
                        StrokeKind::Inside,
                    );
                    let c = with_alpha(self.theme.on_accent, if disabled { 170 } else { 255 });
                    let pts = vec![
                        Pos2::new(b.left() + 5.0, b.top() + 10.4),
                        Pos2::new(b.left() + 8.6, b.top() + 14.0),
                        Pos2::new(b.left() + 15.2, b.top() + 6.2),
                    ];
                    p.add(Shape::line(pts, Stroke::new(2.0_f32, c)));
                } else {
                    let fill = if disabled {
                        with_alpha(self.theme.surface2, 150)
                    } else {
                        mix(
                            self.theme.surface,
                            self.theme.bg,
                            if dark { 0.25 } else { 0.35 },
                        )
                    };
                    let border = mix(
                        if dark {
                            self.theme.border
                        } else {
                            mix(self.theme.border, ink, 0.35)
                        },
                        self.theme.accent,
                        0.55 * interactive_t,
                    );
                    p.rect_filled(b, br, fill);
                    p.rect_stroke(
                        b,
                        br,
                        Stroke::new(
                            1.4_f32,
                            if disabled {
                                with_alpha(border, 110)
                            } else {
                                border
                            },
                        ),
                        StrokeKind::Inside,
                    );
                    p.line_segment(
                        [
                            Pos2::new(b.left() + 3.0, b.top() + 1.8),
                            Pos2::new(b.right() - 3.0, b.top() + 1.8),
                        ],
                        Stroke::new(1.0_f32, with_alpha(self.theme.surface, 90)),
                    );
                }
            }
            if has_label {
                if let Some(g) = &ln.galley {
                    let gs = g.size();
                    let x = rect.left() + if is_switch { 42.0 + 10.0 } else { 20.0 + 10.0 };
                    let y = cy - gs.y * 0.5;
                    let col = if disabled {
                        with_alpha(self.theme.text, 140)
                    } else {
                        self.theme.text
                    };
                    let clipped = clip_painter(&p, clip.intersect(rect));
                    clipped.galley_with_override_text_color(Pos2::new(x, y), g.clone(), col);
                }
            }
            if let Some(r) = resp {
                if hovered && !disabled {
                    self.ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if r.clicked() && !disabled {
                    self.call(widget.id, "onChange", &[CallbackArg::Bool(!checked)], true);
                }
            }
            let _ = control_h;
            return;
        }
        if is_switch {
            let track =
                Rect::from_min_size(Pos2::new(rect.left(), cy - 12.0), Vec2::new(42.0, 24.0));
            let track_cr = CornerRadius::same(12);
            let off_col = mix(self.theme.surface2, self.theme.border, 0.45);
            let on_col = self.theme.accent;
            let (track_col, track_border) = if checked {
                (
                    if glass {
                        with_alpha(mix(on_col, Color32::WHITE, 0.08 * t), 232)
                    } else {
                        mix(on_col, Color32::WHITE, 0.10 * t)
                    },
                    if glass {
                        Some(with_alpha(self.theme.highlight, 190))
                    } else {
                        None
                    },
                )
            } else {
                (
                    if glass {
                        with_alpha(self.theme.surface2, if self.theme.dark { 195 } else { 185 })
                    } else {
                        mix(off_col, self.theme.muted, 0.15 * t)
                    },
                    Some(if glass {
                        with_alpha(self.theme.highlight, 170)
                    } else {
                        with_alpha(self.theme.muted, 150)
                    }),
                )
            };
            let track_col = if disabled {
                with_alpha(track_col, 110)
            } else {
                track_col
            };
            p.rect_filled(track, track_cr, track_col);
            if let Some(tc) = track_border {
                p.rect_stroke(
                    track,
                    track_cr,
                    Stroke::new(1.0_f32, tc),
                    StrokeKind::Inside,
                );
            }
            if glass && checked && !disabled {
                paint_glass_rim(&p, track, 12.0, self.theme, 0.9);
            }
            let knob_x = track.left() + if checked { 30.5 } else { 11.5 };
            let knob_r = if glass {
                9.0
            } else if checked {
                9.5
            } else {
                8.0
            };
            let knob_fill = if disabled {
                with_alpha(Color32::WHITE, 190)
            } else if glass {
                Color32::from_rgb(0xFF, 0xFF, 0xFF)
            } else if checked {
                self.theme.on_accent
            } else {
                self.theme.muted
            };
            p.circle_filled(
                Pos2::new(knob_x, cy + 1.2),
                knob_r,
                Color32::from_rgba_unmultiplied(0, 0, 0, if glass { 30 } else { 24 }),
            );
            p.circle_filled(Pos2::new(knob_x, cy), knob_r, knob_fill);
            if glass && !disabled {
                p.circle_filled(
                    Pos2::new(knob_x - knob_r * 0.28, cy - knob_r * 0.32),
                    knob_r * 0.32,
                    with_alpha(Color32::WHITE, 200),
                );
            }
        } else {
            let b = Rect::from_min_size(Pos2::new(rect.left(), cy - 10.0), Vec2::splat(20.0));
            let cr = CornerRadius::same(if glass { 7 } else { 3 });
            if checked {
                let fill = if disabled {
                    with_alpha(self.theme.accent, 120)
                } else if glass {
                    with_alpha(mix(self.theme.accent, Color32::WHITE, 0.10 * t), 235)
                } else {
                    mix(self.theme.accent, Color32::WHITE, 0.10 * t)
                };
                p.rect_filled(b, cr, fill);
                if glass && !disabled {
                    paint_glass_rim(&p, b, 7.0, self.theme, 0.8);
                }
                // check mark
                let c = self.theme.on_accent;
                let stroke = Stroke::new(2.2_f32, if disabled { with_alpha(c, 180) } else { c });
                let pts = vec![
                    Pos2::new(b.left() + 5.0, b.top() + 10.6),
                    Pos2::new(b.left() + 8.6, b.top() + 14.0),
                    Pos2::new(b.left() + 15.0, b.top() + 6.4),
                ];
                p.add(Shape::line(pts, stroke));
            } else {
                let fill = if disabled {
                    with_alpha(self.theme.surface2, 150)
                } else if glass {
                    with_alpha(self.theme.surface2, 180)
                } else {
                    self.theme.surface2
                };
                let border = mix(self.theme.border, self.theme.accent, 0.55 * t);
                p.rect_filled(b, cr, fill);
                p.rect_stroke(
                    b,
                    cr,
                    Stroke::new(
                        if glass { 1.2_f32 } else { 2.0_f32 },
                        if disabled {
                            with_alpha(border, 120)
                        } else {
                            border
                        },
                    ),
                    StrokeKind::Inside,
                );
            }
        }
        if has_label {
            if let Some(g) = &ln.galley {
                let gs = g.size();
                let x = rect.left() + if is_switch { 42.0 + 10.0 } else { 20.0 + 10.0 };
                let y = cy - gs.y * 0.5;
                let col = if disabled {
                    with_alpha(self.theme.text, 140)
                } else {
                    self.theme.text
                };
                let clipped = clip_painter(&p, clip.intersect(rect));
                clipped.galley_with_override_text_color(Pos2::new(x, y), g.clone(), col);
            }
        }
        if let Some(r) = resp {
            if hovered && !disabled {
                self.ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if r.clicked() && !disabled {
                self.call(widget.id, "onChange", &[CallbackArg::Bool(!checked)], true);
            }
        }
        let _ = control_h;
    }

    fn paint_spinner(&self, widget: &WidgetNode, rect: Rect, clip: Rect) {
        let p = clip_painter(&self.painter, clip.intersect(rect));
        let s = rect.width().min(rect.height()).max(6.0);
        let center = rect.center();
        let radius = s * 0.36;
        let col = widget
            .color_prop("color")
            .map(crate::theme::c32)
            .unwrap_or(self.theme.accent);
        let track = with_alpha(col, 45);
        p.circle_stroke(center, radius, Stroke::new((s * 0.10).max(1.6), track));
        let phase = (self.time * 2.6) as f32 % std::f32::consts::TAU;
        let steps = 20;
        let pts: Vec<Pos2> = (0..=steps)
            .map(|i| {
                let a = phase + i as f32 / steps as f32 * 4.4;
                Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin())
            })
            .collect();
        let fade_col = with_alpha(col, 220);
        p.add(Shape::line(pts, Stroke::new((s * 0.10).max(1.6), fade_col)));
        self.ui.ctx().request_repaint();
    }

    fn paint_progress(&self, widget: &WidgetNode, rect: Rect, clip: Rect) {
        let p = clip_painter(&self.painter, clip.intersect(rect));
        let h = rect.height().max(2.0);
        if self.theme.is_vintage() {
            // A brass-rimmed measuring gauge: hatched track, engraved ticks
            // and a warm wax fill.
            let r = CornerRadius::same((h * 0.22).round().clamp(1.0, 3.0) as u8);
            let track_col = if self.theme.dark {
                mix(self.theme.surface2, self.theme.bg, 0.35)
            } else {
                mix(self.theme.surface2, self.theme.bg, 0.30)
            };
            p.rect_filled(rect, r, track_col);
            // Engraved scale ticks across the empty track.
            if rect.width() > 90.0 && h >= 4.0 {
                let ticks = 24;
                for k in 1..ticks {
                    let x = rect.left() + rect.width() * k as f32 / ticks as f32;
                    p.line_segment(
                        [
                            Pos2::new(x, rect.top() + 1.5),
                            Pos2::new(x, rect.bottom() - 1.5),
                        ],
                        Stroke::new(
                            0.7_f32,
                            with_alpha(self.theme.text, if self.theme.dark { 24 } else { 20 }),
                        ),
                    );
                }
            }
            p.rect_stroke(
                rect,
                r,
                Stroke::new(
                    1.0_f32,
                    with_alpha(
                        mix(self.theme.warm, self.theme.text, 0.35),
                        if self.theme.dark { 150 } else { 135 },
                    ),
                ),
                StrokeKind::Inside,
            );
            let value = widget.num_prop("value").unwrap_or(0.0).clamp(0.0, 1.0) as f32;
            if value > 0.0 {
                let col = widget
                    .color_prop("color")
                    .map(crate::theme::c32)
                    .unwrap_or(self.theme.accent);
                let fw = (rect.width() * value).max(h);
                let fill = Rect::from_min_size(rect.min, Vec2::new(fw.min(rect.width()), h));
                paint_rounded_gradient(
                    &p,
                    fill,
                    h * 0.22,
                    mix(col, Color32::WHITE, 0.18),
                    mix(col, self.theme.warm, 0.18),
                );
                p.line_segment(
                    [
                        Pos2::new(fill.left() + 2.0, fill.top() + 1.2),
                        Pos2::new(
                            (fill.right() - 2.0).max(fill.left() + 2.0),
                            fill.top() + 1.2,
                        ),
                    ],
                    Stroke::new(0.8_f32, with_alpha(Color32::WHITE, 70)),
                );
                if fw < rect.width() - 4.0 {
                    // A tiny brass needle at the current reading.
                    let nx = rect.left() + fw;
                    p.line_segment(
                        [
                            Pos2::new(nx, rect.top() - 1.5),
                            Pos2::new(nx, rect.bottom() + 1.5),
                        ],
                        Stroke::new(1.4_f32, with_alpha(self.theme.warm, 220)),
                    );
                }
            }
            return;
        }
        let r = CornerRadius::same((h * 0.5).round().clamp(1.0, 16.0) as u8);
        let track_col = if self.theme.dark {
            with_alpha(Color32::WHITE, 22)
        } else {
            with_alpha(self.theme.text, 24)
        };
        p.rect_filled(rect, r, track_col);
        let value = widget.num_prop("value").unwrap_or(0.0).clamp(0.0, 1.0) as f32;
        if value > 0.0 {
            let col = widget
                .color_prop("color")
                .map(crate::theme::c32)
                .unwrap_or(self.theme.accent);
            let fill = Rect::from_min_size(rect.min, Vec2::new((rect.width() * value).max(h), h));
            p.rect_filled(fill, r, col);
        }
    }

    fn paint_badge(&self, widget: &WidgetNode, ln: &LayoutNode, rect: Rect, clip: Rect) {
        let p = clip_painter(&self.painter, clip.intersect(rect));
        let bg = widget
            .color_prop("background")
            .map(crate::theme::c32)
            .unwrap_or(self.theme.accent_soft);
        let fg = widget
            .color_prop("color")
            .map(crate::theme::c32)
            .unwrap_or(self.theme.accent_ink);
        if self.theme.is_vintage() {
            let cr = CornerRadius::same(2);
            p.rect_filled(rect, cr, bg);
            let edge = with_alpha(
                mix(self.theme.warm, fg, 0.35),
                if self.theme.dark { 130 } else { 115 },
            );
            p.rect_stroke(rect, cr, Stroke::new(1.0_f32, edge), StrokeKind::Inside);
            if rect.height() >= 17.0 {
                p.line_segment(
                    [
                        Pos2::new(rect.left() + 3.0, rect.top() + 1.4),
                        Pos2::new(rect.right() - 3.0, rect.top() + 1.4),
                    ],
                    Stroke::new(
                        0.8_f32,
                        with_alpha(Color32::WHITE, if self.theme.dark { 20 } else { 66 }),
                    ),
                );
            }
            if let Some(g) = &ln.galley {
                let gs = g.size();
                let y = rect.center().y - gs.y * 0.5;
                p.galley_with_override_text_color(
                    Pos2::new(rect.center().x - gs.x * 0.5, y),
                    g.clone(),
                    fg,
                );
            }
            return;
        }
        let radius = (rect.height() * 0.5).min(if self.theme.is_material() { 9.0 } else { 20.0 });
        let cr = CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8);
        if self.theme.is_glass() && bg.a() == 255 {
            let tint = if self.theme.dark {
                mix(bg, self.theme.accent_soft, 0.20)
            } else {
                mix(bg, Color32::WHITE, 0.18)
            };
            let tint = with_alpha(tint, 222);
            let top = with_alpha(
                mix(
                    tint,
                    Color32::WHITE,
                    if self.theme.dark { 0.14 } else { 0.24 },
                ),
                tint.a(),
            );
            paint_rounded_gradient(&p, rect, radius, top, tint);
            paint_glass_rim(&p, rect, radius, self.theme, 0.9);
        } else {
            p.rect_filled(rect, cr, bg);
            if self.theme.is_material() {
                p.rect_stroke(
                    rect,
                    cr,
                    Stroke::new(1.0_f32, with_alpha(self.theme.border, 90)),
                    StrokeKind::Inside,
                );
            }
        }
        if let Some(g) = &ln.galley {
            let gs = g.size();
            let y = rect.center().y - gs.y * 0.5;
            p.galley_with_override_text_color(
                Pos2::new(rect.center().x - gs.x * 0.5, y),
                g.clone(),
                fg,
            );
        }
    }

    fn paint_chip(&mut self, widget: &WidgetNode, ln: &LayoutNode, rect: Rect, clip: Rect) {
        let active = widget.bool_prop("active", false);
        let disabled = widget.bool_prop("disabled", false);
        let has_cb = widget.callback("onTap").is_some() && !disabled;
        let id = Id::new(("aui-chip", widget.id));
        let resp = self.interact(
            rect,
            clip,
            id,
            if has_cb {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let hovered = !disabled && resp.as_ref().map(|r| r.hovered()).unwrap_or(false);
        let t = if disabled {
            0.0
        } else {
            match &resp {
                Some(r) => self.hover(r, id),
                None => 0.0,
            }
        };
        let glass = self.theme.is_glass();
        let vintage = self.theme.is_vintage();
        let (bg, fg, border) = if vintage {
            if active {
                (
                    mix(self.theme.accent, Color32::WHITE, 0.08 * t),
                    self.theme.on_accent,
                    Some(with_alpha(self.theme.warm, 195)),
                )
            } else {
                (
                    mix(
                        mix(self.theme.surface, self.theme.bg, 0.25),
                        self.theme.accent_soft,
                        0.60 * t,
                    ),
                    mix(self.theme.text, self.theme.accent_ink, 0.55 * t),
                    Some(mix(
                        with_alpha(self.theme.border, 220),
                        self.theme.accent,
                        0.45 * t,
                    )),
                )
            }
        } else if glass {
            if active {
                (
                    with_alpha(mix(self.theme.accent, Color32::WHITE, 0.10 * t), 232),
                    self.theme.on_accent,
                    None,
                )
            } else {
                (
                    with_alpha(
                        mix(self.theme.surface, self.theme.accent_soft, 0.35 * t),
                        if self.theme.dark { 188 } else { 178 },
                    ),
                    mix(self.theme.text, self.theme.accent_ink, 0.55 * t),
                    None,
                )
            }
        } else if active {
            // Material filter chip: secondary container, tonal, calm.
            (
                mix(self.theme.accent_soft, self.theme.accent, 0.10 * t),
                self.theme.accent_ink,
                Some(with_alpha(self.theme.accent, 90)),
            )
        } else {
            (
                mix(self.theme.surface, self.theme.accent_soft, 0.38 * t),
                mix(self.theme.text, self.theme.accent_ink, 0.65 * t),
                Some(mix(self.theme.border, self.theme.accent, 0.45 * t)),
            )
        };
        let (bg, fg, border) = if disabled {
            (
                with_alpha(bg, if glass { 120 } else { 150 }),
                with_alpha(self.theme.muted, 135),
                border.map(|b| with_alpha(b, 90)),
            )
        } else {
            (bg, fg, border)
        };
        let p = clip_painter(&self.painter, clip.intersect(rect));
        let radius = if vintage { 3.0 } else { rect.height() * 0.5 };
        let cr = CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8);
        if glass {
            let top = with_alpha(
                mix(
                    bg,
                    Color32::WHITE,
                    if self.theme.dark { 0.14 } else { 0.24 },
                ),
                bg.a(),
            );
            paint_rounded_gradient(&p, rect, radius, top, bg);
            paint_glass_rim(
                &p,
                rect,
                radius,
                self.theme,
                if active { 0.95 } else { 0.75 },
            );
        } else if vintage {
            if active {
                paint_rounded_gradient(
                    &p,
                    rect,
                    radius,
                    mix(bg, Color32::WHITE, 0.10),
                    mix(bg, self.theme.text, 0.06),
                );
            } else {
                let top = mix(
                    bg,
                    Color32::WHITE,
                    if self.theme.dark { 0.04 } else { 0.14 },
                );
                paint_rounded_gradient(&p, rect, radius, top, bg);
            }
        } else {
            p.rect_filled(rect, cr, bg);
        }
        if let Some(b) = border {
            p.rect_stroke(
                rect,
                cr,
                Stroke::new(if vintage { 1.0_f32 } else { 1.0_f32 }, b),
                StrokeKind::Inside,
            );
        }
        if vintage && active && !disabled {
            p.rect_stroke(
                rect.shrink(2.4),
                CornerRadius::same(1),
                Stroke::new(0.75_f32, with_alpha(self.theme.on_accent, 70)),
                StrokeKind::Inside,
            );
        }
        let icon = widget.str_prop("icon");
        let icon_size = 15.0;
        let gap = 6.0;
        let icon_w = if icon.is_some() { icon_size + gap } else { 0.0 };
        let text_w = ln.galley.as_ref().map(|g| g.size().x).unwrap_or(0.0);
        let mut x = rect.center().x - (icon_w + text_w) * 0.5;
        if let Some(name) = icon {
            let sq = Rect::from_center_size(
                Pos2::new(x + icon_size * 0.5, rect.center().y),
                Vec2::splat(icon_size),
            );
            paint_icon(&p, sq, name, fg);
            x += icon_w;
        }
        if let Some(g) = &ln.galley {
            let gs = g.size();
            let y = rect.center().y - gs.y * 0.5;
            p.galley_with_override_text_color(Pos2::new(x, y), g.clone(), fg);
        }
        if let Some(r) = resp {
            if hovered && has_cb {
                self.ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if r.clicked() && has_cb {
                self.call(widget.id, "onTap", &[], true);
            }
        }
    }
}

/// Return the ids of text-bearing widgets whose visible text contains
/// `query` (case-insensitive), in document order and capped at 500 matches.
pub fn find_widgets(root: &WidgetNode, query: &str) -> Vec<u64> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    fn text_of(node: &WidgetNode) -> Option<&str> {
        match node.tag.as_str() {
            "Text" | "Code" | "Link" | "Badge" | "Chip" => node.str_prop("text"),
            "Button" => node.str_prop("label"),
            "Checkbox" | "Switch" => node.str_prop("label"),
            "TextField" => node.str_prop("placeholder"),
            _ => None,
        }
    }
    fn walk(node: &WidgetNode, needle: &str, out: &mut Vec<u64>) {
        if out.len() >= 500 {
            return;
        }
        if let Some(text) = text_of(node) {
            if !text.is_empty() && text.to_lowercase().contains(needle) {
                out.push(node.id);
            }
        }
        for child in &node.children {
            walk(child, needle, out);
            if out.len() >= 500 {
                return;
            }
        }
    }
    let mut out = Vec::new();
    walk(root, &needle, &mut out);
    out
}

/// Scroll the nearest scroll container(s) so `widget_id` is visible near the
/// middle of the viewport. Uses the unscrolled layout geometry so nested
/// scroll regions remain consistent. Returns true when the widget exists.
pub fn reveal_widget(cache: &PageCache, state: &mut PageState, widget_id: u64) -> bool {
    #[derive(Clone)]
    struct ScrollCtx {
        id: u64,
        top: f32,
        view_h: f32,
        content_h: f32,
    }
    fn walk(
        node: &LayoutNode,
        parent_origin: Pos2,
        chain: &mut Vec<ScrollCtx>,
        target: u64,
        found: &mut Option<(f32, Vec<ScrollCtx>)>,
    ) -> bool {
        let abs_min = parent_origin + node.rect.min.to_vec2();
        if node.id == target {
            *found = Some((abs_min.y, chain.clone()));
            return true;
        }
        if let Some(content_h) = node.scroll_content {
            if let Some(inner) = node.children.first() {
                let inner_origin = abs_min + inner.rect.min.to_vec2();
                chain.push(ScrollCtx {
                    id: node.id,
                    top: abs_min.y,
                    view_h: node.rect.height(),
                    content_h,
                });
                let hit = if inner.id == target {
                    *found = Some((inner_origin.y, chain.clone()));
                    true
                } else {
                    inner
                        .children
                        .iter()
                        .any(|c| walk(c, inner_origin, chain, target, found))
                };
                if hit {
                    return true;
                }
                chain.pop();
            }
            return false;
        }
        node.children
            .iter()
            .any(|c| walk(c, abs_min, chain, target, found))
    }
    let mut chain = Vec::new();
    let mut found = None;
    if !walk(
        &cache.layout.root,
        Pos2::ZERO,
        &mut chain,
        widget_id,
        &mut found,
    ) {
        return false;
    }
    if let Some((target_y, contexts)) = found {
        for ctx in contexts {
            let max_scroll = (ctx.content_h - ctx.view_h).max(0.0);
            let desired = target_y - ctx.top - ctx.view_h * 0.42;
            let off = desired.clamp(0.0, max_scroll);
            state.scroll.insert(ctx.id, off);
        }
    }
    true
}

/// Mask the four corners of `rect` outside a rounded rectangle, painting
/// each with its own corner color (order: top-left, top-right, bottom-right,
/// bottom-left). Used to give gradients and page backgrounds crisp rounded
/// corners without a blur/clip mask.
pub fn mask_rounded_corners(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    colors: [Color32; 4],
) {
    let r = radius.clamp(0.0, rect.width().min(rect.height()) * 0.5);
    if r <= 0.5 || rect.width() <= 1.0 || rect.height() <= 1.0 {
        return;
    }
    let corners = [
        (
            rect.left_top(),
            Pos2::new(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
            colors[0],
        ),
        (
            rect.right_top(),
            Pos2::new(rect.right() - r, rect.top() + r),
            1.5 * std::f32::consts::PI,
            colors[1],
        ),
        (
            rect.right_bottom(),
            Pos2::new(rect.right() - r, rect.bottom() - r),
            0.0,
            colors[2],
        ),
        (
            rect.left_bottom(),
            Pos2::new(rect.left() + r, rect.bottom() - r),
            0.5 * std::f32::consts::PI,
            colors[3],
        ),
    ];
    let segs = 7usize;
    for (corner, center, start_angle, color) in corners {
        let mut prev = Pos2::new(
            center.x + r * start_angle.cos(),
            center.y + r * start_angle.sin(),
        );
        for i in 1..=segs {
            let a = start_angle + (i as f32 / segs as f32) * std::f32::consts::FRAC_PI_2;
            let next = Pos2::new(center.x + r * a.cos(), center.y + r * a.sin());
            painter.add(Shape::convex_polygon(
                vec![corner, prev, next],
                color,
                Stroke::NONE,
            ));
            prev = next;
        }
    }
}

pub fn mask_rounded_corners_solid(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    color: Color32,
) {
    mask_rounded_corners(painter, rect, radius, [color; 4]);
}

#[cfg(test)]
mod find_tests {
    use super::*;
    use aura_aui::widget::PropValue;
    use std::collections::BTreeMap;

    fn node(
        id: u64,
        tag: &str,
        props: Vec<(&str, PropValue)>,
        children: Vec<WidgetNode>,
    ) -> WidgetNode {
        WidgetNode {
            id,
            tag: tag.into(),
            key: None,
            props: props
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect::<BTreeMap<_, _>>(),
            children,
        }
    }

    #[test]
    fn find_widgets_matches_text_bearing_widgets_in_order() {
        let tree = node(
            1,
            "Page",
            vec![],
            vec![
                node(
                    2,
                    "Text",
                    vec![("text", PropValue::Str("Hello Sakura".into()))],
                    vec![],
                ),
                node(
                    3,
                    "Column",
                    vec![],
                    vec![
                        node(
                            4,
                            "Button",
                            vec![("label", PropValue::Str("Open settings".into()))],
                            vec![],
                        ),
                        node(
                            5,
                            "Text",
                            vec![("text", PropValue::Str("another line".into()))],
                            vec![],
                        ),
                        node(
                            6,
                            "Chip",
                            vec![("text", PropValue::Str("SAKURA mood".into()))],
                            vec![],
                        ),
                    ],
                ),
                node(
                    7,
                    "TextField",
                    vec![("placeholder", PropValue::Str("Search sakura".into()))],
                    vec![],
                ),
            ],
        );
        assert_eq!(find_widgets(&tree, "sakura"), vec![2, 6, 7]);
        assert_eq!(find_widgets(&tree, "OPEN SETTINGS"), vec![4]);
        assert_eq!(find_widgets(&tree, "missing"), Vec::<u64>::new());
        assert!(find_widgets(&tree, "   ").is_empty());
    }

    #[test]
    fn reveal_widget_scrolls_the_containing_viewport_and_handles_edges() {
        use crate::layout::{LayoutNode, LayoutTree};
        let mk = |id: u64, y: f32, h: f32| LayoutNode {
            id,
            rect: Rect::from_min_size(Pos2::new(0.0, y), Vec2::new(400.0, h)),
            children: Vec::new(),
            galley: None,
            image_key: None,
            scroll_content: None,
        };
        // A 300px viewport holding 1000px of content, with target widget at y=700.
        let inner = LayoutNode {
            id: 2,
            rect: Rect::from_min_size(Pos2::new(0.0, 10.0), Vec2::new(400.0, 1000.0)),
            children: vec![mk(42, 690.0, 40.0)],
            galley: None,
            image_key: None,
            scroll_content: None,
        };
        let root = LayoutNode {
            id: 1,
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0)),
            children: vec![inner],
            galley: None,
            image_key: None,
            scroll_content: Some(1020.0),
        };
        let tree = WidgetNode {
            id: 1,
            tag: "Page".into(),
            key: None,
            props: BTreeMap::new(),
            children: Vec::new(),
        };
        let cache = PageCache {
            tab_id: 1,
            epoch: 1,
            dark: false,
            style: UiStyle::Material,
            region: RegionStyle::Classic,
            images_version: 0,
            viewport: Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0)),
            tree,
            layout: LayoutTree {
                root,
                animated: false,
            },
        };
        let mut state = PageState::default();
        assert!(reveal_widget(&cache, &mut state, 42));
        let off = *state.scroll.get(&1).expect("scroll offset stored");
        let max = 1020.0 - 300.0;
        // Target absolute y = 10 + 690 = 700; desired = 700 - 300*0.42 = 574.
        assert!((off - 574.0).abs() < 0.01, "offset was {off}");
        assert!(off >= 0.0 && off <= max);
        // Unknown widget is reported without touching scroll state.
        let mut untouched = PageState::default();
        assert!(!reveal_widget(&cache, &mut untouched, 99));
        assert!(untouched.scroll.is_empty());
    }
}

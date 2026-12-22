//! Flutter-style layout engine for AuraUI.
//!
//! Every layout is computed once per (tree, viewport, theme, image) change
//! and cached by the shell. Coordinates are relative to the parent widget;
//! the painter walks the widget tree and layout tree in lockstep.
//!
//! The model is deliberately close to Flutter's constraint system:
//! - Parents pass `Constraints` (min/max width/height).
//! - Widgets choose a size inside those constraints and position children.
//! - `width: fill` / `height: fill` expand to the available maximum.
//! - `Expanded` / `Spacer` share remaining main-axis space in `Row`/`Column`.
//! - `Page` and `Scroll` scroll vertically; text wraps at the available width.

use crate::fonts::*;
use crate::theme::LayoutTheme;
use aura_aui::widget::{Length, WidgetNode};
use egui::text::LayoutJob;
use egui::{Align, Color32, FontFamily, FontId, Galley, Pos2, Rect, Vec2};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct ImageInfo {
    pub key: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

pub type ImageLookup<'a> = &'a mut dyn FnMut(&str) -> ImageInfo;

#[derive(Clone, Debug)]
pub struct LayoutNode {
    pub id: u64,
    /// Rectangle relative to the parent's border-box origin.
    pub rect: Rect,
    pub children: Vec<LayoutNode>,
    pub galley: Option<Arc<Galley>>,
    pub image_key: Option<String>,
    /// Present on `Page` (when scrolling) and `Scroll`: total height of the
    /// scrollable children coordinate space. `rect.height()` is the viewport.
    pub scroll_content: Option<f32>,
}

impl LayoutNode {
    fn new(id: u64, size: Vec2) -> Self {
        LayoutNode {
            id,
            rect: Rect::from_min_size(Pos2::ZERO, size),
            children: Vec::new(),
            galley: None,
            image_key: None,
            scroll_content: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct LayoutTree {
    pub root: LayoutNode,
    /// True when the tree contains an animated widget (e.g. Spinner).
    pub animated: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Constraints {
    pub min_w: f32,
    pub max_w: f32,
    pub min_h: f32,
    pub max_h: f32,
}

impl Constraints {
    pub fn tight(w: f32, h: f32) -> Self {
        Constraints {
            min_w: w,
            max_w: w,
            min_h: h,
            max_h: h,
        }
    }
    pub fn loose(max_w: f32, max_h: f32) -> Self {
        Constraints {
            min_w: 0.0,
            max_w: max_w.max(0.0),
            min_h: 0.0,
            max_h: max_h.max(0.0),
        }
    }
}

fn clamp_dim(v: f32, min: f32, max: f32) -> f32 {
    let v = if v.is_finite() { v } else { 0.0 };
    let min = if min.is_finite() { min.max(0.0) } else { 0.0 };
    let max = if max.is_finite() {
        max.max(0.0)
    } else {
        f32::INFINITY
    };
    v.max(min).min(max.max(min))
}

fn constrain(c: &Constraints, size: Vec2) -> Vec2 {
    Vec2::new(
        clamp_dim(size.x, c.min_w, c.max_w),
        clamp_dim(size.y, c.min_h, c.max_h),
    )
}

/// Resolve the forced size along one axis: an incoming tight constraint
/// wins; otherwise explicit pixel / fill / stretch requests apply.
fn forced_axis(min: f32, max: f32, len: Length, stretch: bool) -> Option<f32> {
    if max.is_finite() && (max - min).abs() <= 0.01 {
        return Some(clamp_dim(min, min, max));
    }
    match len {
        Length::Px(v) => Some(clamp_dim(v, min, max)),
        Length::Fill if max.is_finite() => Some(max),
        _ if stretch && max.is_finite() => Some(max),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AlignH {
    Start,
    Center,
    End,
    Stretch,
}

impl AlignH {
    fn from_str(s: Option<&str>) -> Self {
        match s {
            Some("center") => AlignH::Center,
            Some("end") => AlignH::End,
            Some("stretch") => AlignH::Stretch,
            _ => AlignH::Start,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Justify {
    Start,
    Center,
    End,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

impl Justify {
    fn from_str(s: Option<&str>) -> Self {
        match s {
            Some("center") => Justify::Center,
            Some("end") => Justify::End,
            Some("spaceBetween") => Justify::SpaceBetween,
            Some("spaceAround") => Justify::SpaceAround,
            Some("spaceEvenly") => Justify::SpaceEvenly,
            _ => Justify::Start,
        }
    }
    /// Returns `(start_offset, extra_space_between_children)`.
    fn distribute(self, extra: f32, n: usize) -> (f32, f32) {
        let extra = extra.max(0.0);
        match self {
            Justify::Start => (0.0, 0.0),
            Justify::Center => (extra * 0.5, 0.0),
            Justify::End => (extra, 0.0),
            Justify::SpaceBetween => (0.0, if n > 1 { extra / (n as f32 - 1.0) } else { 0.0 }),
            Justify::SpaceAround => {
                if n > 0 {
                    let g = extra / n as f32;
                    (g * 0.5, g)
                } else {
                    (0.0, 0.0)
                }
            }
            Justify::SpaceEvenly => {
                let g = extra / (n as f32 + 1.0);
                (g, g)
            }
        }
    }
}

#[derive(Clone, Copy)]
struct LinearOpts {
    padding: f32,
    gap: f32,
    align: AlignH,
    justify: Justify,
    width: Length,
    height: Length,
}

struct LayoutEnv<'a> {
    ctx: &'a egui::Context,
    theme: &'a LayoutTheme,
    image_lookup: ImageLookup<'a>,
    depth_guard: usize,
    animated: bool,
}

/// Font family for an AuraUI `family` + numeric weight (default style).
pub fn font_family(family: &str, weight: f32, italic: bool) -> FontFamily {
    font_family_for(
        aura_aui::theme::UiStyle::Material,
        aura_aui::theme::RegionStyle::Classic,
        family,
        weight,
        italic,
    )
}

/// Font family for an AuraUI `family` + weight under a regional aesthetic.
/// The British region uses classical Liberation Serif for display/serif text;
/// other regions use Instrument Serif for `serif` and Plus Jakarta Sans for
/// sans text.
pub fn font_family_for(
    style: aura_aui::theme::UiStyle,
    region: aura_aui::theme::RegionStyle,
    family: &str,
    weight: f32,
    italic: bool,
) -> FontFamily {
    if style == aura_aui::theme::UiStyle::Vintage {
        match family {
            "serif" => {
                let name = if italic {
                    SERIF_VINTAGE_ITALIC
                } else if weight >= 700.0 {
                    SERIF_VINTAGE_BOLD
                } else {
                    SERIF_VINTAGE
                };
                return FontFamily::Name(name.into());
            }
            "caps" => {
                let name = if weight >= 700.0 { CAPS_BOLD } else { CAPS };
                return FontFamily::Name(name.into());
            }
            "mono" => return FontFamily::Name(MONO.into()),
            _ => {}
        }
    }
    match family {
        "serif" => {
            let name = match region {
                aura_aui::theme::RegionStyle::British => {
                    if italic {
                        SERIF_BRITISH_ITALIC
                    } else if weight >= 600.0 {
                        SERIF_BRITISH_BOLD
                    } else {
                        SERIF_BRITISH
                    }
                }
                _ => {
                    if italic {
                        SERIF_ITALIC
                    } else {
                        SERIF
                    }
                }
            };
            FontFamily::Name(name.into())
        }
        "caps" => FontFamily::Name(SERIF.into()),
        "mono" => FontFamily::Name(MONO.into()),
        _ => {
            let name = if weight >= 750.0 {
                SANS_800
            } else if weight >= 650.0 {
                SANS_700
            } else if weight >= 550.0 {
                SANS_600
            } else if weight >= 450.0 {
                SANS_500
            } else {
                SANS_400
            };
            FontFamily::Name(name.into())
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn make_galley(
    env: &LayoutEnv,
    text: &str,
    font: FontId,
    color: Color32,
    wrap_width: f32,
    max_rows: usize,
    halign: Align,
    line_height: Option<f32>,
    letter_spacing: f32,
) -> Arc<Galley> {
    let mut job = LayoutJob::simple(text.to_string(), font, color, wrap_width);
    job.wrap.max_rows = max_rows;
    job.wrap.break_anywhere = max_rows == 1;
    job.wrap.overflow_character = Some('…');
    job.halign = halign;
    if let Some(section) = job.sections.first_mut() {
        section.format.line_height = line_height;
        section.format.extra_letter_spacing = letter_spacing;
    }
    env.ctx.fonts(|f| f.layout_job(job))
}

fn num(node: &WidgetNode, name: &str, default: f32) -> f32 {
    node.num_prop(name).map(|v| v as f32).unwrap_or(default)
}

fn color_or(node: &WidgetNode, name: &str, default: Color32) -> Color32 {
    node.color_prop(name)
        .map(crate::theme::c32)
        .unwrap_or(default)
}

fn is_flex_child(child: &WidgetNode) -> Option<f32> {
    if matches!(child.tag.as_str(), "Expanded" | "Spacer") {
        Some(child.num_prop("flex").unwrap_or(1.0).clamp(0.0, 1000.0) as f32)
    } else {
        None
    }
}

/// Compute layout for a full page. `tree` must be the validated `Page` root.
pub fn layout_page(
    ctx: &egui::Context,
    theme: &LayoutTheme,
    tree: &WidgetNode,
    viewport: Vec2,
    image_lookup: ImageLookup,
) -> LayoutTree {
    let mut env = LayoutEnv {
        ctx,
        theme,
        image_lookup,
        depth_guard: 0,
        animated: false,
    };
    let vw = viewport.x.max(1.0);
    let vh = viewport.y.max(1.0);
    let root = layout_node(&mut env, tree, Constraints::tight(vw, vh), 0);
    LayoutTree {
        root,
        animated: env.animated,
    }
}

fn layout_node(env: &mut LayoutEnv, node: &WidgetNode, c: Constraints, depth: usize) -> LayoutNode {
    if depth > 72 || env.depth_guard > 12_000 {
        return LayoutNode::new(node.id, constrain(&c, Vec2::ZERO));
    }
    env.depth_guard += 1;
    let out = match node.tag.as_str() {
        "Page" => layout_page_root(env, node, c, depth),
        "Column" => {
            let opts = LinearOpts {
                padding: num(node, "padding", 0.0),
                gap: num(node, "gap", 0.0),
                align: AlignH::from_str(node.str_prop("align")),
                justify: Justify::from_str(node.str_prop("justify")),
                width: node.length_prop("width"),
                height: node.length_prop("height"),
            };
            layout_column_children(env, node.id, &node.children, opts, c, depth)
        }
        "Row" => {
            let opts = LinearOpts {
                padding: num(node, "padding", 0.0),
                gap: num(node, "gap", 0.0),
                align: AlignH::from_str(node.str_prop("align")),
                justify: Justify::from_str(node.str_prop("justify")),
                width: node.length_prop("width"),
                height: node.length_prop("height"),
            };
            layout_row_children(env, node.id, &node.children, opts, c, depth)
        }
        "Card" => {
            let opts = LinearOpts {
                padding: num(node, "padding", 20.0),
                gap: num(node, "gap", 0.0),
                align: AlignH::from_str(node.str_prop("align")),
                justify: Justify::from_str(node.str_prop("justify")),
                width: node.length_prop("width"),
                height: node.length_prop("height"),
            };
            layout_column_children(env, node.id, &node.children, opts, c, depth)
        }
        "Stack" => layout_stack(env, node, c, depth),
        "Wrap" => layout_wrap(env, node, c, depth),
        "Center" => layout_center(env, node, c, depth),
        "SizedBox" => layout_sized_box(env, node, c, depth),
        "Expanded" => layout_expanded(env, node, c, depth),
        "Positioned" => layout_expanded(env, node, c, depth),
        "Spacer" => LayoutNode::new(node.id, constrain(&c, Vec2::ZERO)),
        "Scroll" => layout_scroll(env, node, c, depth),
        "Text" => layout_text(env, node, c),
        "Link" => layout_link(env, node, c),
        "Code" => layout_code(env, node, c),
        "Divider" => layout_divider(env, node, c),
        "Icon" => layout_icon(env, node, c),
        "Image" => layout_image(env, node, c),
        "Button" => layout_button(env, node, c),
        "IconButton" => layout_icon_button(env, node, c),
        "TextField" => layout_text_field(env, node, c),
        "Checkbox" => layout_toggle(env, node, c, ToggleKind::Checkbox),
        "Switch" => layout_toggle(env, node, c, ToggleKind::Switch),
        "Spinner" => {
            env.animated = true;
            let s = clamp_dim(num(node, "size", 22.0), 4.0, 400.0);
            LayoutNode::new(node.id, constrain(&c, Vec2::new(s, s)))
        }
        "ProgressBar" => layout_progress(env, node, c),
        "Badge" => layout_pill(env, node, c, PillKind::Badge),
        "Chip" => layout_pill(env, node, c, PillKind::Chip),
        _ => LayoutNode::new(node.id, constrain(&c, Vec2::ZERO)),
    };
    env.depth_guard -= 1;
    out
}

// ---------------------------------------------------------------------------
// Pages & scrolling
// ---------------------------------------------------------------------------

fn layout_page_root(
    env: &mut LayoutEnv,
    node: &WidgetNode,
    c: Constraints,
    depth: usize,
) -> LayoutNode {
    let vw = c.max_w.max(1.0);
    let vh = c.max_h;
    let max_width = num(node, "maxWidth", 960.0).clamp(200.0, 4000.0);
    let padding = num(node, "padding", 36.0).clamp(0.0, 400.0);
    let gap = num(node, "gap", 24.0).clamp(0.0, 200.0);
    let scroll = node.bool_prop("scroll", true);
    let center_children = node.str_prop("align") == Some("center");
    let content_max = vw.min(max_width);
    let inner_w = (content_max - 2.0 * padding).max(0.0);
    let inner_x = (vw - content_max) * 0.5 + padding;
    let avail_h = if vh.is_finite() { vh } else { 0.0 };
    let inner_h = (avail_h - 2.0 * padding).max(0.0);

    let inner_id = node.id.rotate_left(13) ^ 0x9e37_79b9_7f4a_7c15;
    let opts = LinearOpts {
        padding: 0.0,
        gap,
        align: if center_children {
            AlignH::Center
        } else {
            AlignH::Start
        },
        justify: Justify::Start,
        width: Length::Auto,
        height: Length::Auto,
    };
    let inner_c = if scroll {
        Constraints {
            min_w: inner_w,
            max_w: inner_w,
            min_h: 0.0,
            max_h: f32::INFINITY,
        }
    } else {
        Constraints {
            min_w: inner_w,
            max_w: inner_w,
            min_h: inner_h,
            max_h: inner_h,
        }
    };
    let mut inner = layout_column_children(env, inner_id, &node.children, opts, inner_c, depth + 1);
    let content_h = inner.rect.height();
    inner.rect = inner.rect.translate(Vec2::new(inner_x, padding));

    let mut root = LayoutNode::new(node.id, Vec2::new(vw, avail_h));
    root.children.push(inner);
    if scroll {
        root.scroll_content = Some((content_h + 2.0 * padding).max(avail_h));
    }
    root
}

fn layout_scroll(
    env: &mut LayoutEnv,
    node: &WidgetNode,
    c: Constraints,
    depth: usize,
) -> LayoutNode {
    let pad = num(node, "padding", 0.0);
    let gap = num(node, "gap", 0.0);
    let fw = forced_axis(c.min_w, c.max_w, node.length_prop("width"), false).or_else(|| {
        if c.max_w.is_finite() {
            Some(c.max_w)
        } else {
            None
        }
    });
    let fh = forced_axis(c.min_h, c.max_h, node.length_prop("height"), false).or_else(|| {
        if c.max_h.is_finite() {
            Some(c.max_h)
        } else {
            None
        }
    });
    let inner_w = fw.map(|w| (w - 2.0 * pad).max(0.0));
    let inner_id = node.id.rotate_left(11) ^ 0x517c_c1b7_2722_0a95;
    let opts = LinearOpts {
        padding: 0.0,
        gap,
        align: AlignH::Start,
        justify: Justify::Start,
        width: Length::Auto,
        height: Length::Auto,
    };
    let inner_c = match inner_w {
        Some(w) => Constraints {
            min_w: w,
            max_w: w,
            min_h: 0.0,
            max_h: f32::INFINITY,
        },
        None => Constraints {
            min_w: 0.0,
            max_w: c.max_w - 2.0 * pad,
            min_h: 0.0,
            max_h: f32::INFINITY,
        },
    };
    let mut inner = layout_column_children(env, inner_id, &node.children, opts, inner_c, depth + 1);
    let content_h = inner.rect.height();
    inner.rect = inner.rect.translate(Vec2::new(pad, pad));
    let own_w = fw.unwrap_or_else(|| clamp_dim(inner.rect.width() + 2.0 * pad, c.min_w, c.max_w));
    let own_h = fh.unwrap_or_else(|| clamp_dim(content_h + 2.0 * pad, c.min_h, c.max_h));
    let mut out = LayoutNode::new(node.id, Vec2::new(own_w, own_h));
    out.children.push(inner);
    out.scroll_content = Some((content_h + 2.0 * pad).max(own_h));
    out
}

// ---------------------------------------------------------------------------
// Row / Column / Card
// ---------------------------------------------------------------------------

fn layout_column_children(
    env: &mut LayoutEnv,
    id: u64,
    children: &[WidgetNode],
    opts: LinearOpts,
    c: Constraints,
    depth: usize,
) -> LayoutNode {
    let pad = opts.padding.max(0.0);
    let gap = opts.gap.max(0.0);
    let stretch = opts.align == AlignH::Stretch;
    let fw = forced_axis(c.min_w, c.max_w, opts.width, stretch);
    let fh = forced_axis(c.min_h, c.max_h, opts.height, false);
    let inner_w_known = fw.map(|w| (w - 2.0 * pad).max(0.0));
    let inner_h_known = fh.map(|h| (h - 2.0 * pad).max(0.0));
    let inner_max_w = if let Some(w) = inner_w_known {
        w
    } else if c.max_w.is_finite() {
        (c.max_w - 2.0 * pad).max(0.0)
    } else {
        f32::INFINITY
    };
    let n = children.len();
    let gap_total = if n > 1 { gap * (n as f32 - 1.0) } else { 0.0 };
    let (cw_min, cw_max) = match (stretch, inner_w_known) {
        (true, Some(w)) => (w, w),
        _ => (0.0, inner_max_w.max(0.0)),
    };
    let total_flex: f32 = children.iter().filter_map(is_flex_child).sum();
    let do_flex = total_flex > 0.0 && inner_h_known.is_some();

    let mut laid: Vec<Option<LayoutNode>> = (0..n).map(|_| None).collect();
    let mut nonflex_h = 0.0f32;
    for (i, child) in children.iter().enumerate() {
        if do_flex && is_flex_child(child).is_some() {
            continue;
        }
        let cc = Constraints {
            min_w: cw_min,
            max_w: cw_max,
            min_h: 0.0,
            max_h: f32::INFINITY,
        };
        let laid_child = layout_node(env, child, cc, depth + 1);
        nonflex_h += laid_child.rect.height();
        laid[i] = Some(laid_child);
    }
    if do_flex {
        let ih = inner_h_known.unwrap_or(0.0);
        let remaining = (ih - gap_total - nonflex_h).max(0.0);
        for (i, child) in children.iter().enumerate() {
            if laid[i].is_some() {
                continue;
            }
            let flex = is_flex_child(child).unwrap_or(0.0);
            let share = remaining * (flex / total_flex);
            let cc = Constraints {
                min_w: cw_min,
                max_w: cw_max,
                min_h: share,
                max_h: share,
            };
            laid[i] = Some(layout_node(env, child, cc, depth + 1));
        }
    }
    let laid: Vec<LayoutNode> = laid
        .into_iter()
        .enumerate()
        .map(|(i, x)| x.unwrap_or_else(|| LayoutNode::new(children[i].id, Vec2::ZERO)))
        .collect();
    let content_w = laid.iter().map(|c| c.rect.width()).fold(0.0f32, f32::max);
    let content_h: f32 = laid.iter().map(|c| c.rect.height()).sum::<f32>() + gap_total;
    let own_w = fw.unwrap_or_else(|| clamp_dim(content_w + 2.0 * pad, c.min_w, c.max_w));
    let own_h = fh.unwrap_or_else(|| clamp_dim(content_h + 2.0 * pad, c.min_h, c.max_h));
    let inner_w = (own_w - 2.0 * pad).max(0.0);
    let inner_h = (own_h - 2.0 * pad).max(0.0);
    let extra = (inner_h - content_h).max(0.0);
    let (start_off, extra_gap) = opts.justify.distribute(extra, n);
    let mut y = pad + start_off;
    let mut out = LayoutNode::new(id, Vec2::new(own_w, own_h));
    for mut child in laid {
        let cw = child.rect.width();
        let ch = child.rect.height();
        let x = match opts.align {
            AlignH::Center => pad + ((inner_w - cw) * 0.5).max(0.0),
            AlignH::End => pad + (inner_w - cw).max(0.0),
            _ => pad,
        };
        child.rect = child.rect.translate(Vec2::new(x, y));
        y += ch + gap + extra_gap;
        out.children.push(child);
    }
    out
}

fn layout_row_children(
    env: &mut LayoutEnv,
    id: u64,
    children: &[WidgetNode],
    opts: LinearOpts,
    c: Constraints,
    depth: usize,
) -> LayoutNode {
    let pad = opts.padding.max(0.0);
    let gap = opts.gap.max(0.0);
    let stretch = opts.align == AlignH::Stretch;
    let fw = forced_axis(c.min_w, c.max_w, opts.width, false);
    let fh = forced_axis(c.min_h, c.max_h, opts.height, stretch);
    let inner_w_known = fw.map(|w| (w - 2.0 * pad).max(0.0));
    let inner_h_known = fh.map(|h| (h - 2.0 * pad).max(0.0));
    let inner_max_w = if let Some(w) = inner_w_known {
        w
    } else if c.max_w.is_finite() {
        (c.max_w - 2.0 * pad).max(0.0)
    } else {
        f32::INFINITY
    };
    let inner_max_h = if let Some(h) = inner_h_known {
        h
    } else if c.max_h.is_finite() {
        (c.max_h - 2.0 * pad).max(0.0)
    } else {
        f32::INFINITY
    };
    let (ch_min, ch_max) = match (stretch, inner_h_known) {
        (true, Some(h)) => (h, h),
        _ => (0.0, inner_max_h.max(0.0)),
    };
    let n = children.len();
    let gap_total = if n > 1 { gap * (n as f32 - 1.0) } else { 0.0 };
    let total_flex: f32 = children.iter().filter_map(is_flex_child).sum();
    let do_flex = total_flex > 0.0 && inner_w_known.is_some();

    let mut laid: Vec<Option<LayoutNode>> = (0..n).map(|_| None).collect();
    let mut nonflex_w = 0.0f32;
    for (i, child) in children.iter().enumerate() {
        if do_flex && is_flex_child(child).is_some() {
            continue;
        }
        let cc = Constraints {
            min_w: 0.0,
            max_w: inner_max_w.max(0.0),
            min_h: ch_min,
            max_h: ch_max,
        };
        let laid_child = layout_node(env, child, cc, depth + 1);
        nonflex_w += laid_child.rect.width();
        laid[i] = Some(laid_child);
    }
    if do_flex {
        let iw = inner_w_known.unwrap_or(0.0);
        let remaining = (iw - gap_total - nonflex_w).max(0.0);
        for (i, child) in children.iter().enumerate() {
            if laid[i].is_some() {
                continue;
            }
            let flex = is_flex_child(child).unwrap_or(0.0);
            let share = remaining * (flex / total_flex);
            let cc = Constraints {
                min_w: share,
                max_w: share,
                min_h: ch_min,
                max_h: ch_max,
            };
            laid[i] = Some(layout_node(env, child, cc, depth + 1));
        }
    }
    let laid: Vec<LayoutNode> = laid
        .into_iter()
        .enumerate()
        .map(|(i, x)| x.unwrap_or_else(|| LayoutNode::new(children[i].id, Vec2::ZERO)))
        .collect();
    let content_w: f32 = laid.iter().map(|c| c.rect.width()).sum::<f32>() + gap_total;
    let content_h = laid.iter().map(|c| c.rect.height()).fold(0.0f32, f32::max);
    let own_w = fw.unwrap_or_else(|| clamp_dim(content_w + 2.0 * pad, c.min_w, c.max_w));
    let own_h = fh.unwrap_or_else(|| clamp_dim(content_h + 2.0 * pad, c.min_h, c.max_h));
    let inner_w = (own_w - 2.0 * pad).max(0.0);
    let inner_h = (own_h - 2.0 * pad).max(0.0);
    let extra = (inner_w - content_w).max(0.0);
    let (start_off, extra_gap) = opts.justify.distribute(extra, n);
    let mut x = pad + start_off;
    let mut out = LayoutNode::new(id, Vec2::new(own_w, own_h));
    for mut child in laid {
        let cw = child.rect.width();
        let ch = child.rect.height();
        let y = match opts.align {
            AlignH::Center => pad + ((inner_h - ch) * 0.5).max(0.0),
            AlignH::End => pad + (inner_h - ch).max(0.0),
            _ => pad,
        };
        child.rect = child.rect.translate(Vec2::new(x, y));
        x += cw + gap + extra_gap;
        out.children.push(child);
    }
    out
}

// ---------------------------------------------------------------------------
// Stack / Wrap / Center / SizedBox / Expanded
// ---------------------------------------------------------------------------

fn stack_align(s: &str) -> (f32, f32) {
    match s {
        "topCenter" => (0.5, 0.0),
        "topEnd" => (1.0, 0.0),
        "centerStart" => (0.0, 0.5),
        "center" => (0.5, 0.5),
        "centerEnd" => (1.0, 0.5),
        "bottomStart" => (0.0, 1.0),
        "bottomCenter" => (0.5, 1.0),
        "bottomEnd" => (1.0, 1.0),
        _ => (0.0, 0.0),
    }
}

fn layout_stack(
    env: &mut LayoutEnv,
    node: &WidgetNode,
    c: Constraints,
    depth: usize,
) -> LayoutNode {
    let pad = num(node, "padding", 0.0).max(0.0);
    let (ax, ay) = stack_align(node.str_prop("align").unwrap_or("topStart"));
    let fw = forced_axis(c.min_w, c.max_w, node.length_prop("width"), false);
    let fh = forced_axis(c.min_h, c.max_h, node.length_prop("height"), false);
    let inner_known_w = fw.map(|w| (w - 2.0 * pad).max(0.0));
    let inner_known_h = fh.map(|h| (h - 2.0 * pad).max(0.0));
    let max_child_w = if let Some(w) = inner_known_w {
        w
    } else if c.max_w.is_finite() {
        (c.max_w - 2.0 * pad).max(0.0)
    } else {
        f32::INFINITY
    };
    let max_child_h = if let Some(h) = inner_known_h {
        h
    } else if c.max_h.is_finite() {
        (c.max_h - 2.0 * pad).max(0.0)
    } else {
        f32::INFINITY
    };
    let n = node.children.len();
    let mut laid: Vec<Option<LayoutNode>> = (0..n).map(|_| None).collect();
    let mut np_w = 0.0f32;
    let mut np_h = 0.0f32;
    for (i, child) in node.children.iter().enumerate() {
        if child.tag == "Positioned" {
            continue;
        }
        let l = layout_node(
            env,
            child,
            Constraints::loose(max_child_w, max_child_h),
            depth + 1,
        );
        np_w = np_w.max(l.rect.width());
        np_h = np_h.max(l.rect.height());
        laid[i] = Some(l);
    }
    let own_w = fw.unwrap_or_else(|| clamp_dim(np_w + 2.0 * pad, c.min_w, c.max_w));
    let own_h = fh.unwrap_or_else(|| clamp_dim(np_h + 2.0 * pad, c.min_h, c.max_h));
    let inner_w = (own_w - 2.0 * pad).max(0.0);
    let inner_h = (own_h - 2.0 * pad).max(0.0);
    let mut out = LayoutNode::new(node.id, Vec2::new(own_w, own_h));
    for (i, child) in node.children.iter().enumerate() {
        if child.tag != "Positioned" {
            let Some(mut l) = laid[i].take() else {
                continue;
            };
            let x = pad + ((inner_w - l.rect.width()) * ax).max(0.0);
            let y = pad + ((inner_h - l.rect.height()) * ay).max(0.0);
            l.rect = l.rect.translate(Vec2::new(x, y));
            out.children.push(l);
            continue;
        }
        let left = child.num_prop("left").map(|v| v as f32);
        let top = child.num_prop("top").map(|v| v as f32);
        let right = child.num_prop("right").map(|v| v as f32);
        let bottom = child.num_prop("bottom").map(|v| v as f32);
        let wl = child.length_prop("width");
        let hl = child.length_prop("height");
        let (w_min, w_max, w_explicit) = match wl {
            Length::Px(w) => {
                let w = clamp_dim(w, 0.0, 1_000_000.0);
                (w, w, Some(w))
            }
            Length::Fill => {
                let w = (inner_w - left.unwrap_or(0.0) - right.unwrap_or(0.0)).max(0.0);
                (w, w, Some(w))
            }
            Length::Auto => {
                if let (Some(l), Some(r)) = (left, right) {
                    let w = (inner_w - l - r).max(0.0);
                    (w, w, Some(w))
                } else {
                    let cap = if inner_w > 0.0 { inner_w } else { max_child_w };
                    (0.0, cap, None)
                }
            }
        };
        let (h_min, h_max, h_explicit) = match hl {
            Length::Px(h) => {
                let h = clamp_dim(h, 0.0, 1_000_000.0);
                (h, h, Some(h))
            }
            Length::Fill => {
                let h = (inner_h - top.unwrap_or(0.0) - bottom.unwrap_or(0.0)).max(0.0);
                (h, h, Some(h))
            }
            Length::Auto => {
                if let (Some(t), Some(b)) = (top, bottom) {
                    let h = (inner_h - t - b).max(0.0);
                    (h, h, Some(h))
                } else {
                    let cap = if inner_h > 0.0 { inner_h } else { max_child_h };
                    (0.0, cap, None)
                }
            }
        };
        let cc = Constraints {
            min_w: w_min,
            max_w: w_max,
            min_h: h_min,
            max_h: h_max,
        };
        let inner = child
            .children
            .first()
            .map(|w| layout_node(env, w, cc, depth + 1));
        let (cw, ch) = match &inner {
            Some(l) => (l.rect.width(), l.rect.height()),
            None => (w_explicit.unwrap_or(0.0), h_explicit.unwrap_or(0.0)),
        };
        let x = if let Some(l) = left {
            pad + l
        } else if let Some(r) = right {
            pad + inner_w - r - cw
        } else {
            pad + ((inner_w - cw) * ax).max(0.0)
        };
        let y = if let Some(t) = top {
            pad + t
        } else if let Some(b) = bottom {
            pad + inner_h - b - ch
        } else {
            pad + ((inner_h - ch) * ay).max(0.0)
        };
        let mut pnode = LayoutNode::new(child.id, Vec2::new(cw, ch));
        if let Some(mut ic) = inner {
            ic.rect = ic.rect.translate(Vec2::new(-ic.rect.min.x, -ic.rect.min.y));
            pnode.children.push(ic);
        }
        pnode.rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(cw, ch));
        out.children.push(pnode);
    }
    out
}

fn layout_wrap(env: &mut LayoutEnv, node: &WidgetNode, c: Constraints, depth: usize) -> LayoutNode {
    let gap = num(node, "gap", 8.0).max(0.0);
    let run_gap = num(node, "runGap", 8.0).max(0.0);
    let align = AlignH::from_str(node.str_prop("align"));
    let fw = forced_axis(c.min_w, c.max_w, node.length_prop("width"), false);
    let fh = forced_axis(c.min_h, c.max_h, node.length_prop("height"), false);
    let avail = if let Some(w) = fw {
        w
    } else if c.max_w.is_finite() {
        c.max_w
    } else {
        f32::INFINITY
    };
    let n = node.children.len();
    let mut laid: Vec<LayoutNode> = Vec::with_capacity(n);
    for child in &node.children {
        let cc = Constraints {
            min_w: 0.0,
            max_w: avail,
            min_h: 0.0,
            max_h: f32::INFINITY,
        };
        laid.push(layout_node(env, child, cc, depth + 1));
    }
    // Greedy line breaking.
    struct Line {
        items: Vec<usize>,
        width: f32,
        height: f32,
    }
    let mut lines: Vec<Line> = Vec::new();
    let mut cur = Line {
        items: Vec::new(),
        width: 0.0,
        height: 0.0,
    };
    for (i, l) in laid.iter().enumerate() {
        let w = l.rect.width();
        let h = l.rect.height();
        let extra = if cur.items.is_empty() { w } else { gap + w };
        if !cur.items.is_empty() && avail.is_finite() && cur.width + extra > avail + 0.01 {
            lines.push(std::mem::replace(
                &mut cur,
                Line {
                    items: Vec::new(),
                    width: 0.0,
                    height: 0.0,
                },
            ));
            cur.items.push(i);
            cur.width = w;
            cur.height = h;
        } else {
            cur.width += extra;
            cur.height = cur.height.max(h);
            cur.items.push(i);
        }
    }
    if !cur.items.is_empty() {
        lines.push(cur);
    }
    let max_line_w = lines.iter().map(|l| l.width).fold(0.0f32, f32::max);
    let total_h: f32 = lines.iter().map(|l| l.height).sum::<f32>()
        + if lines.len() > 1 {
            run_gap * (lines.len() as f32 - 1.0)
        } else {
            0.0
        };
    let own_w = fw.unwrap_or_else(|| clamp_dim(max_line_w, c.min_w, c.max_w));
    let own_h = fh.unwrap_or_else(|| clamp_dim(total_h, c.min_h, c.max_h));
    let inner_w = own_w;
    let mut out = LayoutNode::new(node.id, Vec2::new(own_w, own_h));
    let mut child_nodes: Vec<Option<LayoutNode>> = laid.into_iter().map(Some).collect();
    let mut y = 0.0f32;
    for line in &lines {
        let x0 = match align {
            AlignH::Center => ((inner_w - line.width) * 0.5).max(0.0),
            AlignH::End => (inner_w - line.width).max(0.0),
            _ => 0.0,
        };
        let mut x = x0;
        for &i in &line.items {
            if let Some(mut l) = child_nodes[i].take() {
                l.rect = l.rect.translate(Vec2::new(x, y));
                x += l.rect.width() + gap;
                out.children.push(l);
            }
        }
        y += line.height + run_gap;
    }
    out
}

fn layout_center(
    env: &mut LayoutEnv,
    node: &WidgetNode,
    c: Constraints,
    depth: usize,
) -> LayoutNode {
    let fw = forced_axis(c.min_w, c.max_w, node.length_prop("width"), false);
    let fh = forced_axis(c.min_h, c.max_h, node.length_prop("height"), false);
    let avail_w = fw.unwrap_or(if c.max_w.is_finite() {
        c.max_w
    } else {
        f32::INFINITY
    });
    let avail_h = fh.unwrap_or(if c.max_h.is_finite() {
        c.max_h
    } else {
        f32::INFINITY
    });
    let mut out_child = None;
    let mut cw = 0.0f32;
    let mut ch = 0.0f32;
    if let Some(child) = node.children.first() {
        let l = layout_node(env, child, Constraints::loose(avail_w, avail_h), depth + 1);
        cw = l.rect.width();
        ch = l.rect.height();
        out_child = Some(l);
    }
    let own_w_target = fw.unwrap_or(if c.max_w.is_finite() { c.max_w } else { cw });
    let own_h_target = fh.unwrap_or(if c.max_h.is_finite() { c.max_h } else { ch });
    let size = constrain(&c, Vec2::new(own_w_target, own_h_target));
    let mut out = LayoutNode::new(node.id, size);
    if let Some(mut l) = out_child {
        let x = ((size.x - cw) * 0.5).max(0.0);
        let y = ((size.y - ch) * 0.5).max(0.0);
        l.rect = l.rect.translate(Vec2::new(x, y));
        out.children.push(l);
    }
    out
}

fn layout_sized_box(
    env: &mut LayoutEnv,
    node: &WidgetNode,
    c: Constraints,
    depth: usize,
) -> LayoutNode {
    let fw = forced_axis(c.min_w, c.max_w, node.length_prop("width"), false);
    let fh = forced_axis(c.min_h, c.max_h, node.length_prop("height"), false);
    let child_c = Constraints {
        min_w: fw.unwrap_or(0.0),
        max_w: fw.unwrap_or(c.max_w),
        min_h: fh.unwrap_or(0.0),
        max_h: fh.unwrap_or(c.max_h),
    };
    let mut out_child = None;
    let mut cw = 0.0f32;
    let mut ch = 0.0f32;
    if let Some(child) = node.children.first() {
        let l = layout_node(env, child, child_c, depth + 1);
        cw = l.rect.width();
        ch = l.rect.height();
        out_child = Some(l);
    }
    let size = constrain(&c, Vec2::new(fw.unwrap_or(cw), fh.unwrap_or(ch)));
    let mut out = LayoutNode::new(node.id, size);
    if let Some(mut l) = out_child {
        l.rect = l.rect.translate(Vec2::new(0.0, 0.0));
        out.children.push(l);
    }
    out
}

fn layout_expanded(
    env: &mut LayoutEnv,
    node: &WidgetNode,
    c: Constraints,
    depth: usize,
) -> LayoutNode {
    let mut out = LayoutNode::new(node.id, constrain(&c, Vec2::ZERO));
    if let Some(child) = node.children.first() {
        let mut l = layout_node(env, child, c, depth + 1);
        l.rect = l.rect.translate(Vec2::new(0.0, 0.0));
        let size = constrain(&c, l.rect.size());
        out.rect = Rect::from_min_size(Pos2::ZERO, size);
        out.children.push(l);
    }
    out
}

// ---------------------------------------------------------------------------
// Leaf widgets
// ---------------------------------------------------------------------------

fn layout_text(env: &mut LayoutEnv, node: &WidgetNode, c: Constraints) -> LayoutNode {
    let text = node.str_prop("text").unwrap_or("");
    let size = num(node, "size", 16.0).clamp(4.0, 400.0);
    let weight = num(node, "weight", 400.0);
    let family = node.str_prop("family").unwrap_or("sans");
    let italic = node.bool_prop("italic", false);
    let color = color_or(node, "color", env.theme.text);
    let align = match node.str_prop("align").unwrap_or("start") {
        "center" => Align::Center,
        "end" => Align::RIGHT,
        _ => Align::LEFT,
    };
    let line_height = num(node, "lineHeight", 1.35).clamp(0.8, 3.0) * size;
    let letter = num(node, "letterSpacing", 0.0);
    let max_rows = node
        .num_prop("maxLines")
        .map(|n| (n as usize).max(1))
        .unwrap_or(usize::MAX);
    let wrap_w = if c.max_w.is_finite() {
        c.max_w.max(1.0)
    } else {
        f32::INFINITY
    };
    let galley = make_galley(
        env,
        text,
        FontId::new(
            size,
            font_family_for(env.theme.style, env.theme.region, family, weight, italic),
        ),
        color,
        wrap_w,
        max_rows,
        align,
        Some(line_height),
        letter,
    );
    let gs = galley.size();
    let size_v = constrain(&c, gs);
    let mut out = LayoutNode::new(node.id, size_v);
    out.galley = Some(galley);
    out
}

fn layout_link(env: &mut LayoutEnv, node: &WidgetNode, c: Constraints) -> LayoutNode {
    let text = node.str_prop("text").unwrap_or("");
    let size = num(node, "size", 16.0).clamp(10.0, 60.0);
    let weight = num(node, "weight", 500.0);
    let color = color_or(node, "color", env.theme.accent);
    let wrap_w = if c.max_w.is_finite() {
        c.max_w.max(1.0)
    } else {
        f32::INFINITY
    };
    let galley = make_galley(
        env,
        text,
        FontId::new(
            size,
            font_family_for(env.theme.style, env.theme.region, "sans", weight, false),
        ),
        color,
        wrap_w,
        usize::MAX,
        Align::LEFT,
        Some(size * 1.4),
        0.0,
    );
    let gs = galley.size();
    let size_v = constrain(&c, gs);
    let mut out = LayoutNode::new(node.id, size_v);
    out.galley = Some(galley);
    out
}

fn layout_code(env: &mut LayoutEnv, node: &WidgetNode, c: Constraints) -> LayoutNode {
    let text = node.str_prop("text").unwrap_or("");
    let size = num(node, "size", 13.0).clamp(8.0, 48.0);
    let pad = num(node, "padding", 16.0).clamp(0.0, 100.0);
    let fg = color_or(node, "color", env.theme.code_fg);
    let wrap_w = if c.max_w.is_finite() {
        (c.max_w - 2.0 * pad).max(1.0)
    } else {
        f32::INFINITY
    };
    let galley = make_galley(
        env,
        text,
        FontId::new(
            size,
            font_family_for(env.theme.style, env.theme.region, "mono", 500.0, false),
        ),
        fg,
        wrap_w,
        usize::MAX,
        Align::LEFT,
        Some(size * 1.55),
        0.0,
    );
    let gs = galley.size();
    let desired = Vec2::new(gs.x + 2.0 * pad, gs.y + 2.0 * pad);
    let size_v = constrain(&c, desired);
    let mut out = LayoutNode::new(node.id, size_v);
    out.galley = Some(galley);
    out
}

fn layout_divider(_env: &mut LayoutEnv, node: &WidgetNode, c: Constraints) -> LayoutNode {
    let thickness = num(node, "thickness", 1.0).clamp(0.5, 8.0);
    let w = if c.max_w.is_finite() { c.max_w } else { 120.0 };
    let size_v = constrain(&c, Vec2::new(w, thickness));
    LayoutNode::new(node.id, size_v)
}

fn layout_icon(_env: &mut LayoutEnv, node: &WidgetNode, c: Constraints) -> LayoutNode {
    let s = num(node, "size", 20.0).clamp(8.0, 400.0);
    LayoutNode::new(node.id, constrain(&c, Vec2::new(s, s)))
}

fn layout_image(env: &mut LayoutEnv, node: &WidgetNode, c: Constraints) -> LayoutNode {
    let src = node.str_prop("src").unwrap_or("");
    let info = (env.image_lookup)(src);
    let nat_w = info.width.filter(|w| *w > 0);
    let nat_h = info.height.filter(|h| *h > 0);
    let aspect = match (nat_w, nat_h) {
        (Some(w), Some(h)) => w as f32 / h as f32,
        _ => 1.6,
    };
    let base_w = nat_w.map(|w| w as f32).unwrap_or(360.0);
    let base_h = nat_h.map(|h| h as f32).unwrap_or(base_w / aspect);
    let wl = node.length_prop("width");
    let hl = node.length_prop("height");
    let mut w = match wl {
        Length::Px(v) => Some(v),
        Length::Fill => {
            if c.max_w.is_finite() {
                Some(c.max_w)
            } else {
                None
            }
        }
        Length::Auto => None,
    };
    let mut h = match hl {
        Length::Px(v) => Some(v),
        Length::Fill => {
            if c.max_h.is_finite() {
                Some(c.max_h)
            } else {
                None
            }
        }
        Length::Auto => None,
    };
    match (w, h) {
        (Some(_), Some(_)) => {}
        (Some(wv), None) => h = Some(wv / aspect),
        (None, Some(hv)) => w = Some(hv * aspect),
        (None, None) => {
            w = Some(base_w);
            h = Some(base_h);
        }
    }
    let mut wv = w.unwrap_or(base_w);
    let mut hv = h.unwrap_or(base_h);
    // Shrink to fit when automatic, then clamp to incoming constraints.
    if matches!(wl, Length::Auto) && c.max_w.is_finite() && wv > c.max_w {
        let scale = c.max_w / wv;
        wv *= scale;
        hv *= scale;
    }
    if matches!(hl, Length::Auto) && c.max_h.is_finite() && hv > c.max_h {
        let scale = c.max_h / hv;
        wv *= scale;
        hv *= scale;
    }
    let size = constrain(&c, Vec2::new(wv, hv));
    let mut out = LayoutNode::new(node.id, size);
    out.image_key = Some(info.key);
    out
}

fn layout_button(env: &mut LayoutEnv, node: &WidgetNode, c: Constraints) -> LayoutNode {
    let (h, pad_h, font_size, icon_size, gap) = match node.str_prop("size").unwrap_or("md") {
        "sm" => (34.0, 14.0, 13.0, 16.0, 6.0),
        "lg" => (50.0, 24.0, 16.0, 20.0, 9.0),
        _ => (42.0, 18.0, 14.5, 18.0, 8.0),
    };
    let label = node.str_prop("label").unwrap_or("");
    let has_icon = node.str_prop("icon").is_some();
    let vintage = env.theme.style == aura_aui::theme::UiStyle::Vintage;
    let galley = if label.is_empty() {
        None
    } else {
        Some(make_galley(
            env,
            label,
            FontId::new(
                font_size,
                font_family_for(
                    env.theme.style,
                    env.theme.region,
                    if vintage { "caps" } else { "sans" },
                    600.0,
                    false,
                ),
            ),
            env.theme.on_accent,
            f32::INFINITY,
            1,
            Align::LEFT,
            Some(font_size * 1.3),
            if vintage { 0.35 } else { 0.0 },
        ))
    };
    let label_w = galley.as_ref().map(|g| g.size().x).unwrap_or(0.0);
    let content_w = (if has_icon { icon_size } else { 0.0 })
        + if has_icon && galley.is_some() {
            gap
        } else {
            0.0
        }
        + label_w;
    let mut desired = (content_w + 2.0 * pad_h).max(h);
    if content_w <= 0.0 {
        desired = (2.0 * pad_h).max(h);
    }
    let fw = forced_axis(c.min_w, c.max_w, node.length_prop("width"), false);
    let own_w = fw.unwrap_or_else(|| clamp_dim(desired, c.min_w, c.max_w));
    let own_h = clamp_dim(h, c.min_h, c.max_h);
    let mut out = LayoutNode::new(node.id, Vec2::new(own_w, own_h));
    out.galley = galley;
    out
}

fn layout_icon_button(_env: &mut LayoutEnv, node: &WidgetNode, c: Constraints) -> LayoutNode {
    let s = match node.str_prop("size").unwrap_or("md") {
        "sm" => 32.0,
        "lg" => 46.0,
        _ => 38.0,
    };
    LayoutNode::new(node.id, constrain(&c, Vec2::new(s, s)))
}

fn layout_text_field(_env: &mut LayoutEnv, node: &WidgetNode, c: Constraints) -> LayoutNode {
    let size = num(node, "size", 15.0).clamp(11.0, 36.0);
    let h = (size * 1.45 + 18.0).clamp(36.0, 64.0);
    let wl = node.length_prop("width");
    let fw = match wl {
        Length::Auto => {
            if c.max_w.is_finite() {
                Some(c.max_w)
            } else {
                None
            }
        }
        _ => forced_axis(c.min_w, c.max_w, wl, false),
    };
    let own_w = fw.unwrap_or_else(|| clamp_dim(220.0, c.min_w, c.max_w));
    let own_h = clamp_dim(h, c.min_h, c.max_h);
    LayoutNode::new(node.id, Vec2::new(own_w, own_h))
}

#[derive(Clone, Copy)]
enum ToggleKind {
    Checkbox,
    Switch,
}

fn layout_toggle(
    env: &mut LayoutEnv,
    node: &WidgetNode,
    c: Constraints,
    kind: ToggleKind,
) -> LayoutNode {
    let label = node.str_prop("label").unwrap_or("");
    let control_w = match kind {
        ToggleKind::Checkbox => 20.0,
        ToggleKind::Switch => 42.0,
    };
    let control_h: f32 = match kind {
        ToggleKind::Checkbox => 20.0,
        ToggleKind::Switch => 24.0,
    };
    let gap = 10.0;
    let label_wrap = if c.max_w.is_finite() {
        (c.max_w - control_w - gap).max(20.0)
    } else {
        f32::INFINITY
    };
    let galley = if label.is_empty() {
        None
    } else {
        Some(make_galley(
            env,
            label,
            FontId::new(
                15.0,
                font_family_for(env.theme.style, env.theme.region, "sans", 500.0, false),
            ),
            env.theme.text,
            label_wrap,
            2,
            Align::LEFT,
            Some(15.0 * 1.35),
            0.0,
        ))
    };
    let lw = galley.as_ref().map(|g| g.size().x).unwrap_or(0.0);
    let lh = galley.as_ref().map(|g| g.size().y).unwrap_or(0.0);
    let desired_w = control_w + if galley.is_some() { gap + lw } else { 0.0 };
    let desired_h = control_h.max(lh);
    let size = constrain(&c, Vec2::new(desired_w, desired_h));
    let mut out = LayoutNode::new(node.id, size);
    out.galley = galley;
    out
}

fn layout_progress(_env: &mut LayoutEnv, node: &WidgetNode, c: Constraints) -> LayoutNode {
    let h = num(node, "height", 6.0).clamp(2.0, 32.0);
    let wl = node.length_prop("width");
    let fw = match wl {
        Length::Auto => {
            if c.max_w.is_finite() {
                Some(c.max_w)
            } else {
                Some(120.0)
            }
        }
        _ => forced_axis(c.min_w, c.max_w, wl, false).or_else(|| {
            if c.max_w.is_finite() {
                Some(c.max_w)
            } else {
                Some(120.0)
            }
        }),
    };
    let w = fw.unwrap_or(120.0);
    LayoutNode::new(node.id, constrain(&c, Vec2::new(w, h)))
}

#[derive(Clone, Copy)]
enum PillKind {
    Badge,
    Chip,
}

fn layout_pill(
    env: &mut LayoutEnv,
    node: &WidgetNode,
    c: Constraints,
    kind: PillKind,
) -> LayoutNode {
    let (font_size, pad_h, height, icon_size, gap): (f32, f32, f32, f32, f32) = match kind {
        PillKind::Badge => (num(node, "size", 12.0).clamp(9.0, 28.0), 8.0, 0.0, 0.0, 0.0),
        PillKind::Chip => (13.0, 12.0, 32.0, 15.0, 6.0),
    };
    let text = node.str_prop("text").unwrap_or("");
    let vintage = env.theme.style == aura_aui::theme::UiStyle::Vintage;
    let galley = make_galley(
        env,
        text,
        FontId::new(
            font_size,
            font_family_for(
                env.theme.style,
                env.theme.region,
                if vintage { "caps" } else { "sans" },
                600.0,
                false,
            ),
        ),
        env.theme.accent_ink,
        f32::INFINITY,
        1,
        Align::LEFT,
        Some(font_size * 1.3),
        if vintage { 0.45 } else { 0.0 },
    );
    let tw = galley.size().x;
    let th = galley.size().y;
    let has_icon = matches!(kind, PillKind::Chip) && node.str_prop("icon").is_some();
    let content_w = tw + if has_icon { icon_size + gap } else { 0.0 };
    let desired_w = content_w + 2.0 * pad_h;
    let desired_h = match kind {
        PillKind::Badge => (th + 6.0).max(20.0),
        PillKind::Chip => height.max(th + 10.0),
    };
    let size = constrain(&c, Vec2::new(desired_w, desired_h));
    let mut out = LayoutNode::new(node.id, size);
    out.galley = Some(galley);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonts;
    use aura_aui::widget::PropValue;
    use aura_aui::ThemeTokens;
    use std::collections::BTreeMap;

    fn n(tag: &str, props: Vec<(&str, PropValue)>, children: Vec<WidgetNode>) -> WidgetNode {
        WidgetNode {
            id: 0,
            tag: tag.into(),
            key: None,
            props: props
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect::<BTreeMap<_, _>>(),
            children,
        }
    }

    fn page(children: Vec<WidgetNode>) -> WidgetNode {
        n(
            "Page",
            vec![
                ("padding", PropValue::Num(20.0)),
                ("maxWidth", PropValue::Num(600.0)),
                ("gap", PropValue::Num(0.0)),
                ("scroll", PropValue::Bool(true)),
            ],
            children,
        )
    }

    fn run(root: &WidgetNode, size: Vec2) -> LayoutTree {
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        fonts::install(&ctx);
        let theme = LayoutTheme::new(&ThemeTokens::light(), false);
        layout_page(&ctx, &theme, root, size, &mut |src| ImageInfo {
            key: src.to_string(),
            width: None,
            height: None,
        })
    }

    #[test]
    fn page_centers_content_and_reports_scroll_extent() {
        let tall = n(
            "Column",
            vec![("gap", PropValue::Num(0.0))],
            (0..3)
                .map(|_| {
                    n(
                        "SizedBox",
                        vec![
                            ("width", PropValue::Length(Length::Fill)),
                            ("height", PropValue::Length(Length::Px(400.0))),
                        ],
                        vec![],
                    )
                })
                .collect(),
        );
        let tree = run(&page(vec![tall]), Vec2::new(800.0, 500.0));
        assert_eq!(tree.root.rect.width(), 800.0);
        assert_eq!(tree.root.rect.height(), 500.0);
        // Content column: width = min(800, 600) - 2*20 = 560, x = (800-600)/2 + 20 = 120.
        let inner = &tree.root.children[0];
        assert!((inner.rect.left() - 120.0).abs() < 0.01, "{:?}", inner.rect);
        assert!(
            (inner.rect.width() - 560.0).abs() < 0.01,
            "{:?}",
            inner.rect
        );
        assert!(
            (inner.rect.height() - 1200.0).abs() < 0.01,
            "{:?}",
            inner.rect
        );
        // Scroll extent includes top+bottom padding.
        let scroll = tree.root.scroll_content.expect("Page scroll_content");
        assert!((scroll - 1240.0).abs() < 0.01, "{scroll}");
        // Each SizedBox filled the column width.
        let first = &inner.children[0];
        assert!(
            (first.rect.width() - 560.0).abs() < 0.01,
            "{:?}",
            first.rect
        );
    }

    #[test]
    fn row_shares_space_between_expanded_and_spacer() {
        let make = |w: f32| {
            n(
                "SizedBox",
                vec![
                    ("width", PropValue::Length(Length::Px(w))),
                    ("height", PropValue::Length(Length::Px(20.0))),
                ],
                vec![],
            )
        };
        let row = n(
            "Row",
            vec![
                ("width", PropValue::Length(Length::Px(500.0))),
                ("height", PropValue::Length(Length::Px(100.0))),
                ("gap", PropValue::Num(10.0)),
            ],
            vec![
                make(100.0),
                n(
                    "Expanded",
                    vec![],
                    vec![n(
                        "SizedBox",
                        vec![("height", PropValue::Length(Length::Px(30.0)))],
                        vec![],
                    )],
                ),
                n("Spacer", vec![], vec![]),
            ],
        );
        let tree = run(&page(vec![row]), Vec2::new(800.0, 500.0));
        let row_l = &tree.root.children[0].children[0];
        assert!((row_l.rect.width() - 500.0).abs() < 0.01);
        assert_eq!(row_l.children.len(), 3);
        let widths: Vec<f32> = row_l.children.iter().map(|c| c.rect.width()).collect();
        assert!((widths[0] - 100.0).abs() < 0.01, "{widths:?}");
        assert!((widths[1] - 190.0).abs() < 0.01, "{widths:?}");
        assert!((widths[2] - 190.0).abs() < 0.01, "{widths:?}");
        let xs: Vec<f32> = row_l.children.iter().map(|c| c.rect.left()).collect();
        assert!((xs[0] - 0.0).abs() < 0.01, "{xs:?}");
        assert!((xs[1] - 110.0).abs() < 0.01, "{xs:?}");
        assert!((xs[2] - 310.0).abs() < 0.01, "{xs:?}");
    }

    #[test]
    fn wrap_breaks_into_rows_using_available_width() {
        let item = |_i: usize| {
            n(
                "SizedBox",
                vec![
                    ("width", PropValue::Length(Length::Px(250.0))),
                    ("height", PropValue::Length(Length::Px(50.0))),
                ],
                vec![],
            )
        };
        let wrap = n(
            "Wrap",
            vec![
                ("width", PropValue::Length(Length::Px(700.0))),
                ("gap", PropValue::Num(10.0)),
                ("runGap", PropValue::Num(10.0)),
            ],
            (0..5).map(item).collect(),
        );
        let tree = run(&page(vec![wrap]), Vec2::new(800.0, 500.0));
        let w = &tree.root.children[0].children[0];
        assert_eq!(w.children.len(), 5);
        assert!((w.rect.height() - 170.0).abs() < 0.01, "{:?}", w.rect);
        let pos: Vec<(f32, f32)> = w
            .children
            .iter()
            .map(|c| (c.rect.left(), c.rect.top()))
            .collect();
        assert!((pos[0].0 - 0.0).abs() < 0.01 && (pos[0].1 - 0.0).abs() < 0.01);
        assert!((pos[1].0 - 260.0).abs() < 0.01 && (pos[1].1 - 0.0).abs() < 0.01);
        assert!((pos[2].0 - 0.0).abs() < 0.01 && (pos[2].1 - 60.0).abs() < 0.01);
        assert!((pos[3].0 - 260.0).abs() < 0.01 && (pos[3].1 - 60.0).abs() < 0.01);
        assert!((pos[4].0 - 0.0).abs() < 0.01 && (pos[4].1 - 120.0).abs() < 0.01);
    }

    #[test]
    fn stack_centers_children_and_honours_positioned() {
        let stack = n(
            "Stack",
            vec![
                ("width", PropValue::Length(Length::Px(300.0))),
                ("height", PropValue::Length(Length::Px(200.0))),
                ("align", PropValue::Str("center".into())),
            ],
            vec![
                n(
                    "SizedBox",
                    vec![
                        ("width", PropValue::Length(Length::Px(50.0))),
                        ("height", PropValue::Length(Length::Px(50.0))),
                    ],
                    vec![],
                ),
                n(
                    "Positioned",
                    vec![
                        ("left", PropValue::Num(10.0)),
                        ("top", PropValue::Num(20.0)),
                    ],
                    vec![n(
                        "SizedBox",
                        vec![
                            ("width", PropValue::Length(Length::Px(40.0))),
                            ("height", PropValue::Length(Length::Px(30.0))),
                        ],
                        vec![],
                    )],
                ),
            ],
        );
        let tree = run(&page(vec![stack]), Vec2::new(800.0, 500.0));
        let s = &tree.root.children[0].children[0];
        let centered = &s.children[0];
        assert!(
            (centered.rect.left() - 125.0).abs() < 0.01,
            "{:?}",
            centered.rect
        );
        assert!(
            (centered.rect.top() - 75.0).abs() < 0.01,
            "{:?}",
            centered.rect
        );
        let pos = &s.children[1];
        assert!((pos.rect.left() - 10.0).abs() < 0.01, "{:?}", pos.rect);
        assert!((pos.rect.top() - 20.0).abs() < 0.01, "{:?}", pos.rect);
        assert!((pos.rect.width() - 40.0).abs() < 0.01);
        assert!((pos.rect.height() - 30.0).abs() < 0.01);
    }
}

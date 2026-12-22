//! Decorative surfaces shared by the browser chrome and AuraUI pages:
//! specular glass rims and subtle regional watermarks (Chinese moon gate and
//! clouds, Japanese rising sun and seigaiha waves, British tartan and double
//! rules). Everything is drawn with egui shapes and low-alpha palette colors
//! so it stays behind content and never competes with readability.

use crate::theme::{mix, with_alpha, ChromeTheme};
use aura_aui::theme::RegionStyle;
use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};

/// A thin specular rim plus a top highlight — the signature of a glass panel.
pub fn paint_glass_rim(
    painter: &Painter,
    rect: Rect,
    radius: f32,
    theme: &ChromeTheme,
    strength: f32,
) {
    if !rect.is_positive() {
        return;
    }
    let cr = CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8);
    let scale = |v: u8| (v as f32 * strength).clamp(0.0, 255.0) as u8;
    let rim = with_alpha(theme.highlight, scale(theme.highlight.a()));
    painter.rect_stroke(
        rect.shrink(0.5),
        cr,
        Stroke::new(1.0_f32, rim),
        StrokeKind::Inside,
    );
    let inset = radius.min(rect.width() * 0.32).max(8.0);
    if rect.width() > inset * 2.0 + 8.0 && rect.height() > 6.0 {
        let y = rect.top() + 1.2;
        let col = with_alpha(
            Color32::WHITE,
            if theme.dark { scale(54) } else { scale(150) },
        );
        painter.line_segment(
            [
                Pos2::new(rect.left() + inset, y),
                Pos2::new(rect.right() - inset, y),
            ],
            Stroke::new(1.1_f32, col),
        );
    }
}

/// A small five-petal blossom (used by the Japanese sakura aesthetic).
fn paint_blossom(
    p: &Painter,
    center: Pos2,
    r: f32,
    rot: f32,
    petal_col: Color32,
    heart_col: Color32,
) {
    for i in 0..5 {
        let ang = rot + i as f32 * std::f32::consts::TAU / 5.0;
        let dir = Vec2::new(ang.cos(), ang.sin());
        let perp = Vec2::new(-ang.sin(), ang.cos());
        let pc = center + dir * (r * 0.55);
        let mut pts = Vec::with_capacity(16);
        for k in 0..16 {
            let a = k as f32 / 16.0 * std::f32::consts::TAU;
            let along = a.cos() * r * 0.54 * (1.0 - 0.12 * a.cos().max(0.0).powi(4));
            let across = a.sin() * r * 0.36;
            pts.push(pc + dir * along + perp * across);
        }
        p.add(Shape::convex_polygon(pts, petal_col, Stroke::NONE));
    }
    p.circle_filled(center, r * 0.22, heart_col);
}

/// Paint the regional watermark onto a surface. `strength` scales all alpha
/// values (1.0 for pages; slightly lower for lush glass panels).
pub fn paint_watermark(painter: &Painter, rect: Rect, theme: &ChromeTheme, strength: f32) {
    if !rect.is_positive() || theme.region == RegionStyle::Classic {
        return;
    }
    let clip = painter.clip_rect().intersect(rect);
    if !clip.is_positive() {
        return;
    }
    let p = painter.with_clip_rect(clip);
    let dark = theme.dark;
    let boost = if dark { 1.35 } else { 1.0 } * strength;
    let a = |v: f32| (v * boost).clamp(0.0, 255.0) as u8;
    let w = rect.width();
    let h = rect.height();

    match theme.region {
        RegionStyle::Chinese => {
            // A moon gate with a quiet lattice, half-hidden in the corner.
            let c = Pos2::new(
                rect.right() - 92.0,
                rect.top() + (h * 0.30).clamp(96.0, 230.0),
            );
            let r = 72.0;
            let sky_a = if dark { 30.0 } else { 24.0 };
            p.circle_filled(c, r, with_alpha(theme.sky, a(sky_a)));
            p.circle_stroke(c, r, Stroke::new(1.3_f32, with_alpha(theme.warm, a(58.0))));
            p.circle_stroke(
                c,
                r - 7.0,
                Stroke::new(1.0_f32, with_alpha(theme.accent, a(42.0))),
            );
            let lattice = with_alpha(theme.warm, a(28.0));
            for t in [-0.42_f32, 0.0, 0.42] {
                let half = (r * r - (r * t) * (r * t)).sqrt();
                let x = c.x + r * t;
                p.line_segment(
                    [Pos2::new(x, c.y - half), Pos2::new(x, c.y + half)],
                    Stroke::new(1.0_f32, lattice),
                );
                let y = c.y + r * t;
                p.line_segment(
                    [Pos2::new(c.x - half, y), Pos2::new(c.x + half, y)],
                    Stroke::new(1.0_f32, lattice),
                );
            }
            // Auspicious clouds drifting near the upper-left.
            let cloud = Pos2::new(rect.left() + 88.0, rect.top() + 84.0);
            for (dx, dy, rr) in [
                (-20.0_f32, 7.0_f32, 12.0_f32),
                (0.0, -4.0, 16.0),
                (20.0, 6.0, 12.0),
                (36.0, 11.0, 8.0),
            ] {
                p.circle_stroke(
                    Pos2::new(cloud.x + dx, cloud.y + dy),
                    rr,
                    Stroke::new(1.1_f32, with_alpha(theme.accent, a(46.0))),
                );
            }
            p.line_segment(
                [
                    Pos2::new(cloud.x - 34.0, cloud.y + 12.0),
                    Pos2::new(cloud.x + 48.0, cloud.y + 12.0),
                ],
                Stroke::new(1.0_f32, with_alpha(theme.accent, a(36.0))),
            );
            // Ink-wash hills along the bottom-left.
            let base_y = rect.bottom() + 4.0;
            let span = (w * 0.42).clamp(140.0, 420.0);
            for (k, amp, fill_a) in [(1.0_f32, 34.0_f32, 34.0_f32), (0.72, 22.0, 48.0)] {
                let mut pts = Vec::with_capacity(28);
                pts.push(Pos2::new(rect.left(), base_y));
                for i in 0..=24 {
                    let t = i as f32 / 24.0;
                    let x = rect.left() + span * k * t;
                    let profile =
                        (t * std::f32::consts::PI).sin() * amp + (t * 7.0).sin() * (amp * 0.16);
                    pts.push(Pos2::new(x, base_y - profile.max(0.0)));
                }
                pts.push(Pos2::new(rect.left() + span * k, base_y));
                p.add(Shape::convex_polygon(
                    pts,
                    with_alpha(theme.accent, a(fill_a)),
                    Stroke::NONE,
                ));
            }
            // A small cinnabar seal watermark in the lower-right.
            let seal = Rect::from_min_size(
                Pos2::new(rect.right() - 46.0, rect.bottom() - 46.0),
                egui::Vec2::splat(26.0),
            );
            p.rect_filled(
                seal,
                CornerRadius::same(4),
                with_alpha(theme.accent, a(if dark { 86.0 } else { 70.0 })),
            );
            let inner = with_alpha(Color32::from_rgb(0xFF, 0xF8, 0xEE), a(150.0));
            p.line_segment(
                [
                    Pos2::new(seal.left() + 7.0, seal.center().y - 4.0),
                    Pos2::new(seal.right() - 7.0, seal.center().y - 4.0),
                ],
                Stroke::new(1.4_f32, inner),
            );
            p.line_segment(
                [
                    Pos2::new(seal.center().x, seal.top() + 6.0),
                    Pos2::new(seal.center().x, seal.bottom() - 6.0),
                ],
                Stroke::new(1.4_f32, inner),
            );
            p.line_segment(
                [
                    Pos2::new(seal.left() + 7.0, seal.center().y + 5.0),
                    Pos2::new(seal.right() - 7.0, seal.center().y + 5.0),
                ],
                Stroke::new(1.1_f32, inner),
            );
        }
        RegionStyle::Japanese => {
            // Soft rising sun.
            let sun = Pos2::new(rect.right() - 98.0, rect.top() + 104.0);
            let sun_a = if dark { 30.0 } else { 34.0 };
            p.circle_filled(sun, 58.0, with_alpha(theme.warm, a(sun_a)));
            p.circle_stroke(
                sun,
                58.0,
                Stroke::new(1.0_f32, with_alpha(theme.warm, a(64.0))),
            );
            // Two quiet rows of seigaiha waves along the lower edge.
            let wave = with_alpha(theme.accent, a(if dark { 34.0 } else { 26.0 }));
            let row_gap = 18.0;
            for row in 0..2 {
                let base_y = rect.bottom() - 7.0 - row as f32 * row_gap;
                let offset = if row % 2 == 0 { 0.0 } else { 24.0 };
                let mut x = rect.left() - 32.0 + offset;
                while x < rect.right() + 32.0 {
                    for rr in [23.0_f32, 15.5, 8.0] {
                        let mut pts = Vec::with_capacity(17);
                        for i in 0..=16 {
                            let ang = std::f32::consts::PI + i as f32 / 16.0 * std::f32::consts::PI;
                            pts.push(Pos2::new(x + rr * ang.cos(), base_y + rr * ang.sin()));
                        }
                        p.add(Shape::line(pts, Stroke::new(1.0_f32, wave)));
                    }
                    x += 48.0;
                }
            }
            // A faint ensō-like arc breathing in the lower-left.
            let c = Pos2::new(rect.left() + 68.0, rect.bottom() - 84.0);
            let mut pts = Vec::with_capacity(26);
            for i in 0..=24 {
                let ang = -0.9 + i as f32 / 24.0 * 4.9;
                let rr = 24.0 + (i as f32 / 24.0) * 1.8;
                pts.push(Pos2::new(c.x + rr * ang.cos(), c.y + rr * ang.sin()));
            }
            p.add(Shape::line(
                pts,
                Stroke::new(1.4_f32, with_alpha(theme.muted, a(34.0))),
            ));

            // Scattered sakura blossoms — the gentle signature of the
            // Japanese shoujo palette.
            let w = rect.width();
            let h = rect.height();
            let petal_col = with_alpha(
                mix(theme.warm, theme.accent, 0.30),
                a(if dark { 46.0 } else { 42.0 }),
            );
            let heart_col = with_alpha(theme.accent, a(if dark { 84.0 } else { 70.0 }));
            let blossoms = [
                (
                    rect.left() + w * 0.24,
                    rect.top() + 62.0,
                    12.0_f32,
                    0.35_f32,
                ),
                (rect.left() + w * 0.72, rect.top() + 48.0, 9.0, 1.20),
                (rect.right() - 46.0, rect.top() + h * 0.50, 11.0, 0.20),
                (rect.left() + w * 0.42, rect.bottom() - 62.0, 10.0, 0.85),
                (rect.right() - w * 0.18, rect.bottom() - 42.0, 8.5, 1.55),
            ];
            for (bx, by, br, rot) in blossoms {
                if bx - br > rect.left() && bx + br < rect.right() {
                    paint_blossom(&p, Pos2::new(bx, by), br, rot, petal_col, heart_col);
                }
            }
            // A few loose petals drifting near the blossoms.
            for (k, (bx, by, br, rot)) in blossoms.iter().enumerate() {
                let (sx, sy) = (
                    bx + if k % 2 == 0 { br * 1.4 } else { -br * 1.2 },
                    by + br * (0.9 + 0.3 * (k % 3) as f32),
                );
                let ang = rot + 0.7;
                let dir = Vec2::new(ang.cos(), ang.sin());
                let perp = Vec2::new(-ang.sin(), ang.cos());
                let mut pts = Vec::with_capacity(10);
                for j in 0..10 {
                    let aa = j as f32 / 10.0 * std::f32::consts::TAU;
                    let along = aa.cos() * br * 0.42;
                    let across = aa.sin() * br * 0.22;
                    pts.push(Pos2::new(sx, sy) + dir * along + perp * across);
                }
                p.add(Shape::convex_polygon(
                    pts,
                    with_alpha(
                        mix(theme.warm, theme.surface, 0.25),
                        a(if dark { 38.0 } else { 32.0 }),
                    ),
                    Stroke::NONE,
                ));
            }
        }
        RegionStyle::British => {
            // Whisper-quiet tartan bands: a suggestion of tweed, never a
            // tablecloth — the page copy must stay effortless to read.
            let band = with_alpha(theme.accent, a(if dark { 15.0 } else { 9.0 }));
            let line = with_alpha(theme.warm, a(if dark { 22.0 } else { 14.0 }));
            let spacing = 92.0;
            let mut x = rect.left() + 22.0;
            while x < rect.right() {
                p.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(x, rect.top()),
                        Pos2::new((x + 14.0).min(rect.right()), rect.bottom()),
                    ),
                    0.0,
                    band,
                );
                if x + 32.0 < rect.right() {
                    p.line_segment(
                        [
                            Pos2::new(x + 32.0, rect.top()),
                            Pos2::new(x + 32.0, rect.bottom()),
                        ],
                        Stroke::new(1.0_f32, line),
                    );
                }
                x += spacing;
            }
            let mut y = rect.top() + 26.0;
            while y < rect.bottom() {
                p.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(rect.left(), y),
                        Pos2::new(rect.right(), (y + 12.0).min(rect.bottom())),
                    ),
                    0.0,
                    band,
                );
                if y + 28.0 < rect.bottom() {
                    p.line_segment(
                        [
                            Pos2::new(rect.left(), y + 28.0),
                            Pos2::new(rect.right(), y + 28.0),
                        ],
                        Stroke::new(1.0_f32, line),
                    );
                }
                y += spacing;
            }
            // Double-rule frame, like a club invitation or bookplate.
            if w > 80.0 && h > 80.0 {
                p.rect_stroke(
                    rect.shrink(12.0),
                    CornerRadius::same(10),
                    Stroke::new(1.1_f32, with_alpha(theme.accent, a(52.0))),
                    StrokeKind::Inside,
                );
                p.rect_stroke(
                    rect.shrink(16.5),
                    CornerRadius::same(8),
                    Stroke::new(1.0_f32, with_alpha(theme.warm, a(64.0))),
                    StrokeKind::Inside,
                );
            }
        }
        RegionStyle::Classic => {}
    }
}

/// Smooth radial glow rendered as a single triangle-fan mesh: the center
/// carries the tinted alpha and the rim is fully transparent (premultiplied
/// zero), so there are no banding rings from stacked circles.
pub fn paint_soft_glow(painter: &Painter, center: Pos2, radius: f32, color: Color32, alpha: f32) {
    if radius <= 0.5 || alpha <= 0.5 {
        return;
    }
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    let center_col = Color32::from_rgba_unmultiplied(r, g, b, alpha.clamp(0.0, 255.0) as u8);
    let edge = Color32::from_rgba_premultiplied(0, 0, 0, 0);
    let mut mesh = Mesh::default();
    mesh.vertices.push(Vertex {
        pos: center,
        uv: WHITE_UV,
        color: center_col,
    });
    let segs = 48u32;
    for i in 0..segs {
        let ang = i as f32 / segs as f32 * std::f32::consts::TAU;
        mesh.vertices.push(Vertex {
            pos: Pos2::new(center.x + radius * ang.cos(), center.y + radius * ang.sin()),
            uv: WHITE_UV,
            color: edge,
        });
    }
    for i in 0..segs {
        let a = 1 + i;
        let b = 1 + (i + 1) % segs;
        mesh.indices.extend_from_slice(&[0, a, b]);
    }
    painter.add(Shape::mesh(mesh));
}

/// Paint a vertical two-color gradient clipped to a rounded rectangle.
/// egui's mesh gradients are square, so this builds a small rounded-rect
/// triangle fan with per-vertex colors — used for all Liquid Glass surfaces.
pub fn paint_rounded_gradient(
    painter: &Painter,
    rect: Rect,
    radius: f32,
    top: Color32,
    bottom: Color32,
) {
    if !rect.is_positive() || rect.width() < 1.0 || rect.height() < 1.0 {
        return;
    }
    let r = radius.clamp(0.0, rect.width().min(rect.height()) * 0.5);
    if top == bottom {
        painter.rect_filled(
            rect,
            CornerRadius::same(r.round().clamp(0.0, 255.0) as u8),
            top,
        );
        return;
    }
    // Interpolate premultiplied arrays directly: mesh vertex colors are
    // premultiplied, so no extra multiplication is applied to translucent
    // glass gradients.
    let lerp_color = |a: Color32, b: Color32, t: f32| -> Color32 {
        let t = t.clamp(0.0, 1.0);
        let a = a.to_array();
        let b = b.to_array();
        let f = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8;
        Color32::from_rgba_premultiplied(f(0), f(1), f(2), f(3))
    };
    let mut pts: Vec<Pos2> = Vec::new();
    let seg = 8usize;
    let arc = |c: Pos2, a0: f32, a1: f32, pts: &mut Vec<Pos2>| {
        for i in 0..=seg {
            let a = a0 + (a1 - a0) * i as f32 / seg as f32;
            pts.push(Pos2::new(c.x + r * a.cos(), c.y + r * a.sin()));
        }
    };
    if r > 0.5 {
        arc(
            Pos2::new(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
            1.5 * std::f32::consts::PI,
            &mut pts,
        );
        arc(
            Pos2::new(rect.right() - r, rect.top() + r),
            1.5 * std::f32::consts::PI,
            2.0 * std::f32::consts::PI,
            &mut pts,
        );
        for i in 1..8 {
            let t = i as f32 / 8.0;
            pts.push(Pos2::new(
                rect.right(),
                rect.top() + r + (rect.height() - 2.0 * r) * t,
            ));
        }
        arc(
            Pos2::new(rect.right() - r, rect.bottom() - r),
            0.0,
            0.5 * std::f32::consts::PI,
            &mut pts,
        );
        arc(
            Pos2::new(rect.left() + r, rect.bottom() - r),
            0.5 * std::f32::consts::PI,
            std::f32::consts::PI,
            &mut pts,
        );
        for i in 1..8 {
            let t = 1.0 - i as f32 / 8.0;
            pts.push(Pos2::new(
                rect.left(),
                rect.top() + r + (rect.height() - 2.0 * r) * t,
            ));
        }
    } else {
        pts.push(rect.left_top());
        pts.push(rect.right_top());
        pts.push(rect.right_bottom());
        pts.push(rect.left_bottom());
    }
    let h = rect.height();
    let color_at = |y: f32| -> Color32 { lerp_color(top, bottom, (y - rect.top()) / h) };
    let mut mesh = Mesh::default();
    let center = rect.center();
    mesh.vertices.push(Vertex {
        pos: center,
        uv: WHITE_UV,
        color: lerp_color(top, bottom, 0.5),
    });
    for pt in &pts {
        mesh.vertices.push(Vertex {
            pos: *pt,
            uv: WHITE_UV,
            color: color_at(pt.y),
        });
    }
    let n = pts.len() as u32;
    for i in 0..n {
        let a = 1 + i;
        let b = 1 + (i + 1) % n;
        mesh.indices.extend_from_slice(&[0, a, b]);
    }
    painter.add(Shape::mesh(mesh));
}

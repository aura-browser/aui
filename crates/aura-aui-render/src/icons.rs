//! Hand-drawn vector icons on a 24×24 grid. No icon font, no SVG, no network.
//! Every icon is a short list of strokes/polygons painted with egui shapes.

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

fn arc(cx: f32, cy: f32, r: f32, a0: f32, a1: f32, steps: usize) -> Vec<(f32, f32)> {
    (0..=steps)
        .map(|i| {
            let t = a0 + (a1 - a0) * i as f32 / steps as f32;
            (cx + r * t.cos(), cy + r * t.sin())
        })
        .collect()
}

fn star_points(cx: f32, cy: f32, outer: f32, inner: f32) -> Vec<(f32, f32)> {
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        let r = if i % 2 == 0 { outer } else { inner };
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        pts.push((cx + r * a.cos(), cy + r * a.sin()));
    }
    pts
}

fn bez(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), steps: usize) -> Vec<(f32, f32)> {
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let u = 1.0 - t;
            (
                u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0,
                u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1,
            )
        })
        .collect()
}

pub fn paint_icon(painter: &Painter, rect: Rect, name: &str, color: Color32) {
    let s = rect.width().min(rect.height());
    if s <= 0.5 {
        return;
    }
    let ox = rect.center().x - s * 0.5;
    let oy = rect.center().y - s * 0.5;
    let pt = |x: f32, y: f32| Pos2::new(ox + x / 24.0 * s, oy + y / 24.0 * s);
    let sw = (s * 0.082).clamp(1.15, 3.2);
    let stroke = Stroke::new(sw, color);

    let line = |pts: &[(f32, f32)]| {
        if pts.len() < 2 {
            return;
        }
        painter.add(Shape::line(
            pts.iter().map(|&(x, y)| pt(x, y)).collect(),
            stroke,
        ));
    };
    let closed = |pts: &[(f32, f32)]| {
        if pts.len() < 2 {
            return;
        }
        painter.add(Shape::closed_line(
            pts.iter().map(|&(x, y)| pt(x, y)).collect(),
            stroke,
        ));
    };
    let fill = |pts: &[(f32, f32)]| {
        painter.add(Shape::convex_polygon(
            pts.iter().map(|&(x, y)| pt(x, y)).collect(),
            color,
            Stroke::NONE,
        ));
    };
    let circle = |cx: f32, cy: f32, r: f32| {
        painter.circle_stroke(pt(cx, cy), r / 24.0 * s, stroke);
    };
    let dot = |cx: f32, cy: f32, r: f32| {
        painter.circle_filled(pt(cx, cy), r / 24.0 * s, color);
    };
    let rrect = |x1: f32, y1: f32, x2: f32, y2: f32, r: f32| {
        let rad = ((r / 24.0 * s).round() as u8).max(1);
        painter.rect_stroke(
            Rect::from_min_max(pt(x1, y1), pt(x2, y2)),
            CornerRadius::same(rad),
            stroke,
            StrokeKind::Middle,
        );
    };

    match name {
        "arrow-left" => {
            line(&[(19.0, 12.0), (5.0, 12.0)]);
            line(&[(11.0, 6.0), (5.0, 12.0), (11.0, 18.0)]);
        }
        "arrow-right" => {
            line(&[(5.0, 12.0), (19.0, 12.0)]);
            line(&[(13.0, 6.0), (19.0, 12.0), (13.0, 18.0)]);
        }
        "arrow-up-right" => {
            line(&[(7.0, 17.0), (17.0, 7.0)]);
            line(&[(8.5, 7.0), (17.0, 7.0), (17.0, 15.5)]);
        }
        "reload" => {
            // Open ring with a clear arrowhead at the clockwise end.
            let a = arc(12.0, 12.2, 7.0, 0.55, 5.59, 30);
            line(&a);
            line(&[(14.16, 7.0), (17.36, 7.70), (17.22, 4.42)]);
        }
        "x" => {
            line(&[(6.0, 6.0), (18.0, 18.0)]);
            line(&[(18.0, 6.0), (6.0, 18.0)]);
        }
        "plus" => {
            line(&[(12.0, 5.0), (12.0, 19.0)]);
            line(&[(5.0, 12.0), (19.0, 12.0)]);
        }
        "minus" => {
            line(&[(5.0, 12.0), (19.0, 12.0)]);
        }
        "search" => {
            circle(11.0, 11.0, 6.4);
            line(&[(15.8, 15.8), (20.2, 20.2)]);
        }
        "home" => {
            line(&[(3.5, 11.5), (12.0, 4.0), (20.5, 11.5)]);
            line(&[(5.8, 10.0), (5.8, 20.0), (18.2, 20.0), (18.2, 10.0)]);
            line(&[(10.0, 20.0), (10.0, 14.0), (14.0, 14.0), (14.0, 20.0)]);
        }
        "star" => {
            closed(&star_points(12.0, 12.4, 8.6, 3.7));
        }
        "star-filled" => {
            let p = star_points(12.0, 12.4, 8.8, 3.8);
            for i in 0..5 {
                let outer = p[i * 2];
                let next_inner = p[(i * 2 + 1) % 10];
                let prev_inner = p[(i * 2 + 9) % 10];
                fill(&[outer, next_inner, prev_inner]);
            }
        }
        "bookmark" => {
            closed(&[
                (6.5, 4.0),
                (17.5, 4.0),
                (17.5, 20.0),
                (12.0, 15.3),
                (6.5, 20.0),
            ]);
        }
        "clock" => {
            circle(12.0, 12.0, 8.2);
            line(&[(12.0, 7.2), (12.0, 12.2), (15.6, 14.2)]);
        }
        "settings" => {
            circle(12.0, 12.0, 6.4);
            circle(12.0, 12.0, 2.4);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::PI / 4.0;
                let (sx, sy) = (a.cos(), a.sin());
                line(&[
                    (12.0 + 6.9 * sx, 12.0 + 6.9 * sy),
                    (12.0 + 9.6 * sx, 12.0 + 9.6 * sy),
                ]);
            }
        }
        "sidebar" => {
            rrect(3.5, 4.5, 20.5, 19.5, 2.4);
            line(&[(9.3, 4.5), (9.3, 19.5)]);
            line(&[(5.8, 8.2), (7.2, 8.2)]);
            line(&[(5.8, 11.6), (7.2, 11.6)]);
        }
        "globe" => {
            circle(12.0, 12.0, 8.6);
            line(&[(3.4, 12.0), (20.6, 12.0)]);
            let ell: Vec<(f32, f32)> = (0..=24)
                .map(|i| {
                    let t = i as f32 / 24.0 * std::f32::consts::TAU;
                    (12.0 + 3.9 * t.sin(), 12.0 - 8.6 * t.cos())
                })
                .collect();
            closed(&ell);
        }
        "lock" => {
            rrect(5.5, 10.5, 18.5, 20.0, 2.4);
            let mut shackle = vec![(8.3, 10.5)];
            shackle.extend(arc(
                12.0,
                8.4,
                3.7,
                std::f32::consts::PI,
                std::f32::consts::TAU,
                12,
            ));
            shackle.push((15.7, 10.5));
            line(&shackle);
            dot(12.0, 14.4, 1.25);
            line(&[(12.0, 14.8), (12.0, 17.0)]);
        }
        "info" => {
            circle(12.0, 12.0, 8.6);
            line(&[(12.0, 11.0), (12.0, 16.6)]);
            dot(12.0, 7.9, 1.25);
        }
        "alert" => {
            closed(&[(12.0, 3.8), (21.0, 19.6), (3.0, 19.6)]);
            line(&[(12.0, 9.8), (12.0, 14.8)]);
            dot(12.0, 17.1, 1.2);
        }
        "check" => {
            line(&[(5.0, 12.6), (9.8, 17.4), (19.2, 7.2)]);
        }
        "chevron-left" => {
            line(&[(14.8, 5.8), (8.4, 12.0), (14.8, 18.2)]);
        }
        "chevron-right" => {
            line(&[(9.2, 5.8), (15.6, 12.0), (9.2, 18.2)]);
        }
        "chevron-down" => {
            line(&[(5.8, 9.2), (12.0, 15.6), (18.2, 9.2)]);
        }
        "chevron-up" => {
            line(&[(5.8, 14.8), (12.0, 8.4), (18.2, 14.8)]);
        }
        "book" => {
            let left1 = bez((12.0, 6.2), (8.5, 4.6), (4.0, 4.8), 10);
            let mut left = left1.clone();
            left.extend([(4.0, 19.0)]);
            let l2 = bez((4.0, 19.0), (8.5, 18.8), (12.0, 18.6), 10);
            left.extend(l2);
            line(&left);
            let right1 = bez((12.0, 6.2), (15.5, 4.6), (20.0, 4.8), 10);
            let mut right = right1.clone();
            right.extend([(20.0, 19.0)]);
            let r2 = bez((20.0, 19.0), (15.5, 18.8), (12.0, 18.6), 10);
            right.extend(r2);
            line(&right);
            line(&[(12.0, 6.2), (12.0, 18.6)]);
        }
        "leaf" => {
            let a = bez((4.8, 19.2), (5.4, 7.4), (19.2, 4.8), 18);
            let b = bez((19.2, 4.8), (19.2, 16.8), (4.8, 19.2), 18);
            let mut pts = a;
            pts.extend(b.into_iter().skip(1));
            closed(&pts);
            line(&[(4.8, 19.2), (14.0, 10.0)]);
            line(&[(4.8, 19.2), (2.8, 21.2)]);
        }
        "sparkles" => {
            let star = |cx: f32, cy: f32, r: f32| -> Vec<(f32, f32)> {
                let i = r * 0.28;
                vec![
                    (cx, cy - r),
                    (cx + i, cy - i),
                    (cx + r, cy),
                    (cx + i, cy + i),
                    (cx, cy + r),
                    (cx - i, cy + i),
                    (cx - r, cy),
                    (cx - i, cy - i),
                    (cx, cy - r),
                ]
            };
            closed(&star(10.0, 11.0, 7.2));
            closed(&star(18.0, 6.0, 3.2));
            closed(&star(18.2, 17.4, 2.6));
        }
        "sun" => {
            circle(12.0, 12.0, 4.0);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::PI / 4.0;
                let (c, sn) = (a.cos(), a.sin());
                line(&[
                    (12.0 + 6.8 * c, 12.0 + 6.8 * sn),
                    (12.0 + 9.5 * c, 12.0 + 9.5 * sn),
                ]);
            }
        }
        "moon" => {
            // Crescent: outer arc plus a concave inner arc.
            let mut c = arc(12.0, 12.0, 8.4, 0.85, 5.43, 26);
            c.extend(arc(17.0, 12.0, 7.2, 1.98, 4.30, 22));
            closed(&c);
        }
        "trash" => {
            line(&[(4.0, 7.0), (20.0, 7.0)]);
            line(&[(9.2, 7.0), (9.2, 4.4), (14.8, 4.4), (14.8, 7.0)]);
            line(&[(6.4, 7.0), (7.4, 20.0), (16.6, 20.0), (17.6, 7.0)]);
            line(&[(10.2, 10.6), (10.6, 16.8)]);
            line(&[(13.8, 10.6), (13.4, 16.8)]);
        }
        "copy" => {
            rrect(8.6, 8.6, 20.0, 20.0, 2.2);
            line(&[
                (15.6, 5.6),
                (15.4, 4.2),
                (4.2, 4.2),
                (4.2, 15.4),
                (5.6, 15.6),
            ]);
        }
        "external" => {
            line(&[(13.0, 5.0), (19.5, 5.0), (19.5, 11.5)]);
            line(&[(11.0, 13.0), (19.2, 4.8)]);
            line(&[
                (18.5, 14.5),
                (18.5, 19.5),
                (4.5, 19.5),
                (4.5, 5.5),
                (9.5, 5.5),
            ]);
        }
        "folder" => {
            closed(&[
                (3.2, 7.4),
                (3.2, 19.4),
                (20.8, 19.4),
                (20.8, 9.4),
                (11.6, 9.4),
                (9.6, 7.0),
                (4.2, 7.0),
            ]);
        }
        "compass" => {
            circle(12.0, 12.0, 8.6);
            closed(&[(15.8, 8.2), (13.4, 13.4), (8.2, 15.8), (10.6, 10.6)]);
        }
        "layers" => {
            closed(&[(12.0, 3.6), (21.0, 8.6), (12.0, 13.6), (3.0, 8.6)]);
            line(&[(4.4, 12.6), (12.0, 16.8), (19.6, 12.6)]);
            line(&[(4.4, 16.4), (12.0, 20.6), (19.6, 16.4)]);
        }
        "edit" => {
            closed(&[
                (4.0, 20.0),
                (5.2, 15.2),
                (16.0, 4.4),
                (19.6, 8.0),
                (8.8, 18.8),
            ]);
            line(&[(13.6, 6.8), (17.2, 10.4)]);
        }
        "more" => {
            dot(5.6, 12.0, 1.7);
            dot(12.0, 12.0, 1.7);
            dot(18.4, 12.0, 1.7);
        }
        "shield" => {
            let mut pts = vec![(12.0, 3.0), (19.6, 5.8), (19.2, 12.4)];
            pts.extend(
                bez((19.2, 12.4), (18.4, 17.2), (12.0, 21.0), 10)
                    .into_iter()
                    .skip(1),
            );
            pts.extend(
                bez((12.0, 21.0), (5.6, 17.2), (4.8, 12.4), 10)
                    .into_iter()
                    .skip(1),
            );
            pts.extend([(4.4, 5.8)]);
            closed(&pts);
            line(&[(8.8, 11.8), (11.2, 14.2), (15.4, 9.4)]);
        }
        "play" => {
            fill(&[(8.0, 5.4), (19.0, 12.0), (8.0, 18.6)]);
        }
        "pause" => {
            fill(&[(7.0, 5.2), (10.4, 5.2), (10.4, 18.8), (7.0, 18.8)]);
            fill(&[(13.6, 5.2), (17.0, 5.2), (17.0, 18.8), (13.6, 18.8)]);
        }
        "rotate" => {
            // Counter-clockwise open ring with an arrowhead, mirroring reload.
            let a: Vec<(f32, f32)> = arc(12.0, 12.2, 7.0, 0.55, 5.59, 30)
                .into_iter()
                .map(|(x, y)| (24.0 - x, y))
                .collect();
            line(&a);
            line(&[(9.84, 7.0), (6.64, 7.70), (6.78, 4.42)]);
        }
        "eye-off" => {
            let mut top = bez((3.2, 12.0), (7.4, 6.2), (12.0, 6.2), 12);
            top.extend(
                bez((12.0, 6.2), (16.6, 6.2), (20.8, 12.0), 12)
                    .into_iter()
                    .skip(1),
            );
            line(&top);
            let mut bottom = bez((3.2, 12.0), (7.4, 17.8), (12.0, 17.8), 12);
            bottom.extend(
                bez((12.0, 17.8), (16.6, 17.8), (20.8, 12.0), 12)
                    .into_iter()
                    .skip(1),
            );
            line(&bottom);
            circle(12.0, 12.0, 2.8);
            line(&[(4.6, 4.6), (19.4, 19.4)]);
        }
        "keyboard" => {
            rrect(2.8, 6.2, 21.2, 17.8, 2.4);
            for x in [6.4_f32, 9.6, 12.8, 16.0] {
                dot(x, 9.4, 0.85);
            }
            line(&[(6.6, 12.2), (7.8, 12.2)]);
            line(&[(10.0, 12.2), (11.2, 12.2)]);
            line(&[(13.4, 12.2), (14.6, 12.2)]);
            line(&[(16.8, 12.2), (17.8, 12.2)]);
            line(&[(7.6, 14.9), (16.4, 14.9)]);
        }
        "code" => {
            line(&[(8.6, 7.0), (3.6, 12.0), (8.6, 17.0)]);
            line(&[(15.4, 7.0), (20.4, 12.0), (15.4, 17.0)]);
            line(&[(13.6, 5.0), (10.4, 19.0)]);
        }
        "terminal" => {
            rrect(3.0, 4.8, 21.0, 19.2, 2.4);
            line(&[(7.2, 9.6), (10.2, 12.2), (7.2, 14.8)]);
            line(&[(12.6, 15.2), (17.2, 15.2)]);
        }
        "image" => {
            rrect(3.2, 4.6, 20.8, 19.4, 2.4);
            circle(8.4, 9.4, 1.5);
            line(&[
                (4.4, 17.2),
                (9.6, 12.2),
                (13.0, 15.4),
                (16.0, 12.6),
                (20.0, 16.4),
            ]);
        }
        _ => {
            // Unknown icon: a quiet dot so nothing crashes.
            dot(12.0, 12.0, 2.0);
        }
    }
}

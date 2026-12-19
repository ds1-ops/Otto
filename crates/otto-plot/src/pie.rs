//! Pie and donut charts: one slice per X category, sized by the **sum** of its Y values.
//!
//! A pie shows parts of a whole, so its slices add up rather than average: two rows of 3
//! make a slice of 6, not of 3. That is the one place Otto departs from the bar graphs,
//! where a category is its mean, and it is why a pie carries no error bars or points.
//! The scene has no axes; the circle fills the format's plot area and the categories are
//! named in the legend, with each slice's share written on it where it fits.

use otto_core::{GraphKind, GraphSpec};

use crate::distill::{PlotData, XValue};
use crate::draw::text;
use crate::font::{text_width, CAP_HEIGHT, DESCENT};
use crate::scene::{Anchor, Color, Frame, Item, Scene, Stroke};
use crate::theme::{bar_color, Theme, PT_PER_MM};

/// Inner radius of a donut, as a fraction of the outer one.
const DONUT_INNER: f64 = 0.55;
/// Arc resolution: one polygon point per this many degrees (the scene has no arcs, so a
/// slice is a polygon; at 2 degrees the straight edges are invisible at publication size).
const ARC_STEP_DEG: f64 = 2.0;
/// Clear space around a percentage written on a slice (pt).
const LABEL_PAD: f64 = 1.0;
/// Gap between the edge of the circle and a percentage that did not fit inside its slice.
const OUTSIDE_GAP: f64 = 2.5;
/// Clear space between the circle and the edge of the plot area, so the wedges are not
/// flush against the figure and a share written outside has room to breathe.
const CIRCLE_PAD: f64 = 2.5;
/// Gap between the columns of a legend row (swatch, share, name).
const LEGEND_PAD: f64 = 2.5;

/// Slice value per X category: the sum of the values plotted there. Categories with a
/// negative or zero total contribute nothing — a pie cannot show a negative share.
pub fn slices(data: &PlotData) -> Vec<f64> {
    let mut out = vec![0.0; data.x_levels.len().max(1)];
    for p in &data.points {
        if let XValue::Cat(i) = p.x {
            if i < out.len() && p.y.is_finite() {
                out[i] += p.y;
            }
        }
    }
    out.iter_mut().for_each(|v| *v = v.max(0.0));
    out
}

/// A point on the circle. Angles run clockwise from twelve o'clock, as pies are read.
fn on_circle(cx: f64, cy: f64, r: f64, turns: f64) -> (f64, f64) {
    let a = turns * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
    (cx + r * a.cos(), cy + r * a.sin())
}

/// The outline of one slice, from `start` to `end` in turns (0–1) of the circle.
fn slice_polygon(cx: f64, cy: f64, r_out: f64, r_in: f64, start: f64, end: f64) -> Vec<(f64, f64)> {
    let steps = (((end - start) * 360.0 / ARC_STEP_DEG).ceil() as usize).max(2);
    let at = |i: usize| start + (end - start) * i as f64 / steps as f64;
    let mut pts: Vec<(f64, f64)> = (0..=steps).map(|i| on_circle(cx, cy, r_out, at(i))).collect();
    if r_in > 0.0 {
        pts.extend((0..=steps).rev().map(|i| on_circle(cx, cy, r_in, at(i))));
    } else {
        pts.push((cx, cy));
    }
    pts
}

/// The share of the whole a slice takes, as it is written: "25%", "33.3%".
fn share_label(span: f64) -> String {
    format!("{}%", otto_core::table::format_number((1000.0 * span).round() / 10.0))
}

/// Where each slice sits on the circle and how its share is written.
struct Slice {
    /// Index into `PlotData::x_levels`.
    cat: usize,
    start: f64,
    end: f64,
    share: String,
    /// The share fits inside the slice, so it is written across it rather than beside it.
    inside: bool,
}

pub fn draw(data: &PlotData, spec: &GraphSpec, theme: &Theme) -> Scene {
    let fs = theme.font_size;
    let cap = CAP_HEIGHT * fs;
    let desc = DESCENT * fs;
    let lw = theme.line_width;
    let black = Stroke { color: Color::BLACK, width: lw };
    let edge = spec.outline.then_some(black);
    let (wmm, hmm) = spec.format.axis_mm();
    let (w, h) = (wmm * PT_PER_MM, hmm * PT_PER_MM);

    let values = slices(data);
    let total: f64 = values.iter().sum();

    // The circle is as large as the plot area allows once it is padded, and sits in the
    // middle of it.
    let d = (w.min(h) - 2.0 * CIRCLE_PAD).max(1.0);
    let r_out = d / 2.0;
    let r_in = if data.kind == GraphKind::Donut { r_out * DONUT_INNER } else { 0.0 };
    let r_mid = (r_out + r_in) / 2.0;
    let band = r_out - r_in;

    // Where every slice lands, and whether its share has room inside it. Worked out before
    // anything is drawn, because a share written outside the circle decides how much room
    // the figure needs around it.
    let mut layout: Vec<Slice> = Vec::new();
    let mut at = 0.0;
    for (cat, &v) in values.iter().enumerate() {
        if v <= 0.0 || total <= 0.0 {
            continue;
        }
        let span = v / total;
        let (start, end) = (at, at + span);
        at = end;
        let share = share_label(span);
        // The slice is as wide as its chord at the text's radius, and as deep as its band.
        // Past a half turn the chord starts closing again, though the slice only gets
        // wider, so anything that big is measured as a half.
        let chord = 2.0 * r_mid * (span.min(0.5) * std::f64::consts::PI).sin();
        let inside = chord >= text_width(&share, fs) + 2.0 * LABEL_PAD && band >= cap + 2.0 * LABEL_PAD;
        layout.push(Slice { cat, start, end, share, inside });
    }

    // Only the categories that actually have a slice; a legend entry for a slice that
    // was never drawn reads as a missing wedge.
    let labels: Vec<&String> = layout.iter().map(|s| &data.x_levels[s.cat]).collect();
    let legend = spec.show_legend && labels.len() > 1;
    let sw = theme.legend_swatch;
    // The shares line up in a column of their own between the swatch and the name.
    let pct_w = layout.iter().map(|s| text_width(&s.share, fs)).fold(0.0, f64::max);
    let legend_w = if legend {
        sw + LEGEND_PAD + pct_w + LEGEND_PAD + labels.iter().map(|l| text_width(l, fs)).fold(0.0, f64::max)
    } else {
        0.0
    };

    // How far the shares that did not fit reach past the circle, measured from its centre.
    let (mut over_l, mut over_r, mut over_t, mut over_b) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for s in layout.iter().filter(|s| !s.inside) {
        let (dx, dy) = on_circle(0.0, 0.0, r_out + OUTSIDE_GAP, (s.start + s.end) / 2.0);
        let tw = text_width(&s.share, fs);
        let (x0, x1) = if dx >= 0.0 { (dx, dx + tw) } else { (dx - tw, dx) };
        over_l = over_l.max(-(x0 + w / 2.0));
        over_r = over_r.max(x1 - w / 2.0);
        over_t = over_t.max(-(dy - cap / 2.0 + h / 2.0));
        over_b = over_b.max(dy + cap / 2.0 + desc - h / 2.0);
    }

    let (left, top) = (theme.pad + over_l, theme.pad + over_t);
    let f = Frame { left, top, width: w, height: h };
    let (cx, cy) = (f.left + w / 2.0, f.top + h / 2.0);

    let mut wedges = Vec::new();
    let mut shares = Vec::new();
    for s in &layout {
        let fill = bar_color(spec.palette, data.x_color(s.cat));
        // One group per slice, named after its category: every slice is a colour of its
        // own, so this is what makes recolouring one wedge in Illustrator a single click.
        wedges.push(Item::Group {
            id: format!("slice-{}", crate::draw::slug(&data.x_levels[s.cat])),
            items: vec![Item::Polygon { points: slice_polygon(cx, cy, r_out, r_in, s.start, s.end), fill: Some(fill), stroke: edge }],
        });
        let mid = (s.start + s.end) / 2.0;
        if s.inside {
            let (tx, ty) = on_circle(cx, cy, r_mid, mid);
            let ink = if fill.luminance() > 0.179 { Color::BLACK } else { Color::WHITE };
            shares.push(Item::Text { x: tx, y: ty + cap / 2.0, text: s.share.clone(), size: fs, anchor: Anchor::Middle, rotate: 0.0, color: ink });
        } else {
            // Too thin to write across: the share goes just outside, beside its own slice,
            // reading away from the circle.
            let (tx, ty) = on_circle(cx, cy, r_out + OUTSIDE_GAP, mid);
            let anchor = if tx >= cx { Anchor::Start } else { Anchor::End };
            shares.push(Item::Text { x: tx, y: ty + cap / 2.0, text: s.share.clone(), size: fs, anchor, rotate: 0.0, color: Color::BLACK });
        }
    }

    let mut items = vec![Item::Group { id: "slices".into(), items: wedges }];
    if !shares.is_empty() {
        items.push(Item::Group { id: "shares".into(), items: shares });
    }
    if legend {
        let x0 = f.right() + over_r + theme.legend_gap;
        let mut rows = Vec::new();
        for (row, s) in layout.iter().enumerate() {
            let y = f.top + row as f64 * theme.legend_row;
            let base = y + theme.legend_row / 2.0 + cap / 2.0;
            rows.push(Item::Rect {
                x: x0,
                y: y + (theme.legend_row - sw) / 2.0,
                w: sw,
                h: sw,
                fill: Some(bar_color(spec.palette, data.x_color(s.cat))),
                stroke: edge,
            });
            // The share first, right-aligned so the names below it still start together.
            rows.push(text(x0 + sw + LEGEND_PAD + pct_w, base, s.share.clone(), fs, Anchor::End, 0.0));
            rows.push(text(x0 + sw + LEGEND_PAD + pct_w + LEGEND_PAD, base, data.x_levels[s.cat].clone(), fs, Anchor::Start, 0.0));
        }
        items.push(Item::Group { id: "legend".into(), items: rows });
    }
    // The title names what the slices add up to, since a pie has no axis to carry it.
    let title_h = if data.y_title.is_empty() { 0.0 } else { cap + desc + theme.title_gap };
    if !data.y_title.is_empty() {
        items.push(Item::Group {
            id: "title".into(),
            items: vec![text(cx, f.bottom() + over_b + theme.title_gap + cap, data.y_title.clone(), fs, Anchor::Middle, 0.0)],
        });
    }
    let legend_h = labels.len() as f64 * theme.legend_row;
    Scene {
        width: left + w + over_r + if legend { theme.legend_gap + legend_w } else { 0.0 } + theme.pad,
        height: (top + h + over_b + title_h + theme.pad).max(if legend { top + legend_h + theme.pad } else { 0.0 }),
        font_family: theme.font_family.to_string(),
        bold: theme.bold,
        plot: f,
        items,
        stats_height: 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_close_the_circle() {
        // A full turn of slices starts at twelve o'clock and comes back to it.
        let p = slice_polygon(0.0, 0.0, 10.0, 0.0, 0.0, 1.0);
        let first = p[0];
        assert!((first.0 - 0.0).abs() < 1e-9 && (first.1 + 10.0).abs() < 1e-9, "starts at the top: {first:?}");
        // Every point of a pie slice is inside the circle, and the last one is its centre.
        assert_eq!(*p.last().unwrap(), (0.0, 0.0));
        assert!(p.iter().all(|&(x, y)| x.hypot(y) <= 10.0 + 1e-9));
        // A donut sector never reaches the centre.
        let d = slice_polygon(0.0, 0.0, 10.0, 5.5, 0.25, 0.5);
        assert!(d.iter().all(|&(x, y)| x.hypot(y) >= 5.5 - 1e-9 && x.hypot(y) <= 10.0 + 1e-9));
    }

    /// A share too wide for its slice is written beside the circle instead of vanishing,
    /// and the figure grows to hold it. The legend carries every share as well.
    #[test]
    fn a_share_that_does_not_fit_goes_outside_the_circle() {
        use crate::scene::Item;
        use otto_core::{DataTable, GraphKind, GraphSpec};
        // One slice takes almost everything, leaving slivers that cannot be written across.
        let mut table = DataTable::new("T1", "t");
        table.columns = vec![
            otto_core::Column::categorical("Cell", &[Some("A".into()), Some("B".into()), Some("C".into())]),
            otto_core::Column::numeric("Count", vec![Some(200.0), Some(2.0), Some(1.0)]),
        ];
        table.nrows = 3;
        let mut spec = GraphSpec::new("G1", "pie", "T1", GraphKind::Pie);
        spec.x = vec!["Cell".into()];
        spec.y = vec!["Count".into()];
        let data = crate::distill::distill(&spec, &table).expect("distilled");
        let scene = draw(&data, &spec, &Theme::default());

        let group = |id: &str| -> Vec<&Item> {
            scene
                .items
                .iter()
                .find_map(|i| match i {
                    Item::Group { id: g, items } if g == id => Some(items.iter().collect::<Vec<_>>()),
                    _ => None,
                })
                .unwrap_or_default()
        };
        let shares: Vec<&String> = group("shares")
            .iter()
            .filter_map(|i| if let Item::Text { text, .. } = i { Some(text) } else { None })
            .collect();
        assert_eq!(shares.len(), 3, "every slice says its share: {shares:?}");
        // The two slivers are written beside the circle, past its edge.
        let (cx, cy) = (scene.plot.left + scene.plot.width / 2.0, scene.plot.top + scene.plot.height / 2.0);
        let r = (scene.plot.width.min(scene.plot.height) - 2.0 * CIRCLE_PAD) / 2.0;
        // Text is placed by its baseline, half a cap height below the point it marks.
        let cap = crate::font::CAP_HEIGHT * Theme::default().font_size;
        let outside = group("shares")
            .iter()
            .filter(|i| matches!(i, Item::Text { x, y, .. } if (x - cx).hypot(y - cap / 2.0 - cy) > r))
            .count();
        assert_eq!(outside, 2, "the two slivers are written outside");
        // The figure grew upwards to hold them.
        assert!(scene.plot.top > Theme::default().pad, "the figure made room above the circle");
        // Nothing is written off the figure.
        for item in group("shares") {
            if let Item::Text { x, y, .. } = item {
                assert!(*x >= 0.0 && *x <= scene.width, "share at x {x} is off a figure {} wide", scene.width);
                assert!(*y >= 0.0 && *y <= scene.height, "share at y {y} is off a figure {} tall", scene.height);
            }
        }
        // Every legend row carries its share next to the name.
        let legend: Vec<String> = group("legend")
            .iter()
            .filter_map(|i| if let Item::Text { text, .. } = i { Some(text.clone()) } else { None })
            .collect();
        assert!(legend.iter().any(|t| t.ends_with('%')), "the legend says the shares: {legend:?}");
        assert!(legend.contains(&"A".to_string()) && legend.contains(&"B".to_string()));
    }
}

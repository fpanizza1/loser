//! The weight chart: the trend line, each weigh-in as a faint dot, and the goal as a dashed line.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use rune::{Color, El, LineCap, Path, Shape, canvas_with};

use crate::theme::p;

pub struct Series {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub weights: Vec<(NaiveDate, f64)>,
    pub trend: Vec<(NaiveDate, f64)>,
    pub goal: Option<f64>,
}

impl Series {
    pub fn new(weights: &BTreeMap<NaiveDate, f64>, trend: &BTreeMap<NaiveDate, f64>, to: NaiveDate, days: i64, goal: Option<f64>) -> Series {
        let from = to - chrono::Duration::days(days - 1);
        Series {
            from,
            to,
            weights: weights.range(from..=to).map(|(d, w)| (*d, *w)).collect(),
            trend: trend.range(from..=to).map(|(d, w)| (*d, *w)).collect(),
            goal,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.weights.is_empty()
    }
}

fn dashed(mut s: Shape, y: f32, w: f32, color: Color) -> Shape {
    let mut x = 0.0;
    while x < w {
        s = s.line([x, y], [(x + 4.0).min(w), y], 1.0, LineCap::Butt, color);
        x += 9.0;
    }
    s
}

/// The chart, drawn to whatever size it's given.
pub fn chart(series: Series) -> El {
    let pal = p();
    canvas_with(move |[w, h], _scale| {
        let mut s = Shape::new();
        if series.weights.is_empty() {
            return s;
        }
        let mut lo = f64::MAX;
        let mut hi = f64::MIN;
        for v in series.weights.iter().map(|x| x.1).chain(series.trend.iter().map(|x| x.1)) {
            lo = lo.min(v);
            hi = hi.max(v);
        }
        // Show the goal when it's near enough not to flatten the line.
        let goal = series.goal.filter(|g| *g > lo - (hi - lo).max(1.5) && *g < hi + (hi - lo).max(1.5));
        if let Some(g) = goal {
            lo = lo.min(g);
            hi = hi.max(g);
        }
        let pad = ((hi - lo) * 0.12).max(0.3);
        lo -= pad;
        hi += pad;
        let span_days = (series.to - series.from).num_days().max(1) as f32;
        let (left, right, top, bottom) = (4.0f32, 8.0f32, 6.0f32, 6.0f32);
        let x = |d: NaiveDate| left + (d - series.from).num_days() as f32 / span_days * (w - left - right);
        let y = |v: f64| top + ((hi - v) / (hi - lo)) as f32 * (h - top - bottom);
        if let Some(g) = goal {
            s = dashed(s, y(g), w, pal.faint);
        }
        for (d, v) in &series.weights {
            let (cx, cy) = (x(*d), y(*v));
            s = s.line([cx - 0.01, cy], [cx + 0.01, cy], 3.2, LineCap::Round, pal.muted.alpha(0.55));
        }
        if series.trend.len() >= 2 {
            let mut path = Path::new().move_to([x(series.trend[0].0), y(series.trend[0].1)]);
            for (d, v) in &series.trend[1..] {
                path = path.line_to([x(*d), y(*v)]);
            }
            s = s.stroke_path(&path, 1.75, LineCap::Round, pal.accent);
        }
        if let Some((d, v)) = series.trend.last() {
            let (cx, cy) = (x(*d), y(*v));
            s = s.line([cx - 0.01, cy], [cx + 0.01, cy], 7.0, LineCap::Round, pal.accent);
        }
        s
    })
}

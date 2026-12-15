//! OLED Mono, dark and light: black (or white) ground, one lime accent. The palette is chosen
//! each frame from Settings › Appearance; small helpers the screens share.

use std::cell::Cell;

use rune::{Color, El, TextStyle, col, el, row, text};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pal {
    pub dark: bool,
    pub bg: Color,
    pub card: Color,
    pub raised: Color,
    pub text: Color,
    pub muted: Color,
    pub faint: Color,
    pub line: Color,
    pub track: Color,
    /// Fills: the scan button, progress, the trend line.
    pub accent: Color,
    /// Accent as text on the ground (darker in light mode, so it reads).
    pub accent_ink: Color,
    pub on_accent: Color,
    /// Within 10 % of the target, and over it.
    pub warn: Color,
    pub over: Color,
    pub scrim: Color,
    pub protein: Color,
    pub carbs: Color,
    pub fat: Color,
}

/// An sRGB hex colour (Rune colours are linear).
fn c(rgb: u32) -> Color {
    Color::srgb(rgb)
}

fn ca(rgb: u32, a: f32) -> Color {
    Color { a, ..Color::srgb(rgb) }
}

pub fn dark() -> Pal {
    Pal {
    dark: true,
    bg: c(0x000000),
    card: c(0x0b0b0b),
    raised: c(0x161616),
    text: c(0xffffff),
    muted: c(0x6b6b6b),
    faint: c(0x3a3a3a),
    line: ca(0xffffff, 0.08),
    track: ca(0xffffff, 0.10),
    accent: c(0xd4ff3a),
    accent_ink: c(0xd4ff3a),
    on_accent: c(0x000000),
    warn: c(0xffb020),
    over: c(0xff5a4f),
    scrim: ca(0x000000, 0.72),
    protein: c(0xffffff),
    carbs: c(0xbdbdbd),
    fat: c(0x7a7a7a),
    }
}

pub fn light() -> Pal {
    Pal {
    dark: false,
    bg: c(0xffffff),
    card: c(0xf5f5f4),
    raised: c(0xededec),
    text: c(0x0a0a0a),
    muted: c(0x737373),
    faint: c(0xc4c4c4),
    line: ca(0x000000, 0.09),
    track: ca(0x000000, 0.08),
    accent: c(0xc6f432),
    accent_ink: c(0x4d7c0f),
    on_accent: c(0x000000),
    warn: c(0xc2700c),
    over: c(0xdc2626),
    scrim: ca(0x000000, 0.40),
    protein: c(0x0a0a0a),
    carbs: c(0x6b6b6b),
    fat: c(0xa8a8a8),
    }
}

thread_local! {
    static PAL: Cell<Pal> = Cell::new(dark());
}

/// The palette for this frame.
pub fn p() -> Pal {
    PAL.with(Cell::get)
}

pub fn set_palette(pal: Pal) {
    PAL.with(|c| c.set(pal));
}

pub const RADIUS: f32 = 6.0;

pub const HERO: TextStyle = TextStyle::new(104.0, 700.0).lh(108.0).features("'tnum' 1");
pub const BIG: TextStyle = TextStyle::new(56.0, 700.0).lh(62.0).features("'tnum' 1");
pub const TITLE: TextStyle = TextStyle::new(22.0, 650.0).lh(28.0);
pub const STAT: TextStyle = TextStyle::new(20.0, 650.0).lh(26.0).features("'tnum' 1");
pub const BODY: TextStyle = TextStyle::new(15.0, 420.0).lh(20.0);
pub const BODY_STRONG: TextStyle = TextStyle::new(15.0, 600.0).lh(20.0).features("'tnum' 1");
pub const SMALL: TextStyle = TextStyle::new(12.0, 450.0).lh(16.0).features("'tnum' 1");
/// The bottom buttons' labels.
pub const LABEL: TextStyle = TextStyle::new(13.0, 600.0).lh(16.0);
/// Uppercase labels ("REMAINING", "TODAY").
pub const CAPS: TextStyle = TextStyle::new(11.0, 550.0).lh(14.0);
pub const KEY: TextStyle = TextStyle::new(26.0, 500.0).lh(30.0).features("'tnum' 1");

/// A spaced-out uppercase label.
pub fn caps(s: &str) -> El {
    let spaced: String = s.to_uppercase().chars().flat_map(|c| [c, '\u{200A}']).collect();
    text(spaced.trim_end().to_owned()).font(CAPS).color(p().muted)
}

/// A whole number without a thousands separator ("1240", "−200").
pub fn whole(v: f64) -> String {
    let r = v.round();
    if r < 0.0 { format!("−{}", -r as i64) } else { format!("{}", r as i64) }
}

/// One decimal, trimmed ("82.4", "60").
pub fn dec(v: f64) -> String {
    let s = format!("{:.1}", v);
    s.strip_suffix(".0").map(str::to_owned).unwrap_or(s)
}

/// A thin horizontal progress bar.
pub fn bar(frac: f64, color: Color, h: f32) -> El {
    let frac = frac.clamp(0.0, 1.0) as f32;
    el().w_full().h(h).fill(p().track).child(el().h(h).w_frac(frac).fill(color).motion(rune::Spring::new(0.35, 0.0)))
}

/// A full-width button: the accent one is the main action.
pub fn button(label: &str, primary: bool) -> El {
    let pal = p();
    let (fill, color) = if primary { (pal.accent, pal.on_accent) } else { (pal.raised, pal.text) };
    let mut b = row().h(52.0).w_full().center().radius(RADIUS).fill(fill).press_scale(0.97).role("button").label(label.to_owned());
    if !primary {
        b = b.border(1.0, pal.line);
    }
    b.child(text(label.to_owned()).font(BODY_STRONG).color(color))
}

/// A small pill ("1 bar · 45 g", "Lunch").
pub fn chip(label: &str, on: bool) -> El {
    let pal = p();
    let (fill, color, border) = if on { (pal.accent, pal.on_accent, pal.accent) } else { (pal.bg, pal.text, pal.line) };
    row().h(34.0).px(12.0).center().radius(17.0).fill(fill).border(1.0, border).press_scale(0.96).role("button").label(label.to_owned()).child(
        text(label.to_owned()).font(SMALL).color(color).nowrap(),
    )
}

/// A full-screen page's header: back arrow, title, and an optional action on the right.
pub fn header(title: &str, action: Option<El>) -> El {
    let back = row()
        .key("back")
        .size(44.0, 44.0)
        .center()
        .role("button")
        .label("Back")
        .press_scale(0.9)
        .child(rune::icon(&rune_kit::glyphs::CHEVRON_LEFT, 20.0).color(p().text))
        .on_press(|s: &mut crate::State| s.back());
    let mut r = row().w_full().h(52.0).center_y().gap(4.0).child(back).child(text(title.to_owned()).font(TITLE).color(p().text).truncate().shrink());
    r = r.child(el().grow(1.0));
    if let Some(a) = action {
        r = r.child(a);
    }
    r
}

/// A labelled section of a settings-style page.
pub fn section(title: &str, body: El) -> El {
    col().w_full().gap(10.0).pt(18.0).child(caps(title)).child(body)
}


/// A row of mutually exclusive options.
pub fn segmented<T: Copy + PartialEq + 'static>(key: &str, options: &[(T, &str)], current: T, set: fn(&mut crate::State, T, &mut rune::Tx)) -> El {
    let pal = p();
    let mut r = row().key(key.to_owned()).w_full().h(40.0).padding(3.0).gap(3.0).radius(RADIUS).fill(pal.card).border(1.0, pal.line);
    for (i, (v, label)) in options.iter().enumerate() {
        let on = *v == current;
        let v = *v;
        r = r.child(
            row()
                .key(format!("{key}-{i}"))
                .grow(1.0)
                .h_full()
                .center()
                .radius(RADIUS - 2.0)
                .fill(if on { pal.text } else { pal.card })
                .role("button")
                .label((*label).to_owned())
                .child(text((*label).to_owned()).font(SMALL).color(if on { pal.bg } else { pal.muted }))
                .on_press(move |s: &mut crate::State, tx: &mut rune::Tx| set(s, v, tx)),
        );
    }
    r
}

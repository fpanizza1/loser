//! The step goal's celebration: a ring that pops in with a check, a shock wave, and confetti
//! bursting out and falling away. About two seconds, then it's gone.

use std::sync::OnceLock;

use rune::{Beat, Easing, El, Sequence, el, text};

use crate::theme::*;

pub static CHECK: rune::Icon = rune::Icon {
    name: "loser-check",
    view: 16.0,
    body: r#"<path d="M3.5 8.5L6.5 11.5L12.5 4.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

/// How long it plays (the state drops it a little after).
pub const SECS: f64 = 2.1;

const BOX: f32 = 320.0;
const PIECES: usize = 18;

static RING: &[Beat] = &[
    Beat::new(0.0).scale(0.3).opacity(0.0),
    Beat::new(0.32).scale(1.08).opacity(1.0).easing(Easing::EASE_OUT),
    Beat::new(0.48).scale(1.0),
    Beat::new(1.6).scale(1.0),
    Beat::new(2.0).scale(1.15).opacity(0.0).easing(Easing::EASE_IN),
];
static WAVE: &[Beat] = &[
    Beat::new(0.0).scale(0.6).opacity(0.0),
    Beat::new(0.2).scale(0.8).opacity(0.8),
    Beat::new(0.85).scale(2.1).opacity(0.0).easing(Easing::EASE_OUT),
];
static INSIDE: &[Beat] = &[
    Beat::new(0.0).scale(0.4).opacity(0.0),
    Beat::new(0.15).scale(0.4).opacity(0.0),
    Beat::new(0.45).scale(1.12).opacity(1.0).easing(Easing::EASE_OUT),
    Beat::new(0.6).scale(1.0),
    Beat::new(1.6).scale(1.0),
    Beat::new(2.0).scale(0.9).opacity(0.0).easing(Easing::EASE_IN),
];
static SCRIM: &[Beat] = &[
    Beat::new(0.0).opacity(0.0),
    Beat::new(0.25).opacity(1.0),
    Beat::new(1.6).opacity(1.0),
    Beat::new(2.05).opacity(0.0),
];

/// Each confetti piece's flight: out from the middle, a turn, then a drop as it fades.
fn flights() -> &'static [&'static [Beat]] {
    static F: OnceLock<Vec<&'static [Beat]>> = OnceLock::new();
    F.get_or_init(|| {
        (0..PIECES)
            .map(|i| {
                let a = i as f32 / PIECES as f32 * std::f32::consts::TAU + (i % 3) as f32 * 0.12;
                let r = if i % 2 == 0 { 125.0 } else { 100.0 };
                let (x, y) = (a.cos() * r, a.sin() * r);
                let spin = if i % 2 == 0 { 2.4 } else { -2.0 };
                let beats: Vec<Beat> = vec![
                    Beat::new(0.0).scale(0.3).opacity(0.0),
                    Beat::new(0.1).scale(0.6).opacity(1.0),
                    Beat::new(0.65).translate(x, y).rotate(spin).easing(Easing::cubic(0.1, 0.8, 0.3, 1.0)),
                    Beat::new(1.5).translate(x * 1.1, y * 1.1 + 70.0).rotate(spin * 2.0).opacity(0.0).easing(Easing::EASE_IN),
                ];
                &*Box::leak(beats.into_boxed_slice())
            })
            .collect()
    })
}

/// `el` centred in the box.
fn mid(e: El, w: f32, h: f32) -> El {
    e.pin(Some((BOX - w) / 2.0), Some((BOX - h) / 2.0), None, None)
}

/// The celebration for play number `id` (a new id replays it), over the whole screen.
pub fn overlay(id: u64, steps: u32) -> El {
    let pal = p();
    let colors = [pal.accent, pal.text, pal.warn, pal.protein];
    let mut burst = el().size(BOX, BOX);
    burst = burst.child(mid(el().key(format!("cel-wave-{id}")).size(150.0, 150.0).radius(75.0).border(2.0, pal.accent).sequence(Sequence::new(WAVE)), 150.0, 150.0));
    for (i, beats) in flights().iter().enumerate() {
        let (w, h) = if i % 3 == 0 { (7.0, 7.0) } else { (6.0, 13.0) };
        let piece = el().key(format!("cel-{id}-{i}")).size(w, h).radius(if i % 3 == 0 { 3.5 } else { 2.0 }).fill(colors[i % colors.len()]).sequence(Sequence::new(beats));
        burst = burst.child(mid(piece, w, h));
    }
    burst = burst.child(mid(el().key(format!("cel-ring-{id}")).size(150.0, 150.0).radius(75.0).fill(pal.bg).border(3.0, pal.accent).sequence(Sequence::new(RING)), 150.0, 150.0));
    let inside = rune::col().center()
        .key(format!("cel-in-{id}"))
        .size(150.0, 150.0)
        .gap(2.0)
        .sequence(Sequence::new(INSIDE))
        .child(rune::icon(&CHECK, 44.0).color(pal.accent_ink))
        .child(text(whole(steps as f64)).font(BODY_STRONG).color(pal.text))
        .child(text("STEP GOAL").font(LABEL).color(pal.muted));
    burst = burst.child(mid(inside, 150.0, 150.0));

    el().w_full()
        .h_full()
        .center()
        .child(el().key(format!("cel-scrim-{id}")).fill(pal.scrim).sequence(Sequence::new(SCRIM)).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)))
        .child(burst)
}

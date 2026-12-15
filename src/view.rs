//! The home screen, and how pages and sheets stack over it.

use rune::{Cx, El, ScrollSpec, Transition, col, el, row, text};
use rune_kit::{Kit, RollingText};

use crate::data::{self, Event, Kind};
use crate::theme::*;
use crate::theme::dark as dark_pal;
use crate::{AmountMode, KcalMode, Screen, State, calc, graph, pages, sheets};

pub static GEAR: rune::Icon = rune::Icon {
    name: "loser-gear",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="2" stroke="currentColor" stroke-width="1.2" fill="none"/><path d="M6.9 2.5H9.1L9.5 4.1L10.8 4.8L12.4 4.3L13.5 6.2L12.3 7.3V8.7L13.5 9.8L12.4 11.7L10.8 11.2L9.5 11.9L9.1 13.5H6.9L6.5 11.9L5.2 11.2L3.6 11.7L2.5 9.8L3.7 8.7V7.3L2.5 6.2L3.6 4.3L5.2 4.8L6.5 4.1Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/>"#,
};

pub static BARCODE: rune::Icon = rune::Icon {
    name: "loser-barcode",
    view: 16.0,
    body: r#"<path d="M2.5 5V3.5A1 1 0 0 1 3.5 2.5H5M11 2.5H12.5A1 1 0 0 1 13.5 3.5V5M13.5 11V12.5A1 1 0 0 1 12.5 13.5H11M5 13.5H3.5A1 1 0 0 1 2.5 12.5V11M5.5 5.5V10.5M7.5 5.5V10.5M9.5 5.5V10.5M11 5.5V10.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" fill="none"/>"#,
};

pub static LABEL_ICON: rune::Icon = rune::Icon {
    name: "loser-label",
    view: 16.0,
    body: r#"<rect x="3" y="2" width="10" height="12" rx="1.5" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M5.5 5.2H10.5M5.5 8H10.5M5.5 10.8H8.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" fill="none"/>"#,
};

pub static PLATE_ICON: rune::Icon = rune::Icon {
    name: "loser-plate",
    view: 16.0,
    body: r#"<path d="M2 12H14M3 12A5 5 0 0 1 13 12M8 7V5.4M6.8 5.4H9.2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static PHOTO_ICON: rune::Icon = rune::Icon {
    name: "loser-photo",
    view: 16.0,
    body: r#"<rect x="2" y="2.75" width="12" height="10.5" rx="1.5" stroke="currentColor" stroke-width="1.3" fill="none"/><circle cx="5.75" cy="6.25" r="1.1" fill="currentColor"/><path d="M2.5 11.2L6.2 8L8.8 10.2L10.8 8.5L13.5 11.2" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static BACKSPACE: rune::Icon = rune::Icon {
    name: "loser-backspace",
    view: 16.0,
    body: r#"<path d="M5.5 3.5H13A1 1 0 0 1 14 4.5V11.5A1 1 0 0 1 13 12.5H5.5L1.8 8Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/><path d="M7.5 6L11 9.5M11 6L7.5 9.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" fill="none"/>"#,
};

pub static LIST: rune::Icon = rune::Icon {
    name: "loser-list",
    view: 16.0,
    body: r#"<path d="M5.5 4H13.5M5.5 8H13.5M5.5 12H13.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" fill="none"/><circle cx="2.8" cy="4" r="0.9" fill="currentColor"/><circle cx="2.8" cy="8" r="0.9" fill="currentColor"/><circle cx="2.8" cy="12" r="0.9" fill="currentColor"/>"#,
};

pub static FOOD: rune::Icon = rune::Icon {
    name: "loser-food",
    view: 16.0,
    body: r#"<path d="M3.5 2V6A1.75 1.75 0 0 0 7 6V2M5.25 2V14M11.5 14V2C10 3 9.5 5.5 9.6 8.5H11.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static SCALE: rune::Icon = rune::Icon {
    name: "loser-scale",
    view: 16.0,
    body: r#"<rect x="1.75" y="2.25" width="12.5" height="11.5" rx="2" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M4.75 7.25A3.25 3.25 0 0 1 11.25 7.25M8 7.25L9.3 5.2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" fill="none"/>"#,
};

/// One of the three bottom buttons: an icon over a short label.
fn dock_button(key: &str, icon: &'static rune::Icon, label: &str, accent: bool, f: fn(&mut State)) -> El {
    let (fill, ink) = if accent { (p().accent, p().on_accent) } else { (p().card, p().text) };
    let mut b = col()
        .key(key.to_owned())
        .h(64.0)
        .grow(1.0)
        .center()
        .gap(5.0)
        .radius(RADIUS)
        .fill(fill)
        .press_scale(0.96)
        .role("button")
        .label(label.to_owned())
        .child(rune::icon(icon, 20.0).color(ink))
        .child(text(label.to_owned()).font(LABEL).color(ink).nowrap());
    if !accent {
        b = b.border(1.0, p().line);
    }
    b.on_press(f)
}

/// A square icon button for a header.
pub fn icon_button(key: &str, icon: &'static rune::Icon, label: &str, f: fn(&mut State)) -> El {
    row().key(key.to_owned()).size(44.0, 44.0).center().role("button").label(label.to_owned()).press_scale(0.9).child(rune::icon(icon, 20.0).color(p().muted)).on_press(f)
}

pub struct Frame {
    pub top: f32,
    pub bottom: f32,
    pub keyboard: f32,
    pub h: f32,
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let [top, right, bottom, left] = cx.safe_area();
    let keyboard = cx.keyboard_inset();
    let (w, h) = cx.window_size();
    let _ = w;
    let fr = Frame { top, bottom, keyboard, h };
    let dark = match s.store.settings.appearance {
        crate::data::Appearance::Dark => true,
        crate::data::Appearance::Light => false,
        crate::data::Appearance::System => cx.system_dark(),
    };
    set_palette(if dark { dark_pal() } else { light() });
    crate::widget::sync(s, dark);
    let k = Kit::neutral(dark);

    // The page under any sheets: the last full page on the stack, else home.
    let page_at = s.stack.iter().rposition(|x| !x.is_sheet());
    let page = match page_at.map(|i| &s.stack[i]) {
        Some(Screen::Product(f)) => pages::product(s, f, &fr),
        Some(Screen::Plate(f)) => pages::plate(s, f, &fr),
        Some(Screen::Meal(m)) => pages::meal(s, m, &fr),
        Some(Screen::Profile(f, setup)) => pages::profile(s, f, *setup, &fr),
        Some(Screen::Scan(sc)) => pages::scan(s, sc, &fr),
        Some(Screen::Foods(q)) => pages::foods(s, q, &fr),
        Some(Screen::Crash(t)) => pages::crash(t, &fr),
        _ => home(s, &k, &fr),
    };
    let page = el().key(format!("page-{}", page_at.map_or(0, |i| i + 1))).w_full().h_full().fill(p().bg).transition(Transition::opacity()).child(page);

    let mut root = el().w_full().h_full().fill(p().bg).pl(left).pr(right).child(page);

    // Sheets above the page.
    let sheet_at = page_at.map_or(0, |i| i + 1);
    if let Some(top_sheet) = s.stack.get(sheet_at..).and_then(|v| v.last()) {
        let body = match top_sheet {
            Screen::Kcal(k) => sheets::kcal(s, k, &fr),
            Screen::Weight(d) => sheets::weight(s, d, &fr),
            Screen::Amount(a) => sheets::amount(s, a, &fr),
            Screen::Actions(id) => sheets::actions(s, id, &fr),
            Screen::ScanMenu(then) => sheets::scan_menu(s, then, &fr),
            _ => el(),
        };
        let scrim = el().key("scrim").w_full().h_full().fill(p().scrim).transition(Transition::opacity()).on_press(|s: &mut State| s.back());
        let sheet = col()
            .key(format!("sheet-{}", s.stack.len()))
            .w_full()
            .fill(p().card)
            .clip_corners([16.0, 16.0, 0.0, 0.0])
            .border_sides([1.0, 0.0, 0.0, 0.0], p().line)
            .px(20.0)
            .pt(10.0)
            .pb(fr.bottom.max(fr.keyboard) + 16.0)
            .transition(Transition::move_edge(rune::Edge::Bottom))
            .child(el().w(36.0).h(4.0).radius(2.0).fill(p().faint).self_center().mb(10.0))
            .child(body);
        root = root
            .child(scrim.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)))
            .child(col().w_full().pin(Some(0.0), None, Some(0.0), Some(0.0)).child(sheet));
    }

    if let Some(id) = s.celebrating {
        let steps = s.store.steps.get(&crate::data::today()).copied().unwrap_or(0);
        root = root.child(crate::celebrate::overlay(id, steps).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)));
    }

    if let Some((id, msg)) = &s.toast {
        let lift = fr.bottom.max(fr.keyboard) + 96.0;
        let t = row()
            .key(format!("toast-{id}"))
            .px(16.0)
            .h(40.0)
            .center()
            .radius(20.0)
            .fill(p().raised)
            .border(1.0, p().line)
            .transition(Transition::offset(0.0, 12.0))
            .child(text(msg.clone()).font(SMALL).color(p().text).truncate());
        root = root.child(row().w_full().justify_center().px(24.0).pin(Some(0.0), None, Some(0.0), Some(lift)).child(t));
    }
    root
}

fn home(s: &State, k: &Kit, fr: &Frame) -> El {
    let st = &s.store.settings;
    let today = data::today();
    let eaten = s.store.eaten(s.day);
    // Walking adds to the day: the target plus the steps' calories.
    let walked = s.store.steps_kcal(s.day);
    let budget = st.target_kcal + walked;
    let left = budget - eaten.kcal;
    let frac = if budget > 0.0 { eaten.kcal / budget } else { 0.0 };
    // White while there's room, amber in the last 10 %, red once over.
    let tone = if left < 0.0 {
        p().over
    } else if left < budget * 0.1 {
        p().warn
    } else {
        p().text
    };

    // Header: the day, with arrows to step through days, and settings.
    let day_label = if s.day == today {
        s.day.format("%a %-d %b").to_string()
    } else if s.day == today.pred_opt().unwrap_or(today) {
        format!("Yesterday · {}", s.day.format("%a %-d %b"))
    } else {
        s.day.format("%a %-d %b").to_string()
    };
    let arrow = |key: &str, glyph: &'static rune::Icon, on: bool, by: i64| {
        let r = row().key(key.to_owned()).size(36.0, 44.0).center().role("button").label(if by < 0 { "Previous day" } else { "Next day" });
        if on {
            r.press_scale(0.9).child(rune::icon(glyph, 16.0).color(p().muted)).on_press(move |s: &mut State| s.shift_day(by))
        } else {
            r.child(rune::icon(glyph, 16.0).color(p().faint))
        }
    };
    let header = row()
        .w_full()
        .h(44.0)
        .center_y()
        .child(arrow("prev-day", &rune_kit::glyphs::CHEVRON_LEFT, true, -1))
        .child(
            row()
                .key("day")
                .h(44.0)
                .center_y()
                .role("button")
                .label("Today")
                .child(caps(&day_label))
                .on_press(|s: &mut State| s.day = data::today()),
        )
        .child(arrow("next-day", &rune_kit::glyphs::CHEVRON_RIGHT, s.day < today, 1))
        .child(el().grow(1.0))
        .child(icon_button("foods", &LIST, "Products and meals", |s| s.stack.push(Screen::Foods(crate::edit("")))))
        .child(icon_button("settings", &GEAR, "Settings", |s| {
            let f = s.profile_form();
            s.stack.push(Screen::Profile(f, false));
        }));

    // Calories left: the biggest thing on screen, rolling as it changes.
    let number = RollingText::new("left", whole(left)).value(left).font(HERO).color(tone).build(k);
    let untracked = s.store.untracked_macros(s.day);
    let hero = col()
        .w_full()
        .pt(18.0)
        .child(caps(if left < 0.0 { "Over" } else { "Remaining" }))
        .child(row().pt(6.0).child(if left < 0.0 { RollingText::new("left", whole(-left)).value(-left).font(HERO).color(tone).build(k) } else { number }))
        .child(el().h(14.0))
        .child(bar(frac, if left < 0.0 { p().over } else { p().accent }, 2.0))
        .child(
            row()
                .w_full()
                .pt(6.0)
                .child(text(format!("{} IN", whole(eaten.kcal))).font(SMALL).color(p().muted))
                .child(el().grow(1.0))
                .child(text(format!("{} TARGET", whole(st.target_kcal))).font(SMALL).color(p().muted)),
        );

    // Macros: three thin bars. A dot when some calories today came without macros.
    let macro_col = |key: &str, name: &str, v: Option<f64>, goal: f64, color: rune::Color| {
        let v = v.unwrap_or(0.0);
        col()
            .key(key.to_owned())
            .grow(1.0)
            .gap(6.0)
            .child(
                row()
                    .w_full()
                    .child(text(name.to_owned()).font(SMALL).color(p().muted))
                    .child(el().grow(1.0))
                    .child(text(format!("{}", whole(v))).font(SMALL).color(p().text))
                    .child(text(format!("/{}g", whole(goal))).font(SMALL).color(p().muted)),
            )
            .child(bar(if goal > 0.0 { v / goal } else { 0.0 }, color, 3.0))
    };
    let mut macros = row()
        .w_full()
        .gap(14.0)
        .pt(22.0)
        .child(macro_col("m-p", "P", eaten.p, st.protein_g, p().protein))
        .child(macro_col("m-c", "C", eaten.c, st.carbs_g, p().carbs))
        .child(macro_col("m-f", "F", eaten.f, st.fat_g, p().fat));
    if untracked {
        macros = macros.child(text("·").font(SMALL).color(p().muted).help("Some calories have no macros"));
    }

    // Weight: trend, weekly rate, the chart.
    let u = st.units;
    let weights = s.store.weights();
    let trend = calc::trend(&weights);
    // Shown in the person's units (stored in kg).
    let shown = |m: &std::collections::BTreeMap<chrono::NaiveDate, f64>| m.iter().map(|(d, v)| (*d, u.show_kg(*v))).collect::<std::collections::BTreeMap<_, _>>();
    let (weights_u, trend_u) = (shown(&weights), shown(&trend));
    let rate = calc::weekly_rate(&trend).map(|r| u.show_kg(r));
    let trend_now = trend_u.range(..=s.day).next_back().map(|(_, v)| *v);
    let series = graph::Series::new(&weights_u, &trend_u, s.day, s.range, Some(u.show_kg(st.goal_kg)));
    let rate_text = match rate {
        Some(r) if r <= -0.05 => format!("▼ {} / wk", dec(-r)),
        Some(r) if r >= 0.05 => format!("▲ {} / wk", dec(r)),
        Some(_) => "steady".into(),
        None => String::new(),
    };
    let chart_body = if series.is_empty() {
        col().w_full().h(110.0).center().child(text("No weigh-ins").font(SMALL).color(p().muted))
    } else {
        graph::chart(series).w_full().h(110.0)
    };
    let weight_card = col()
        .key("weight")
        .w_full()
        .mt(22.0)
        .padding(14.0)
        .gap(8.0)
        .fill(p().card)
        .border(1.0, p().line)
        .radius(RADIUS)
        .role("button")
        .label("Weight trend: tap to change the range")
        .child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(text(trend_now.map(|v| format!("{:.1}", v)).unwrap_or_else(|| "—".into())).font(STAT).color(p().text))
                .child(text(format!("{} trend", u.weight())).font(SMALL).color(p().muted))
                .child(el().grow(1.0))
                .child(text(rate_text).font(BODY_STRONG).color(p().accent_ink))
                .child(text(format!("  {}d", s.range)).font(SMALL).color(p().muted)),
        )
        .child(chart_body)
        .on_press(|s: &mut State| {
            s.range = match s.range {
                30 => 90,
                90 => 365,
                _ => 30,
            }
        });

    // The day's entries.
    let entries = s.store.entries(s.day);
    let steps = if st.steps { col().w_full().pt(22.0).child(caps("Steps")).child(steps_row(s, walked)) } else { el() };
    let mut list = col().w_full().pt(22.0).gap(0.0).child(caps(if s.day == today { "Today" } else { "That day" }));
    if entries.is_empty() {
        list = list.child(text("Empty").font(BODY).color(p().faint).pt(14.0));
    }
    for e in entries {
        list = list.child(entry_row(s, e));
    }

    let content = col()
        .w_full()
        .px(20.0)
        .pt(fr.top + 6.0)
        .pb(24.0)
        .child(header)
        .child(update_card(s))
        .child(hero)
        .child(macros)
        .child(weight_card)
        .child(steps)
        .child(list);

    // The three buttons, or the selection bar.
    let actions = match &s.selecting {
        Some(sel) => {
            let n = sel.len();
            row()
                .w_full()
                .gap(10.0)
                .child(button("Cancel", false).key("sel-cancel").grow(1.0).on_press(|s: &mut State| s.selecting = None))
                .child(
                    button(&format!("Save {n} as meal"), true)
                        .key("sel-save")
                        .grow(2.0)
                        .opacity(if n == 0 { 0.4 } else { 1.0 })
                        .on_press(|s: &mut State| {
                            if s.selecting.as_ref().is_some_and(|v| !v.is_empty()) {
                                s.selection_to_meal();
                            }
                        }),
                )
        }
        None => {
            let kcal = dock_button("btn-kcal", &FOOD, "Food / exercise", false, |s| s.open_kcal(KcalMode::Log));
            let scan = dock_button("btn-scan", &BARCODE, "Scan", true, |s| s.open_scan_menu(AmountMode::Log));
            let kg = dock_button("btn-kg", &SCALE, "Add weight", false, |s| s.open_weight());
            row().w_full().gap(10.0).child(kcal).child(scan).child(kg)
        }
    };
    let dock = col().w_full().px(20.0).pt(10.0).pb(fr.bottom + 14.0).fill(p().bg).child(actions);

    col()
        .w_full()
        .h_full()
        .child(col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(content).key("home-scroll"))
        .child(dock)
}

/// The day's steps: always there with steps on, updated from Health Connect.
/// A newer release: Update, its progress, or what went wrong.
fn update_card(s: &State) -> El {
    use crate::update::Update;
    let Some(r) = s.update.release() else { return el() };
    let (title, right, tappable) = match &s.update {
        Update::Downloading(_, pct) => (format!("Downloading {}", r.version), format!("{pct}%"), false),
        Update::Installing(_) => (format!("Installing {}", r.version), "Confirm".to_owned(), false),
        Update::Failed(_, e) => (e.clone(), "Retry".to_owned(), true),
        _ => (format!("Update to {}", r.version), "Update".to_owned(), true),
    };
    let mut card = row()
        .key("update")
        .w_full()
        .h(48.0)
        .mt(10.0)
        .px(16.0)
        .gap(12.0)
        .center_y()
        .radius(RADIUS)
        .fill(p().card)
        .border(1.0, p().line)
        .child(text(title).font(BODY).color(p().text).truncate().grow(1.0))
        .child(text(right).font(BODY_STRONG).color(if tappable { p().accent_ink } else { p().muted }));
    if tappable {
        card = card.role("button").press_scale(0.98).on_press(|s: &mut State| s.start_update());
    }
    card
}

fn steps_row(s: &State, walked: f64) -> El {
    let n = s.store.steps.get(&s.day).copied().unwrap_or(0);
    let goal = s.store.step_goal();
    let line = row()
        .w_full()
        .h(46.0)
        .center_y()
        .gap(12.0)
        .child(text(format!("+{}", whole(walked))).font(BODY_STRONG).color(p().accent_ink).w(64.0))
        .child(text(format!("{} steps", whole(n as f64))).font(BODY).color(p().text))
        .child(el().grow(1.0))
        .child(text(format!("Goal {}", whole(goal as f64))).font(SMALL).color(if n >= goal { p().accent_ink } else { p().muted }));
    col()
        .key("entry-steps")
        .w_full()
        .role("button")
        .label("Steps")
        .child(line)
        .child(bar(n as f64 / goal.max(1) as f64, p().accent, 2.0))
        .on_press(|s: &mut State| s.refresh_steps())
}

fn entry_row(s: &State, e: &Event) -> El {
    let n = e.nutr().unwrap_or_default();
    let (name, sub) = match &e.kind {
        Kind::Quick { label, .. } => (if label.is_empty() { if n.kcal < 0.0 { "Correction".into() } else { "Quick add".into() } } else { label.clone() }, String::new()),
        Kind::Food { label, g, food, .. } => {
            let ml = s.store.foods.get(food).is_some_and(|f| f.ml);
            (label.clone(), amount_text(s, *g, ml))
        }
        Kind::Meal { label, portions, g, .. } => {
            let amount = match (portions, g) {
                (_, Some(g)) => amount_text(s, *g, false),
                (Some(p), _) if (*p - 1.0).abs() < 1e-9 => String::new(),
                (Some(p), _) => format!("× {}", dec(*p)),
                _ => String::new(),
            };
            (format!("◆ {label}"), amount)
        }
        _ => (String::new(), String::new()),
    };
    let sign = if n.kcal < 0.0 { whole(n.kcal) } else { format!("+{}", whole(n.kcal)) };
    let selected = s.selecting.as_ref().map(|v| v.contains(&e.id));
    let id = e.id.clone();
    let id2 = e.id.clone();
    let mut r = row()
        .key(format!("entry-{}", e.id))
        .w_full()
        .h(48.0)
        .center_y()
        .gap(12.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], p().line)
        .role("button")
        .label(name.clone());
    if let Some(on) = selected {
        r = r.child(
            el().size(18.0, 18.0)
                .radius(4.0)
                .border(1.5, if on { p().accent } else { p().muted })
                .fill(if on { p().accent } else { p().bg })
                .child(if on { rune::icon(&rune_kit::glyphs::CHECK_SMALL, 16.0).color(p().on_accent) } else { el() }),
        );
    }
    r = r
        .child(text(sign).font(BODY_STRONG).color(if n.kcal < 0.0 { p().accent_ink } else { p().text }).w(64.0))
        .child(text(name).font(BODY).color(p().text).truncate().shrink())
        .child(if sub.is_empty() { el() } else { text(sub).font(SMALL).color(p().muted).nowrap() })
        .child(el().grow(1.0))
        .child(text(e.t.format("%H:%M").to_string()).font(SMALL).color(p().muted));
    r.on_press(move |s: &mut State| {
        if s.selecting.is_some() {
            s.toggle_selected(&id);
        } else {
            s.edit_entry(&id);
        }
    })
    .on_long_press(move |s: &mut State, _, tx| {
        if s.selecting.is_none() {
            tx.haptic(rune::Haptic::Impact(rune::ImpactStrength::Medium));
            s.stack.push(Screen::Actions(id2.clone()));
        }
    })
}

/// A logged amount: "60 g", "250 ml", or "2.1 oz" / "8.5 fl oz" in imperial (1 fl oz taken as
/// 1 oz of water: close enough for a diary).
pub fn amount_text(s: &State, g: f64, ml: bool) -> String {
    match (s.store.settings.units, ml) {
        (crate::data::Units::Metric, false) => format!("{} g", dec(g)),
        (crate::data::Units::Metric, true) => format!("{} ml", dec(g)),
        (crate::data::Units::Imperial, false) => format!("{} oz", dec((g / crate::data::G_PER_OZ * 10.0).round() / 10.0)),
        (crate::data::Units::Imperial, true) => format!("{} fl oz", dec((g / crate::data::G_PER_OZ * 10.0).round() / 10.0)),
    }
}

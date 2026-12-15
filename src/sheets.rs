//! The sheets that slide up over the page: calories (with search), weight, amount, and an
//! entry's actions.

use rune::{El, InputMode, ScrollSpec, Tx, col, el, row, text, text_input};

use crate::data::{Event, Kind, Units};
use crate::search::{self, Hit};
use crate::theme::*;
use crate::view::{BACKSPACE, BARCODE, Frame, LABEL_ICON, PHOTO_ICON, PLATE_ICON, amount_text};
use crate::{AmountMode, AmountOf, AmountSheet, AmountUnit, KcalMode, KcalSheet, ScanKind, Screen, State, data};

/// A 3 × 4 keypad. The bottom-left key is `.` (decimals), `±` (sign) or nothing.
fn pad(key: &str, corner: Option<char>, on: fn(&mut State, char)) -> El {
    let k = |label: char| -> El {
        let pal = p();
        let face = match label {
            '⌫' => rune::icon(&BACKSPACE, 22.0).color(pal.text),
            c => text(c.to_string()).font(KEY).color(pal.text),
        };
        row()
            .key(format!("{key}-{label}"))
            .grow(1.0)
            .h(54.0)
            .center()
            .radius(RADIUS)
            .press_scale(0.94)
            .preserve_focus_on_press(true)
            .role("button")
            .label(match label {
                '⌫' => "Delete".to_owned(),
                '±' => "Plus or minus".to_owned(),
                c => c.to_string(),
            })
            .child(face)
            .on_press(move |s: &mut State| on(s, label))
    };
    let blank = || el().grow(1.0).h(54.0);
    let mut grid = col().w_full().gap(4.0);
    for r in [['1', '2', '3'], ['4', '5', '6'], ['7', '8', '9']] {
        grid = grid.child(row().w_full().gap(4.0).children(r.map(k)));
    }
    let corner = match corner {
        Some(c) => k(c),
        None => blank(),
    };
    grid.child(row().w_full().gap(4.0).child(corner).child(k('0')).child(k('⌫')))
}

fn display(value: &str, unit: &str, color: rune::Color) -> El {
    let pal = p();
    let shown = if value.is_empty() { "0".to_owned() } else { value.to_owned() };
    row()
        .w_full()
        .items_end()
        .gap(8.0)
        .py(6.0)
        .child(text(shown).font(BIG).color(if value.is_empty() { pal.faint } else { color }))
        .child(text(unit.to_owned()).font(BODY).color(pal.muted).pb(10.0))
}

fn field(edit: &rune::TextEdit, key: &str, placeholder: &str, mode: InputMode, lens: fn(&mut State) -> Option<&mut rune::TextEdit>) -> El {
    let pal = p();
    text_input(edit, BODY)
        .key(key.to_owned())
        .label(placeholder.to_owned())
        .placeholder(placeholder.to_owned(), pal.muted)
        .input_mode(mode)
        .color(pal.text)
        .w_full()
        .px(12.0)
        .py(12.0)
        .radius(RADIUS)
        .fill(pal.bg)
        .border(1.0, pal.line)
        .on_edit_opt(lens)
}

// The calories sheet.

pub fn kcal(s: &State, k: &KcalSheet, fr: &Frame) -> El {
    let pal = p();
    let searching = !k.search.text.trim().is_empty();
    let scan_btn = row()
        .key("kcal-scan")
        .size(44.0, 44.0)
        .center()
        .radius(RADIUS)
        .fill(pal.bg)
        .border(1.0, pal.line)
        .role("button")
        .label("Scan")
        .press_scale(0.92)
        .child(rune::icon(&BARCODE, 20.0).color(pal.text))
        .on_press(|s: &mut State| {
            let then = if s.kcal_sheet().is_some_and(|k| k.mode == KcalMode::Pick) { AmountMode::Pick } else { AmountMode::Log };
            s.open_scan_menu(then);
        });
    let search_field = field(&k.search, "search", "Search foods and meals", InputMode::Search, |s| s.kcal_sheet().map(|k| &mut k.search))
        .grow(1.0);
    let mut top = row().w_full().gap(8.0).child(search_field);
    if !matches!(k.mode, KcalMode::Edit(_)) {
        top = top.child(scan_btn);
    }
    let body = if searching { results(s, k, fr) } else { calories(s, k) };
    col().w_full().gap(12.0).child(top).child(body)
}

fn result_row(key: String, name: String, sub: String, right: String, f: impl Fn(&mut State) + 'static) -> El {
    let pal = p();
    row()
        .key(key)
        .w_full()
        .h(54.0)
        .center_y()
        .gap(10.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.line)
        .role("button")
        .label(name.clone())
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(text(name).font(BODY).color(pal.text).truncate())
                .child(if sub.is_empty() { el() } else { text(sub).font(SMALL).color(pal.muted).truncate() }),
        )
        .child(text(right).font(SMALL).color(pal.muted).nowrap())
        .on_press(f)
}

fn results(s: &State, k: &KcalSheet, fr: &Frame) -> El {
    let q = k.search.text.trim().to_owned();
    let mut list = col().w_full();
    let hits = search::local(&s.store, &s.usage, &q, data::today(), 30);
    for hit in hits {
        match hit {
            Hit::Meal(id) => {
                let Some(m) = s.store.meal(&id) else { continue };
                let per = m.total(&s.store.foods).kcal / m.portions.max(1.0);
                let sub = format!("meal · {} item{}", m.items.len(), if m.items.len() == 1 { "" } else { "s" });
                let id2 = id.clone();
                list = list.child(result_row(format!("hit-m-{id}"), format!("◆ {}", m.name), sub, format!("{} / portion", whole(per)), move |s| s.pick(AmountOf::Meal(id2.clone()))));
            }
            Hit::Food(id) => {
                let Some(f) = s.store.foods.get(&id) else { continue };
                let id2 = id.clone();
                list = list.child(result_row(format!("hit-f-{id}"), f.name.clone(), f.brand.clone(), format!("{} / 100 {}", whole(f.kcal), f.unit()), move |s| {
                    s.pick(AmountOf::Food(id2.clone()))
                }));
            }
        }
    }
    let q2 = q.clone();
    list = list.child(result_row("new-product".into(), format!("＋ New product “{q}”"), String::new(), String::new(), move |s| s.new_product(&q2, None, None)));
    if k.mode == KcalMode::Log {
        let q3 = q.clone();
        list = list.child(result_row("new-meal".into(), format!("＋ New meal “{q}”"), String::new(), String::new(), move |s| s.new_meal(&q3)));
    }
    let max = (fr.h - fr.top - fr.keyboard.max(fr.bottom) - 160.0).clamp(160.0, 520.0);
    col().w_full().max_h(max).scroll(ScrollSpec::default()).key("results").child(list)
}

fn kcal_key(s: &mut State, key: char) {
    let Some(k) = s.kcal_sheet() else { return };
    if key == '±' {
        k.neg = !k.neg;
    } else {
        State::pad_key(&mut k.digits, key, false, 5);
    }
}

fn calories(s: &State, k: &KcalSheet) -> El {
    let pal = p();
    let sign = if k.neg { "−" } else { "+" };
    let value = if k.digits.is_empty() { String::new() } else { format!("{sign}{}", k.digits) };
    let mut c = col().w_full().gap(10.0).child(display(&value, "kcal", if k.neg { pal.accent_ink } else { pal.text }));
    if k.mode == KcalMode::Log && !k.more {
        let labels = s.recent_labels();
        if !labels.is_empty() {
            let mut chips = row().w_full().gap(6.0).scroll_x();
            for (i, (label, kcal)) in labels.into_iter().enumerate() {
                let on = k.label.text == label;
                let l2 = label.clone();
                chips = chips.child(chip(&label, on).key(format!("label-{i}")).on_press(move |s: &mut State| {
                    if let Some(k) = s.kcal_sheet() {
                        k.label = crate::edit(l2.clone());
                        k.digits = format!("{}", kcal.round() as i64);
                        k.neg = false;
                    }
                }));
            }
            c = c.child(chips.child(el().grow(1.0)).key("labels"));
        }
    }
    if k.more {
        let name_hint = if k.mode == KcalMode::Pick { "Ingredient name" } else { "Label (optional)" };
        c = c.child(field(&k.label, "label", name_hint, InputMode::Text, |s| s.kcal_sheet().map(|k| &mut k.label))).child(
            row()
                .w_full()
                .gap(6.0)
                .child(field(&k.p, "p", "Protein g", InputMode::Decimal, |s| s.kcal_sheet().map(|k| &mut k.p)).grow(1.0))
                .child(field(&k.c, "c", "Carbs g", InputMode::Decimal, |s| s.kcal_sheet().map(|k| &mut k.c)).grow(1.0))
                .child(field(&k.f, "f", "Fat g", InputMode::Decimal, |s| s.kcal_sheet().map(|k| &mut k.f)).grow(1.0)),
        );
    } else {
        let more = if k.mode == KcalMode::Pick { "Name, macros" } else { "Label, macros" };
        c = c.child(
            row()
                .key("more")
                .h(32.0)
                .center_y()
                .role("button")
                .child(text(format!("＋ {more}")).font(SMALL).color(pal.muted))
                .on_press(|s: &mut State| {
                    if let Some(k) = s.kcal_sheet() {
                        k.more = true;
                    }
                }),
        );
    }
    let action = match k.mode {
        KcalMode::Log => "Log",
        KcalMode::Pick => "Add ingredient",
        KcalMode::Edit(_) => "Save",
    };
    let ready = k.digits.parse::<f64>().is_ok_and(|v| v > 0.0);
    c.child(pad("kcal-pad", Some('±'), kcal_key))
        .child(button(action, true).key("kcal-ok").opacity(if ready { 1.0 } else { 0.4 }).on_press(|s: &mut State, tx: &mut Tx| s.submit_kcal(tx)))
}

// Weight.

fn weight_key(s: &mut State, key: char) {
    if let Some(Screen::Weight(d)) = s.stack.last_mut() {
        State::pad_key(d, key, true, 5);
    }
}

pub fn weight(s: &State, digits: &str, _fr: &Frame) -> El {
    let pal = p();
    let u = s.units();
    let title = if s.day == data::today() { "Weight today".to_owned() } else { format!("Weight on {}", s.day.format("%a %-d %b")) };
    col()
        .w_full()
        .gap(10.0)
        .child(caps(&title))
        .child(display(digits, u.weight(), pal.text))
        .child(pad("kg-pad", Some('.'), weight_key))
        .child(button("Save", true).key("kg-ok").on_press(|s: &mut State, tx: &mut Tx| s.submit_weight(tx)))
}

// Amount.

fn amount_key(s: &mut State, key: char) {
    if let Some(Screen::Amount(a)) = s.stack.last_mut() {
        if a.fresh {
            a.fresh = false;
            if key.is_ascii_digit() {
                a.digits.clear();
            }
        }
        State::pad_key(&mut a.digits, key, true, 6);
    }
}

fn set_amount(s: &mut State, v: String) {
    if let Some(Screen::Amount(a)) = s.stack.last_mut() {
        a.digits = v;
        a.fresh = true;
    }
}

fn unit_pill(key: String, label: String, active: bool, u: AmountUnit) -> El {
    let pal = p();
    let (fill, color, border) = if active { (pal.text, pal.bg, pal.text) } else { (pal.bg, pal.text, pal.line) };
    row()
        .key(key)
        .h(36.0)
        .px(12.0)
        .center()
        .radius(RADIUS)
        .fill(fill)
        .border(1.0, border)
        .press_scale(0.96)
        .role("button")
        .label(label.clone())
        .child(text(label).font(SMALL).color(color).nowrap())
        .on_press(move |s: &mut State| s.set_amount_unit(u))
}

fn macros_line(n: &data::Nutr) -> String {
    let g = |v: Option<f64>| v.map(|v| format!("{}", dec((v * 10.0).round() / 10.0))).unwrap_or_else(|| "–".into());
    format!("P {}  C {}  F {}", g(n.p), g(n.c), g(n.f))
}

pub fn amount(s: &State, a: &AmountSheet, _fr: &Frame) -> El {
    let pal = p();
    let u = s.units();
    let mut c = col().w_full().gap(10.0);
    let mut unit_row = row().w_full().gap(6.0).scroll_x().key("amount-units");
    let mut chips = row().w_full().gap(6.0).scroll_x().key("amount-chips");
    let mut links = row().w_full().gap(16.0);
    let unit_label: String;
    let mut equiv = String::new();
    let mut is_ml = false;
    let is_meal = matches!(a.of, AmountOf::Meal(_));

    match &a.of {
        AmountOf::Food(id) => {
            let Some(f) = s.store.foods.get(id) else { return c.child(text("This product is gone").font(BODY).color(pal.muted)) };
            is_ml = f.ml;
            let metric_u = if f.ml { "ml" } else { "g" };
            let imp_u = if f.ml { "fl oz" } else { "oz" };

            c = c.child(text(f.title()).font(TITLE).color(pal.text).truncate()).child(
                text(format!("{} kcal per 100 {}  ·  {}", whole(f.kcal), f.unit(), macros_line(&f.per_100())))
                    .font(SMALL)
                    .color(pal.muted)
                    .truncate(),
            );

            // Unit picker: user's weight/volume unit, then product portions/servings, then alternate weight unit.
            let (first_u, first_lbl, second_u, second_lbl) = if u == Units::Imperial {
                (AmountUnit::Oz, imp_u, AmountUnit::Grams, metric_u)
            } else {
                (AmountUnit::Grams, metric_u, AmountUnit::Oz, imp_u)
            };
            unit_row = unit_row.child(unit_pill("u-w1".into(), first_lbl.into(), a.unit == first_u, first_u));
            for (i, sv) in f.servings.iter().enumerate() {
                let lbl = format!("{} · {}", sv.label, amount_text(s, sv.grams, f.ml));
                unit_row = unit_row.child(unit_pill(format!("u-sv-{i}"), lbl, a.unit == AmountUnit::Serving(i), AmountUnit::Serving(i)));
            }
            unit_row = unit_row.child(unit_pill("u-w2".into(), second_lbl.into(), a.unit == second_u, second_u));

            unit_label = match a.unit {
                AmountUnit::Grams => metric_u.into(),
                AmountUnit::Oz => imp_u.into(),
                AmountUnit::Serving(i) => match f.servings.get(i) {
                    Some(sv) => {
                        if let Some(t) = a.digits.parse::<f64>().ok().filter(|v| *v > 0.0) {
                            equiv = format!("· {}", amount_text(s, t * sv.grams, f.ml));
                        }
                        if a.digits == "1" { sv.label.clone() } else { format!("× {}", sv.label) }
                    }
                    None => metric_u.into(),
                },
                AmountUnit::Portions => "portions".into(),
            };

            let fid = id.clone();
            links = links.child(
                text("Edit product").font(SMALL).color(pal.muted).key("edit-product").role("button").on_press(move |s: &mut State| s.edit_product(&fid)),
            );
        }
        AmountOf::Meal(id) => {
            let Some(m) = s.store.meal(id) else { return c.child(text("This meal is gone").font(BODY).color(pal.muted)) };
            let total = m.total(&s.store.foods);
            let per = if m.portions > 1.0 {
                format!("{} kcal per portion ({} portions)", whole(total.kcal / m.portions), dec(m.portions))
            } else {
                format!("{} kcal", whole(total.kcal))
            };
            c = c.child(text(format!("◆ {}", m.name)).font(TITLE).color(pal.text).truncate()).child(text(per).font(SMALL).color(pal.muted));

            unit_row = unit_row.child(unit_pill("u-pt".into(), "Portions".into(), a.unit == AmountUnit::Portions, AmountUnit::Portions));
            if let Some(w) = m.weight_g() {
                let (first_u, first_lbl, second_u, second_lbl) = if u == Units::Imperial {
                    (AmountUnit::Oz, "oz", AmountUnit::Grams, "g")
                } else {
                    (AmountUnit::Grams, "g", AmountUnit::Oz, "oz")
                };
                unit_row = unit_row
                    .child(unit_pill("u-w1".into(), first_lbl.into(), a.unit == first_u, first_u))
                    .child(unit_pill("u-w2".into(), second_lbl.into(), a.unit == second_u, second_u));
                if a.unit == AmountUnit::Portions {
                    if let Some(t) = a.digits.parse::<f64>().ok().filter(|v| *v > 0.0) {
                        equiv = format!("· {}", amount_text(s, w * t / m.portions.max(0.01), false));
                    }
                }
            }

            unit_label = match a.unit {
                AmountUnit::Grams => "g".into(),
                AmountUnit::Oz => "oz".into(),
                _ => if a.digits == "1" { "portion".into() } else { "portions".into() },
            };

            let mid = id.clone();
            links = links.child(text("Edit meal").font(SMALL).color(pal.muted).key("edit-meal").role("button").on_press(move |s: &mut State| s.edit_meal(&mid)));
            if a.mode == AmountMode::Log {
                links = links.child(
                    text("Adjust once").font(SMALL).color(pal.muted).key("adjust").role("button").on_press(|s: &mut State| s.adjust_meal()),
                );
            }
        }
    }

    // Context-aware quick amount chips for the selected unit.
    match a.unit {
        AmountUnit::Serving(_) | AmountUnit::Portions => {
            for (i, (val, lbl)) in [("0.5", "½"), ("1", "1"), ("1.5", "1.5"), ("2", "2"), ("3", "3")].into_iter().enumerate() {
                chips = chips.child(chip(lbl, a.digits == val).key(format!("qa-{i}")).on_press(move |s: &mut State| set_amount(s, val.to_owned())));
            }
        }
        AmountUnit::Grams => {
            let suffix = if is_ml { "ml" } else { "g" };
            let presets: [&str; 5] = if is_ml {
                ["100", "200", "250", "330", "500"]
            } else if is_meal {
                ["100", "200", "300", "400", "500"]
            } else {
                ["50", "100", "150", "200", "250"]
            };
            for (i, val) in presets.into_iter().enumerate() {
                chips = chips.child(chip(&format!("{val} {suffix}"), a.digits == val).key(format!("qa-{i}")).on_press(move |s: &mut State| set_amount(s, val.to_owned())));
            }
        }
        AmountUnit::Oz => {
            let suffix = if is_ml { "fl oz" } else { "oz" };
            for (i, val) in ["1", "2", "4", "6", "8"].into_iter().enumerate() {
                chips = chips.child(chip(&format!("{val} {suffix}"), a.digits == val).key(format!("qa-{i}")).on_press(move |s: &mut State| set_amount(s, val.to_owned())));
            }
        }
    }

    let n = s.amount_nutr(a);
    let result = match n {
        Some(n) => format!("= {} kcal   {}", whole(n.kcal), macros_line(&n)),
        None => " ".into(),
    };
    let action = match a.mode {
        AmountMode::Log => "Log",
        AmountMode::Pick => "Add to meal",
        AmountMode::EditEntry(_) | AmountMode::EditItem(_) => "Save",
    };
    let ready = a.digits.parse::<f64>().is_ok_and(|v| v > 0.0);
    let display_unit = if equiv.is_empty() { unit_label } else { format!("{unit_label}  {equiv}") };
    c.child(unit_row.child(el().grow(1.0)))
        .child(display(&a.digits, &display_unit, pal.text))
        .child(text(result).font(BODY_STRONG).color(pal.accent_ink).key("amount-result"))
        .child(chips.child(el().grow(1.0)))
        .child(pad("amount-pad", Some('.'), amount_key))
        .child(button(action, true).key("amount-ok").opacity(if ready { 1.0 } else { 0.4 }).on_press(|s: &mut State, tx: &mut Tx| s.submit_amount(tx)))
        .child(links.pt(4.0))
}

// An entry's long-press actions.

pub fn actions(s: &State, id: &str, _fr: &Frame) -> El {
    let pal = p();
    let Some(e) = s.store.event(id) else { return el() };
    let name = match &e.kind {
        Kind::Quick { label, n } if label.is_empty() => format!("{} kcal", whole(n.kcal)),
        _ => e.label().to_owned(),
    };
    let (a, b, c, d) = (id.to_owned(), id.to_owned(), id.to_owned(), id.to_owned());
    col()
        .w_full()
        .gap(8.0)
        .child(text(name).font(TITLE).color(pal.text).truncate().pb(6.0))
        .child(button("Edit", false).key("act-edit").on_press(move |s: &mut State| {
            s.stack.pop();
            s.edit_entry(&a);
        }))
        .child(button("Log again", false).key("act-again").on_press(move |s: &mut State, tx: &mut Tx| {
            s.stack.pop();
            s.log_again(&b, tx);
        }))
        .child(button("Save as meal…", false).key("act-select").on_press(move |s: &mut State| {
            s.stack.pop();
            s.selecting = Some(vec![c.clone()]);
        }))
        .child(
            row()
                .key("act-delete")
                .h(52.0)
                .w_full()
                .center()
                .radius(RADIUS)
                .border(1.0, pal.over)
                .role("button")
                .press_scale(0.97)
                .child(text("Delete").font(BODY_STRONG).color(pal.over))
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    s.stack.pop();
                    s.delete_entry(&d, tx);
                }),
        )
}

// Scan options: barcode, label (camera or photo upload), and plate.

pub fn scan_menu(_s: &State, then: &AmountMode, _fr: &Frame) -> El {
    let pal = p();
    let option = |key: &str, icon: &'static rune::Icon, title: &str, hint: &str| {
        let mut r = row()
            .key(key.to_owned())
            .grow(1.0)
            .h(56.0)
            .px(16.0)
            .center_y()
            .gap(12.0)
            .radius(RADIUS)
            .fill(pal.raised)
            .border(1.0, pal.line)
            .press_scale(0.97)
            .role("button")
            .label(title.to_owned())
            .child(rune::icon(icon, 20.0).color(pal.text))
            .child(text(title.to_owned()).font(BODY_STRONG).color(pal.text).nowrap());
        if !hint.is_empty() {
            r = r.child(el().grow(1.0)).child(text(hint.to_owned()).font(SMALL).color(pal.muted).nowrap());
        }
        r
    };
    let upload_btn = |key: &str, a11y: &str| {
        row()
            .key(key.to_owned())
            .h(56.0)
            .px(14.0)
            .center()
            .gap(6.0)
            .radius(RADIUS)
            .fill(pal.bg)
            .border(1.0, pal.line)
            .press_scale(0.96)
            .role("button")
            .label(a11y.to_owned())
            .child(rune::icon(&PHOTO_ICON, 18.0).color(pal.text))
            .child(text("Upload").font(SMALL).color(pal.text).nowrap())
    };
    let (t1, t2, t3, t4, t5) = (then.clone(), then.clone(), then.clone(), then.clone(), then.clone());
    col()
        .w_full()
        .gap(10.0)
        .child(text("Scan").font(TITLE).color(pal.text).pb(4.0))
        .child(
            option("scan-opt-barcode", &BARCODE, "Scan barcode", "EAN / UPC")
                .w_full()
                .on_press(move |s: &mut State| s.start_barcode_scan(t1.clone())),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(option("scan-opt-label", &LABEL_ICON, "Scan label", "").on_press(move |s: &mut State| s.start_photo_scan(ScanKind::Label, t2.clone(), false)))
                .child(upload_btn("scan-opt-label-upload", "Upload label photo").on_press(move |s: &mut State| s.start_photo_scan(ScanKind::Label, t3.clone(), true))),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(option("scan-opt-plate", &PLATE_ICON, "Scan plate", "").on_press(move |s: &mut State| s.start_photo_scan(ScanKind::Plate, t4.clone(), false)))
                .child(upload_btn("scan-opt-plate-upload", "Upload plate photo").on_press(move |s: &mut State| s.start_photo_scan(ScanKind::Plate, t5.clone(), true))),
        )
}

/// Used by `State::log_again`.
pub fn copy_entry(e: &Event, t: chrono::NaiveDateTime) -> Event {
    Event::new(t, e.kind.clone())
}

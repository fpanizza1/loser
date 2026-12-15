//! Full pages: the product form (also the label-scan confirm screen), the meal editor, settings
//! (and the first-launch setup), the scan flow, and the list of products and meals.

use rune::{El, InputMode, ScrollSpec, TextEdit, Tx, col, el, row, text, text_input};

use crate::ai::Provider;
use crate::data::{self, Item, Sex, Units};
use crate::search::{self, Hit};
use crate::theme::*;
use crate::view::{Frame, amount_text};
use crate::{AmountMode, KcalMode, MealForm, MealMode, PlateForm, ProductForm, ProfileForm, ScanKind, ScanScreen, ScanStage, Screen, State, calc, parse};

/// Header, a scrolling body, and an optional footer kept above the keyboard.
fn shell(fr: &Frame, head: El, body: El, footer: Option<El>) -> El {
    let pal = p();
    let mut page = col()
        .w_full()
        .h_full()
        .fill(pal.bg)
        .child(col().w_full().px(8.0).pt(fr.top + 2.0).child(head))
        .child(col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).key("page-scroll").child(col().w_full().px(20.0).pb(28.0).child(body)));
    let bottom = fr.bottom.max(fr.keyboard);
    match footer {
        Some(f) => page = page.child(col().w_full().px(20.0).pt(10.0).pb(bottom + 14.0).border_sides([1.0, 0.0, 0.0, 0.0], pal.line).child(f)),
        None => page = page.child(el().h(bottom)),
    }
    page
}

type Lens = fn(&mut State) -> Option<&mut TextEdit>;

/// A labelled text field.
fn labelled(label: &str, edit: &TextEdit, key: &str, hint: &str, mode: InputMode, lens: Lens) -> El {
    let pal = p();
    col().w_full().gap(6.0).child(text(label.to_owned()).font(SMALL).color(pal.muted)).child(input(edit, key, hint, mode, lens))
}

fn input(edit: &TextEdit, key: &str, hint: &str, mode: InputMode, lens: impl Fn(&mut State) -> Option<&mut TextEdit> + 'static) -> El {
    let pal = p();
    text_input(edit, BODY)
        .key(key.to_owned())
        .label(hint.to_owned())
        .placeholder(hint.to_owned(), pal.faint)
        .input_mode(mode)
        .color(pal.text)
        .w_full()
        .px(12.0)
        .py(13.0)
        .radius(RADIUS)
        .fill(pal.card)
        .border(1.0, pal.line)
        .on_edit_opt(lens)
}

fn link(key: &str, label: &str) -> El {
    let pal = p();
    row().key(key.to_owned()).h(44.0).center_y().role("button").child(text(label.to_owned()).font(BODY_STRONG).color(pal.accent_ink))
}

fn note(msg: &str, color: rune::Color) -> El {
    text(msg.to_owned()).font(SMALL).color(color).wrap()
}

// The product form.

pub fn product(s: &State, f: &ProductForm, fr: &Frame) -> El {
    let pal = p();
    let title = match (f.id.is_some(), f.source) {
        (true, _) => "Edit product",
        (false, data::Source::Ai) => "Check the label",
        _ => "New product",
    };
    let action = f.id.is_some().then(|| link("del-product", "Delete").on_press(|s: &mut State| s.delete_product()));
    let unit = if f.ml { "ml" } else { "g" };
    let mut body = col().w_full().gap(14.0).pt(6.0);
    if f.source == data::Source::Ai && f.id.is_none() {
        let conf = f.confidence.as_deref().unwrap_or("unknown");
        let mut card = col()
            .w_full()
            .padding(12.0)
            .gap(4.0)
            .radius(RADIUS)
            .fill(pal.card)
            .border(1.0, if conf == "high" { pal.line } else { pal.warn })
            .child(text(format!("Confidence: {conf}")).font(BODY_STRONG).color(if conf == "high" { pal.text } else { pal.warn }));
        if let Some(n) = &f.notes {
            card = card.child(note(n, pal.muted));
        }
        body = body.child(card);
    }
    body = body.child(labelled("Name", &f.name, "p-name", "Greek yoghurt", InputMode::Text, |s| s.product_form().map(|f| &mut f.name))).child(labelled(
        "Brand",
        &f.brand,
        "p-brand",
        "Optional",
        InputMode::Text,
        |s| s.product_form().map(|f| &mut f.brand),
    ));
    if let Some(code) = &f.barcode {
        body = body.child(text(format!("Barcode {code}")).font(SMALL).color(pal.muted));
    }
    body = body.child(segmented("p-per", &[(false, "Per 100 g"), (true, "Per 100 ml")], f.ml, |s, v, _| {
        if let Some(f) = s.product_form() {
            f.ml = v;
        }
    }));
    // The four main numbers, large.
    let (kcal, pr, c, fat) = (parse(&f.kcal), parse(&f.p), parse(&f.c), parse(&f.f));
    let consistent = match (kcal, pr, c, fat) {
        (Some(k), Some(p_), Some(c_), Some(f_)) => Some((calc::kcal_consistent(k, p_, c_, f_), calc::impossible(k, p_, c_, f_), 4.0 * p_ + 4.0 * c_ + 9.0 * f_)),
        _ => None,
    };
    let warn_border = |bad: bool| if bad { pal.warn } else { pal.line };
    let bad = consistent.is_some_and(|(ok, imp, _)| !ok || imp);
    let big = |label: &str, e: &TextEdit, key: &str, lens: Lens| {
        col()
            .grow(1.0)
            .gap(6.0)
            .child(text(label.to_owned()).font(SMALL).color(pal.muted))
            .child(input(e, key, "0", InputMode::Decimal, lens).border(1.0, warn_border(bad)).py(16.0))
    };
    body = body
        .child(caps(&format!("Per 100 {unit}")))
        .child(row().w_full().gap(10.0).child(big("kcal", &f.kcal, "p-kcal", |s| s.product_form().map(|f| &mut f.kcal))).child(big("Protein g", &f.p, "p-p", |s| s.product_form().map(|f| &mut f.p))))
        .child(row().w_full().gap(10.0).child(big("Carbs g", &f.c, "p-c", |s| s.product_form().map(|f| &mut f.c))).child(big("Fat g", &f.f, "p-f", |s| s.product_form().map(|f| &mut f.f))));
    match consistent {
        Some((_, true, _)) => body = body.child(note("Impossible per 100 g.", pal.over)),
        Some((false, _, est)) => {
            body = body.child(note(&format!("Macros add up to {} kcal, not {}.", whole(est), whole(kcal.unwrap_or(0.0))), pal.warn))
        }
        _ => {}
    }
    body = body.child(caps("Portion / serving units"));
    for (i, (sv_label, sv_g)) in f.servings.iter().enumerate() {
        let mut r = row()
            .key(format!("p-sv-row-{i}"))
            .w_full()
            .gap(8.0)
            .center_y()
            .child(input(sv_label, &format!("p-sv-label-{i}"), "1 bar, 1 tbsp…", InputMode::Text, move |s| s.product_form().and_then(|f| f.servings.get_mut(i)).map(|x| &mut x.0)).grow(2.0))
            .child(input(sv_g, &format!("p-sv-g-{i}"), unit, InputMode::Decimal, move |s| s.product_form().and_then(|f| f.servings.get_mut(i)).map(|x| &mut x.1)).grow(1.0));
        if f.servings.len() > 1 {
            r = r.child(
                row()
                    .key(format!("p-sv-x-{i}"))
                    .size(36.0, 44.0)
                    .center()
                    .role("button")
                    .label("Remove unit")
                    .child(rune::icon(&rune_kit::glyphs::CLOSE, 14.0).color(pal.muted))
                    .on_press(move |s: &mut State| {
                        if let Some(f) = s.product_form() {
                            if i < f.servings.len() && f.servings.len() > 1 {
                                f.servings.remove(i);
                            }
                        }
                    }),
            );
        }
        body = body.child(r);
    }
    body = body.child(link("p-sv-add", "＋ Add unit").on_press(|s: &mut State| {
        if let Some(f) = s.product_form() {
            f.servings.push((crate::edit(""), crate::edit("")));
        }
    }));
    if f.more {
        body = body
            .child(row().w_full().gap(10.0).child(labelled("Sugar g", &f.sugar, "p-sugar", "", InputMode::Decimal, |s| s.product_form().map(|f| &mut f.sugar)).grow(1.0)).child(
                labelled("Sat. fat g", &f.sat, "p-sat", "", InputMode::Decimal, |s| s.product_form().map(|f| &mut f.sat)).grow(1.0),
            ))
            .child(row().w_full().gap(10.0).child(labelled("Fibre g", &f.fibre, "p-fibre", "", InputMode::Decimal, |s| s.product_form().map(|f| &mut f.fibre)).grow(1.0)).child(
                labelled("Salt g", &f.salt, "p-salt", "", InputMode::Decimal, |s| s.product_form().map(|f| &mut f.salt)).grow(1.0),
            ));
    } else {
        body = body.child(link("p-more", "＋ Sugar, fibre, salt").on_press(|s: &mut State| {
            if let Some(f) = s.product_form() {
                f.more = true;
            }
        }));
    }
    let ready = State::check_product(f).is_ok();
    let opacity = if ready { 1.0 } else { 0.4 };
    let _ = s;
    let footer = if let Some(mode) = &f.then {
        let label = match mode {
            AmountMode::Pick => "Save and add",
            _ => "Save and log",
        };
        row()
            .w_full()
            .gap(10.0)
            .child(button("Save", false).key("p-save-only").grow(1.0).opacity(opacity).on_press(|s: &mut State| s.save_product(false)))
            .child(button(label, true).key("p-save").grow(1.4).opacity(opacity).on_press(|s: &mut State| s.save_product(true)))
    } else {
        button("Save", true).key("p-save").opacity(opacity).on_press(|s: &mut State| s.save_product(false))
    };
    shell(fr, header(title, action), body, Some(footer))
}

// The plate estimate confirm screen.

pub fn plate(s: &State, f: &PlateForm, fr: &Frame) -> El {
    let pal = p();
    let mut body = col().w_full().gap(14.0).pt(6.0);
    let conf = f.confidence.as_deref().unwrap_or("medium");
    let mut card = col()
        .w_full()
        .padding(12.0)
        .gap(4.0)
        .radius(RADIUS)
        .fill(pal.card)
        .border(1.0, if conf == "high" { pal.line } else { pal.warn })
        .child(text(format!("Confidence: {conf}")).font(BODY_STRONG).color(if conf == "high" { pal.text } else { pal.warn }));
    if let Some(n) = &f.notes {
        card = card.child(note(n, pal.muted));
    }
    body = body.child(card);
    body = body.child(labelled("Meal", &f.name, "pl-name", "Lunch", InputMode::Text, |s| s.plate_form_mut().map(|f| &mut f.name)));

    let (kcal, pr, c, fat) = (parse(&f.kcal), parse(&f.p), parse(&f.c), parse(&f.f));
    let consistent = match (kcal, pr, c, fat) {
        (Some(k), Some(p_), Some(c_), Some(f_)) => Some((calc::kcal_consistent(k, p_, c_, f_), 4.0 * p_ + 4.0 * c_ + 9.0 * f_)),
        _ => None,
    };
    let bad = consistent.is_some_and(|(ok, _)| !ok);
    let warn_border = if bad { pal.warn } else { pal.line };
    let big = |label: &str, e: &TextEdit, key: &str, lens: Lens| {
        col()
            .grow(1.0)
            .gap(6.0)
            .child(text(label.to_owned()).font(SMALL).color(pal.muted))
            .child(input(e, key, "0", InputMode::Decimal, lens).border(1.0, warn_border).py(16.0))
    };
    body = body
        .child(caps("Estimated total"))
        .child(row().w_full().gap(10.0).child(big("kcal", &f.kcal, "pl-kcal", |s| s.plate_form_mut().map(|f| &mut f.kcal))).child(big("Protein g", &f.p, "pl-p", |s| s.plate_form_mut().map(|f| &mut f.p))))
        .child(row().w_full().gap(10.0).child(big("Carbs g", &f.c, "pl-c", |s| s.plate_form_mut().map(|f| &mut f.c))).child(big("Fat g", &f.f, "pl-f", |s| s.plate_form_mut().map(|f| &mut f.f))));
    if let Some((false, est)) = consistent {
        body = body.child(note(&format!("Macros add up to {} kcal, not {}.", whole(est), whole(kcal.unwrap_or(0.0))), pal.warn));
    }

    if !f.items.is_empty() {
        let mut items = col().w_full();
        for (i, item) in f.items.iter().enumerate() {
            let grams = item.grams.filter(|g| *g > 0.0).map(|g| amount_text(s, g, false)).unwrap_or_default();
            items = items.child(
                row()
                    .key(format!("pl-item-{i}"))
                    .w_full()
                    .h(48.0)
                    .center_y()
                    .gap(10.0)
                    .border_sides([0.0, 0.0, 1.0, 0.0], pal.line)
                    .child(text(item.name.clone()).font(BODY).color(pal.text).truncate().shrink())
                    .child(el().grow(1.0))
                    .child(if grams.is_empty() { el() } else { text(grams).font(SMALL).color(pal.muted).nowrap() })
                    .child(text(whole(item.kcal)).font(BODY_STRONG).color(pal.text).w(48.0))
                    .child(
                        row()
                            .key(format!("pl-item-x-{i}"))
                            .size(36.0, 44.0)
                            .center()
                            .role("button")
                            .label("Remove")
                            .child(rune::icon(&rune_kit::glyphs::CLOSE, 14.0).color(pal.muted))
                            .on_press(move |s: &mut State| s.remove_plate_item(i)),
                    ),
            );
        }
        body = body.child(caps("Estimated items")).child(items);
    }

    let ready = State::check_plate(f).is_ok();
    let label = match f.then {
        AmountMode::Pick => "Add to meal",
        _ => "Log",
    };
    let save = button(label, true).key("pl-save").opacity(if ready { 1.0 } else { 0.4 }).on_press(|s: &mut State, tx: &mut Tx| s.submit_plate(tx));
    shell(fr, header("Check the plate", None), body, Some(save))
}

// The meal editor.

pub fn meal(s: &State, m: &MealForm, fr: &Frame) -> El {
    let pal = p();
    let (title, action) = match &m.mode {
        MealMode::Adjust { .. } => ("Adjust".to_owned(), None),
        MealMode::Saved if m.id.is_some() => ("Edit meal".to_owned(), Some(link("del-meal", "Delete").on_press(|s: &mut State| s.delete_meal()))),
        MealMode::Saved => ("New meal".to_owned(), None),
    };
    let tmp = data::Meal { id: String::new(), name: String::new(), items: m.items.clone(), portions: m.portions.max(1.0), cooked_g: None };
    let total = tmp.total(&s.store.foods);
    let g = |v: Option<f64>| whole(v.unwrap_or(0.0));
    let mut body = col().w_full().gap(14.0).pt(6.0);
    body = body.child(input(&m.name, "m-name", "Meal name", InputMode::Text, |s| s.meal_form().map(|m| &mut m.name)));
    body = body.child(
        col()
            .w_full()
            .gap(2.0)
            .child(text(format!("{} kcal", whole(total.kcal))).font(STAT).color(pal.text))
            .child(text(format!("P {}  ·  C {}  ·  F {}", g(total.p), g(total.c), g(total.f))).font(SMALL).color(pal.muted))
            .child(if m.portions > 1.0 { text(format!("{} kcal per portion", whole(total.kcal / m.portions))).font(SMALL).color(pal.accent_ink) } else { el() }),
    );
    let mut items = col().w_full();
    for (i, item) in m.items.iter().enumerate() {
        let n = data::item_nutr(item, &s.store.foods);
        let name = data::item_label(item, &s.store.foods);
        let amount = match item {
            Item::Food { food, g } => amount_text(s, *g, s.store.foods.get(food).is_some_and(|f| f.ml)),
            Item::Manual { .. } => "by hand".into(),
        };
        let is_food = matches!(item, Item::Food { .. });
        let mut r = row()
            .key(format!("item-{i}"))
            .w_full()
            .h(50.0)
            .center_y()
            .gap(10.0)
            .border_sides([0.0, 0.0, 1.0, 0.0], pal.line)
            .child(text(name).font(BODY).color(pal.text).truncate().shrink())
            .child(el().grow(1.0))
            .child(text(amount).font(SMALL).color(if is_food { pal.accent_ink } else { pal.muted }).nowrap())
            .child(text(whole(n.kcal)).font(BODY_STRONG).color(pal.text).w(48.0))
            .child(
                row()
                    .key(format!("item-x-{i}"))
                    .size(36.0, 44.0)
                    .center()
                    .role("button")
                    .label("Remove")
                    .child(rune::icon(&rune_kit::glyphs::CLOSE, 14.0).color(pal.muted))
                    .on_press(move |s: &mut State| {
                        if let Some(m) = s.meal_form() {
                            if i < m.items.len() {
                                m.items.remove(i);
                            }
                        }
                    }),
            );
        if is_food {
            r = r.role("button").on_press(move |s: &mut State| {
                let food = match s.meal_form().and_then(|m| m.items.get(i).cloned()) {
                    Some(Item::Food { food, .. }) => food,
                    _ => return,
                };
                s.open_amount(crate::AmountOf::Food(food), AmountMode::EditItem(i));
            });
        }
        items = items.child(r);
    }
    if m.items.is_empty() {
        items = items.child(note("No items.", pal.muted).py(10.0));
    }
    body = body.child(caps("Items")).child(items).child(link("m-add", "＋ Add item").on_press(|s: &mut State| s.open_kcal(KcalMode::Pick)));
    if let MealMode::Saved = m.mode {
        let stepper = |label: &str, key: &str, by: f64| {
            row()
                .key(key.to_owned())
                .size(44.0, 44.0)
                .center()
                .radius(RADIUS)
                .fill(pal.card)
                .border(1.0, pal.line)
                .role("button")
                .label(label.to_owned())
                .press_scale(0.92)
                .child(rune::icon(if by < 0.0 { &rune_kit::glyphs::MINUS } else { &rune_kit::glyphs::PLUS }, 16.0).color(pal.text))
                .on_press(move |s: &mut State| {
                    if let Some(m) = s.meal_form() {
                        m.portions = (m.portions + by).clamp(1.0, 50.0);
                    }
                })
        };
        body = body
            .child(caps("Portions"))
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(12.0)
                    .child(text("Makes").font(BODY).color(pal.muted))
                    .child(stepper("Fewer portions", "m-less", -1.0))
                    .child(text(dec(m.portions)).font(STAT).color(pal.text).w(36.0))
                    .child(stepper("More portions", "m-more", 1.0))
                    .child(text(if m.portions == 1.0 { "portion" } else { "portions" }).font(BODY).color(pal.muted)),
            )
            .child(labelled(
                &format!("Cooked weight ({}, optional)", s.units().food()),
                &m.cooked,
                "m-cooked",
                "",
                InputMode::Decimal,
                |s| s.meal_form().map(|m| &mut m.cooked),
            ));
    }
    let label = match m.mode {
        MealMode::Adjust { portions, .. } => format!("Log {} kcal", whole(total.kcal / m.portions.max(1.0) * portions)),
        MealMode::Saved => "Save meal".into(),
    };
    let save = button(&label, true).key("m-save").on_press(|s: &mut State, tx: &mut Tx| s.save_meal(tx));
    shell(fr, header(&title, action), body, Some(save))
}

// Settings, and the setup screen on first launch.

fn set_units(s: &mut State, u: Units, _: &mut Tx) {
    if let Some(f) = s.profile() {
        f.set_units(u);
    }
}

pub fn profile(s: &State, f: &ProfileForm, setup: bool, fr: &Frame) -> El {
    let pal = p();
    let u = f.units;
    let mut body = col().w_full().gap(4.0);
    if setup {
        body = body.child(text("Loser").font(BIG).color(pal.text).pt(8.0));
    }
    body = body.child(section("Units", segmented("units", &[(Units::Metric, "Metric · kg, cm, g"), (Units::Imperial, "Imperial · lb, in, oz")], u, set_units)));

    let you = col()
        .w_full()
        .gap(12.0)
        .child(segmented("sex", &[(Sex::Male, "Male"), (Sex::Female, "Female")], f.sex, |s, v, _| {
            if let Some(f) = s.profile() {
                f.sex = v;
            }
        }))
        .child(
            row()
                .w_full()
                .gap(10.0)
                .child(labelled("Age", &f.age, "age", "30", InputMode::Numeric, |s| s.profile().map(|f| &mut f.age)).grow(1.0))
                .child(labelled(&format!("Height ({})", u.height()), &f.height, "height", if u == Units::Metric { "178" } else { "70" }, InputMode::Decimal, |s| s.profile().map(|f| &mut f.height)).grow(1.0)),
        )
        .child({
            let mut r = row().w_full().gap(10.0);
            if setup {
                r = r.child(labelled(&format!("Weight now ({})", u.weight()), &f.weight, "weight", "", InputMode::Decimal, |s| s.profile().map(|f| &mut f.weight)).grow(1.0));
            }
            r.child(labelled(&format!("Goal ({})", u.weight()), &f.goal, "goal", "", InputMode::Decimal, |s| s.profile().map(|f| &mut f.goal)).grow(1.0))
        })
        .child(text("Pace").font(SMALL).color(pal.muted))
        .child({
            let opts: [(f64, &str); 3] = if u == Units::Metric { [(0.25, "0.25 kg/wk"), (0.5, "0.5 kg/wk"), (0.75, "0.75 kg/wk")] } else { [(0.25, "0.5 lb/wk"), (0.5, "1 lb/wk"), (0.75, "1.5 lb/wk")] };
            segmented("pace", &opts, f.pace, |s, v, _| {
                if let Some(f) = s.profile() {
                    f.pace = v;
                }
            })
        })
        .child(segmented("steps", &[(true, "Steps from phone"), (false, "No steps")], f.steps, |s, v, _| s.set_steps(v)));
    // With steps on, walking comes from the steps entry: no activity level to pick.
    let you = if f.steps {
        let goal = crate::form_step_goal(f, s.store.latest_weight());
        you.child(text(format!("Step goal {} a day", whole(goal as f64))).font(SMALL).color(pal.muted))
    } else {
        you.child(text("Activity outside exercise").font(SMALL).color(pal.muted)).child(segmented(
            "activity",
            &[(1.2, "Desk"), (1.375, "Light"), (1.55, "Active"), (1.725, "Very")],
            f.activity,
            |s, v, _| {
                if let Some(f) = s.profile() {
                    f.activity = v;
                }
            },
        ))
    };
    body = body.child(section("You", you));

    if !setup {
        let mut targets = col()
            .w_full()
            .gap(12.0)
            .child(labelled("Calories a day", &f.target, "target", "2000", InputMode::Numeric, |s| s.profile().map(|f| &mut f.target)))
            .child(
                row()
                    .w_full()
                    .gap(10.0)
                    .child(labelled("Protein g", &f.protein, "t-p", "", InputMode::Numeric, |s| s.profile().map(|f| &mut f.protein)).grow(1.0))
                    .child(labelled("Carbs g", &f.carbs, "t-c", "", InputMode::Numeric, |s| s.profile().map(|f| &mut f.carbs)).grow(1.0))
                    .child(labelled("Fat g", &f.fat, "t-f", "", InputMode::Numeric, |s| s.profile().map(|f| &mut f.fat)).grow(1.0)),
            )
            .child(link("recompute", "Recalculate from my profile").on_press(|s: &mut State| s.recompute_targets()));
        if let Some(m) = s.maintenance_offer() {
            let target = calc::target_for(&s.store.settings, m);
            targets = targets.child(
                col()
                    .w_full()
                    .padding(12.0)
                    .gap(8.0)
                    .radius(RADIUS)
                    .fill(pal.card)
                    .border(1.0, pal.accent)
                    .child(note(&format!("Measured maintenance ~{} kcal → target {} kcal.", whole(m), whole(target)), pal.text))
                    .child(
                        row()
                            .gap(16.0)
                            .child(link("adapt-yes", "Update target").on_press(move |s: &mut State| s.accept_maintenance(m)))
                            .child(link("adapt-no", "Not now").on_press(move |s: &mut State| s.dismiss_maintenance(m))),
                    ),
            );
        }
        body = body.child(section("Daily targets", targets));

        body = body.child(section(
            "Appearance",
            segmented("appearance", &[(data::Appearance::System, "System"), (data::Appearance::Dark, "Dark"), (data::Appearance::Light, "Light")], f.appearance, |s, v, tx| {
                if let Some(f) = s.profile() {
                    f.appearance = v;
                }
                // Applies now: the page shows the new look while it's open.
                s.store.settings.appearance = v;
                s.store.save_settings();
                tx.set_color_scheme(crate::scheme(v));
            }),
        ));
        body = body.child(section("AI scanning", providers(f)));


        body = body.child(section(
            "Data",
            col()
                .w_full()
                .gap(8.0)
                .child(button("Products and meals", false).key("to-foods").on_press(|s: &mut State| s.stack.push(Screen::Foods(crate::edit("")))))
                .child(button("Export CSV", false).key("export").on_press(|s: &mut State, tx: &mut Tx| s.export_csv(tx)))
                .child(note(&format!("{} · {} · {}", count(s.store.live().count(), "entry", "entries"), count(s.store.foods.len(), "product", "products"), count(s.store.meals.len(), "meal", "meals")), pal.muted)),
        ));
        body = body.child(section(
            "About",
            col()
                .w_full()
                .gap(4.0)
                .child(note(&format!("Loser {}", crate::update::CURRENT), pal.muted))
                .child(note("Food data: Open Food Facts, ODbL", pal.muted)),
        ));
    }
    let footer = setup.then(|| button("Start", true).key("start").on_press(|s: &mut State| s.finish_setup()));
    let head = if setup { el().h(8.0) } else { header("Settings", None) };
    shell(fr, head, body, footer)
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn providers(f: &ProfileForm) -> El {
    let pal = p();
    let mut list = col().w_full().gap(8.0);
    for prov in Provider::ALL {
        let set = f.providers.get(&prov).is_some_and(|c| c.is_set(prov));
        let active = f.provider == Some(prov) && set;
        let open = f.open == Some(prov);
        let status = if active {
            "In use"
        } else if set {
            "Key saved"
        } else {
            "Not set"
        };
        let mut card = col().key(format!("prov-{prov:?}")).w_full().radius(RADIUS).fill(pal.card).border(1.0, if active { pal.accent } else { pal.line });
        card = card.child(
            row()
                .key(format!("prov-head-{prov:?}"))
                .w_full()
                .h(50.0)
                .px(14.0)
                .center_y()
                .role("button")
                .label(prov.name())
                .child(text(prov.name()).font(BODY_STRONG).color(pal.text))
                .child(el().grow(1.0))
                .child(text(status).font(SMALL).color(if active { pal.accent_ink } else { pal.muted }))
                .child(rune::icon(if open { &rune_kit::glyphs::CHEVRON_UP } else { &rune_kit::glyphs::CHEVRON_DOWN }, 14.0).color(pal.muted).ml(8.0))
                .on_press(move |s: &mut State| {
                    if let Some(f) = s.profile() {
                        f.open_provider(prov);
                    }
                }),
        );
        if open {
            let mut fields = col().w_full().px(14.0).pb(14.0).gap(10.0);
            if prov == Provider::Custom {
                fields = fields
                    .child(input(&f.purl, "prov-url", "https://scan.example.com", InputMode::Url, |s| s.profile().map(|f| &mut f.purl)))
                    .child(input(&f.pkey, "prov-key", "Token", InputMode::Text, |s| s.profile().map(|f| &mut f.pkey)).secure());
            } else {
                fields = fields
                    .child(input(&f.pkey, "prov-key", "API key", InputMode::Text, |s| s.profile().map(|f| &mut f.pkey)).secure())
                    .child(input(&f.pmodel, "prov-model", &format!("Model (default {})", prov.default_model()), InputMode::Text, |s| s.profile().map(|f| &mut f.pmodel)));
            }
            fields = fields.child(
                row()
                    .gap(16.0)
                    .child(link("prov-use", "Use for scanning").on_press(move |s: &mut State| {
                        if let Some(f) = s.profile() {
                            f.close_provider();
                            if f.providers.get(&prov).is_some_and(|c| c.is_set(prov)) {
                                f.provider = Some(prov);
                            }
                        }
                    }))
                    .child(link("prov-clear", "Remove key").on_press(move |s: &mut State| {
                        if let Some(f) = s.profile() {
                            f.pkey = crate::edit("");
                            f.purl = crate::edit("");
                            f.close_provider();
                        }
                    })),
            );
            card = card.child(fields);
        }
        list = list.child(card);
    }
    list
}

// Scanning.

pub fn scan(s: &State, sc: &ScanScreen, fr: &Frame) -> El {
    let pal = p();
    let has_ai = s.has_ai();
    let is_plate = sc.kind == ScanKind::Plate;
    let title = match sc.kind {
        ScanKind::Barcode => "Scan barcode",
        ScanKind::Label => "Scan label",
        ScanKind::Plate => "Scan plate",
    };
    let big = |t: &str| text(t.to_owned()).font(TITLE).color(pal.text).wrap();
    let photo = || {
        button(if is_plate { "Photograph plate" } else { "Photograph label" }, true)
            .key("sc-photo")
            .on_press(|s: &mut State| s.take_photo())
    };
    let upload = || button("Upload photo", false).key("sc-upload").on_press(|s: &mut State| s.pick_photo());
    let by_hand = || button("Type it in", false).key("sc-hand").on_press(|s: &mut State| s.scan_by_hand());
    let rescan = || button("Scan barcode", false).key("sc-rescan").on_press(|s: &mut State| s.rescan_barcode());
    let settings = || {
        button("Add an AI provider", true).key("sc-settings").on_press(|s: &mut State| {
            let mut f = s.profile_form();
            f.open = None;
            s.stack.push(Screen::Profile(f, false));
        })
    };
    let mut body = col().w_full().gap(12.0).pt(24.0);
    match &sc.stage {
        ScanStage::Barcode => body = body.child(big("Scanning…")),
        ScanStage::NoAi => {
            if has_ai {
                body = body.child(big(title)).child(photo()).child(upload());
            } else {
                body = body
                    .child(big("AI provider needed"))
                    .child(note("Add an API key in Settings to scan labels and plates.", pal.muted))
                    .child(settings());
            }
            if !is_plate {
                body = body.child(by_hand());
            }
        }
        ScanStage::Choose => match sc.kind {
            ScanKind::Barcode => {
                body = body.child(big("No barcode"));
                if !cfg!(target_os = "android") {
                    body = body.child(input(&sc.typed, "sc-code", "Type a barcode", InputMode::Numeric, |s| s.scan().map(|x| &mut x.typed)).on_submit(|s: &mut State, _: &mut Tx| {
                        let code = s.scan().map(|x| x.typed.text.clone()).unwrap_or_default();
                        s.got_barcode(code);
                    }));
                }
                if has_ai {
                    body = body.child(photo()).child(upload());
                } else {
                    body = body.child(settings());
                }
                body = body.child(rescan()).child(by_hand());
            }
            ScanKind::Label => {
                body = body.child(big("Scan label"));
                if has_ai {
                    body = body.child(photo()).child(upload());
                } else {
                    body = body.child(settings());
                }
                body = body.child(by_hand());
            }
            ScanKind::Plate => {
                body = body.child(big("Scan plate"));
                if has_ai {
                    body = body.child(photo()).child(upload());
                } else {
                    body = body.child(settings());
                }
            }
        },
        ScanStage::NotFound => {
            body = body.child(big("Not found")).child(note(sc.barcode.as_deref().unwrap_or(""), pal.muted));
            if has_ai {
                body = body.child(photo()).child(upload());
            } else {
                body = body.child(settings());
            }
            body = body.child(by_hand());
        }
        ScanStage::Camera => body = body.child(big(if is_plate { "Photograph your plate" } else { "Photograph the nutrition table" })),
        ScanStage::Picking => body = body.child(big("Choose a photo")),
        ScanStage::Reading => body = body.child(big(if is_plate { "Estimating…" } else { "Reading…" })),
        ScanStage::Failed(msg) => {
            body = body.child(note(msg, pal.warn));
            if has_ai {
                body = body.child(photo()).child(upload());
            } else {
                body = body.child(settings());
            }
            if !is_plate {
                body = body.child(by_hand());
            }
        }
    }
    shell(fr, header(title, None), body, None)
}

// Products and meals.

pub fn foods(s: &State, q: &TextEdit, fr: &Frame) -> El {
    let pal = p();
    let mut body = col().w_full().gap(10.0).pt(4.0);
    body = body.child(input(q, "foods-q", "Search", InputMode::Search, |s| match s.stack.last_mut() {
        Some(Screen::Foods(q)) => Some(q),
        _ => None,
    }));
    body = body.child(
        row()
            .w_full()
            .gap(10.0)
            .child(button("＋ Product", false).key("f-new-p").grow(1.0).on_press(|s: &mut State| s.new_product_plain()))
            .child(button("＋ Meal", false).key("f-new-m").grow(1.0).on_press(|s: &mut State| s.new_meal(""))),
    );
    let hits = search::local(&s.store, &s.usage, &q.text, data::today(), 400);
    if hits.is_empty() {
        body = body.child(note("Empty.", pal.muted).pt(10.0));
    }
    let mut list = col().w_full();
    for hit in hits {
        let (key, name, sub, right, h) = match &hit {
            Hit::Meal(id) => {
                let Some(m) = s.store.meal(id) else { continue };
                let per = m.total(&s.store.foods).kcal / m.portions.max(1.0);
                (format!("fm-{id}"), format!("◆ {}", m.name), count(m.items.len(), "item", "items"), format!("{} / portion", whole(per)), hit.clone())
            }
            Hit::Food(id) => {
                let Some(f) = s.store.foods.get(id) else { continue };
                let src = match f.source {
                    data::Source::Manual => "typed in",
                    data::Source::Off => "Open Food Facts",
                    data::Source::Generic => "common food",
                    data::Source::Ai => "read from a label",
                };
                let sub = if f.brand.is_empty() { src.to_owned() } else { format!("{} · {src}", f.brand) };
                (format!("ff-{id}"), f.name.clone(), sub, format!("{} / 100 {}", whole(f.kcal), f.unit()), hit.clone())
            }
        };
        list = list.child(
            row()
                .key(key)
                .w_full()
                .h(54.0)
                .center_y()
                .gap(10.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], pal.line)
                .role("button")
                .label(name.clone())
                .child(col().grow(1.0).shrink().min_w(0.0).child(text(name).font(BODY).color(pal.text).truncate()).child(text(sub).font(SMALL).color(pal.muted).truncate()))
                .child(text(right).font(SMALL).color(pal.muted).nowrap())
                .on_press(move |s: &mut State| match &h {
                    Hit::Meal(id) => s.edit_meal(id),
                    Hit::Food(id) => s.edit_product(id),
                }),
        );
    }
    shell(fr, header("Products and meals", None), body.child(list), None)
}

/// Last time's crash: the error, to send.
pub fn crash(t: &str, fr: &Frame) -> El {
    let pal = p();
    let body = col().w_full().gap(10.0).child(text(t.to_owned()).font(SMALL).color(pal.muted).wrap());
    let footer = row()
        .w_full()
        .gap(10.0)
        .child(button("Dismiss", false).key("crash-dismiss").grow(1.0).on_press(|s: &mut State| s.dismiss_crash()))
        .child(button("Share", true).key("crash-share").grow(1.0).on_press(|s: &mut State, tx: &mut Tx| s.share_crash(tx)));
    shell(fr, header("Last crash", None), body, Some(footer))
}

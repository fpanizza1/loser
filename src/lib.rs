//! Loser: a calorie and weight tracker. Simple, snappy, no bloat.
//!
//! One home screen (calories left, macros, the weight trend, today's entries) and three buttons:
//! `kcal` (type calories, or search products and meals), `scan` (barcode, nutrition label camera
//! or photo upload, or AI plate estimate) and `kg`. Everything else is a sheet or a page pushed on
//! top.

#[cfg(target_os = "android")]
mod android;
mod ai;
mod calc;
mod celebrate;
mod data;
mod graph;
mod net;
mod search;
mod sheets;
mod pages;
mod theme;
mod view;
mod update;
mod widget;

use std::fs::OpenOptions;
use std::io::Write;
use std::sync::OnceLock;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use rune::{AppSpec, KeyEvent, TextEdit, Tx};

use data::{Event, Food, Item, Kind, Meal, Nutr, Store};
use search::Usage;

/// The Android package (`android/build.gradle.kts`): its private files directory holds the data.
pub const ANDROID_PACKAGE: &str = "app.loser";

static APP: OnceLock<rune::AppHandle<State>> = OnceLock::new();

/// Runs `f` on the UI state from any thread.
pub(crate) fn later(f: impl FnOnce(&mut State, &mut Tx) + Send + 'static) {
    if let Some(h) = APP.get() {
        h.update(f);
    }
}

/// Runs `work` on a thread, then `done` with its result on the UI state.
pub(crate) fn spawn<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static, done: impl FnOnce(&mut State, T, &mut Tx) + Send + 'static) {
    std::thread::spawn(move || {
        let v = work();
        later(move |s, tx| done(s, v, tx));
    });
}

/// What the calories sheet is for.
#[derive(Clone, Debug, PartialEq)]
pub enum KcalMode {
    /// Log to the day shown.
    Log,
    /// Pick an item for the meal being edited (typed calories become a manual ingredient).
    Pick,
    /// Change a logged quick entry.
    Edit(String),
}

pub struct KcalSheet {
    pub mode: KcalMode,
    pub search: TextEdit,
    pub digits: String,
    pub neg: bool,
    /// The label, P, C and F fields are open.
    pub more: bool,
    pub label: TextEdit,
    pub p: TextEdit,
    pub c: TextEdit,
    pub f: TextEdit,
}

impl KcalSheet {
    pub fn new(mode: KcalMode) -> KcalSheet {
        KcalSheet {
            mode,
            search: TextEdit::new(""),
            digits: String::new(),
            neg: false,
            more: false,
            label: TextEdit::new(""),
            p: TextEdit::new(""),
            c: TextEdit::new(""),
            f: TextEdit::new(""),
        }
    }
}

/// What the amount sheet measures.
#[derive(Clone, Debug, PartialEq)]
pub enum AmountOf {
    Food(String),
    Meal(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum AmountMode {
    Log,
    /// Add to the meal being edited.
    Pick,
    /// Change a logged entry.
    EditEntry(String),
    /// Change an item of the meal being edited (its index).
    EditItem(usize),
}

/// The unit typed on the amount sheet's keypad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmountUnit {
    /// Grams (or ml for liquids).
    Grams,
    /// Ounces (or fl oz for liquids).
    Oz,
    /// One of a product's serving sizes (`Food.servings[i]`).
    Serving(usize),
    /// Meal portions (`AmountOf::Meal`).
    Portions,
}

impl AmountUnit {
    pub fn is_weight(self) -> bool {
        matches!(self, AmountUnit::Grams | AmountUnit::Oz)
    }
}

pub struct AmountSheet {
    pub of: AmountOf,
    pub mode: AmountMode,
    pub digits: String,
    pub unit: AmountUnit,
    /// Pre-filled amount: the first digit pressed replaces it rather than appending.
    pub fresh: bool,
}

/// The product form: new (by hand, from a label scan) or editing.
pub struct ProductForm {
    /// Editing this product (else a new one).
    pub id: Option<String>,
    pub barcode: Option<String>,
    pub source: data::Source,
    pub name: TextEdit,
    pub brand: TextEdit,
    pub ml: bool,
    pub kcal: TextEdit,
    pub p: TextEdit,
    pub c: TextEdit,
    pub f: TextEdit,
    pub sugar: TextEdit,
    pub sat: TextEdit,
    pub fibre: TextEdit,
    pub salt: TextEdit,
    /// Custom portion/serving units: `(label, grams/ml)` pairs.
    pub servings: Vec<(TextEdit, TextEdit)>,
    /// The less used fields are open.
    pub more: bool,
    /// After saving: open the amount sheet for it (to log, or to add to a meal).
    pub then: Option<AmountMode>,
    /// From a label scan: how sure the model was, and what it noted.
    pub confidence: Option<String>,
    pub notes: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MealMode {
    /// Create or edit a saved meal.
    Saved,
    /// Change a meal for one log entry only (portions to log).
    Adjust { meal: String, portions: f64 },
}

pub struct MealForm {
    pub id: Option<String>,
    pub mode: MealMode,
    pub name: TextEdit,
    pub items: Vec<Item>,
    pub portions: f64,
    pub cooked: TextEdit,
}

#[derive(Clone)]
pub struct ProfileForm {
    pub sex: data::Sex,
    pub age: TextEdit,
    pub height: TextEdit,
    pub weight: TextEdit,
    pub goal: TextEdit,
    pub pace: f64,
    pub activity: f64,
    pub steps: bool,
    pub target: TextEdit,
    pub protein: TextEdit,
    pub carbs: TextEdit,
    pub fat: TextEdit,
    pub units: data::Units,
    pub appearance: data::Appearance,
    pub providers: std::collections::BTreeMap<ai::Provider, ai::ProviderCfg>,
    pub provider: Option<ai::Provider>,
    /// The provider whose key and model fields are open.
    pub open: Option<ai::Provider>,
    pub pkey: TextEdit,
    pub pmodel: TextEdit,
    pub purl: TextEdit,
}

impl ProfileForm {
    /// Opens a provider's fields (closing, and keeping, the open one's).
    pub fn open_provider(&mut self, p: ai::Provider) {
        let reopen = self.open != Some(p);
        self.close_provider();
        if reopen {
            let c = self.providers.get(&p).cloned().unwrap_or_default();
            self.pkey = edit(c.key);
            self.pmodel = edit(c.model);
            self.purl = edit(c.url);
            self.open = Some(p);
        }
    }

    /// Keeps the open provider's fields.
    pub fn close_provider(&mut self) {
        if let Some(p) = self.open.take() {
            let c = ai::ProviderCfg { key: self.pkey.text.trim().to_owned(), model: self.pmodel.text.trim().to_owned(), url: self.purl.text.trim().to_owned() };
            if c.is_set(p) {
                self.providers.insert(p, c);
                if self.provider.is_none() {
                    self.provider = Some(p);
                }
            } else {
                self.providers.remove(&p);
                if self.provider == Some(p) {
                    self.provider = None;
                }
            }
        }
    }

    /// Switching units converts what's typed.
    pub fn set_units(&mut self, u: data::Units) {
        if u == self.units {
            return;
        }
        let old = self.units;
        let conv = |e: &TextEdit, f: &dyn Fn(f64) -> f64| match parse(e) {
            Some(v) => edit(theme::dec((f(v) * 10.0).round() / 10.0)),
            None => e.clone(),
        };
        self.height = conv(&self.height, &|v| u.show_cm(old.to_cm(v)));
        self.weight = conv(&self.weight, &|v| u.show_kg(old.to_kg(v)));
        self.goal = conv(&self.goal, &|v| u.show_kg(old.to_kg(v)));
        self.units = u;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanKind {
    Barcode,
    Label,
    Plate,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ScanStage {
    /// The barcode scanner is open.
    Barcode,
    /// Pick what to do next (camera/scanner cancelled, or desktop barcode entry).
    Choose,
    /// Nobody knows this code: photograph or upload the label.
    NotFound,
    /// No AI provider configured yet.
    NoAi,
    /// The camera is open.
    Camera,
    /// The photo picker is open.
    Picking,
    /// The photo is with the model.
    Reading,
    Failed(String),
}

pub struct ScanScreen {
    pub kind: ScanKind,
    pub stage: ScanStage,
    pub barcode: Option<String>,
    /// Log the product/plate, or add it to the meal being edited.
    pub then: AmountMode,
    /// Desktop (no camera): type a barcode.
    pub typed: TextEdit,
}

/// The confirm screen for a plate the AI estimated.
pub struct PlateForm {
    pub name: TextEdit,
    pub kcal: TextEdit,
    pub p: TextEdit,
    pub c: TextEdit,
    pub f: TextEdit,
    pub items: Vec<net::PlateItem>,
    pub confidence: Option<String>,
    pub notes: Option<String>,
    pub then: AmountMode,
}

pub enum Screen {
    Kcal(KcalSheet),
    Weight(String),
    Amount(AmountSheet),
    Product(ProductForm),
    Plate(PlateForm),
    Meal(MealForm),
    Profile(ProfileForm, bool),
    ScanMenu(AmountMode),
    Scan(ScanScreen),
    Foods(TextEdit),
    /// What went wrong last time (files/crash.txt), to share.
    Crash(String),
    /// Long-press actions for an entry.
    Actions(String),
}

impl Screen {
    /// Sheets slide up over the page; the rest are full pages.
    pub fn is_sheet(&self) -> bool {
        matches!(self, Screen::Kcal(_) | Screen::Weight(_) | Screen::Amount(_) | Screen::Actions(_) | Screen::ScanMenu(_))
    }
}

pub struct State {
    pub store: Store,
    pub usage: Usage,
    /// The day the home screen shows.
    pub day: NaiveDate,
    pub stack: Vec<Screen>,
    /// The weight graph's span in days (30, 90, 365).
    pub range: i64,
    /// Entries ticked to save as a meal.
    pub selecting: Option<Vec<String>>,
    pub toast: Option<(u64, String)>,
    toasts: u64,
    /// The diary day when the app last came to the front.
    opened_on: NaiveDate,
    /// The step goal's celebration playing (its play number).
    pub celebrating: Option<u64>,
    celebrations: u64,
    /// A newer release, and how far installing it got.
    pub update: update::Update,
}

pub(crate) fn edit(v: impl Into<String>) -> TextEdit {
    TextEdit::new(v.into())
}

pub(crate) fn parse(e: &TextEdit) -> Option<f64> {
    let t = e.text.trim().replace(',', ".");
    if t.is_empty() { None } else { t.parse::<f64>().ok().filter(|v| v.is_finite()) }
}

fn opt_dec(v: Option<f64>) -> String {
    v.map(theme::dec).unwrap_or_default()
}

impl State {
    fn new() -> State {
        let store = Store::open(data::dir());
        let usage = Usage::of(&store);
        let mut s = State {
            store,
            usage,
            day: data::today(),
            stack: Vec::new(),
            range: 30,
            selecting: None,
            toast: None,
            toasts: 0,
            opened_on: data::today(),
            celebrating: None,
            celebrations: 0,
            update: update::Update::None,
        };
        if !s.store.settings.ready {
            s.stack.push(Screen::Profile(s.profile_form(), true));
        }
        if let Ok(text) = std::fs::read_to_string(s.store.dir().join(CRASH_FILE)) {
            if !text.trim().is_empty() {
                s.stack.push(Screen::Crash(text));
            }
        }
        s
    }

    pub fn share_crash(&mut self, tx: &mut Tx) {
        let path = self.store.dir().join(CRASH_FILE);
        #[cfg(target_os = "android")]
        {
            let _ = tx;
            android::share_file(&path.to_string_lossy());
        }
        #[cfg(not(target_os = "android"))]
        tx.share(rune::Share::new().title("Loser crash").file(path.clone()), "crash", move |s: &mut State, res, _| {
            if res.is_err() {
                s.show_toast(format!("Saved to {}", path.display()));
            }
        });
    }

    /// A `loser://food`, `loser://scan` or `loser://weight` link (the widget's buttons): today's
    /// home with that sheet open.
    pub fn open_link(&mut self, url: &str) {
        let what = url.trim_start_matches("loser://").trim_end_matches('/');
        // Close what's open, except the first-run setup and a crash report.
        while let Some(top) = self.stack.last() {
            if matches!(top, Screen::Profile(_, true) | Screen::Crash(_)) {
                return;
            }
            self.back();
        }
        self.selecting = None;
        self.day = data::today();
        match what {
            "food" => self.open_kcal(KcalMode::Log),
            "scan" => self.open_scan_menu(AmountMode::Log),
            "weight" => self.open_weight(),
            _ => {}
        }
    }

    /// The update check found `r`.
    fn found_update(&mut self, r: update::Release) {
        let same = self.update.release().is_some_and(|old| old.version == r.version);
        if !self.update.busy() && !(same && matches!(self.update, update::Update::Failed(..))) {
            self.update = update::Update::Available(r);
        }
    }

    /// Update pressed (or Retry): download the release, check it, and hand it to the installer.
    pub fn start_update(&mut self) {
        let Some(r) = self.update.release().cloned() else { return };
        if self.update.busy() {
            return;
        }
        self.update = update::Update::Downloading(r.clone(), 0);
        std::thread::spawn(move || {
            let progress = |pct| {
                later(move |s, _| {
                    if let update::Update::Downloading(_, p) = &mut s.update {
                        *p = pct;
                    }
                })
            };
            match update::download(&r.asset, progress) {
                Ok(path) => {
                    let r2 = r.clone();
                    later(move |s, _| s.update = update::Update::Installing(r2));
                    update::install(&path);
                }
                Err(e) => later(move |s, _| s.update = update::Update::Failed(r, e)),
            }
        });
    }

    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    fn install_failed(&mut self, msg: String) {
        if let Some(r) = self.update.release().cloned() {
            self.update = update::Update::Failed(r, if msg.is_empty() { "The install failed".to_owned() } else { msg });
        }
    }

    pub fn dismiss_crash(&mut self) {
        let _ = std::fs::remove_file(self.store.dir().join(CRASH_FILE));
        if let Some(Screen::Crash(_)) = self.stack.last() {
            self.stack.pop();
        }
    }

    pub fn units(&self) -> data::Units {
        self.store.settings.units
    }

    /// A mass in grams as the amount sheet shows it (g or oz).
    fn show_g(&self, g: f64) -> String {
        let v = self.units().show_g(g);
        theme::dec(if self.units() == data::Units::Imperial { (v * 10.0).round() / 10.0 } else { v.round() })
    }

    pub fn top(&self) -> Option<&Screen> {
        self.stack.last()
    }

    /// Back: closes the top sheet or page (saving settings on the way out).
    pub fn back(&mut self) {
        if let Some(Screen::Profile(f, setup)) = self.stack.last() {
            if *setup {
                // The setup screen stays until it's done.
                return;
            }
            let f = f.clone();
            self.apply_profile(f, false);
        }
        if self.stack.pop().is_none() {
            self.selecting = None;
        }
    }

    pub fn show_toast(&mut self, msg: impl Into<String>) {
        self.toasts += 1;
        let id = self.toasts;
        self.toast = Some((id, msg.into()));
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(2600));
            later(move |s, _| {
                if s.toast.as_ref().is_some_and(|t| t.0 == id) {
                    s.toast = None;
                }
            });
        });
    }

    /// When a new entry for the day shown is logged: now for today, else that evening.
    fn entry_time(&self) -> NaiveDateTime {
        if self.day == data::today() { data::now() } else { self.day.and_time(NaiveTime::from_hms_opt(20, 0, 0).unwrap()) }
    }

    fn logged(&mut self, tx: &mut Tx) {
        self.usage = Usage::of(&self.store);
        tx.haptic(rune::Haptic::Notify(rune::HapticOutcome::Success));
        if let Some(e) = self.store.error.take() {
            self.show_toast(e);
        }
    }

    /// Replaces a logged entry with `kind`, keeping its time.
    fn replace_entry(&mut self, id: &str, kind: Kind) {
        let t = self.store.event(id).map(|e| e.t).unwrap_or_else(data::now);
        self.store.delete(id);
        self.store.append(Event { id: data::new_id(), t, kind });
    }

    // Days.

    pub fn shift_day(&mut self, by: i64) {
        let next = self.day + chrono::Duration::days(by);
        if next <= data::today() {
            self.day = next;
            self.refresh_steps();
        }
    }

    // Steps.

    /// Asks Health Connect for the shown day's steps (and today's), when steps are on.
    pub fn refresh_steps(&mut self) {
        if !self.store.settings.steps {
            return;
        }
        #[cfg(target_os = "android")]
        {
            let today = data::today();
            let mut days = vec![today];
            if self.day != today {
                days.push(self.day);
            }
            for d in days {
                let (start, end) = data::day_bounds_ms(d);
                android::read_steps(&d.to_string(), start, end);
            }
        }
    }

    /// The Steps switch in Settings.
    pub fn set_steps(&mut self, on: bool) {
        if let Some(f) = self.profile() {
            f.steps = on;
        }
        self.recompute_targets_if_formula();
        if on {
            #[cfg(target_os = "android")]
            android::steps_access();
            #[cfg(not(target_os = "android"))]
            self.show_toast("Steps need Android");
        }
    }

    /// Health Connect answered the permission request.
    pub fn steps_access(&mut self, status: i32) {
        match status {
            0 => {
                self.store.settings.steps = true;
                self.store.save_settings();
                self.refresh_steps();
            }
            _ => {
                if let Some(f) = self.profile() {
                    f.steps = false;
                }
                self.store.settings.steps = false;
                self.store.save_settings();
                self.recompute_targets_if_formula();
                self.show_toast(if status == 2 { "Health Connect not available" } else { "No permission for steps" });
            }
        }
    }

    pub fn got_steps(&mut self, day: String, count: i64, tx: &mut Tx) {
        let Ok(d) = day.parse::<NaiveDate>() else { return };
        if count >= 0 {
            self.store.set_steps(d, count.min(u32::MAX as i64) as u32);
        }
        self.check_step_goal(tx);
    }

    /// Plays the step goal's celebration the first time each day the goal is met, on the home
    /// screen (opened later, it plays then).
    pub fn check_step_goal(&mut self, tx: &mut Tx) {
        let today = data::today();
        let st = &self.store.settings;
        if !st.steps || st.steps_celebrated == Some(today) || !self.stack.is_empty() || self.day != today {
            return;
        }
        if self.store.steps.get(&today).copied().unwrap_or(0) < self.store.step_goal() {
            return;
        }
        self.store.settings.steps_celebrated = Some(today);
        self.store.save_settings();
        self.celebrations += 1;
        let id = self.celebrations;
        self.celebrating = Some(id);
        tx.haptic(rune::Haptic::Notify(rune::HapticOutcome::Success));
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs_f64(celebrate::SECS + 0.3));
            later(move |s, _| {
                if s.celebrating == Some(id) {
                    s.celebrating = None;
                }
            });
        });
    }

    /// Steps change what the formula gives (sedentary, or the chosen activity): refresh the
    /// targets, unless the person typed their own (one that isn't what the old setting gave).
    fn recompute_targets_if_formula(&mut self) {
        let Some(f) = self.profile() else { return };
        let mut before = f.clone();
        before.steps = !f.steps;
        let typed = parse(&f.target);
        if typed.is_none_or(|t| (t - formula_target(&before).0).abs() < 1.0) {
            self.recompute_targets();
        }
    }

    // The calories sheet.

    pub fn open_kcal(&mut self, mode: KcalMode) {
        let mut sheet = KcalSheet::new(mode.clone());
        if let KcalMode::Edit(id) = &mode {
            if let Some(e) = self.store.event(id) {
                if let Kind::Quick { label, n } = &e.kind {
                    sheet.digits = theme::whole(n.kcal.abs()).replace('−', "");
                    sheet.neg = n.kcal < 0.0;
                    sheet.label = edit(label.clone());
                    sheet.p = edit(opt_dec(n.p));
                    sheet.c = edit(opt_dec(n.c));
                    sheet.f = edit(opt_dec(n.f));
                    sheet.more = n.has_macros() || !label.is_empty();
                }
            }
        }
        self.stack.push(Screen::Kcal(sheet));
    }

    pub fn kcal_sheet(&mut self) -> Option<&mut KcalSheet> {
        match self.stack.last_mut() {
            Some(Screen::Kcal(k)) => Some(k),
            _ => None,
        }
    }

    /// The recent quick-entry labels with their last calories, newest first (four).
    pub fn recent_labels(&self) -> Vec<(String, f64)> {
        let mut seen = std::collections::HashSet::new();
        let mut v: Vec<&Event> = self.store.live().filter(|e| matches!(e.kind, Kind::Quick { .. })).collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.t));
        let mut out = Vec::new();
        for e in v {
            if let Kind::Quick { label, n } = &e.kind {
                if !label.trim().is_empty() && n.kcal > 0.0 && seen.insert(label.to_lowercase()) {
                    out.push((label.clone(), n.kcal));
                    if out.len() == 4 {
                        break;
                    }
                }
            }
        }
        out
    }

    /// ✓ on the calories sheet.
    pub fn submit_kcal(&mut self, tx: &mut Tx) {
        let Some(Screen::Kcal(k)) = self.stack.last() else { return };
        let Ok(v) = k.digits.parse::<f64>() else { return };
        let kcal = if k.neg { -v } else { v };
        let n = Nutr { kcal, p: parse(&k.p), c: parse(&k.c), f: parse(&k.f) };
        let label = k.label.text.trim().to_owned();
        let mode = k.mode.clone();
        self.stack.pop();
        match mode {
            KcalMode::Log => {
                let e = Event::new(self.entry_time(), Kind::Quick { label, n });
                self.store.append(e);
                self.logged(tx);
            }
            KcalMode::Edit(id) => {
                self.replace_entry(&id, Kind::Quick { label, n });
                self.logged(tx);
            }
            KcalMode::Pick => {
                let name = if label.is_empty() { "Ingredient".to_owned() } else { label };
                if let Some(Screen::Meal(m)) = self.stack.last_mut() {
                    m.items.push(Item::Manual { manual: name, n });
                }
            }
        }
    }

    pub fn pad_key(digits: &mut String, key: char, decimals: bool, max: usize) {
        match key {
            '⌫' => {
                digits.pop();
            }
            '.' if decimals => {
                if !digits.contains('.') {
                    if digits.is_empty() {
                        digits.push('0');
                    }
                    digits.push('.');
                }
            }
            d if d.is_ascii_digit() => {
                if digits == "0" {
                    digits.clear();
                }
                let frac = digits.split('.').nth(1).map_or(0, str::len);
                if digits.len() < max && !(digits.contains('.') && frac >= 1 && decimals) {
                    digits.push(d);
                }
            }
            _ => {}
        }
    }

    fn kcal_mode_amount(&self) -> AmountMode {
        match self.stack.last() {
            Some(Screen::Kcal(k)) if k.mode == KcalMode::Pick => AmountMode::Pick,
            _ => AmountMode::Log,
        }
    }

    /// A search result was tapped.
    pub fn pick(&mut self, of: AmountOf) {
        let mode = self.kcal_mode_amount();
        if let Some(Screen::Kcal(_)) = self.stack.last() {
            self.stack.pop();
        }
        self.open_amount(of, mode);
    }

    // The amount sheet.

    fn default_weight_unit(&self) -> AmountUnit {
        if self.units() == data::Units::Imperial { AmountUnit::Oz } else { AmountUnit::Grams }
    }

    /// If `g` is a clean half-step multiple of one of `f`'s servings, returns `(index, count)`.
    fn serving_match(f: &Food, g: f64) -> Option<(usize, f64)> {
        for (i, sv) in f.servings.iter().enumerate() {
            if sv.grams <= 0.0 {
                continue;
            }
            let n = g / sv.grams;
            let half = (n * 2.0).round() / 2.0;
            if (0.5..=20.0).contains(&half) && (n - half).abs() < 0.02 {
                return Some((i, half));
            }
        }
        None
    }

    pub fn open_amount(&mut self, of: AmountOf, mode: AmountMode) {
        let key = match &of {
            AmountOf::Food(id) => format!("f:{id}"),
            AmountOf::Meal(id) => format!("m:{id}"),
        };
        let weight_unit = self.default_weight_unit();
        let fmt_weight = |g: f64| match weight_unit {
            AmountUnit::Oz => theme::dec((g / data::G_PER_OZ * 10.0).round() / 10.0),
            _ => theme::dec(if g < 10.0 { (g * 10.0).round() / 10.0 } else { g.round() }),
        };
        let food_unit_and_digits = |f: Option<&Food>, g: f64| -> (AmountUnit, String) {
            if let Some((i, n)) = f.and_then(|f| State::serving_match(f, g)) {
                (AmountUnit::Serving(i), theme::dec(n))
            } else {
                (weight_unit, fmt_weight(g))
            }
        };

        let (mut unit, mut digits) = match &of {
            AmountOf::Food(id) => {
                let f = self.store.foods.get(id);
                if f.is_some_and(|f| !f.servings.is_empty()) {
                    (AmountUnit::Serving(0), "1".into())
                } else {
                    (weight_unit, if weight_unit == AmountUnit::Oz { "4".into() } else { "100".into() })
                }
            }
            AmountOf::Meal(id) => {
                let m = self.store.meal(id);
                if m.and_then(|m| m.cooked_g).is_some() {
                    let per = m.and_then(|m| m.weight_g().map(|w| w / m.portions.max(1.0))).unwrap_or(100.0);
                    (weight_unit, fmt_weight(per))
                } else {
                    (AmountUnit::Portions, "1".into())
                }
            }
        };

        match &mode {
            AmountMode::EditEntry(id) => {
                if let Some(e) = self.store.event(id) {
                    match &e.kind {
                        Kind::Food { food, g, .. } => {
                            let (u, d) = food_unit_and_digits(self.store.foods.get(food), *g);
                            unit = u;
                            digits = d;
                        }
                        Kind::Meal { portions: Some(p), .. } => {
                            unit = AmountUnit::Portions;
                            digits = theme::dec(*p);
                        }
                        Kind::Meal { g: Some(g), .. } => {
                            unit = weight_unit;
                            digits = fmt_weight(*g);
                        }
                        _ => {}
                    }
                }
            }
            AmountMode::EditItem(i) => {
                if let Some(Screen::Meal(m)) = self.stack.last() {
                    if let Some(Item::Food { food, g }) = m.items.get(*i) {
                        let (u, d) = food_unit_and_digits(self.store.foods.get(food), *g);
                        unit = u;
                        digits = d;
                    }
                }
            }
            _ => {
                if let Some(&last) = self.usage.last_amount.get(&key) {
                    match &of {
                        AmountOf::Food(id) => {
                            let (u, d) = food_unit_and_digits(self.store.foods.get(id), last);
                            unit = u;
                            digits = d;
                        }
                        AmountOf::Meal(id) => {
                            let in_grams = self.usage.last_meal_grams.get(&key).copied().unwrap_or(false)
                                && self.store.meal(id).and_then(|m| m.weight_g()).is_some();
                            if in_grams {
                                unit = weight_unit;
                                digits = fmt_weight(last);
                            } else {
                                unit = AmountUnit::Portions;
                                digits = theme::dec(last);
                            }
                        }
                    }
                }
            }
        }
        self.stack.push(Screen::Amount(AmountSheet { of, mode, digits, unit, fresh: true }));
    }

    /// Switches the active unit on the amount sheet, converting typed amounts or picking a sensible default.
    pub fn set_amount_unit(&mut self, next: AmountUnit) {
        let Some(Screen::Amount(a)) = self.stack.last() else { return };
        if a.unit == next {
            return;
        }
        let of = a.of.clone();
        let prev_unit = a.unit;
        let fresh = a.fresh;
        let typed = a.digits.parse::<f64>().ok().filter(|v| *v > 0.0);

        let cur_g: Option<f64> = typed.and_then(|t| match &of {
            AmountOf::Food(_) => Some(self.amount_value(a, t)),
            AmountOf::Meal(id) => {
                let m = self.store.meal(id)?;
                if prev_unit == AmountUnit::Portions {
                    Some(m.weight_g()? * t / m.portions.max(0.01))
                } else {
                    Some(self.amount_value(a, t))
                }
            }
        });

        let fmt_g = |g: f64| theme::dec(if g < 10.0 { (g * 10.0).round() / 10.0 } else { g.round() });
        let fmt_oz = |g: f64| theme::dec((g / data::G_PER_OZ * 10.0).round() / 10.0);

        let digits = if !fresh {
            if let Some(g) = cur_g {
                match next {
                    AmountUnit::Grams => fmt_g(g),
                    AmountUnit::Oz => fmt_oz(g),
                    AmountUnit::Serving(i) => {
                        let sv = match &of {
                            AmountOf::Food(id) => self.store.foods.get(id).and_then(|f| f.servings.get(i)).map(|s| s.grams),
                            _ => None,
                        };
                        match sv.filter(|s| *s > 0.0) {
                            Some(sv_g) => theme::dec(((g / sv_g) * 10.0).round().max(1.0) / 10.0),
                            None => "1".into(),
                        }
                    }
                    AmountUnit::Portions => match &of {
                        AmountOf::Meal(id) => match self.store.meal(id).and_then(|m| m.weight_g().map(|w| (w, m.portions))) {
                            Some((w, p)) => theme::dec(((g / w * p) * 10.0).round().max(1.0) / 10.0),
                            None => "1".into(),
                        },
                        _ => "1".into(),
                    },
                }
            } else {
                match next {
                    AmountUnit::Serving(_) | AmountUnit::Portions => "1".into(),
                    AmountUnit::Grams => "100".into(),
                    AmountUnit::Oz => "4".into(),
                }
            }
        } else {
            match next {
                AmountUnit::Serving(_) | AmountUnit::Portions => "1".into(),
                AmountUnit::Grams => match (&of, prev_unit) {
                    (AmountOf::Food(id), AmountUnit::Serving(i)) => self
                        .store
                        .foods
                        .get(id)
                        .and_then(|f| f.servings.get(i))
                        .map(|s| fmt_g(s.grams))
                        .unwrap_or_else(|| "100".into()),
                    (AmountOf::Food(_), AmountUnit::Oz) => cur_g.map(fmt_g).unwrap_or_else(|| "100".into()),
                    (AmountOf::Meal(id), _) => self
                        .store
                        .meal(id)
                        .and_then(|m| m.weight_g().map(|w| fmt_g(w / m.portions.max(1.0))))
                        .unwrap_or_else(|| "100".into()),
                    _ => "100".into(),
                },
                AmountUnit::Oz => match (&of, prev_unit) {
                    (AmountOf::Food(id), AmountUnit::Serving(i)) => self
                        .store
                        .foods
                        .get(id)
                        .and_then(|f| f.servings.get(i))
                        .map(|s| fmt_oz(s.grams))
                        .unwrap_or_else(|| "4".into()),
                    (AmountOf::Food(_), AmountUnit::Grams) => cur_g.map(fmt_oz).unwrap_or_else(|| "4".into()),
                    (AmountOf::Meal(id), _) => self
                        .store
                        .meal(id)
                        .and_then(|m| m.weight_g().map(|w| fmt_oz(w / m.portions.max(1.0))))
                        .unwrap_or_else(|| "4".into()),
                    _ => "4".into(),
                },
            }
        };

        if let Some(Screen::Amount(a)) = self.stack.last_mut() {
            a.unit = next;
            a.digits = digits;
            a.fresh = true;
        }
    }

    /// What the amount sheet's amount comes to.
    pub fn amount_nutr(&self, a: &AmountSheet) -> Option<Nutr> {
        let typed: f64 = a.digits.parse().ok()?;
        if typed <= 0.0 {
            return None;
        }
        let v = self.amount_value(a, typed);
        match &a.of {
            AmountOf::Food(id) => Some(self.store.foods.get(id)?.for_grams(v)),
            AmountOf::Meal(id) => {
                let m = self.store.meal(id)?;
                let total = m.total(&self.store.foods);
                if a.unit.is_weight() {
                    Some(total.scaled(v / m.weight_g()?.max(1.0)))
                } else {
                    Some(total.scaled(v / m.portions.max(0.01)))
                }
            }
        }
    }

    /// The amount sheet's number in stored units: grams/ml (for foods or meals by weight), or portions (for meals).
    pub fn amount_value(&self, a: &AmountSheet, typed: f64) -> f64 {
        let round1 = |x: f64| (x * 10.0).round() / 10.0;
        match a.unit {
            AmountUnit::Grams => round1(typed),
            AmountUnit::Oz => round1(typed * data::G_PER_OZ),
            AmountUnit::Serving(i) => match &a.of {
                AmountOf::Food(id) => self.store.foods.get(id).and_then(|f| f.servings.get(i)).map(|sv| round1(typed * sv.grams)).unwrap_or(0.0),
                AmountOf::Meal(_) => typed,
            },
            AmountUnit::Portions => typed,
        }
    }

    pub fn submit_amount(&mut self, tx: &mut Tx) {
        let Some(Screen::Amount(a)) = self.stack.last() else { return };
        let Some(n) = self.amount_nutr(a) else { return };
        let Ok(typed) = a.digits.parse::<f64>() else { return };
        let v = self.amount_value(a, typed);
        if v <= 0.0 {
            return;
        }
        let n = n.rounded();
        let (of, mode, by_weight) = (a.of.clone(), a.mode.clone(), a.unit.is_weight());
        self.stack.pop();
        let kind = match &of {
            AmountOf::Food(id) => {
                let label = self.store.foods.get(id).map(|f| f.name.clone()).unwrap_or_default();
                Kind::Food { food: id.clone(), label, g: v, n }
            }
            AmountOf::Meal(id) => {
                let label = self.store.meal(id).map(|m| m.name.clone()).unwrap_or_default();
                let (portions, g) = if by_weight { (None, Some(v)) } else { (Some(v), None) };
                Kind::Meal { meal: id.clone(), label, portions, g, n }
            }
        };
        match mode {
            AmountMode::Log => {
                self.store.append(Event::new(self.entry_time(), kind));
                self.logged(tx);
            }
            AmountMode::EditEntry(id) => {
                self.replace_entry(&id, kind);
                self.logged(tx);
            }
            AmountMode::Pick => {
                if let (AmountOf::Food(food), Some(Screen::Meal(m))) = (&of, self.stack.last_mut()) {
                    m.items.push(Item::Food { food: food.clone(), g: v });
                } else if let (AmountOf::Meal(meal), Some(Screen::Meal(m))) = (&of, self.stack.last_mut()) {
                    // A meal inside a meal: its items, scaled.
                    if let Some(inner) = self.store.meals.iter().find(|x| &x.id == meal) {
                        let k = if by_weight { v / inner.weight_g().unwrap_or(1.0).max(1.0) } else { v / inner.portions.max(0.01) };
                        for item in &inner.items {
                            m.items.push(match item {
                                Item::Food { food, g } => Item::Food { food: food.clone(), g: (g * k * 10.0).round() / 10.0 },
                                Item::Manual { manual, n } => Item::Manual { manual: manual.clone(), n: n.scaled(k).rounded() },
                            });
                        }
                    }
                }
            }
            AmountMode::EditItem(i) => {
                if let Some(Screen::Meal(m)) = self.stack.last_mut() {
                    if let Some(Item::Food { g, .. }) = m.items.get_mut(i) {
                        *g = v;
                    }
                }
            }
        }
    }

    // Weight.

    pub fn open_weight(&mut self) {
        let prefill = self.store.weight_event(self.day).and_then(|e| match e.kind {
            Kind::Weight { kg } => Some(kg),
            _ => None,
        });
        let u = self.units();
        let digits = prefill.or_else(|| self.store.latest_weight()).map(|kg| theme::dec((u.show_kg(kg) * 10.0).round() / 10.0)).unwrap_or_default();
        self.stack.push(Screen::Weight(digits));
    }

    pub fn submit_weight(&mut self, tx: &mut Tx) {
        let Some(Screen::Weight(d)) = self.stack.last() else { return };
        let Ok(typed) = d.parse::<f64>() else { return };
        let kg = self.units().to_kg(typed);
        if !(20.0..=400.0).contains(&kg) {
            self.show_toast("Invalid weight");
            return;
        }
        self.stack.pop();
        if let Some(old) = self.store.weight_event(self.day).map(|e| e.id.clone()) {
            self.store.delete(&old);
        }
        let t = if self.day == data::today() { data::now() } else { self.day.and_time(NaiveTime::from_hms_opt(8, 0, 0).unwrap()) };
        self.store.append(Event::new(t, Kind::Weight { kg }));
        self.logged(tx);
    }

    // Entries.

    pub fn edit_entry(&mut self, id: &str) {
        let Some(e) = self.store.event(id) else { return };
        match &e.kind {
            Kind::Quick { .. } => self.open_kcal(KcalMode::Edit(id.to_owned())),
            Kind::Food { food, .. } if self.store.foods.contains_key(food) => {
                let of = AmountOf::Food(food.clone());
                self.open_amount(of, AmountMode::EditEntry(id.to_owned()));
            }
            Kind::Meal { meal, .. } if self.store.meal(meal).is_some() => {
                let of = AmountOf::Meal(meal.clone());
                self.open_amount(of, AmountMode::EditEntry(id.to_owned()));
            }
            _ => self.show_toast("Product or meal deleted"),
        }
    }

    /// The same entry again, now (or on the day shown).
    pub fn log_again(&mut self, id: &str, tx: &mut Tx) {
        let Some(e) = self.store.event(id) else { return };
        let copy = sheets::copy_entry(e, self.entry_time());
        self.store.append(copy);
        self.logged(tx);
    }

    pub fn delete_entry(&mut self, id: &str, tx: &mut Tx) {
        self.store.delete(id);
        self.logged(tx);
        self.show_toast("Deleted");
    }

    pub fn toggle_selected(&mut self, id: &str) {
        if let Some(sel) = &mut self.selecting {
            if let Some(i) = sel.iter().position(|x| x == id) {
                sel.remove(i);
            } else {
                sel.push(id.to_owned());
            }
        }
    }

    /// Ticked entries become a new meal's items (quick entries as manual ingredients).
    pub fn selection_to_meal(&mut self) {
        let Some(sel) = self.selecting.take() else { return };
        let mut items = Vec::new();
        let mut events: Vec<&Event> = sel.iter().filter_map(|id| self.store.event(id)).collect();
        events.sort_by_key(|e| e.t);
        for e in events {
            match &e.kind {
                Kind::Food { food, g, .. } if self.store.foods.contains_key(food) => items.push(Item::Food { food: food.clone(), g: *g }),
                Kind::Meal { meal, portions, g, .. } => {
                    if let Some(m) = self.store.meal(meal) {
                        let k = match (portions, g, m.weight_g()) {
                            (_, Some(g), Some(w)) => g / w.max(1.0),
                            (Some(p), _, _) => p / m.portions.max(0.01),
                            _ => 1.0,
                        };
                        for item in &m.items {
                            items.push(match item {
                                Item::Food { food, g } => Item::Food { food: food.clone(), g: (g * k * 10.0).round() / 10.0 },
                                Item::Manual { manual, n } => Item::Manual { manual: manual.clone(), n: n.scaled(k).rounded() },
                            });
                        }
                    }
                }
                _ => {
                    let n = e.nutr().unwrap_or_default();
                    let name = if e.label().is_empty() { "Calories".to_owned() } else { e.label().to_owned() };
                    items.push(Item::Manual { manual: name, n });
                }
            }
        }
        self.stack.push(Screen::Meal(MealForm { id: None, mode: MealMode::Saved, name: edit(""), items, portions: 1.0, cooked: edit("") }));
    }

    // Meals.

    pub fn new_meal(&mut self, name: &str) {
        if let Some(Screen::Kcal(_)) = self.stack.last() {
            self.stack.pop();
        }
        self.stack.push(Screen::Meal(MealForm { id: None, mode: MealMode::Saved, name: edit(name), items: Vec::new(), portions: 1.0, cooked: edit("") }));
    }

    pub fn edit_meal(&mut self, id: &str) {
        let Some(m) = self.store.meal(id).cloned() else { return };
        self.stack.push(Screen::Meal(MealForm {
            id: Some(m.id),
            mode: MealMode::Saved,
            name: edit(m.name),
            items: m.items,
            portions: m.portions,
            cooked: edit(m.cooked_g.map(|c| self.show_g(c)).unwrap_or_default()),
        }));
    }

    /// "Adjust" on a meal's amount sheet: change its items for this entry only.
    pub fn adjust_meal(&mut self) {
        let Some(Screen::Amount(a)) = self.stack.last() else { return };
        let AmountOf::Meal(id) = &a.of else { return };
        let Some(m) = self.store.meal(id).cloned() else { return };
        let typed = a.digits.parse::<f64>().unwrap_or(1.0);
        let portions = if a.unit.is_weight() { self.amount_value(a, typed) / m.weight_g().unwrap_or(1.0).max(1.0) * m.portions } else { typed };
        self.stack.pop();
        self.stack.push(Screen::Meal(MealForm {
            id: None,
            mode: MealMode::Adjust { meal: m.id.clone(), portions },
            name: edit(m.name),
            items: m.items,
            portions: m.portions,
            cooked: edit(""),
        }));
    }

    pub fn meal_form(&mut self) -> Option<&mut MealForm> {
        match self.stack.last_mut() {
            Some(Screen::Meal(m)) => Some(m),
            _ => None,
        }
    }

    pub fn save_meal(&mut self, tx: &mut Tx) {
        let Some(Screen::Meal(m)) = self.stack.last() else { return };
        let name = m.name.text.trim().to_owned();
        if name.is_empty() {
            self.show_toast("Name required");
            return;
        }
        if m.items.is_empty() {
            self.show_toast("No items");
            return;
        }
        match m.mode.clone() {
            MealMode::Saved => {
                let meal = Meal {
                    id: m.id.clone().unwrap_or_else(|| format!("m_{}", data::new_id())),
                    name,
                    items: m.items.clone(),
                    portions: m.portions.max(1.0),
                    cooked_g: parse(&m.cooked).filter(|v| *v > 0.0).map(|v| self.units().to_g(v)),
                };
                self.stack.pop();
                self.store.put_meal(meal);
                self.show_toast("Meal saved");
            }
            MealMode::Adjust { meal, portions } => {
                let tmp = Meal { id: meal.clone(), name: name.clone(), items: m.items.clone(), portions: m.portions.max(1.0), cooked_g: None };
                let n = tmp.total(&self.store.foods).scaled(portions / tmp.portions).rounded();
                self.stack.pop();
                let label = format!("{name} (adjusted)");
                self.store.append(Event::new(self.entry_time(), Kind::Meal { meal, label, portions: Some(portions), g: None, n }));
                self.logged(tx);
            }
        }
    }

    pub fn delete_meal(&mut self) {
        let Some(Screen::Meal(m)) = self.stack.last() else { return };
        if let Some(id) = m.id.clone() {
            self.store.remove_meal(&id);
        }
        self.stack.pop();
        self.show_toast("Meal deleted");
    }

    // Products.

    pub fn new_product(&mut self, name: &str, barcode: Option<String>, then: Option<AmountMode>) {
        let then = then.or_else(|| Some(self.kcal_mode_amount()));
        if let Some(Screen::Kcal(_)) = self.stack.last() {
            self.stack.pop();
        }
        self.stack.push(Screen::Product(product_form(None, name, barcode, then)));
    }

    /// A new product from the products list: just saved, not logged.
    pub fn new_product_plain(&mut self) {
        self.stack.push(Screen::Product(product_form(None, "", None, None)));
    }

    pub fn edit_product(&mut self, id: &str) {
        let Some(f) = self.store.foods.get(id).cloned() else { return };
        let mut form = product_form(Some(f.id.clone()), &f.name, f.barcode.clone(), None);
        form.source = f.source;
        form.brand = edit(f.brand);
        form.ml = f.ml;
        form.kcal = edit(theme::dec(f.kcal));
        form.p = edit(theme::dec(f.p));
        form.c = edit(theme::dec(f.c));
        form.f = edit(theme::dec(f.f));
        form.sugar = edit(opt_dec(f.sugar));
        form.sat = edit(opt_dec(f.sat_fat));
        form.fibre = edit(opt_dec(f.fibre));
        form.salt = edit(opt_dec(f.salt));
        if !f.servings.is_empty() {
            form.servings = f.servings.into_iter().map(|sv| (edit(sv.label), edit(theme::dec(sv.grams)))).collect();
        }
        self.stack.push(Screen::Product(form));
    }

    pub fn product_form(&mut self) -> Option<&mut ProductForm> {
        match self.stack.last_mut() {
            Some(Screen::Product(p)) => Some(p),
            _ => None,
        }
    }

    /// The form's numbers, and whether they can be saved: `Err` explains what's missing or wrong.
    pub fn check_product(f: &ProductForm) -> Result<(f64, f64, f64, f64), String> {
        if f.name.text.trim().is_empty() {
            return Err("Name required".into());
        }
        let (Some(kcal), Some(p), Some(c), Some(fat)) = (parse(&f.kcal), parse(&f.p), parse(&f.c), parse(&f.f)) else {
            return Err("kcal, protein, carbs, fat required".into());
        };
        if calc::impossible(kcal, p, c, fat) {
            return Err("Impossible per 100 g".into());
        }
        Ok((kcal, p, c, fat))
    }

    pub fn save_product(&mut self, follow: bool) {
        let Some(Screen::Product(form)) = self.stack.last() else { return };
        let (kcal, p, c, fat) = match State::check_product(form) {
            Ok(v) => v,
            Err(e) => return self.show_toast(e),
        };
        let id = form.id.clone().or_else(|| form.barcode.clone()).unwrap_or_else(|| format!("p_{}", data::new_id()));
        let mut servings = Vec::new();
        for (lbl, g_edit) in &form.servings {
            if let Some(g) = parse(g_edit).filter(|g| *g > 0.0) {
                let label = lbl.text.trim();
                servings.push(data::Serving { label: if label.is_empty() { "1 portion".into() } else { label.to_owned() }, grams: g });
            }
        }
        let aliases = self.store.foods.get(&id).map(|o| o.aliases.clone()).unwrap_or_default();
        let food = Food {
            id: id.clone(),
            name: form.name.text.trim().to_owned(),
            aliases,
            brand: form.brand.text.trim().to_owned(),
            barcode: form.barcode.clone(),
            ml: form.ml,
            kcal,
            p,
            c,
            f: fat,
            sugar: parse(&form.sugar),
            sat_fat: parse(&form.sat),
            fibre: parse(&form.fibre),
            salt: parse(&form.salt),
            servings,
            source: form.source,
        };
        let then = if follow { form.then.clone() } else { None };
        self.stack.pop();
        self.store.put_food(food);
        match then {
            Some(mode) => self.open_amount(AmountOf::Food(id), mode),
            None => self.show_toast("Product saved"),
        }
    }

    pub fn delete_product(&mut self) {
        let Some(Screen::Product(f)) = self.stack.last() else { return };
        if let Some(id) = f.id.clone() {
            self.store.remove_food(&id);
        }
        self.stack.pop();
        self.show_toast("Product deleted");
    }

    // Scanning.

    pub fn has_ai(&self) -> bool {
        let st = &self.store.settings;
        st.provider.is_some_and(|p| st.providers.get(&p).is_some_and(|c| c.is_set(p)))
    }

    /// Opens the 3-option scan sheet: barcode, label (camera or photo upload), or plate.
    pub fn open_scan_menu(&mut self, then: AmountMode) {
        if matches!(self.stack.last(), Some(Screen::Kcal(_) | Screen::ScanMenu(_))) {
            self.stack.pop();
        }
        self.stack.push(Screen::ScanMenu(then));
    }

    pub fn start_barcode_scan(&mut self, then: AmountMode) {
        if matches!(self.stack.last(), Some(Screen::Kcal(_) | Screen::ScanMenu(_))) {
            self.stack.pop();
        }
        let stage = if cfg!(target_os = "android") { ScanStage::Barcode } else { ScanStage::Choose };
        self.stack.push(Screen::Scan(ScanScreen { kind: ScanKind::Barcode, stage, barcode: None, then, typed: edit("") }));
        #[cfg(target_os = "android")]
        android::scan_barcode();
    }

    pub fn start_photo_scan(&mut self, kind: ScanKind, then: AmountMode, upload: bool) {
        if matches!(self.stack.last(), Some(Screen::Kcal(_) | Screen::ScanMenu(_))) {
            self.stack.pop();
        }
        if !self.has_ai() {
            self.stack.push(Screen::Scan(ScanScreen { kind, stage: ScanStage::NoAi, barcode: None, then, typed: edit("") }));
            return;
        }
        let stage = if upload { ScanStage::Picking } else { ScanStage::Camera };
        self.stack.push(Screen::Scan(ScanScreen { kind, stage, barcode: None, then, typed: edit("") }));
        if upload {
            self.pick_photo();
        } else {
            self.take_photo();
        }
    }

    pub fn scan(&mut self) -> Option<&mut ScanScreen> {
        match self.stack.last_mut() {
            Some(Screen::Scan(s)) => Some(s),
            _ => None,
        }
    }

    pub fn rescan_barcode(&mut self) {
        if let Some(sc) = self.scan() {
            sc.kind = ScanKind::Barcode;
            sc.stage = ScanStage::Barcode;
            #[cfg(target_os = "android")]
            android::scan_barcode();
            #[cfg(not(target_os = "android"))]
            {
                sc.stage = ScanStage::Choose;
            }
        }
    }

    pub fn take_photo(&mut self) {
        if let Some(sc) = self.scan() {
            if sc.kind == ScanKind::Barcode {
                sc.kind = ScanKind::Label;
            }
            sc.stage = ScanStage::Camera;
            #[cfg(target_os = "android")]
            android::take_photo();
            #[cfg(not(target_os = "android"))]
            {
                sc.stage = ScanStage::Failed("The camera is only on the phone".into());
            }
        }
    }

    pub fn pick_photo(&mut self) {
        if let Some(sc) = self.scan() {
            if sc.kind == ScanKind::Barcode {
                sc.kind = ScanKind::Label;
            }
            sc.stage = ScanStage::Picking;
            #[cfg(target_os = "android")]
            android::pick_photo();
            #[cfg(not(target_os = "android"))]
            {
                sc.stage = ScanStage::Failed("Photo upload is only on the phone".into());
            }
        }
    }

    pub fn got_barcode(&mut self, code: String) {
        let code: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
        let Some(sc) = self.scan() else { return };
        if code.is_empty() {
            sc.stage = ScanStage::Choose;
            return;
        }
        sc.barcode = Some(code.clone());
        let then = sc.then.clone();
        let known = self.store.foods.values().find(|f| f.barcode.as_deref() == Some(code.as_str()) || f.id == code).map(|f| f.id.clone());
        if let Some(id) = known {
            self.stack.pop();
            self.open_amount(AmountOf::Food(id), then);
            return;
        }
        if let Some(sc) = self.scan() {
            sc.stage = ScanStage::NotFound;
        }
    }

    pub fn got_photo(&mut self, path: String) {
        let Some(sc) = self.scan() else { return };
        let kind = sc.kind;
        sc.stage = ScanStage::Reading;
        let st = &self.store.settings;
        let provider = st.provider.filter(|p| st.providers.get(p).is_some_and(|c| c.is_set(*p)));
        let Some(provider) = provider else {
            let _ = std::fs::remove_file(&path);
            if let Some(sc) = self.scan() {
                sc.stage = ScanStage::NoAi;
            }
            return;
        };
        let cfg = st.providers.get(&provider).cloned().unwrap_or_default();
        if kind == ScanKind::Plate {
            spawn(
                move || {
                    let bytes = std::fs::read(&path).map_err(|e| format!("Couldn't read the photo: {e}"))?;
                    let _ = std::fs::remove_file(&path);
                    ai::read_plate(provider, &cfg, &bytes)
                },
                |s, res, _| {
                    let Some(sc) = s.scan() else { return };
                    if sc.stage != ScanStage::Reading {
                        return;
                    }
                    match res {
                        Ok(plate) => {
                            let then = sc.then.clone();
                            s.stack.pop();
                            s.stack.push(Screen::Plate(plate_form(plate, then)));
                        }
                        Err(e) => sc.stage = ScanStage::Failed(e),
                    }
                },
            );
        } else {
            spawn(
                move || {
                    let bytes = std::fs::read(&path).map_err(|e| format!("Couldn't read the photo: {e}"))?;
                    let _ = std::fs::remove_file(&path);
                    ai::read_label(provider, &cfg, &bytes)
                },
                |s, res, _| {
                    let Some(sc) = s.scan() else { return };
                    if sc.stage != ScanStage::Reading {
                        return;
                    }
                    match res {
                        Ok(label) => {
                            let (barcode, then) = (sc.barcode.clone(), sc.then.clone());
                            s.stack.pop();
                            s.stack.push(Screen::Product(label_form(label, barcode, then)));
                        }
                        Err(e) => sc.stage = ScanStage::Failed(e),
                    }
                },
            );
        }
    }

    pub fn scan_cancelled(&mut self, msg: String) {
        let Some(sc) = self.scan() else { return };
        sc.stage = if msg.is_empty() {
            match sc.stage {
                ScanStage::Camera | ScanStage::Picking if sc.barcode.is_some() => ScanStage::NotFound,
                _ => ScanStage::Choose,
            }
        } else {
            ScanStage::Failed(msg)
        };
    }

    /// The scan screen's "Type it in": a product form with the barcode.
    pub fn scan_by_hand(&mut self) {
        let Some(sc) = self.scan() else { return };
        let (barcode, then) = (sc.barcode.clone(), sc.then.clone());
        self.stack.pop();
        self.stack.push(Screen::Product(product_form(None, "", barcode, Some(then))));
    }

    // Plate confirm form.

    pub fn plate_form_mut(&mut self) -> Option<&mut PlateForm> {
        match self.stack.last_mut() {
            Some(Screen::Plate(p)) => Some(p),
            _ => None,
        }
    }

    pub fn remove_plate_item(&mut self, i: usize) {
        let Some(f) = self.plate_form_mut() else { return };
        if i >= f.items.len() {
            return;
        }
        f.items.remove(i);
        if f.items.is_empty() {
            f.kcal = edit("");
            f.p = edit("");
            f.c = edit("");
            f.f = edit("");
        } else {
            let kcal: f64 = f.items.iter().map(|x| x.kcal).sum();
            let sum_opt = |get: fn(&net::PlateItem) -> Option<f64>| f.items.iter().filter_map(get).reduce(|a, b| a + b);
            let fmt = |v: Option<f64>| edit(opt_dec(v.map(|x| (x * 10.0).round() / 10.0)));
            f.kcal = edit(theme::whole(kcal));
            f.p = fmt(sum_opt(|x| x.protein));
            f.c = fmt(sum_opt(|x| x.carbs));
            f.f = fmt(sum_opt(|x| x.fat));
        }
    }

    pub fn check_plate(f: &PlateForm) -> Result<f64, String> {
        match parse(&f.kcal) {
            Some(k) if k > 0.0 => Ok(k),
            _ => Err("Calories required".into()),
        }
    }

    pub fn submit_plate(&mut self, tx: &mut Tx) {
        let Some(Screen::Plate(form)) = self.stack.last() else { return };
        let kcal = match State::check_plate(form) {
            Ok(k) => k,
            Err(e) => return self.show_toast(e),
        };
        let n = Nutr { kcal, p: parse(&form.p), c: parse(&form.c), f: parse(&form.f) }.rounded();
        let label = {
            let t = form.name.text.trim();
            if t.is_empty() { "Plate".to_owned() } else { t.to_owned() }
        };
        let then = form.then.clone();
        self.stack.pop();
        match then {
            AmountMode::Pick => {
                if let Some(Screen::Meal(m)) = self.stack.last_mut() {
                    m.items.push(Item::Manual { manual: label, n });
                }
            }
            _ => {
                self.store.append(Event::new(self.entry_time(), Kind::Quick { label, n }));
                self.logged(tx);
            }
        }
    }

    // Profile and settings.

    pub fn profile_form(&self) -> ProfileForm {
        let s = &self.store.settings;
        let w = self.store.latest_weight();
        let ready = s.ready;
        let u = s.units;
        let num = |v: f64| if ready { theme::dec(v) } else { String::new() };
        ProfileForm {
            sex: s.sex,
            age: edit(if ready { s.age.to_string() } else { String::new() }),
            height: edit(num(u.show_cm(s.height_cm))),
            weight: edit(w.map(|w| theme::dec(u.show_kg(w))).unwrap_or_default()),
            goal: edit(num(u.show_kg(s.goal_kg))),
            pace: s.pace,
            activity: s.activity,
            steps: s.steps,
            target: edit(theme::whole(s.target_kcal)),
            protein: edit(theme::whole(s.protein_g)),
            carbs: edit(theme::whole(s.carbs_g)),
            fat: edit(theme::whole(s.fat_g)),
            units: s.units,
            appearance: s.appearance,
            providers: s.providers.clone(),
            provider: s.provider,
            open: None,
            pkey: edit(""),
            pmodel: edit(""),
            purl: edit(""),
        }
    }

    pub fn profile(&mut self) -> Option<&mut ProfileForm> {
        match self.stack.last_mut() {
            Some(Screen::Profile(f, _)) => Some(f),
            _ => None,
        }
    }

    /// Fills the targets from the profile (formula maintenance, the pace's deficit, default macros).
    pub fn recompute_targets(&mut self) {
        let Some(f) = self.profile() else { return };
        let (target, goal) = formula_target(f);
        let (p, c, fat) = calc::macros_for(goal, target);
        f.target = edit(theme::whole(target));
        f.protein = edit(theme::whole(p));
        f.carbs = edit(theme::whole(c));
        f.fat = edit(theme::whole(fat));
    }

    /// Saves the profile form. On the setup screen, also logs the starting weight.
    pub fn apply_profile(&mut self, mut f: ProfileForm, setup: bool) {
        f.close_provider();
        let u = f.units;
        let st = &mut self.store.settings;
        st.sex = f.sex;
        if let Some(a) = parse(&f.age) {
            st.age = a.clamp(10.0, 110.0) as u32;
        }
        if let Some(h) = parse(&f.height) {
            st.height_cm = u.to_cm(h);
        }
        if let Some(g) = parse(&f.goal) {
            st.goal_kg = u.to_kg(g);
        }
        st.pace = f.pace;
        st.activity = f.activity;
        st.steps = f.steps;
        if let Some(t) = parse(&f.target).filter(|t| *t > 500.0) {
            st.target_kcal = t;
        }
        if let Some(v) = parse(&f.protein) {
            st.protein_g = v;
        }
        if let Some(v) = parse(&f.carbs) {
            st.carbs_g = v;
        }
        if let Some(v) = parse(&f.fat) {
            st.fat_g = v;
        }
        st.units = f.units;
        st.appearance = f.appearance;
        st.providers = f.providers.clone();
        st.provider = f.provider;
        if setup {
            st.ready = true;
            if let Some(kg) = parse(&f.weight).map(|v| u.to_kg(v)).filter(|w| (20.0..=400.0).contains(w)) {
                if self.store.latest_weight().is_none() {
                    self.store.append(Event::new(data::now(), Kind::Weight { kg }));
                }
            }
        }
        self.store.save_settings();
    }

    pub fn finish_setup(&mut self) {
        let Some(Screen::Profile(f, true)) = self.stack.last() else { return };
        if parse(&f.age).is_none() || parse(&f.height).is_none() || parse(&f.weight).is_none() || parse(&f.goal).is_none() {
            self.show_toast("Age, height, weight and goal required");
            return;
        }
        self.recompute_targets();
        let Some(Screen::Profile(f, _)) = self.stack.last() else { return };
        let f = f.clone();
        self.stack.pop();
        self.apply_profile(f, true);
    }

    /// The adaptive maintenance estimate, when it's worth offering.
    pub fn maintenance_offer(&self) -> Option<f64> {
        let trend = calc::trend(&self.store.weights());
        // With steps on, measured against food minus walking, like the target.
        let m = calc::adaptive_maintenance(&self.store.net_intake_by_day(), &trend, data::today())?;
        let st = &self.store.settings;
        let suggested = calc::target_for(st, m);
        if (suggested - st.target_kcal).abs() < 80.0 {
            return None;
        }
        if st.dismissed_maintenance.is_some_and(|d| (d - m).abs() < 100.0) {
            return None;
        }
        Some(m)
    }

    pub fn accept_maintenance(&mut self, m: f64) {
        let st = &self.store.settings;
        let target = calc::target_for(st, m);
        let (p, c, f) = calc::macros_for(st.goal_kg, target);
        if let Some(form) = self.profile() {
            form.target = edit(theme::whole(target));
            form.protein = edit(theme::whole(p));
            form.carbs = edit(theme::whole(c));
            form.fat = edit(theme::whole(f));
        }
        let st = &mut self.store.settings;
        st.target_kcal = target;
        st.protein_g = p;
        st.carbs_g = c;
        st.fat_g = f;
        st.dismissed_maintenance = Some(m);
        self.store.save_settings();
        self.show_toast(format!("Target is now {} kcal", theme::whole(target)));
    }

    pub fn dismiss_maintenance(&mut self, m: f64) {
        self.store.settings.dismissed_maintenance = Some(m);
        self.store.save_settings();
    }

    pub fn export_csv(&mut self, tx: &mut Tx) {
        let path = self.store.dir().join("loser-export.csv");
        if let Err(e) = std::fs::write(&path, self.store.csv()) {
            return self.show_toast(format!("Couldn't write the export: {e}"));
        }
        #[cfg(target_os = "android")]
        {
            let _ = tx;
            android::share_file(&path.to_string_lossy());
        }
        #[cfg(not(target_os = "android"))]
        tx.share(rune::Share::new().title("Loser export").file(path.clone()), "export", move |s: &mut State, res, _| {
            if res.is_err() {
                s.show_toast(format!("Saved to {}", path.display()));
            }
        });
    }
}

pub(crate) fn product_form(id: Option<String>, name: &str, barcode: Option<String>, then: Option<AmountMode>) -> ProductForm {
    ProductForm {
        id,
        barcode,
        source: data::Source::Manual,
        name: edit(name),
        brand: edit(""),
        ml: false,
        kcal: edit(""),
        p: edit(""),
        c: edit(""),
        f: edit(""),
        sugar: edit(""),
        sat: edit(""),
        fibre: edit(""),
        salt: edit(""),
        servings: vec![(edit(""), edit(""))],
        more: false,
        then,
        confidence: None,
        notes: None,
    }
}

/// The confirm screen for a label the model read.
fn label_form(l: net::Label, barcode: Option<String>, then: AmountMode) -> ProductForm {
    let mut f = product_form(None, l.name.as_deref().unwrap_or(""), barcode, Some(then));
    f.source = data::Source::Ai;
    f.brand = edit(l.brand.unwrap_or_default());
    f.ml = l.per_100.as_deref() == Some("ml");
    let d = |v: Option<f64>| edit(opt_dec(v.map(|x| (x * 10.0).round() / 10.0)));
    f.kcal = edit(l.kcal.map(|k| theme::whole(k)).unwrap_or_default());
    f.p = d(l.protein);
    f.c = d(l.carbs);
    f.f = d(l.fat);
    f.sugar = d(l.sugar);
    f.sat = d(l.sat_fat);
    f.fibre = d(l.fibre);
    f.salt = d(l.salt);
    let svs: Vec<_> = ai::expand_servings(l.servings).into_iter().map(|sv| (edit(sv.label), edit(theme::dec(sv.grams)))).collect();
    if !svs.is_empty() {
        f.servings = svs;
    }
    f.more = true;
    f.confidence = l.confidence;
    f.notes = l.notes.filter(|n| !n.trim().is_empty());
    f
}

/// The confirm screen for a plate the model estimated.
fn plate_form(p: net::Plate, then: AmountMode) -> PlateForm {
    let sum_kcal = (!p.items.is_empty()).then(|| p.items.iter().map(|i| i.kcal).sum::<f64>());
    let sum_opt = |get: fn(&net::PlateItem) -> Option<f64>| p.items.iter().filter_map(get).reduce(|a, b| a + b);
    let kcal = p.kcal.or(sum_kcal);
    let protein = p.protein.or_else(|| sum_opt(|i| i.protein));
    let carbs = p.carbs.or_else(|| sum_opt(|i| i.carbs));
    let fat = p.fat.or_else(|| sum_opt(|i| i.fat));
    let name = p
        .name
        .filter(|n| !n.trim().is_empty())
        .or_else(|| (p.items.len() == 1).then(|| p.items[0].name.clone()))
        .unwrap_or_default();
    let d = |v: Option<f64>| edit(opt_dec(v.map(|x| (x * 10.0).round() / 10.0)));
    PlateForm {
        name: edit(name),
        kcal: edit(kcal.map(theme::whole).unwrap_or_default()),
        p: d(protein),
        c: d(carbs),
        f: d(fat),
        items: p.items,
        confidence: p.confidence,
        notes: p.notes.filter(|n| !n.trim().is_empty()),
        then,
    }
}

/// Back (Escape on desktop) closes the top sheet or page; on the home screen it leaves selection
/// mode, then the app.
fn on_key(s: &mut State, ev: &KeyEvent, _: &mut Tx) -> bool {
    if ev.key == rune::Key::Escape && ev.mods == rune::Mods::default() {
        if s.stack.is_empty() {
            if s.selecting.take().is_some() {
                return true;
            }
            if s.day != data::today() {
                s.day = data::today();
                return true;
            }
            return false;
        }
        s.back();
        return true;
    }
    false
}

pub(crate) fn scheme(a: data::Appearance) -> rune::ColorScheme {
    match a {
        data::Appearance::System => rune::ColorScheme::System,
        data::Appearance::Dark => rune::ColorScheme::Dark,
        data::Appearance::Light => rune::ColorScheme::Light,
    }
}

const CRASH_FILE: &str = "crash.txt";

pub fn run() {
    // A panic is written down for the next start to show (and the default hook still runs).
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let line = format!("Rust panic: {info}\n{bt}\n");
        let path = data::dir().join(CRASH_FILE);
        let _ = OpenOptions::new().create(true).append(true).open(path).and_then(|mut f| f.write_all(line.as_bytes()));
        default_hook(info);
    }));
    let mut spec = AppSpec::new("Loser", (400.0, 860.0), || unreachable!(), view::view);
    spec.on_key = Some(on_key);
    let app = rune::App::new(spec);
    let _ = APP.set(app.handle());
    #[cfg(target_os = "android")]
    android::on_result(|c| {
        later(move |s, tx| match c {
            android::Capture::Barcode(code) => s.got_barcode(code),
            android::Capture::Photo(path) => s.got_photo(path),
            android::Capture::Cancelled(msg) => s.scan_cancelled(msg),
            android::Capture::StepsAccess(status) => s.steps_access(status),
            android::Capture::Steps(day, n) => s.got_steps(day, n, tx),
            android::Capture::InstallFailed(msg) => s.install_failed(msg),
        })
    });
    // Updates: at start, then every few hours.
    std::thread::spawn(|| {
        update::cleanup();
        loop {
            if let Ok(Some(r)) = update::check() {
                later(move |s, _| s.found_update(r));
            }
            std::thread::sleep(update::EVERY);
        }
    });
    // Steps keep counting while the app is open: read them again every few minutes.
    std::thread::spawn(|| loop {
        std::thread::sleep(std::time::Duration::from_secs(300));
        later(|s, _| s.refresh_steps());
    });
    let appearance = data::load_settings(&data::dir()).appearance;
    app.color_scheme(scheme(appearance))
        .init(State::new)
        // Back from the background on a new day: show today.
        // The widget's buttons.
        .on_open_url(|s: &mut State, url: &str, _| s.open_link(url))
        .on_focus(|s: &mut State, focused: bool, tx| {
            // Left open overnight: when the diary day has moved on, show the new one.
            let today = data::today();
            if focused {
                s.refresh_steps();
            }
            if focused && s.opened_on != today {
                s.opened_on = today;
                if s.stack.is_empty() && s.selecting.is_none() {
                    s.day = today;
                }
            }
            if focused {
                s.check_step_goal(tx);
            }
        })
        .run();
}

// Android: `RuneView` loads libloser.so, whose `JNI_OnLoad` starts the app.
rune::android_main!(run);

/// The step goal the profile form's numbers give.
pub(crate) fn form_step_goal(f: &ProfileForm, latest_kg: Option<f64>) -> u32 {
    let (tmp, kg) = form_settings(f);
    calc::step_goal(&tmp, latest_kg.unwrap_or(kg))
}

/// The profile form as settings, and its weight in kg.
fn form_settings(f: &ProfileForm) -> (data::Settings, f64) {
    let u = f.units;
    let tmp = data::Settings {
        sex: f.sex,
        pace: f.pace,
        activity: f.activity,
        steps: f.steps,
        age: parse(&f.age).unwrap_or(30.0) as u32,
        height_cm: parse(&f.height).map(|v| u.to_cm(v)).unwrap_or(175.0),
        ..data::Settings::default()
    };
    let kg = parse(&f.weight).map(|v| u.to_kg(v)).unwrap_or(80.0);
    let goal = parse(&f.goal).map(|v| u.to_kg(v)).unwrap_or(kg);
    (data::Settings { goal_kg: goal, ..tmp }, kg)
}

/// The target the profile form's numbers give, and the goal weight in kg.
fn formula_target(f: &ProfileForm) -> (f64, f64) {
    let (tmp, kg) = form_settings(f);
    let goal = tmp.goal_kg;
    (calc::target_for(&tmp, calc::formula_maintenance(&tmp, kg)), goal)
}

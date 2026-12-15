//! What Loser keeps on the phone: an append-only event log (`log.jsonl`), products (`foods.json`),
//! meals (`meals.json`) and settings (`settings.json`), all in the app's private files directory.
//!
//! The log is the history. Entries are never rewritten: editing one appends a `delete` for the old
//! entry and a new entry, so replaying the log in order always gives the current state.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{Duration, Local, NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};

/// The day starts at 04:00: a late snack counts toward the evening it belongs to.
pub const DAY_START_HOUR: i64 = 4;

/// The app's private files directory.
pub fn dir() -> PathBuf {
    if cfg!(target_os = "android") {
        PathBuf::from(format!("/data/data/{}/files", crate::ANDROID_PACKAGE))
    } else if let Some(d) = std::env::var_os("LOSER_DIR") {
        PathBuf::from(d)
    } else {
        let base = std::env::var_os("APPDATA").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default();
        base.join("loser")
    }
}

/// The span a diary day's steps come from, as Unix milliseconds: that calendar date, midnight to
/// midnight (or to now), like every steps app. Food keeps the 04:00 day.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn day_bounds_ms(day: NaiveDate) -> (i64, i64) {
    let local = |d: NaiveDate| d.and_hms_opt(0, 0, 0).and_then(|t| t.and_local_timezone(Local).earliest()).map(|t| t.timestamp_millis()).unwrap_or(0);
    let start = local(day);
    let end = local(day + chrono::Duration::days(1)).min(Local::now().timestamp_millis());
    (start, end.max(start))
}

/// The diary day a moment belongs to (days roll over at 04:00).
pub fn day_of(t: NaiveDateTime) -> NaiveDate {
    (t - Duration::hours(DAY_START_HOUR)).date()
}

pub fn now() -> NaiveDateTime {
    use chrono::Timelike;
    let t = Local::now().naive_local();
    t.with_nanosecond(0).unwrap_or(t)
}

pub fn today() -> NaiveDate {
    day_of(now())
}

/// Calories and macros (grams). Macros are `None` when the entry didn't say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Nutr {
    pub kcal: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub c: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub f: Option<f64>,
}

impl Nutr {
    pub fn kcal(kcal: f64) -> Nutr {
        Nutr { kcal, ..Nutr::default() }
    }

    pub fn has_macros(&self) -> bool {
        self.p.is_some() || self.c.is_some() || self.f.is_some()
    }

    pub fn scaled(&self, k: f64) -> Nutr {
        Nutr { kcal: self.kcal * k, p: self.p.map(|v| v * k), c: self.c.map(|v| v * k), f: self.f.map(|v| v * k) }
    }

    pub fn add(&mut self, o: &Nutr) {
        self.kcal += o.kcal;
        let sum = |a: Option<f64>, b: Option<f64>| match (a, b) {
            (None, None) => None,
            (a, b) => Some(a.unwrap_or(0.0) + b.unwrap_or(0.0)),
        };
        self.p = sum(self.p, o.p);
        self.c = sum(self.c, o.c);
        self.f = sum(self.f, o.f);
    }

    /// Rounded for storage: whole kcal, one decimal for grams.
    pub fn rounded(&self) -> Nutr {
        let g = |v: Option<f64>| v.map(|v| (v * 10.0).round() / 10.0);
        Nutr { kcal: self.kcal.round(), p: g(self.p), c: g(self.c), f: g(self.f) }
    }
}

/// What a log entry is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "lowercase")]
pub enum Kind {
    /// Calories typed in (negative for corrections), with optional macros.
    Quick {
        label: String,
        #[serde(flatten)]
        n: Nutr,
    },
    /// An amount of a product. `n` is a snapshot: editing the product later never changes history.
    Food {
        food: String,
        label: String,
        g: f64,
        #[serde(flatten)]
        n: Nutr,
    },
    /// A meal, by portions or by grams (meals with a cooked weight). `n` is a snapshot too.
    Meal {
        meal: String,
        label: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        portions: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        g: Option<f64>,
        #[serde(flatten)]
        n: Nutr,
    },
    /// A weigh-in. A second one on the same day replaces the first.
    Weight { kg: f64 },
    /// Removes an earlier event.
    Delete { target: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub id: String,
    /// Local time, without a zone: a diary follows the clock on the wall.
    pub t: NaiveDateTime,
    #[serde(flatten)]
    pub kind: Kind,
}

impl Event {
    pub fn new(t: NaiveDateTime, kind: Kind) -> Event {
        Event { id: new_id(), t, kind }
    }

    pub fn day(&self) -> NaiveDate {
        day_of(self.t)
    }

    /// Calories and macros eaten (zero for weights and deletes).
    pub fn nutr(&self) -> Option<Nutr> {
        match &self.kind {
            Kind::Quick { n, .. } | Kind::Food { n, .. } | Kind::Meal { n, .. } => Some(*n),
            _ => None,
        }
    }

    pub fn label(&self) -> &str {
        match &self.kind {
            Kind::Quick { label, .. } | Kind::Food { label, .. } | Kind::Meal { label, .. } => label,
            _ => "",
        }
    }
}

/// A unique enough id: milliseconds since the epoch plus a counter and a little randomness.
pub fn new_id() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let ms = Local::now().timestamp_millis();
    let n = N.fetch_add(1, Ordering::Relaxed);
    let salt = (std::process::id() as u64 ^ (ms as u64).rotate_left(17)) % 4096;
    format!("{ms:x}{n:02x}{salt:03x}")
}

/// One serving size of a product ("1 bar", 45 g).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Serving {
    pub label: String,
    pub grams: f64,
}

/// Where a product came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// Typed in by hand.
    #[default]
    Manual,
    /// Open Food Facts (no longer looked up; kept for products saved before).
    Off,
    /// The built-in list of common foods.
    Generic,
    /// Read from a label photo by the AI scan.
    Ai,
}

/// A product, with values per 100 g (or 100 ml).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Food {
    /// The barcode, or a generated id for products without one.
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub brand: String,
    /// Other names search finds it by (the built-in foods' Spanish names).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub barcode: Option<String>,
    #[serde(default)]
    pub ml: bool,
    /// Per 100 g / 100 ml.
    pub kcal: f64,
    #[serde(default)]
    pub p: f64,
    #[serde(default)]
    pub c: f64,
    #[serde(default)]
    pub f: f64,
    #[serde(default)]
    pub sugar: Option<f64>,
    #[serde(default)]
    pub sat_fat: Option<f64>,
    #[serde(default)]
    pub fibre: Option<f64>,
    #[serde(default)]
    pub salt: Option<f64>,
    #[serde(default)]
    pub servings: Vec<Serving>,
    #[serde(default)]
    pub source: Source,
}

impl Food {
    pub fn per_100(&self) -> Nutr {
        Nutr { kcal: self.kcal, p: Some(self.p), c: Some(self.c), f: Some(self.f) }
    }

    pub fn for_grams(&self, g: f64) -> Nutr {
        self.per_100().scaled(g / 100.0)
    }

    pub fn unit(&self) -> &'static str {
        if self.ml { "ml" } else { "g" }
    }

    pub fn title(&self) -> String {
        if self.brand.trim().is_empty() { self.name.clone() } else { format!("{} · {}", self.name, self.brand) }
    }
}

/// One part of a meal: a product and an amount, or an ingredient typed in by hand.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Item {
    Food { food: String, g: f64 },
    Manual {
        manual: String,
        #[serde(flatten)]
        n: Nutr,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Meal {
    pub id: String,
    pub name: String,
    pub items: Vec<Item>,
    /// How many portions the whole meal makes.
    #[serde(default = "one")]
    pub portions: f64,
    /// The finished weight of a batch, to log servings in grams.
    #[serde(default)]
    pub cooked_g: Option<f64>,
}

fn one() -> f64 {
    1.0
}

impl Meal {
    /// The whole meal's calories and macros (all portions).
    pub fn total(&self, foods: &HashMap<String, Food>) -> Nutr {
        let mut t = Nutr { kcal: 0.0, p: Some(0.0), c: Some(0.0), f: Some(0.0) };
        for item in &self.items {
            t.add(&item_nutr(item, foods));
        }
        t
    }

    /// Total gram weight: `cooked_g` when set, else the sum of food items if all items are weighed.
    pub fn weight_g(&self) -> Option<f64> {
        if let Some(c) = self.cooked_g.filter(|v| *v > 0.0) {
            return Some(c);
        }
        if self.items.is_empty() {
            return None;
        }
        let mut sum = 0.0;
        for item in &self.items {
            match item {
                Item::Food { g, .. } => sum += *g,
                Item::Manual { .. } => return None,
            }
        }
        (sum > 0.0).then_some(sum)
    }
}

pub fn item_nutr(item: &Item, foods: &HashMap<String, Food>) -> Nutr {
    match item {
        Item::Food { food, g } => foods.get(food).map(|f| f.for_grams(*g)).unwrap_or_default(),
        Item::Manual { n, .. } => *n,
    }
}

pub fn item_label(item: &Item, foods: &HashMap<String, Food>) -> String {
    match item {
        Item::Food { food, .. } => foods.get(food).map(|f| f.name.clone()).unwrap_or_else(|| "Missing product".into()),
        Item::Manual { manual, .. } => manual.clone(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Sex {
    #[default]
    Male,
    Female,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    /// kg, cm, g.
    #[default]
    Metric,
    /// lb, in, oz. Stored metric all the same.
    Imperial,
}

pub const LB_PER_KG: f64 = 2.204_622_6;
pub const G_PER_OZ: f64 = 28.349_523;
pub const CM_PER_IN: f64 = 2.54;

impl Units {
    pub fn weight(self) -> &'static str {
        match self {
            Units::Metric => "kg",
            Units::Imperial => "lb",
        }
    }

    /// Body weight for display, from kg.
    pub fn show_kg(self, kg: f64) -> f64 {
        match self {
            Units::Metric => kg,
            Units::Imperial => kg * LB_PER_KG,
        }
    }

    /// Body weight as typed, to kg.
    pub fn to_kg(self, v: f64) -> f64 {
        match self {
            Units::Metric => v,
            Units::Imperial => v / LB_PER_KG,
        }
    }

    pub fn height(self) -> &'static str {
        match self {
            Units::Metric => "cm",
            Units::Imperial => "in",
        }
    }

    pub fn show_cm(self, cm: f64) -> f64 {
        match self {
            Units::Metric => cm,
            Units::Imperial => cm / CM_PER_IN,
        }
    }

    pub fn to_cm(self, v: f64) -> f64 {
        match self {
            Units::Metric => v,
            Units::Imperial => v * CM_PER_IN,
        }
    }

    /// Food amounts: grams, or ounces.
    pub fn food(self) -> &'static str {
        match self {
            Units::Metric => "g",
            Units::Imperial => "oz",
        }
    }

    pub fn show_g(self, g: f64) -> f64 {
        match self {
            Units::Metric => g,
            Units::Imperial => g / G_PER_OZ,
        }
    }

    pub fn to_g(self, v: f64) -> f64 {
        match self {
            Units::Metric => v,
            Units::Imperial => v * G_PER_OZ,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Dark,
    Light,
}

/// The profile, targets and connections. Everything the setup screen and settings change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// False until the setup screen is done.
    pub ready: bool,
    pub sex: Sex,
    pub age: u32,
    pub height_cm: f64,
    pub goal_kg: f64,
    /// kg a week to lose: 0.25, 0.5 or 0.75.
    pub pace: f64,
    /// Mifflin-St Jeor × this, before the adaptive estimate takes over.
    pub activity: f64,
    /// The daily calorie target. Set from the profile, or by accepting the adaptive estimate.
    pub target_kcal: f64,
    pub protein_g: f64,
    pub carbs_g: f64,
    pub fat_g: f64,
    pub units: Units,
    pub appearance: Appearance,
    /// The AI providers set up for reading labels, and the one in use.
    pub providers: BTreeMap<crate::ai::Provider, crate::ai::ProviderCfg>,
    pub provider: Option<crate::ai::Provider>,
    /// The version of the built-in food list last added to the products.
    pub generic_foods: u32,
    /// Steps from Health Connect: a daily entry that adds the walking's calories to the day.
    /// The target then leaves walking out (sedentary activity).
    pub steps: bool,
    /// Maintenance estimate the person dismissed (so it isn't offered again until it moves).
    pub dismissed_maintenance: Option<f64>,
    /// The last diary day the step goal's celebration played.
    #[serde(default)]
    pub steps_celebrated: Option<NaiveDate>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            ready: false,
            sex: Sex::Male,
            age: 30,
            height_cm: 178.0,
            goal_kg: 75.0,
            pace: 0.5,
            activity: 1.375,
            target_kcal: 2000.0,
            protein_g: 140.0,
            carbs_g: 200.0,
            fat_g: 60.0,
            units: Units::Metric,
            appearance: Appearance::System,
            providers: BTreeMap::new(),
            provider: None,
            generic_foods: 0,
            steps: false,
            dismissed_maintenance: None,
            steps_celebrated: None,
        }
    }
}

/// Everything on disk, loaded.
pub struct Store {
    dir: PathBuf,
    /// Every event, in log order (including deletes).
    pub events: Vec<Event>,
    /// Ids removed by a `delete`.
    pub deleted: HashSet<String>,
    pub foods: HashMap<String, Food>,
    pub meals: Vec<Meal>,
    pub settings: Settings,
    /// Steps per diary day, as Health Connect last reported them.
    pub steps: BTreeMap<NaiveDate, u32>,
    /// A write that failed, for the UI to show.
    pub error: Option<String>,
}

impl Store {
    pub fn open(dir: PathBuf) -> Store {
        let _ = fs::create_dir_all(&dir);
        let mut events = Vec::new();
        if let Ok(text) = fs::read_to_string(dir.join("log.jsonl")) {
            for line in text.lines().filter(|l| !l.trim().is_empty()) {
                match serde_json::from_str::<Event>(line) {
                    Ok(e) => events.push(e),
                    Err(e) => eprintln!("loser: skipping a log line: {e}"),
                }
            }
        }
        let foods: Vec<Food> = read_json(&dir.join("foods.json")).unwrap_or_default();
        let meals: Vec<Meal> = read_json(&dir.join("meals.json")).unwrap_or_default();
        let settings: Settings = read_json(&dir.join("settings.json")).unwrap_or_default();
        let deleted = events
            .iter()
            .filter_map(|e| match &e.kind {
                Kind::Delete { target } => Some(target.clone()),
                _ => None,
            })
            .collect();
        let steps: BTreeMap<NaiveDate, u32> = read_json(&dir.join("steps.json")).unwrap_or_default();
        let mut store = Store { dir, events, deleted, foods: foods.into_iter().map(|f| (f.id.clone(), f)).collect(), meals, settings, steps, error: None };
        store.add_generic_foods();
        store
    }

    /// Adds the built-in common foods once (and again when the list's version goes up), without
    /// touching edits or deletions; backfills any newly added default servings on untouched generic foods.
    fn add_generic_foods(&mut self) {
        if self.settings.generic_foods >= GENERIC_FOODS_VERSION {
            return;
        }
        let list: Vec<Food> = serde_json::from_str(GENERIC_FOODS).unwrap_or_default();
        for f in list {
            match self.foods.get_mut(&f.id) {
                Some(existing) if existing.source == Source::Generic && !f.servings.is_empty() => {
                    for sv in f.servings {
                        if !existing.servings.iter().any(|e| e.label.eq_ignore_ascii_case(&sv.label)) {
                            existing.servings.push(sv);
                        }
                    }
                }
                Some(_) => {}
                None => {
                    self.foods.insert(f.id.clone(), f);
                }
            }
        }
        self.settings.generic_foods = GENERIC_FOODS_VERSION;
        self.save_foods();
        self.save_settings();
    }

    /// Adds an event to the log (memory and disk).
    pub fn append(&mut self, e: Event) {
        if let Kind::Delete { target } = &e.kind {
            self.deleted.insert(target.clone());
        }
        let line = serde_json::to_string(&e).unwrap_or_default();
        let res = OpenOptions::new().create(true).append(true).open(self.dir.join("log.jsonl")).and_then(|mut f| writeln!(f, "{line}"));
        if let Err(err) = res {
            self.error = Some(format!("Couldn't save: {err}"));
        }
        self.events.push(e);
    }

    pub fn delete(&mut self, id: &str) {
        self.append(Event::new(now(), Kind::Delete { target: id.to_owned() }));
    }

    /// Live (not deleted) events.
    pub fn live(&self) -> impl Iterator<Item = &Event> {
        self.events.iter().filter(|e| !matches!(e.kind, Kind::Delete { .. }) && !self.deleted.contains(&e.id))
    }

    pub fn event(&self, id: &str) -> Option<&Event> {
        self.live().find(|e| e.id == id)
    }

    /// A day's food entries, oldest first.
    pub fn entries(&self, day: NaiveDate) -> Vec<&Event> {
        let mut v: Vec<&Event> = self.live().filter(|e| e.nutr().is_some() && e.day() == day).collect();
        v.sort_by_key(|e| e.t);
        v
    }

    /// What a day added up to.
    pub fn eaten(&self, day: NaiveDate) -> Nutr {
        let mut n = Nutr::default();
        for e in self.entries(day) {
            n.add(&e.nutr().unwrap_or_default());
        }
        n
    }

    /// Whether any of a day's calories came without macros.
    pub fn untracked_macros(&self, day: NaiveDate) -> bool {
        self.entries(day).iter().any(|e| e.nutr().is_some_and(|n| !n.has_macros() && n.kcal > 0.0))
    }

    /// One weight per day (the last of the day), by day.
    pub fn weights(&self) -> BTreeMap<NaiveDate, f64> {
        let mut m = BTreeMap::new();
        let mut v: Vec<&Event> = self.live().filter(|e| matches!(e.kind, Kind::Weight { .. })).collect();
        v.sort_by_key(|e| e.t);
        for e in v {
            if let Kind::Weight { kg } = e.kind {
                m.insert(e.day(), kg);
            }
        }
        m
    }

    /// The weigh-in event of a day, if any.
    pub fn weight_event(&self, day: NaiveDate) -> Option<&Event> {
        self.live().filter(|e| matches!(e.kind, Kind::Weight { .. }) && e.day() == day).max_by_key(|e| e.t)
    }

    pub fn latest_weight(&self) -> Option<f64> {
        self.weights().values().next_back().copied()
    }

    /// Daily intake totals for days with at least one entry.
    /// Records a day's step count (from Health Connect). Saved only when it changed.
    pub fn set_steps(&mut self, day: NaiveDate, n: u32) {
        if self.steps.get(&day) == Some(&n) {
            return;
        }
        self.steps.insert(day, n);
        let s = self.steps.clone();
        self.write("steps.json", &s);
    }

    /// The calories a day's steps burned, above resting, or 0 with steps off.
    pub fn steps_kcal(&self, day: NaiveDate) -> f64 {
        if !self.settings.steps {
            return 0.0;
        }
        let n = self.steps.get(&day).copied().unwrap_or(0);
        crate::calc::step_kcal(n, self.latest_weight().unwrap_or(80.0), self.settings.height_cm)
    }

    /// The daily step goal for the profile and the latest weight.
    pub fn step_goal(&self) -> u32 {
        crate::calc::step_goal(&self.settings, self.latest_weight().unwrap_or(80.0))
    }

    /// Calories eaten minus those walked, per day: what maintenance is measured from.
    pub fn net_intake_by_day(&self) -> BTreeMap<NaiveDate, f64> {
        let mut m = self.intake_by_day();
        for (d, v) in m.iter_mut() {
            *v -= self.steps_kcal(*d);
        }
        m
    }

    pub fn intake_by_day(&self) -> BTreeMap<NaiveDate, f64> {
        let mut m = BTreeMap::new();
        for e in self.live() {
            if let Some(n) = e.nutr() {
                *m.entry(e.day()).or_insert(0.0) += n.kcal;
            }
        }
        m
    }

    pub fn save_foods(&mut self) {
        let mut v: Vec<Food> = self.foods.values().cloned().collect();
        v.sort_by(|a, b| a.id.cmp(&b.id));
        self.write("foods.json", &v);
    }

    pub fn save_meals(&mut self) {
        let meals = self.meals.clone();
        self.write("meals.json", &meals);
    }

    pub fn save_settings(&mut self) {
        let s = self.settings.clone();
        self.write("settings.json", &s);
    }

    pub fn put_food(&mut self, f: Food) {
        self.foods.insert(f.id.clone(), f);
        self.save_foods();
    }

    pub fn put_meal(&mut self, m: Meal) {
        match self.meals.iter_mut().find(|x| x.id == m.id) {
            Some(x) => *x = m,
            None => self.meals.push(m),
        }
        self.save_meals();
    }

    pub fn meal(&self, id: &str) -> Option<&Meal> {
        self.meals.iter().find(|m| m.id == id)
    }

    pub fn remove_meal(&mut self, id: &str) {
        self.meals.retain(|m| m.id != id);
        self.save_meals();
    }

    pub fn remove_food(&mut self, id: &str) {
        self.foods.remove(id);
        self.save_foods();
    }

    /// Writes through a temporary file, so a crash mid-write never leaves half a file.
    fn write<T: Serialize + ?Sized>(&mut self, name: &str, v: &T) {
        let path = self.dir.join(name);
        let tmp = self.dir.join(format!("{name}.tmp"));
        let res = serde_json::to_vec_pretty(v)
            .map_err(std::io::Error::other)
            .and_then(|bytes| fs::write(&tmp, bytes))
            .and_then(|_| fs::rename(&tmp, &path));
        if let Err(err) = res {
            self.error = Some(format!("Couldn't save {name}: {err}"));
        }
    }

    /// Days and weights as CSV: date, kcal, protein, carbs, fat, weight, trend.
    pub fn csv(&self) -> String {
        let intake = self.intake_by_day();
        let weights = self.weights();
        let trend = crate::calc::trend(&weights);
        let mut days: Vec<NaiveDate> = intake.keys().chain(weights.keys()).copied().collect();
        days.sort();
        days.dedup();
        let mut out = String::from("date,kcal,protein_g,carbs_g,fat_g,weight_kg,trend_kg,steps\n");
        for d in days {
            let n = self.eaten(d);
            let g = |v: Option<f64>| v.map(|v| format!("{v:.1}")).unwrap_or_default();
            let w = weights.get(&d).map(|v| format!("{v:.1}")).unwrap_or_default();
            let t = trend.get(&d).map(|v| format!("{v:.2}")).unwrap_or_default();
            let kcal = if intake.contains_key(&d) { format!("{:.0}", n.kcal) } else { String::new() };
            let steps = self.steps.get(&d).map(|n| n.to_string()).unwrap_or_default();
            out.push_str(&format!("{d},{kcal},{},{},{},{w},{t},{steps}\n", g(n.p), g(n.c), g(n.f)));
        }
        out
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

/// Common foods (fruit, vegetables, meat, dairy, staples), from tools/seed_foods.py.
const GENERIC_FOODS: &str = include_str!("../assets/foods.json");
/// Bump when assets/foods.json gains foods or servings, so existing installs get them.
const GENERIC_FOODS_VERSION: u32 = 2;

/// Just the settings (to pick the colour scheme before the window opens).
pub fn load_settings(dir: &Path) -> Settings {
    read_json(&dir.join("settings.json")).unwrap_or_default()
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let text = fs::read_to_string(path).ok()?;
    match serde_json::from_str(&text) {
        Ok(v) => Some(v),
        Err(e) => {
            eprintln!("loser: {}: {e}", path.display());
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    #[test]
    fn days_roll_over_at_four() {
        assert_eq!(day_of(at("2026-12-14 03:59")), NaiveDate::from_ymd_opt(2026, 12, 13).unwrap());
        assert_eq!(day_of(at("2026-12-14 04:00")), NaiveDate::from_ymd_opt(2026, 12, 14).unwrap());
    }

    #[test]
    fn log_round_trips_and_deletes() {
        let dir = std::env::temp_dir().join(format!("loser-test-{}", new_id()));
        let mut s = Store::open(dir.clone());
        let e = Event::new(at("2026-12-14 08:10"), Kind::Quick { label: "Oats".into(), n: Nutr::kcal(420.0) });
        let id = e.id.clone();
        s.append(e);
        s.append(Event::new(at("2026-12-14 09:00"), Kind::Quick { label: "".into(), n: Nutr::kcal(-200.0) }));
        s.append(Event::new(at("2026-12-14 07:00"), Kind::Weight { kg: 82.4 }));
        let day = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        assert_eq!(s.eaten(day).kcal, 220.0);
        s.delete(&id);
        let s = Store::open(dir.clone());
        assert_eq!(s.eaten(day).kcal, -200.0);
        assert_eq!(s.latest_weight(), Some(82.4));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn meal_items_serialize_both_ways() {
        let m = Meal {
            id: "m".into(),
            name: "Oats".into(),
            items: vec![Item::Food { food: "123".into(), g: 60.0 }, Item::Manual { manual: "Honey".into(), n: Nutr::kcal(100.0) }],
            portions: 1.0,
            cooked_g: None,
        };
        let back: Meal = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn generic_foods_all_have_servings() {
        let list: Vec<Food> = serde_json::from_str(GENERIC_FOODS).expect("valid foods.json");
        assert!(list.len() >= 200);
        for f in &list {
            assert!(!f.servings.is_empty(), "{} missing servings", f.id);
            for sv in &f.servings {
                assert!(!sv.label.is_empty() && sv.grams > 0.0, "bad serving on {}", f.id);
            }
        }
    }
}

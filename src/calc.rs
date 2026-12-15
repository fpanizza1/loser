//! The numbers: trend weight, weekly rate, calorie and macro targets, and the adaptive
//! maintenance estimate.

use std::collections::BTreeMap;

use chrono::NaiveDate;

use crate::data::{Settings, Sex};

/// kcal in a kilogram of body fat (the usual rule of thumb).
pub const KCAL_PER_KG: f64 = 7700.0;
/// The trend's smoothing: each weigh-in moves it a tenth of the way (The Hacker's Diet).
pub const ALPHA: f64 = 0.1;

/// The trend weight on each day with a weigh-in: an exponential moving average. Days without a
/// weigh-in are skipped, not filled in.
pub fn trend(weights: &BTreeMap<NaiveDate, f64>) -> BTreeMap<NaiveDate, f64> {
    let mut out = BTreeMap::new();
    let mut ema: Option<f64> = None;
    for (&d, &w) in weights {
        let v = match ema {
            None => w,
            Some(e) => e + ALPHA * (w - e),
        };
        ema = Some(v);
        out.insert(d, v);
    }
    out
}

/// kg a week the trend moved over the last two weeks or so (negative: losing). `None` with too
/// little data.
pub fn weekly_rate(trend: &BTreeMap<NaiveDate, f64>) -> Option<f64> {
    let (&last_day, &last) = trend.iter().next_back()?;
    // The latest point at least 7 days before the last, within 21 days.
    let (&from_day, &from) = trend.range(..=last_day - chrono::Duration::days(7)).next_back()?;
    let days = (last_day - from_day).num_days() as f64;
    if days > 21.0 {
        return None;
    }
    Some((last - from) / days * 7.0)
}

pub fn age_bmr(s: &Settings, kg: f64) -> f64 {
    let base = 10.0 * kg + 6.25 * s.height_cm - 5.0 * s.age as f64;
    match s.sex {
        Sex::Male => base + 5.0,
        Sex::Female => base - 161.0,
    }
}

/// Maintenance from the profile (Mifflin-St Jeor × activity).
pub fn formula_maintenance(s: &Settings, kg: f64) -> f64 {
    // With steps on, walking is counted by the day's steps entry: sedentary here.
    let activity = if s.steps { SEDENTARY } else { s.activity };
    age_bmr(s, kg) * activity
}

pub const SEDENTARY: f64 = 1.2;

/// Calories walking `steps` burns above resting: about 0.5 kcal per kg per km, with a stride of
/// 41.5 % of height.
pub fn step_kcal(steps: u32, kg: f64, height_cm: f64) -> f64 {
    let km = steps as f64 * 0.415 * height_cm / 100_000.0;
    0.5 * kg * km
}

/// A daily step goal: walking that covers about 40 % of the pace's deficit (heavier and taller
/// people burn more a step, so need fewer), between 6 000 and 12 000 (9 000 from 65), in 500s.
/// At or below the goal weight, 8 000.
pub fn step_goal(s: &Settings, kg: f64) -> u32 {
    let max = if s.age >= 65 { 9000.0 } else { 12000.0 };
    if kg <= s.goal_kg {
        return 8000;
    }
    let per_step = step_kcal(1000, kg, s.height_cm) / 1000.0;
    let steps = 0.4 * deficit(s.pace) / per_step.max(0.001);
    round_to(steps.clamp(6000.0, max), 500.0) as u32
}

/// The daily deficit the chosen pace needs.
pub fn deficit(pace_kg_week: f64) -> f64 {
    pace_kg_week * KCAL_PER_KG / 7.0
}

/// A calorie target for a maintenance estimate, never below a safe floor.
pub fn target_for(s: &Settings, maintenance: f64) -> f64 {
    let floor = match s.sex {
        Sex::Male => 1500.0,
        Sex::Female => 1200.0,
    };
    round_to((maintenance - deficit(s.pace)).max(floor), 10.0)
}

/// Default macros: protein 1.8 g per kg of goal weight, fat 25 % of calories, carbs the rest.
pub fn macros_for(goal_kg: f64, kcal: f64) -> (f64, f64, f64) {
    let p = round_to(1.8 * goal_kg, 5.0);
    let f = round_to(kcal * 0.25 / 9.0, 5.0);
    let c = round_to(((kcal - p * 4.0 - f * 9.0) / 4.0).max(0.0), 5.0);
    (p, c, f)
}

pub fn round_to(v: f64, step: f64) -> f64 {
    (v / step).round() * step
}

/// Maintenance estimated from what actually happened: average logged intake, corrected by how the
/// trend weight moved. Needs 21 days of trend and at least 14 logged days in that window.
pub fn adaptive_maintenance(intake: &BTreeMap<NaiveDate, f64>, trend: &BTreeMap<NaiveDate, f64>, today: NaiveDate) -> Option<f64> {
    let window = 28;
    let start = today - chrono::Duration::days(window);
    // Leave today out: it isn't finished.
    let days: Vec<f64> = intake.range(start..today).map(|(_, &v)| v).filter(|&v| v > 300.0).collect();
    if days.len() < 14 {
        return None;
    }
    let avg = days.iter().sum::<f64>() / days.len() as f64;
    let (&first_day, &first) = trend.range(start..).next()?;
    let (&last_day, &last) = trend.range(..today).next_back()?;
    let span = (last_day - first_day).num_days() as f64;
    if span < 21.0 {
        return None;
    }
    Some(round_to(avg - (last - first) * KCAL_PER_KG / span, 10.0))
}

/// `kcal ≈ 4 P + 4 C + 9 F` within 15 %? (Fibre and alcohol explain small gaps.)
pub fn kcal_consistent(kcal: f64, p: f64, c: f64, f: f64) -> bool {
    if kcal <= 0.0 {
        return p + c + f < 1.0;
    }
    let est = 4.0 * p + 4.0 * c + 9.0 * f;
    ((kcal - est).abs() / kcal) <= 0.15
}

/// Values no label can have, per 100 g.
pub fn impossible(kcal: f64, p: f64, c: f64, f: f64) -> bool {
    kcal > 900.0 || p > 100.0 || c > 100.0 || f > 100.0 || p + c + f > 100.5 || kcal < 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(n: i64) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 1).unwrap() + chrono::Duration::days(n)
    }

    #[test]
    fn ten_thousand_steps() {
        // 85 kg, 180 cm: 7.5 km at 0.5 kcal/kg/km.
        let k = step_kcal(10_000, 85.0, 180.0);
        assert!((k - 317.0).abs() < 2.0, "{k}");
    }

    #[test]
    fn trend_skips_missing_days() {
        let w: BTreeMap<_, _> = [(d(0), 80.0), (d(2), 81.0)].into();
        let t = trend(&w);
        assert_eq!(t[&d(0)], 80.0);
        assert!((t[&d(2)] - 80.1).abs() < 1e-9);
        assert!(!t.contains_key(&d(1)));
    }

    #[test]
    fn adaptive_maintenance_from_a_steady_loss() {
        // Eating 2000 a day and losing 0.5 kg a week: maintenance ≈ 2000 + 550.
        let intake: BTreeMap<_, _> = (0..28).map(|i| (d(i), 2000.0)).collect();
        let trend: BTreeMap<_, _> = (0..28).map(|i| (d(i), 85.0 - 0.5 / 7.0 * i as f64)).collect();
        let m = adaptive_maintenance(&intake, &trend, d(28)).unwrap();
        assert!((m - 2550.0).abs() <= 10.0, "{m}");
    }

    #[test]
    fn label_sanity() {
        assert!(kcal_consistent(380.0, 13.0, 60.0, 7.0));
        assert!(!kcal_consistent(100.0, 13.0, 60.0, 7.0));
        assert!(impossible(950.0, 0.0, 0.0, 100.0));
    }

    #[test]
    fn macros_add_up() {
        let (p, c, f) = macros_for(75.0, 2000.0);
        assert!((p * 4.0 + c * 4.0 + f * 9.0 - 2000.0).abs() < 40.0);
    }

    #[test]
    fn step_goal_follows_pace_and_size() {
        let s = |pace: f64, age: u32| Settings { pace, age, height_cm: 178.0, goal_kg: 75.0, ..Settings::default() };
        // 0.5 kg a week at 90 kg: 40 % of 550 kcal, about 6 500 steps.
        assert_eq!(step_goal(&s(0.5, 30), 90.0), 6500);
        assert_eq!(step_goal(&s(0.75, 30), 80.0), 11000);
        assert_eq!(step_goal(&s(0.25, 30), 80.0), 6000);
        assert_eq!(step_goal(&s(0.75, 70), 80.0), 9000);
        assert_eq!(step_goal(&s(0.5, 30), 74.0), 8000);
    }

}

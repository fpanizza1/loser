//! Local search over meals and products: prefix matches first, then by how often and how
//! recently each was logged. Usage is counted from the log, nothing extra is stored.

use std::collections::HashMap;

use chrono::NaiveDate;

use crate::data::{Kind, Store};

#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Meal(String),
    Food(String),
}

/// How often and when each product or meal was last logged.
#[derive(Default)]
pub struct Usage {
    pub count: HashMap<String, u32>,
    pub last: HashMap<String, NaiveDate>,
    /// The grams (products) or portions/grams (meals) used the last time.
    pub last_amount: HashMap<String, f64>,
    /// For meals: whether the last logged amount was in grams rather than portions.
    pub last_meal_grams: HashMap<String, bool>,
}

impl Usage {
    pub fn of(store: &Store) -> Usage {
        let mut u = Usage::default();
        for e in store.live() {
            let (id, amount, meal_grams) = match &e.kind {
                Kind::Food { food, g, .. } => (format!("f:{food}"), Some(*g), None),
                Kind::Meal { meal, portions, g, .. } => (format!("m:{meal}"), portions.or(*g), Some(portions.is_none() && g.is_some())),
                _ => continue,
            };
            *u.count.entry(id.clone()).or_insert(0) += 1;
            u.last.insert(id.clone(), e.day());
            if let Some(a) = amount {
                u.last_amount.insert(id.clone(), a);
            }
            if let Some(mg) = meal_grams {
                u.last_meal_grams.insert(id, mg);
            }
        }
        u
    }

    fn score(&self, id: &str, today: NaiveDate) -> f64 {
        let n = *self.count.get(id).unwrap_or(&0) as f64;
        let age = self.last.get(id).map_or(365, |d| (today - *d).num_days().max(0)) as f64;
        n.ln_1p() * 2.0 + 3.0 / (1.0 + age / 7.0)
    }
}

/// How well `name` matches `q` (lowercase words): 3 for a whole-name prefix, 2 when every word
/// starts some word of the name, 1 when every word appears inside it, else none.
/// Lowercase without accents, so "limon" finds "Limón".
fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

fn matches(name: &str, q: &str) -> Option<u8> {
    let name = fold(name);
    let q = fold(q);
    let q = q.as_str();
    if name == q {
        return Some(4);
    }
    if name.starts_with(q) {
        return Some(3);
    }
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let terms: Vec<&str> = q.split_whitespace().collect();
    if terms.is_empty() {
        return None;
    }
    if terms.iter().all(|t| words.iter().any(|w| w.starts_with(t))) {
        return Some(2);
    }
    if terms.iter().all(|t| name.contains(t)) {
        return Some(1);
    }
    None
}

/// Meals and products matching `q`, best first. An empty query lists the most used.
pub fn local(store: &Store, usage: &Usage, q: &str, today: NaiveDate, limit: usize) -> Vec<Hit> {
    let q = q.trim().to_lowercase();
    let mut hits: Vec<(u8, f64, u8, Hit)> = Vec::new();
    for m in &store.meals {
        let quality = if q.is_empty() { Some(0) } else { matches(&m.name, &q) };
        if let Some(quality) = quality {
            // Meals sort above products on ties.
            hits.push((quality, usage.score(&format!("m:{}", m.id), today), 1, Hit::Meal(m.id.clone())));
        }
    }
    for f in store.foods.values() {
        let quality = if q.is_empty() {
            Some(0)
        } else {
            matches(&f.name, &q)
                .or_else(|| f.aliases.iter().filter_map(|a| matches(a, &q)).max())
                .or_else(|| matches(&f.brand, &q).map(|_| 0)).or_else(|| (f.barcode.as_deref() == Some(q.as_str())).then_some(4))
        };
        if let Some(quality) = quality {
            hits.push((quality, usage.score(&format!("f:{}", f.id), today), 0, Hit::Food(f.id.clone())));
        }
    }
    hits.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)).then(b.2.cmp(&a.2)));
    hits.into_iter().take(limit).map(|h| h.3).collect()
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn prefix_beats_word_beats_substring() {
        assert_eq!(matches("Oats & yoghurt", "oa"), Some(3));
        assert_eq!(matches("Greek yoghurt", "yog"), Some(2));
        assert_eq!(matches("Greek yoghurt", "hurt"), Some(1));
        assert_eq!(matches("Greek yoghurt", "milk"), None);
        assert_eq!(matches("Limón", "limon"), Some(4));
        assert_eq!(matches("pechuga de pollo", "pollo"), Some(2));
    }

    #[test]
    fn generic_foods_load_and_spanish_names_find_them() {
        let dir = std::env::temp_dir().join(format!("loser-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = crate::data::Store::open(dir.clone());
        assert!(store.foods.len() > 200, "{} foods", store.foods.len());
        for f in store.foods.values() {
            assert!(f.kcal >= 0.0 && f.kcal <= 900.0 && f.p <= 100.0 && f.c <= 100.0 && f.f <= 100.0, "{}", f.name);
        }
        let usage = super::Usage::default();
        let today = crate::data::today();
        let first = |q: &str| match super::local(&store, &usage, q, today, 5).into_iter().next() {
            Some(super::Hit::Food(id)) => id,
            other => panic!("{q}: {other:?}"),
        };
        assert_eq!(first("boniato"), "g:sweet-potato");
        assert_eq!(first("pechuga de pollo"), "g:chicken-breast");
        assert_eq!(first("brocoli"), "g:broccoli");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

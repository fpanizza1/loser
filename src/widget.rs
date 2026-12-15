//! The home-screen widget (Android, `app.loser.LoserWidget`): today's calories left, written to a
//! small file the widget reads, and its buttons, which open the app through `loser://` links.

use std::sync::Mutex;

use crate::{State, data, theme};

const FILE: &str = "widget.json";
static LAST: Mutex<String> = Mutex::new(String::new());

/// Writes what the widget shows when it changed, and has Android redraw it.
pub fn sync(s: &State, dark: bool) {
    if !cfg!(target_os = "android") || !s.store.settings.ready {
        return;
    }
    let day = data::today();
    let target = s.store.settings.target_kcal;
    let budget = target + s.store.steps_kcal(day);
    let left = budget - s.store.eaten(day).kcal;
    let tone = if left < 0.0 {
        "over"
    } else if left < budget * 0.1 {
        "warn"
    } else {
        "ok"
    };
    let json = serde_json::json!({
        "day": day.to_string(),
        "left": theme::whole(left.abs()),
        "over": left < 0.0,
        "tone": tone,
        // A new diary day before the app is opened again: the whole target.
        "target": theme::whole(target),
        "dark": dark,
    })
    .to_string();
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if *last == json {
        return;
    }
    if std::fs::write(s.store.dir().join(FILE), &json).is_ok() {
        *last = json;
        #[cfg(target_os = "android")]
        crate::android::update_widget();
    }
}

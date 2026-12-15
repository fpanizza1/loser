//! Reading a nutrition label or estimating a plate of food with an AI model. One prompt and one
//! schema each; each provider gets the request shape it takes. The person picks a provider and
//! pastes their own key in Settings; the key stays in the app's private storage and goes only to
//! that provider.

use std::time::Duration;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::data::Serving;
use crate::net::{Label, Plate};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Anthropic,
    OpenAI,
    Google,
    DeepSeek,
    OpenRouter,
    /// Your own endpoint (the Cloudflare Worker in `worker/`), which holds the key itself.
    Custom,
}

impl Provider {
    pub const ALL: [Provider; 6] = [Provider::Anthropic, Provider::OpenAI, Provider::Google, Provider::DeepSeek, Provider::OpenRouter, Provider::Custom];

    pub fn name(self) -> &'static str {
        match self {
            Provider::Anthropic => "Anthropic",
            Provider::OpenAI => "OpenAI",
            Provider::Google => "Google Gemini",
            Provider::DeepSeek => "DeepSeek",
            Provider::OpenRouter => "OpenRouter",
            Provider::Custom => "Own endpoint",
        }
    }

    /// The model used when the person leaves the field empty. Any model the provider serves can
    /// be typed in instead; it has to accept images.
    pub fn default_model(self) -> &'static str {
        match self {
            Provider::Anthropic => "claude-opus-5-5",
            Provider::OpenAI => "gpt-5-mini",
            Provider::Google => "gemini-2.5-flash",
            Provider::DeepSeek => "deepseek-chat",
            Provider::OpenRouter => "google/gemini-2.5-flash",
            Provider::Custom => "",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ProviderCfg {
    pub key: String,
    pub model: String,
    /// Custom only: the endpoint.
    pub url: String,
}

impl ProviderCfg {
    pub fn is_set(&self, p: Provider) -> bool {
        match p {
            Provider::Custom => !self.url.trim().is_empty(),
            _ => !self.key.trim().is_empty(),
        }
    }

    pub fn model_or_default(&self, p: Provider) -> String {
        let m = self.model.trim();
        if m.is_empty() { p.default_model().to_owned() } else { m.to_owned() }
    }
}

const LABEL_PROMPT: &str = "This photo should show the nutrition facts table of a packaged food. Read it and return the values \
per 100 g (or per 100 ml for drinks: set per_100 to \"ml\"). If the table only gives values per serving, convert them to \
per 100 using the stated serving weight and say so in notes. If energy is only in kJ, convert to kcal (divide by 4.184). \
Use null for anything the label doesn't show; never guess numbers that aren't printed. List the serving sizes the label \
states, with their weight in grams (or ml for drinks). If a serving is expressed as multiple countable items — for example \
\"20 g (4 units)\", \"30 g (3 cookies)\", \"40 g (2 slices)\", or \"Porción: 25 g (5 galletitas)\" — ALWAYS include a \
single-item entry first by dividing the serving weight by the count (e.g. {\"label\": \"1 unit\", \"grams\": 5}, \
{\"label\": \"1 cookie\", \"grams\": 10}, {\"label\": \"1 slice\", \"grams\": 20}), followed by the stated serving \
(e.g. {\"label\": \"1 portion (4 units)\", \"grams\": 20}). If the package also prints a whole-pack or single-container \
weight, you may include that too. name and brand only if printed on the visible part of the package. confidence: \
high when the table is sharp and complete, medium when some values were hard to read, low when much is unreadable or \
this isn't a nutrition table (then explain in notes). Return only the JSON.";

const PLATE_PROMPT: &str = "This photo should show a plate, bowl, or meal of food. Identify each visible food item, \
estimate its portion weight in grams, and estimate its calories (kcal) and macros (protein, carbs, fat in grams). \
Account for likely cooking fats, sauces, or dressings when visible. Return a short name for the overall meal, \
the list of items, and the total kcal, protein, carbs, and fat for the whole plate. \
confidence: high when the foods and portions are clear, medium for typical visual estimates with some uncertainty \
(hidden oils, depth), low when the photo is unclear or doesn't show food (then explain in notes). \
Keep notes brief (e.g. key portion or cooking-oil assumptions). Return only the JSON.";

fn label_schema() -> Value {
    let num = json!({ "type": ["number", "null"] });
    let s = json!({ "type": ["string", "null"] });
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["name", "brand", "per_100", "kcal", "protein", "carbs", "sugar", "fat", "sat_fat", "fibre", "salt", "servings", "confidence", "notes"],
        "properties": {
            "name": s, "brand": s,
            "per_100": { "type": "string", "enum": ["g", "ml"] },
            "kcal": num, "protein": num, "carbs": num, "sugar": num, "fat": num, "sat_fat": num, "fibre": num, "salt": num,
            "servings": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["label", "grams"],
                    "properties": { "label": { "type": "string" }, "grams": { "type": "number" } }
                }
            },
            "confidence": { "type": "string", "enum": ["high", "medium", "low"] },
            "notes": s
        }
    })
}

fn plate_schema() -> Value {
    let num = json!({ "type": ["number", "null"] });
    let s = json!({ "type": ["string", "null"] });
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["name", "items", "kcal", "protein", "carbs", "fat", "confidence", "notes"],
        "properties": {
            "name": s,
            "items": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["name", "grams", "kcal", "protein", "carbs", "fat"],
                    "properties": {
                        "name": { "type": "string" },
                        "grams": num,
                        "kcal": { "type": "number" },
                        "protein": num,
                        "carbs": num,
                        "fat": num
                    }
                }
            },
            "kcal": num,
            "protein": num,
            "carbs": num,
            "fat": num,
            "confidence": { "type": "string", "enum": ["high", "medium", "low"] },
            "notes": s
        }
    })
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(90))).http_status_as_error(false).build().into()
}

/// The JSON object inside a model's text (some wrap it in a code fence).
fn json_in<T: DeserializeOwned>(text: &str) -> Result<T, String> {
    let start = text.find('{').ok_or("The model didn't return JSON")?;
    let end = text.rfind('}').ok_or("The model didn't return JSON")?;
    serde_json::from_str(&text[start..=end]).map_err(|e| format!("The model's JSON didn't fit: {e}"))
}

fn error_of(status: u16, body: &str, who: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let msg = v.pointer("/error/message").and_then(Value::as_str).or_else(|| v.get("message").and_then(Value::as_str)).or_else(|| v.get("error").and_then(Value::as_str));
    match (status, msg) {
        (401 | 403, _) => format!("{who} refused the key (Settings)"),
        (429, _) => format!("{who}: rate limited or out of credit"),
        (_, Some(m)) => format!("{who}: {m}"),
        _ => format!("{who} answered {status}"),
    }
}

fn post(url: &str, headers: &[(&str, String)], body: &Value, who: &str) -> Result<Value, String> {
    let mut req = agent().post(url);
    for (k, v) in headers {
        req = req.header(*k, v);
    }
    let mut resp = req.send_json(body).map_err(|e| format!("Couldn't reach {who}: {e}"))?;
    let status = resp.status().as_u16();
    let text = resp.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(error_of(status, &text, who));
    }
    serde_json::from_str(&text).map_err(|e| format!("{who}: unexpected answer ({e})"))
}

fn call_vision<T: DeserializeOwned>(p: Provider, cfg: &ProviderCfg, jpeg: &[u8], prompt: &str, schema_name: &str, schema: Value) -> Result<T, String> {
    use base64::Engine;
    if !cfg.is_set(p) {
        return Err(format!("No key for {}", p.name()));
    }
    let b64 = base64::engine::general_purpose::STANDARD.encode(jpeg);
    let model = cfg.model_or_default(p);
    let key = cfg.key.trim().to_owned();
    match p {
        Provider::Anthropic => {
            let mut body = json!({
                "model": model,
                "max_tokens": 16000,
                "output_config": { "effort": "medium", "format": { "type": "json_schema", "schema": schema } },
                "messages": [{
                    "role": "user",
                    "content": [
                        { "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": b64 } },
                        { "type": "text", "text": prompt }
                    ]
                }]
            });
            let mut headers = vec![("x-api-key", key), ("anthropic-version", "2026-10-21".to_owned())];
            // Opus 5.5 / Sonnet 5.5 / Fable: a safety decline re-runs on a fallback model in the same call.
            if ["claude-opus-5-5", "claude-sonnet-5-5", "claude-fable-5-2", "claude-fable-5-1", "claude-opus-5"].contains(&model.as_str()) {
                body["fallbacks"] = json!("default");
                headers.push(("anthropic-beta", "server-side-fallback-2026-07-01".to_owned()));
            }
            let v = post("https://api.anthropic.com/v1/messages", &headers, &body, "Anthropic")?;
            match v.get("stop_reason").and_then(Value::as_str) {
                Some("refusal") => return Err("Anthropic declined to read this photo".into()),
                Some("max_tokens") => return Err("Anthropic's answer was cut off".into()),
                _ => {}
            }
            let text: String = v
                .get("content")
                .and_then(Value::as_array)
                .map(|blocks| blocks.iter().filter(|b| b.get("type").and_then(Value::as_str) == Some("text")).filter_map(|b| b.get("text").and_then(Value::as_str)).collect())
                .unwrap_or_default();
            json_in(&text)
        }
        Provider::Google => {
            let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent");
            let body = json!({
                "contents": [{ "parts": [
                    { "inline_data": { "mime_type": "image/jpeg", "data": b64 } },
                    { "text": format!("{prompt}\n\nJSON Schema of the answer:\n{schema}") }
                ]}],
                "generationConfig": { "responseMimeType": "application/json" }
            });
            let v = post(&url, &[("x-goog-api-key", key)], &body, "Google")?;
            let text: String = v
                .pointer("/candidates/0/content/parts")
                .and_then(Value::as_array)
                .map(|parts| parts.iter().filter_map(|x| x.get("text").and_then(Value::as_str)).collect())
                .unwrap_or_default();
            if text.is_empty() {
                return Err("Google returned nothing (the photo may have been blocked)".into());
            }
            json_in(&text)
        }
        Provider::OpenAI | Provider::DeepSeek | Provider::OpenRouter => {
            let (url, who) = match p {
                Provider::OpenAI => ("https://api.openai.com/v1/chat/completions", "OpenAI"),
                Provider::DeepSeek => ("https://api.deepseek.com/chat/completions", "DeepSeek"),
                _ => ("https://openrouter.ai/api/v1/chat/completions", "OpenRouter"),
            };
            // DeepSeek takes JSON mode but not a schema: the schema goes in the prompt.
            let (prompt, format) = if p == Provider::DeepSeek {
                (format!("{prompt}\n\nJSON Schema of the answer:\n{schema}"), json!({ "type": "json_object" }))
            } else {
                (prompt.to_owned(), json!({ "type": "json_schema", "json_schema": { "name": schema_name, "strict": true, "schema": schema } }))
            };
            let body = json!({
                "model": model,
                "response_format": format,
                "messages": [{
                    "role": "user",
                    "content": [
                        { "type": "text", "text": prompt },
                        { "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{b64}") } }
                    ]
                }]
            });
            let mut headers = vec![("Authorization", format!("Bearer {key}"))];
            if p == Provider::OpenRouter {
                headers.push(("X-Title", "Loser".to_owned()));
            }
            let v = post(url, &headers, &body, who)?;
            let text = v.pointer("/choices/0/message/content").and_then(Value::as_str).unwrap_or("");
            if text.is_empty() {
                let refusal = v.pointer("/choices/0/message/refusal").and_then(Value::as_str);
                return Err(refusal.map(|r| format!("{who}: {r}")).unwrap_or_else(|| format!("{who} returned nothing")));
            }
            json_in(text)
        }
        Provider::Custom => unreachable!("custom provider handled by caller"),
    }
}

/// Reads a label photo (JPEG bytes) with the chosen provider.
pub fn read_label(p: Provider, cfg: &ProviderCfg, jpeg: &[u8]) -> Result<Label, String> {
    if p == Provider::Custom {
        return crate::net::scan_label(&cfg.url, &cfg.key, jpeg);
    }
    call_vision(p, cfg, jpeg, LABEL_PROMPT, "nutrition_label", label_schema())
}

/// Estimates a plate/meal photo (JPEG bytes) with the chosen provider.
pub fn read_plate(p: Provider, cfg: &ProviderCfg, jpeg: &[u8]) -> Result<Plate, String> {
    if p == Provider::Custom {
        return crate::net::scan_plate(&cfg.url, &cfg.key, jpeg);
    }
    call_vision(p, cfg, jpeg, PLATE_PROMPT, "plate_estimate", plate_schema())
}

/// Ensures multi-unit servings (e.g. `"1 portion (4 units)"` = 20 g, `"3 cookies"` = 30 g) also
/// have a single-unit entry (`"1 unit"` = 5 g, `"1 cookie"` = 10 g) placed first, without
/// duplicating one the model already included.
pub fn expand_servings(servings: Vec<Serving>) -> Vec<Serving> {
    let valid: Vec<Serving> = servings.into_iter().filter(|sv| sv.grams > 0.0).collect();
    let mut derived = Vec::new();
    for sv in &valid {
        if let Some((count, noun)) = multi_unit_in(&sv.label) {
            let per = (sv.grams / count as f64 * 10.0).round() / 10.0;
            if per < 0.5 {
                continue;
            }
            let already = valid.iter().chain(derived.iter()).any(|e: &Serving| (e.grams - per).abs() < 0.25);
            if !already {
                derived.push(Serving { label: format!("1 {}", singularize(&noun)), grams: per });
            }
        }
    }
    derived.extend(valid);
    derived
}

fn multi_unit_in(label: &str) -> Option<(u32, String)> {
    // Prefer a parenthesized count like "1 portion (4 units)" or "20 g (4 unidades)".
    if let (Some(open), Some(close)) = (label.find('('), label.rfind(')')) {
        if close > open + 1 {
            if let Some(found) = parse_count_noun(&label[open + 1..close]) {
                return Some(found);
            }
        }
    }
    parse_count_noun(label)
}

fn parse_count_noun(s: &str) -> Option<(u32, String)> {
    let mut s = s.trim().trim_start_matches('~').trim();
    for prefix in ["approx.", "approx", "aprox.", "aprox", "about", "unos", "unas"] {
        let lower = s.to_lowercase();
        if let Some(rest) = lower.strip_prefix(prefix) {
            if rest.starts_with(char::is_whitespace) {
                s = s[prefix.len()..].trim();
                break;
            }
        }
    }
    let mut parts = s.split_whitespace();
    let n: u32 = parts.next()?.parse().ok()?;
    if !(2..=100).contains(&n) {
        return None;
    }
    let raw_noun = parts.next()?.trim_matches(|c: char| !c.is_alphabetic());
    if raw_noun.is_empty() {
        return None;
    }
    let lower = raw_noun.to_lowercase();
    // Skip mass, volume and energy units.
    if matches!(
        lower.as_str(),
        "g" | "gr" | "grs" | "gram" | "grams" | "gramo" | "gramos" | "kg" | "mg" | "ml" | "cc" | "cl" | "dl" | "l" | "oz" | "fl" | "lb" | "lbs" | "kcal" | "cal" | "kj"
    ) {
        return None;
    }
    Some((n, lower))
}

fn singularize(word: &str) -> String {
    match word {
        "uds" | "ud" | "unid" | "unids" | "u" => return "unit".into(),
        "unidades" => return "unidad".into(),
        "cookies" => return "cookie".into(),
        "brownies" => return "brownie".into(),
        "pieces" => return "piece".into(),
        "slices" => return "slice".into(),
        "porciones" => return "porción".into(),
        "alfajores" => return "alfajor".into(),
        "sandwiches" => return "sandwich".into(),
        _ => {}
    }
    if let Some(stem) = word.strip_suffix("ies") {
        if stem.len() >= 2 {
            return format!("{stem}y");
        }
    }
    if let Some(stem) = word.strip_suffix("es") {
        if stem.ends_with("ch") || stem.ends_with("sh") || stem.ends_with('x') || stem.ends_with('z') || stem.ends_with("ad") || stem.ends_with("on") || stem.ends_with("or") {
            return stem.to_owned();
        }
    }
    if let Some(stem) = word.strip_suffix('s') {
        if stem.len() >= 2 {
            return stem.to_owned();
        }
    }
    word.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_inside_a_fence() {
        let l: Label = json_in("```json\n{\"name\":\"Oats\",\"kcal\":372,\"servings\":[]}\n```").unwrap();
        assert_eq!(l.kcal, Some(372.0));
    }

    #[test]
    fn plate_json_parses() {
        let p: Plate = json_in(r#"{"name":"Chicken & rice","items":[{"name":"Chicken","grams":150,"kcal":248,"protein":46,"carbs":0,"fat":5}],"kcal":482,"protein":51,"carbs":51,"fat":6,"confidence":"medium","notes":null}"#).unwrap();
        assert_eq!(p.name.as_deref(), Some("Chicken & rice"));
        assert_eq!(p.items.len(), 1);
        assert_eq!(p.kcal, Some(482.0));
    }

    #[test]
    fn expands_multi_unit_servings() {
        let out = expand_servings(vec![Serving { label: "1 portion (4 units)".into(), grams: 20.0 }]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0], Serving { label: "1 unit".into(), grams: 5.0 });
        assert_eq!(out[1], Serving { label: "1 portion (4 units)".into(), grams: 20.0 });

        let es = expand_servings(vec![Serving { label: "Porción (5 galletitas)".into(), grams: 25.0 }]);
        assert_eq!(es[0], Serving { label: "1 galletita".into(), grams: 5.0 });

        let cookies = expand_servings(vec![Serving { label: "3 cookies".into(), grams: 30.0 }]);
        assert_eq!(cookies[0], Serving { label: "1 cookie".into(), grams: 10.0 });

        // Does not duplicate when the model already provided the single unit.
        let already = expand_servings(vec![
            Serving { label: "1 unit".into(), grams: 5.0 },
            Serving { label: "1 portion (4 units)".into(), grams: 20.0 },
        ]);
        assert_eq!(already.len(), 2);

        // Ignores plain gram/ml labels.
        let mass = expand_servings(vec![Serving { label: "100 g".into(), grams: 100.0 }]);
        assert_eq!(mass.len(), 1);
    }
}

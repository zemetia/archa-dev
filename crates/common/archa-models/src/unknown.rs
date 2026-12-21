//! Finds what a typed model dropped from the raw JSON it was read from (unknown keys), so an importer can
//! report it instead of losing it silently. The Electron app's zod schema strips unknown keys the same way.

use serde_json::Value;

/// Paths (dotted, arrays as `[i]`) present in `raw` but absent from `kept` (the model serialised back to JSON).
/// Only presence is compared; values the model filled in by default are not reported.
#[must_use]
pub fn dropped_paths(raw: &Value, kept: &Value) -> Vec<String> {
    let mut out = Vec::new();
    walk(raw, kept, "", &mut out);
    out
}

fn walk(raw: &Value, kept: &Value, path: &str, out: &mut Vec<String>) {
    match (raw, kept) {
        (Value::Object(r), Value::Object(k)) => {
            for (key, rv) in r {
                let here = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                match k.get(key) {
                    Some(kv) => walk(rv, kv, &here, out),
                    None => out.push(here),
                }
            }
        }
        (Value::Array(r), Value::Array(k)) => {
            for (i, rv) in r.iter().enumerate() {
                let here = format!("{path}[{i}]");
                match k.get(i) {
                    Some(kv) => walk(rv, kv, &here, out),
                    None => out.push(here),
                }
            }
        }
        _ => {}
    }
}

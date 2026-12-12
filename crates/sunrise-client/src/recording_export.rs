//! Report only what survived truncation and redaction, per recording.
//! No raw sensor values or free-form metadata are copied into the manifest.
use serde_json::{Value, json};

pub(crate) fn prepare(text: &str) -> (String, usize, Value) {
    let mut valid = String::with_capacity(text.len());
    let mut skipped = 0usize;
    let mut samples = 0usize;
    let mut first = None;
    let mut last = None;
    let mut ended = false;
    let mut size_limit = false;
    let mut observed = std::collections::BTreeMap::new();
    for line in text.lines() {
        // The general log redactor replaces a sensitive line with a non-JSON
        // notice. Keep the rest of the stream parseable without restoring it.
        let row: Value = match serde_json::from_str(line) {
            Ok(Value::Object(fields)) => Value::Object(fields),
            _ => {
                skipped += 1;
                continue;
            }
        };
        if !valid.is_empty() {
            valid.push('\n');
        }
        valid.push_str(line);
        if row["type"] == "end" {
            ended = true;
            size_limit = row["reason"] == "size_limit";
        }
        if row["type"] != "sample" {
            continue;
        }
        samples += 1;
        if let Some(t) = row["t_ms"].as_u64() {
            first = Some(first.unwrap_or(t).min(t));
            last = Some(last.unwrap_or(t).max(t));
        }
        for (key, pointer) in [
            ("cpu_ms", "/frames/cpu/avg_ms"),
            ("gpu_ms", "/frames/gpu/avg_ms"),
            ("update_ms", "/frames/phases_avg_ms/update"),
            ("tick_ms", "/frames/phases_avg_ms/tick"),
            ("prepare_ms", "/frames/phases_avg_ms/prepare"),
            ("render_ms", "/frames/phases_avg_ms/render"),
            ("battery_c", "/context/thermal/battery_celsius"),
            ("cpu_c", "/context/thermal/cpu_celsius"),
            ("gpu_c", "/context/thermal/gpu_celsius"),
            ("headroom", "/context/thermal/headroom"),
        ] {
            if row.pointer(pointer).is_some_and(Value::is_number) {
                *observed.entry(key).or_insert(0usize) += 1;
            }
        }
    }
    let coverage = json!({
        "sample_rows": samples,
        "first_sample_ms": first, "last_sample_ms": last,
        "end_row_present": ended, "size_limit_reached": size_limit,
        "invalid_or_redacted_rows_skipped": skipped,
        "rows_with_measurement": observed,
        "note": "Times are sample endpoints in the exported portion only. Missing keys mean unavailable, not zero. Cached readings may repeat."
    });
    (valid, samples, coverage)
}

#[test]
fn legacy_and_partial_recordings_keep_only_valid_rows_and_measured_channels() {
    let legacy = r#"{"type":"header","schema":1}
{"type":"sample","t_ms":1000,"frames":{"gpu":null},"context":{"thermal":{"battery_celsius":32}}}
[private log line removed]
{"type":"sample","partial":true,"t_ms":1040,"frames":{"phases_avg_ms":{"update":0}}}
{"type":"end","reason":"stopped"}"#;
    let (text, samples, info) = prepare(legacy);
    assert_eq!(samples, 2);
    assert_eq!(text.lines().count(), 4);
    assert!(text.len() <= legacy.len());
    assert!(
        text.lines()
            .all(|l| serde_json::from_str::<Value>(l).is_ok())
    );
    assert_eq!(info["invalid_or_redacted_rows_skipped"], 1);
    assert_eq!(info["first_sample_ms"], 1000);
    assert_eq!(info["last_sample_ms"], 1040);
    assert_eq!(
        info["rows_with_measurement"],
        json!({"battery_c":1,"update_ms":1})
    );
    assert_eq!(info["end_row_present"], true);
    let (_, count, empty) = prepare(r#"{"type":"header"}"#);
    assert_eq!(count, 0);
    assert!(empty["last_sample_ms"].is_null());
    assert_eq!(empty["end_row_present"], false);
}

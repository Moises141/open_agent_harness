//! YAML reading and writing, backed by `serde_norway`.
use anyhow::{Context, Result};
use serde_json::Value;

pub fn parse_yaml(input: &str) -> Result<Value> {
    // Windows editors can save a byte order mark, which is not part of the document
    let input = input.trim_start_matches('\u{feff}');
    let value: Value = serde_norway::from_str(input).context("invalid YAML")?;
    // An empty or comment-only file is an empty document
    Ok(match value {
        Value::Null => Value::Object(Default::default()),
        other => other,
    })
}

pub fn to_yaml_string(val: &Value) -> String {
    serde_norway::to_string(val).expect("a JSON value is always valid YAML")
}

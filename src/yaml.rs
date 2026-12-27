//! Lightweight, robust YAML parser converting YAML to `serde_json::Value`.
//! Handles maps, lists, flow lists/maps, block scalars (| and >), quoted strings,
//! numbers, booleans, and nulls.

use anyhow::Result;
use serde_json::{Map, Number, Value};

pub fn parse_yaml(input: &str) -> Result<Value> {
    let lines = preprocess_lines(input);
    if lines.is_empty() {
        return Ok(Value::Null);
    }
    let mut index = 0;
    parse_block(&lines, &mut index, 0)
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
struct LineInfo {
    indent: usize,
    content: String,
    line_number: usize,
}

fn preprocess_lines(input: &str) -> Vec<LineInfo> {
    let mut result = Vec::new();
    let mut in_block_scalar = false;
    let mut block_scalar_indent = 0;

    for (line_idx, raw_line) in input.lines().enumerate() {
        // Handle indentation
        let trimmed_start = raw_line.trim_start();
        if trimmed_start.is_empty() {
            if in_block_scalar {
                result.push(LineInfo {
                    indent: block_scalar_indent,
                    content: String::new(),
                    line_number: line_idx + 1,
                });
            }
            continue;
        }

        let indent = raw_line.len() - trimmed_start.len();

        if in_block_scalar {
            if indent > block_scalar_indent || (indent == block_scalar_indent && !trimmed_start.is_empty()) {
                result.push(LineInfo {
                    indent,
                    content: trimmed_start.to_string(),
                    line_number: line_idx + 1,
                });
                continue;
            } else {
                in_block_scalar = false;
            }
        }

        // Strip comments if not quoted
        let cleaned = strip_comment(trimmed_start);
        if cleaned.is_empty() {
            continue;
        }

        if cleaned.ends_with(": |") || cleaned.ends_with(": |+") || cleaned.ends_with(": |-")
            || cleaned.ends_with(": >") || cleaned.ends_with(": >+") || cleaned.ends_with(": >-")
            || cleaned == "|" || cleaned == ">"
        {
            in_block_scalar = true;
            block_scalar_indent = indent + 2;
        }

        result.push(LineInfo {
            indent,
            content: cleaned,
            line_number: line_idx + 1,
        });
    }

    result
}

fn strip_comment(line: &str) -> String {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for (i, c) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' {
            escaped = true;
            continue;
        }
        if c == '\'' && !in_double {
            in_single = !in_single;
        } else if c == '"' && !in_single {
            in_double = !in_double;
        } else if c == '#' && !in_single && !in_double {
            return line[..i].trim_end().to_string();
        }
    }
    line.trim_end().to_string()
}

fn parse_block(lines: &[LineInfo], index: &mut usize, min_indent: usize) -> Result<Value> {
    if *index >= lines.len() {
        return Ok(Value::Null);
    }

    let line = &lines[*index];
    if line.indent < min_indent {
        return Ok(Value::Null);
    }

    let cur_indent = line.indent;

    // Is it a sequence?
    if line.content.starts_with("- ") || line.content == "-" {
        let mut list = Vec::new();
        while *index < lines.len() {
            let l = &lines[*index];
            if l.indent < cur_indent {
                break;
            }
            if l.indent == cur_indent && (l.content.starts_with("- ") || l.content == "-") {
                let item_content = if l.content == "-" {
                    ""
                } else {
                    l.content[2..].trim()
                };
                *index += 1;

                if item_content.is_empty() {
                    // Indented block under list item
                    let val = parse_block(lines, index, cur_indent + 1)?;
                    list.push(val);
                } else if let Some((k, v)) = split_key_value(item_content) {
                    // Key value on the same line as list item (e.g. "- id: foo")
                    let mut map = Map::new();
                    if v.is_empty() {
                        let sub_val = parse_block(lines, index, cur_indent + 2)?;
                        map.insert(k, sub_val);
                    } else if v == "|" || v == "|-" || v == "|+" || v == ">" || v == ">-" || v == ">+" {
                        let block_text = parse_block_scalar(lines, index, cur_indent + 1);
                        map.insert(k, Value::String(block_text));
                    } else {
                        map.insert(k, parse_scalar(v));
                    }

                    // Continue reading subsequent keys at the same object indentation (cur_indent + 2)
                    while *index < lines.len() {
                        let next_l = &lines[*index];
                        if next_l.indent <= cur_indent {
                            break;
                        }
                        if let Some((nk, nv)) = split_key_value(&next_l.content) {
                            *index += 1;
                            if nv.is_empty() {
                                let sub_val = parse_block(lines, index, next_l.indent + 1)?;
                                map.insert(nk, sub_val);
                            } else if nv == "|" || nv == "|-" || nv == "|+" || nv == ">" || nv == ">-" || nv == ">+" {
                                let block_text = parse_block_scalar(lines, index, next_l.indent + 1);
                                map.insert(nk, Value::String(block_text));
                            } else {
                                map.insert(nk, parse_scalar(nv));
                            }
                        } else {
                            break;
                        }
                    }
                    list.push(Value::Object(map));
                } else {
                    list.push(parse_scalar(item_content));
                }
            } else if l.indent > cur_indent {
                // Continuation
                *index += 1;
            } else {
                break;
            }
        }
        return Ok(Value::Array(list));
    }

    // Is it a map?
    if split_key_value(&line.content).is_some() {
        let mut map = Map::new();
        while *index < lines.len() {
            let l = &lines[*index];
            if l.indent < cur_indent {
                break;
            }
            if l.indent > cur_indent {
                // Should have been consumed by previous key
                break;
            }

            if let Some((k, v)) = split_key_value(&l.content) {
                *index += 1;
                if v.is_empty() {
                    let sub_val = parse_block(lines, index, cur_indent + 1)?;
                    map.insert(k, sub_val);
                } else if v == "|" || v == "|-" || v == "|+" || v == ">" || v == ">-" || v == ">+" {
                    let block_text = parse_block_scalar(lines, index, cur_indent + 1);
                    map.insert(k, Value::String(block_text));
                } else {
                    map.insert(k, parse_scalar(v));
                }
            } else {
                break;
            }
        }
        return Ok(Value::Object(map));
    }

    // Scalar fallback
    let val = parse_scalar(&line.content);
    *index += 1;
    Ok(val)
}

fn parse_block_scalar(lines: &[LineInfo], index: &mut usize, min_indent: usize) -> String {
    let mut parts = Vec::new();
    while *index < lines.len() {
        let l = &lines[*index];
        if l.indent < min_indent && !l.content.is_empty() {
            break;
        }
        parts.push(l.content.as_str());
        *index += 1;
    }
    parts.join("\n")
}

fn split_key_value(s: &str) -> Option<(String, &str)> {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for (i, c) in s.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' {
            escaped = true;
            continue;
        }
        if c == '\'' && !in_double {
            in_single = !in_single;
        } else if c == '"' && !in_single {
            in_double = !in_double;
        } else if c == ':' && !in_single && !in_double {
            let key = s[..i].trim();
            let val = s[i + 1..].trim();
            // Ensure valid key
            if !key.is_empty() {
                let clean_key = if (key.starts_with('"') && key.ends_with('"'))
                    || (key.starts_with('\'') && key.ends_with('\''))
                {
                    &key[1..key.len() - 1]
                } else {
                    key
                };
                return Some((clean_key.to_string(), val));
            }
        }
    }
    None
}

pub fn parse_scalar(s: &str) -> Value {
    let trimmed = s.trim();

    if trimmed == "null" || trimmed == "~" || trimmed.is_empty() {
        return Value::Null;
    }
    if trimmed == "true" {
        return Value::Bool(true);
    }
    if trimmed == "false" {
        return Value::Bool(false);
    }

    // Flow sequence: [a, b, c]
    if trimmed.starts_with('[') && trimmed.ends_with(']') {
        let inner = &trimmed[1..trimmed.len() - 1].trim();
        if inner.is_empty() {
            return Value::Array(Vec::new());
        }
        let items = split_flow_items(inner);
        let arr = items.into_iter().map(|item| parse_scalar(&item)).collect();
        return Value::Array(arr);
    }

    // Flow map: {a: 1, b: 2}
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        let inner = &trimmed[1..trimmed.len() - 1].trim();
        if inner.is_empty() {
            return Value::Object(Map::new());
        }
        let mut map = Map::new();
        for item in split_flow_items(inner) {
            if let Some((k, v)) = split_key_value(&item) {
                map.insert(k, parse_scalar(v));
            }
        }
        return Value::Object(map);
    }

    // Double-quoted strings: decode escapes, keeping the raw text if they are not valid
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        if let Ok(decoded) = serde_json::from_str::<String>(trimmed) {
            return Value::String(decoded);
        }
    }

    // Quoted strings
    if (trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2)
        || (trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2)
    {
        return Value::String(trimmed[1..trimmed.len() - 1].to_string());
    }

    // Numbers
    if let Ok(i) = trimmed.parse::<i64>() {
        return Value::Number(Number::from(i));
    }
    if let Ok(f) = trimmed.parse::<f64>() {
        if let Some(num) = Number::from_f64(f) {
            return Value::Number(num);
        }
    }

    Value::String(trimmed.to_string())
}

fn split_flow_items(s: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut cur = String::new();
    let mut depth_bracket = 0;
    let mut depth_brace = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for c in s.chars() {
        if escaped {
            escaped = false;
            cur.push(c);
            continue;
        }
        if c == '\\' {
            escaped = true;
            cur.push(c);
            continue;
        }
        if c == '\'' && !in_double {
            in_single = !in_single;
        } else if c == '"' && !in_single {
            in_double = !in_double;
        } else if !in_single && !in_double {
            match c {
                '[' => depth_bracket += 1,
                ']' => depth_bracket -= 1,
                '{' => depth_brace += 1,
                '}' => depth_brace -= 1,
                ',' if depth_bracket == 0 && depth_brace == 0 => {
                    items.push(cur.trim().to_string());
                    cur.clear();
                    continue;
                }
                _ => {}
            }
        }
        cur.push(c);
    }
    if !cur.trim().is_empty() {
        items.push(cur.trim().to_string());
    }
    items
}

/// Serializes a `serde_json::Value` to a clean YAML formatted string.
pub fn to_yaml_string(val: &Value) -> String {
    let mut out = String::new();
    serialize_value(val, 0, &mut out, false);
    out
}

/// True when writing `s` unquoted would not read back as the same string.
fn needs_quotes(s: &str) -> bool {
    s != s.trim()
        || !matches!(parse_scalar(s), Value::String(ref parsed) if parsed == s)
        || s.contains([':', '#', '\'', '"', '\\', '\n', '\r', '\t'])
        || s.starts_with(['-', '|', '>', '[', '{', '&', '*', '!', '%', '@', '`'])
}

fn serialize_value(val: &Value, indent: usize, out: &mut String, in_list: bool) {
    let ind = " ".repeat(indent);
    match val {
        Value::Null => out.push_str("null\n"),
        Value::Bool(b) => {
            out.push_str(&format!("{}\n", b));
        }
        Value::Number(n) => {
            out.push_str(&format!("{}\n", n));
        }
        Value::String(s) => {
            if needs_quotes(s) {
                // JSON string syntax is also a valid YAML double-quoted scalar.
                out.push_str(&Value::String(s.clone()).to_string());
                out.push('\n');
            } else {
                out.push_str(s);
                out.push('\n');
            }
        }
        Value::Array(arr) => {
            if arr.is_empty() {
                out.push_str("[]\n");
                return;
            }
            if !in_list {
                out.push('\n');
            }
            for item in arr {
                out.push_str(&format!("{}- ", ind));
                if let Value::Object(obj) = item {
                    if obj.is_empty() {
                        out.push_str("{}\n");
                    } else {
                        // Print first key on same line
                        let mut first = true;
                        for (k, v) in obj {
                            if first {
                                out.push_str(&format!("{}: ", k));
                                serialize_value(v, indent + 4, out, false);
                                first = false;
                            } else {
                                out.push_str(&format!("{}  {}: ", ind, k));
                                serialize_value(v, indent + 4, out, false);
                            }
                        }
                    }
                } else {
                    serialize_value(item, indent + 2, out, true);
                }
            }
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}\n");
                return;
            }
            if !in_list {
                out.push('\n');
            }
            for (k, v) in map {
                out.push_str(&format!("{}{}: ", ind, k));
                serialize_value(v, indent + 2, out, false);
            }
        }
    }
}

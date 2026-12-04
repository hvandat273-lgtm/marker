//! `json.dumps` và `repr(float)` của Python.
//!
//! Báo cáo JSON, manifest và Markdown của bản Python in số thực bằng `repr`: `30.0`,
//! `0.1`, `1e-05`, `1e+16`. Module này tái tạo đúng cách in đó và cách xuống dòng của
//! `json.dumps(indent=…, ensure_ascii=False)`.

use serde_json::Value;

/// `repr(float)` của Python.
pub fn float_repr(value: f64) -> String {
    if value.is_nan() {
        return "nan".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf".into() } else { "-inf".into() };
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0.0".into() } else { "0.0".into() };
    }
    // Chữ số ngắn nhất khôi phục đúng giá trị (như thuật toán của Python).
    let scientific = format!("{:e}", value);
    let (mantissa, exponent) = scientific.split_once('e').unwrap();
    let exponent: i32 = exponent.parse().unwrap();
    let negative = mantissa.starts_with('-');
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let sign = if negative { "-" } else { "" };
    if (-4..16).contains(&exponent) {
        let point = exponent + 1;
        let body = if point <= 0 {
            format!("0.{}{}", "0".repeat((-point) as usize), digits)
        } else if point as usize >= digits.len() {
            format!("{}{}.0", digits, "0".repeat(point as usize - digits.len()))
        } else {
            format!("{}.{}", &digits[..point as usize], &digits[point as usize..])
        };
        format!("{sign}{body}")
    } else {
        let head = &digits[..1];
        let tail = &digits[1..];
        let mantissa = if tail.is_empty() { head.to_string() } else { format!("{head}.{tail}") };
        let exp_sign = if exponent < 0 { '-' } else { '+' };
        format!("{sign}{mantissa}e{exp_sign}{:02}", exponent.abs())
    }
}

/// `str()`/`repr()` của một số JSON theo Python (int giữ nguyên, float theo `repr`).
pub fn number_repr(number: &serde_json::Number) -> String {
    if let Some(i) = number.as_i64() {
        return i.to_string();
    }
    if let Some(u) = number.as_u64() {
        return u.to_string();
    }
    float_repr(number.as_f64().unwrap_or(0.0))
}

fn escape_string(text: &str, ensure_ascii: bool, out: &mut String) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if ensure_ascii && !c.is_ascii() => {
                let mut buffer = [0u16; 2];
                for unit in c.encode_utf16(&mut buffer) {
                    out.push_str(&format!("\\u{:04x}", unit));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write(value: &Value, indent: Option<usize>, level: usize, ensure_ascii: bool, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(number) => {
            let text = number_repr(number);
            out.push_str(match text.as_str() {
                "nan" => "NaN",
                "inf" => "Infinity",
                "-inf" => "-Infinity",
                other => other,
            });
        }
        Value::String(text) => escape_string(text, ensure_ascii, out),
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                    if indent.is_none() {
                        out.push(' ');
                    }
                }
                if let Some(step) = indent {
                    out.push('\n');
                    out.push_str(&" ".repeat(step * (level + 1)));
                }
                write(item, indent, level + 1, ensure_ascii, out);
            }
            if let Some(step) = indent {
                out.push('\n');
                out.push_str(&" ".repeat(step * level));
            }
            out.push(']');
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (index, (key, item)) in map.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                    if indent.is_none() {
                        out.push(' ');
                    }
                }
                if let Some(step) = indent {
                    out.push('\n');
                    out.push_str(&" ".repeat(step * (level + 1)));
                }
                escape_string(key, ensure_ascii, out);
                out.push_str(": ");
                write(item, indent, level + 1, ensure_ascii, out);
            }
            if let Some(step) = indent {
                out.push('\n');
                out.push_str(&" ".repeat(step * level));
            }
            out.push('}');
        }
    }
}

/// `json.dumps(value, ensure_ascii=False, indent=indent)`.
pub fn dumps_indent(value: &Value, indent: usize) -> String {
    let mut out = String::new();
    write(value, Some(indent), 0, false, &mut out);
    out
}

/// `json.dumps(value, ensure_ascii=False)` (một dòng, dấu phân cách `, ` và `: `).
pub fn dumps(value: &Value) -> String {
    let mut out = String::new();
    write(value, None, 0, false, &mut out);
    out
}

/// `json.dumps(value)` mặc định (`ensure_ascii=True`).
pub fn dumps_ascii(value: &Value) -> String {
    let mut out = String::new();
    write(value, None, 0, true, &mut out);
    out
}

/// `json.dumps(value, ensure_ascii=False, sort_keys=True)`.
pub fn dumps_sorted(value: &Value) -> String {
    dumps(&sort_keys(value))
}

pub fn sort_keys(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let mut sorted = serde_json::Map::new();
            for key in keys {
                sorted.insert(key.clone(), sort_keys(&map[key]));
            }
            Value::Object(sorted)
        }
        Value::Array(items) => Value::Array(items.iter().map(sort_keys).collect()),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn python_float_repr() {
        assert_eq!(float_repr(30.0), "30.0");
        assert_eq!(float_repr(0.1), "0.1");
        assert_eq!(float_repr(1e-5), "1e-05");
        assert_eq!(float_repr(1e16), "1e+16");
        assert_eq!(float_repr(123456789012345.6), "123456789012345.6");
        assert_eq!(float_repr(0.0001), "0.0001");
        assert_eq!(float_repr(-2.5), "-2.5");
        assert_eq!(float_repr(15.384615384615385), "15.384615384615385");
    }

    #[test]
    fn python_dumps() {
        let value = json!({"a": [1, 2.0, "日本"], "b": {}, "c": []});
        assert_eq!(dumps(&value), r#"{"a": [1, 2.0, "日本"], "b": {}, "c": []}"#);
        assert_eq!(dumps_indent(&value, 2), "{\n  \"a\": [\n    1,\n    2.0,\n    \"日本\"\n  ],\n  \"b\": {},\n  \"c\": []\n}");
    }
}

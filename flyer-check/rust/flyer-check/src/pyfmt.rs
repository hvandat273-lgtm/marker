//! Định dạng chuỗi như Python: `f"{x:g}"`, `repr(tuple)`, `repr(list[int])`.

use crate::pyjson::float_repr;

/// `format(value, "g")` (6 chữ số có nghĩa, bỏ số 0 thừa).
pub fn format_g(value: f64) -> String {
    if value.is_nan() {
        return "nan".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf".into() } else { "-inf".into() };
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let sci = format!("{value:.5e}");
    let (mantissa, exponent) = sci.split_once('e').unwrap();
    let exponent: i32 = exponent.parse().unwrap();
    if (-4..6).contains(&exponent) {
        let decimals = (5 - exponent).max(0) as usize;
        let fixed = format!("{value:.decimals$}");
        strip_zeros(&fixed)
    } else {
        let mantissa = strip_zeros(mantissa);
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{mantissa}e{sign}{:02}", exponent.abs())
    }
}

fn strip_zeros(text: &str) -> String {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text.to_string()
    }
}

/// `repr(tuple_of_floats)`.
pub fn float_tuple(values: &[f64]) -> String {
    let parts: Vec<String> = values.iter().map(|v| float_repr(*v)).collect();
    if parts.len() == 1 { format!("({},)", parts[0]) } else { format!("({})", parts.join(", ")) }
}

/// `repr(list_of_ints)`.
pub fn int_list(values: &[i64]) -> String {
    format!("[{}]", values.iter().map(i64::to_string).collect::<Vec<_>>().join(", "))
}

/// `str(value)` của Python cho dữ liệu JSON: chuỗi giữ nguyên, container theo `repr`.
pub fn str_value(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text.clone(),
        other => repr_value(other),
    }
}

/// `repr(value)` của Python cho dữ liệu JSON.
pub fn repr_value(value: &serde_json::Value) -> String {
    use serde_json::Value;
    match value {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Number(n) => crate::pyjson::number_repr(n),
        Value::String(s) => str_repr(s),
        Value::Array(items) => format!("[{}]", items.iter().map(repr_value).collect::<Vec<_>>().join(", ")),
        Value::Object(map) => format!(
            "{{{}}}",
            map.iter().map(|(k, v)| format!("{}: {}", str_repr(k), repr_value(v))).collect::<Vec<_>>().join(", ")
        ),
    }
}

/// `f"{value:,}"` cho số nguyên.
pub fn thousands(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut out = String::new();
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if value < 0 { format!("-{out}") } else { out }
}

/// `repr(str)` đơn giản cho thông báo lỗi.
pub fn str_repr(value: &str) -> String {
    if value.contains('\'') && !value.contains('"') {
        format!("\"{value}\"")
    } else {
        format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g_format() {
        assert_eq!(format_g(30.0), "30");
        assert_eq!(format_g(12.5), "12.5");
        assert_eq!(format_g(0.1), "0.1");
        assert_eq!(format_g(1234567.0), "1.23457e+06");
        assert_eq!(format_g(0.00001), "1e-05");
        assert_eq!(float_tuple(&[1.0, 2.5]), "(1.0, 2.5)");
    }
}

/// `Path.write_text(text, encoding="utf-8")` của Python: chế độ văn bản, trên Windows mọi
/// xuống dòng thành CRLF.
pub fn write_text(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    if cfg!(windows) {
        std::fs::write(path, text.replace('\n', "\r\n"))
    } else {
        std::fs::write(path, text)
    }
}

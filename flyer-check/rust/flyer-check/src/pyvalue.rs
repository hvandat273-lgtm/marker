//! Giá trị JSON theo ngữ nghĩa so sánh của Python (`500 == 500.0`).

use serde_json::{Map, Number, Value};

fn number_value(number: &Number) -> f64 {
    number.as_f64().unwrap_or(0.0)
}

/// `a == b` của Python cho dữ liệu đã chuyển thành JSON: số nguyên và số thực bằng
/// nhau khi cùng giá trị; dict so không theo thứ tự khoá.
pub fn py_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            match (x.as_i64(), y.as_i64()) {
                (Some(i), Some(j)) => i == j,
                _ => number_value(x) == number_value(y),
            }
        }
        (Value::Bool(x), Value::Number(y)) | (Value::Number(y), Value::Bool(x)) => {
            number_value(y) == if *x { 1.0 } else { 0.0 }
        }
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| py_eq(p, q)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(key, value)| y.get(key).is_some_and(|other| py_eq(value, other)))
        }
        _ => a == b,
    }
}

/// Tạo `Value::Object` từ các cặp khoá/giá trị theo đúng thứ tự chèn.
pub fn object<I, K>(pairs: I) -> Value
where
    I: IntoIterator<Item = (K, Value)>,
    K: Into<String>,
{
    let mut map = Map::new();
    for (key, value) in pairs {
        map.insert(key.into(), value);
    }
    Value::Object(map)
}

/// `int` hoặc `float` theo kết quả `_whole` của Python.
pub fn int_or_float(integer: Option<i64>, float: f64) -> Value {
    match integer {
        Some(value) => Value::from(value),
        None => Number::from_f64(float).map(Value::Number).unwrap_or(Value::Null),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers_compare_like_python() {
        assert!(py_eq(&json!(500), &json!(500.0)));
        assert!(py_eq(&json!({"a": 1, "b": [2.0]}), &json!({"b": [2], "a": 1.0})));
        assert!(!py_eq(&json!(1), &json!("1")));
    }
}

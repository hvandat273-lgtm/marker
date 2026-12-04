//! Làm tròn như Python: `round(x)` về số chẵn khi đúng nửa; `round(x, n)` theo giá trị
//! nhị phân chính xác của `x` (như CPython dùng dtoa), không nhân rồi chia.

/// `round(x)` → số nguyên gần nhất, hoà thì về số chẵn.
pub fn round_half_even(value: f64) -> f64 {
    let rounded = value.round();
    if (value - value.trunc()).abs() == 0.5 {
        2.0 * (value / 2.0).round()
    } else {
        rounded
    }
}

/// `round(x, ndigits)` cho ndigits ≥ 0.
pub fn round_to(value: f64, ndigits: usize) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let text = format!("{value:.ndigits$}");
    let parsed: f64 = text.parse().unwrap_or(value);
    if parsed == 0.0 && value.is_sign_negative() {
        -0.0
    } else {
        parsed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_rounding() {
        assert_eq!(round_half_even(2.5), 2.0);
        assert_eq!(round_half_even(3.5), 4.0);
        assert_eq!(round_half_even(-2.5), -2.0);
        assert_eq!(round_half_even(2.6), 3.0);
        assert_eq!(round_to(2.675, 2), 2.67); // giá trị nhị phân nhỏ hơn 2.675
        assert_eq!(round_to(0.125, 2), 0.12);
        assert_eq!(round_to(1.05, 1), 1.1);
    }
}

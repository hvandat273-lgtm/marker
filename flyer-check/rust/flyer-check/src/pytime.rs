//! `datetime` của Python: naive hoặc có múi giờ, `fromisoformat`/`isoformat`/`strptime`.
//!
//! Snapshot List dùng thời điểm có múi giờ; `printed_at` của List là naive. So sánh
//! giữ ngữ nghĩa Python: hai giá trị aware so theo thời điểm UTC, naive so theo đồng hồ.

use std::cmp::Ordering;

use chrono::{Datelike, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike};

#[derive(Clone, Copy, Debug)]
pub struct PyDateTime {
    pub naive: NaiveDateTime,
    pub offset: Option<FixedOffset>,
}

impl PyDateTime {
    pub fn naive(naive: NaiveDateTime) -> Self {
        PyDateTime { naive, offset: None }
    }

    /// `datetime.min` (naive).
    pub fn min() -> Self {
        PyDateTime::naive(NaiveDate::from_ymd_opt(1, 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap())
    }

    pub fn is_aware(&self) -> bool {
        self.offset.is_some()
    }

    /// Thời điểm UTC (chỉ có nghĩa với giá trị aware).
    pub fn utc(&self) -> NaiveDateTime {
        match self.offset {
            Some(offset) => self.naive - chrono::Duration::seconds(offset.local_minus_utc() as i64),
            None => self.naive,
        }
    }

    /// `datetime.isoformat()`.
    pub fn isoformat(&self) -> String {
        let n = self.naive;
        let mut out = format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            n.year(),
            n.month(),
            n.day(),
            n.hour(),
            n.minute(),
            n.second()
        );
        let micros = n.nanosecond() / 1000;
        if micros != 0 {
            out.push_str(&format!(".{micros:06}"));
        }
        if let Some(offset) = self.offset {
            let seconds = offset.local_minus_utc();
            let sign = if seconds < 0 { '-' } else { '+' };
            let seconds = seconds.abs();
            out.push_str(&format!("{sign}{:02}:{:02}", seconds / 3600, (seconds % 3600) / 60));
            if seconds % 60 != 0 {
                out.push_str(&format!(":{:02}", seconds % 60));
            }
        }
        out
    }

    /// `datetime.strptime(text, fmt)` cho các định dạng cố định dùng trong List.
    pub fn strptime(text: &str, fmt: &str) -> Option<PyDateTime> {
        NaiveDateTime::parse_from_str(text, fmt).ok().map(PyDateTime::naive)
    }

    pub fn with_offset(self, offset: FixedOffset) -> PyDateTime {
        PyDateTime { naive: self.naive, offset: Some(offset) }
    }
}

impl PartialEq for PyDateTime {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for PyDateTime {}

impl PartialOrd for PyDateTime {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PyDateTime {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.is_aware(), other.is_aware()) {
            (true, true) => self.utc().cmp(&other.utc()),
            _ => self.naive.cmp(&other.naive),
        }
    }
}

fn parse_offset(text: &str) -> Option<FixedOffset> {
    if text == "Z" {
        return FixedOffset::east_opt(0);
    }
    let sign = match text.chars().next()? {
        '+' => 1,
        '-' => -1,
        _ => return None,
    };
    let body = text[1..].replace(':', "");
    let (hours, rest) = body.split_at(body.len().min(2));
    let hours: i32 = hours.parse().ok()?;
    let minutes: i32 = if rest.len() >= 2 { rest[..2].parse().ok()? } else { 0 };
    let seconds: i32 = if rest.len() >= 4 { rest[2..4].parse().ok()? } else { 0 };
    FixedOffset::east_opt(sign * (hours * 3600 + minutes * 60 + seconds))
}

/// `datetime.fromisoformat` (Python 3.11+): ngày, `T` hoặc dấu cách, giờ tuỳ độ chính
/// xác, phần lẻ giây, `Z` hoặc `±HH:MM`.
pub fn fromisoformat(text: &str) -> Option<PyDateTime> {
    let text = text.trim();
    if text.len() < 10 {
        return None;
    }
    let date = NaiveDate::parse_from_str(&text[..10], "%Y-%m-%d").ok()?;
    let rest = &text[10..];
    if rest.is_empty() {
        return Some(PyDateTime::naive(date.and_hms_opt(0, 0, 0)?));
    }
    let separator = rest.chars().next()?;
    if separator != 'T' && separator != ' ' {
        return None;
    }
    let rest = &rest[1..];
    let split = rest.find(['+', '-', 'Z']).unwrap_or(rest.len());
    let (time_part, offset_part) = rest.split_at(split);
    let (clock, fraction) = match time_part.split_once(['.', ',']) {
        Some((clock, fraction)) => (clock, Some(fraction)),
        None => (time_part, None),
    };
    let fields: Vec<&str> = clock.split(':').collect();
    let hour: u32 = fields.first()?.parse().ok()?;
    let minute: u32 = fields.get(1).map(|v| v.parse().ok()).unwrap_or(Some(0))?;
    let second: u32 = fields.get(2).map(|v| v.parse().ok()).unwrap_or(Some(0))?;
    let micros: u32 = match fraction {
        Some(fraction) => {
            let digits: String = fraction.chars().take(6).collect();
            format!("{digits:0<6}").parse().ok()?
        }
        None => 0,
    };
    let time = NaiveTime::from_hms_micro_opt(hour, minute, second, micros)?;
    let naive = date.and_time(time);
    if offset_part.is_empty() {
        return Some(PyDateTime::naive(naive));
    }
    let offset = parse_offset(offset_part)?;
    Some(PyDateTime { naive, offset: Some(offset) })
}

/// Thời điểm hiện tại theo UTC, có múi giờ (`datetime.now(timezone.utc)`).
pub fn now_utc() -> PyDateTime {
    let now = chrono::Utc::now().naive_utc();
    PyDateTime { naive: now, offset: FixedOffset::east_opt(0) }
}

/// Múi giờ địa phương hiện tại của máy (`datetime.now().astimezone().tzinfo`).
pub fn local_offset() -> FixedOffset {
    let now = chrono::Local::now();
    FixedOffset::east_opt(now.offset().local_minus_utc()).unwrap_or(FixedOffset::east_opt(0).unwrap())
}

/// Gán múi giờ địa phương cho thời điểm naive như `naive.astimezone()`.
pub fn assume_local(naive: NaiveDateTime) -> PyDateTime {
    let offset = chrono::Local
        .from_local_datetime(&naive)
        .single()
        .map(|value| FixedOffset::east_opt(value.offset().local_minus_utc()).unwrap())
        .unwrap_or_else(local_offset);
    PyDateTime { naive, offset: Some(offset) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_roundtrip() {
        let value = fromisoformat("2026-08-27T12:00:00+00:00").unwrap();
        assert_eq!(value.isoformat(), "2026-08-27T12:00:00+00:00");
        assert_eq!(fromisoformat("2026-08-27").unwrap().isoformat(), "2026-08-27T00:00:00");
        assert_eq!(fromisoformat("2026-08-27T12:00:00Z").unwrap().isoformat(), "2026-08-27T12:00:00+00:00");
        assert!(fromisoformat("not a date").is_none());
    }
}

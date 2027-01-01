//! Nepali Bikram Sambat calendar. Month lengths for BS 2000 to 2090 were cross-checked between two
//! independent published tables; `apps/web/test/calendar.mjs` repeats that comparison.
use chrono::{Datelike, Days, NaiveDate};
use serde::Serialize;

pub const FIRST_YEAR: i32 = 2000;
const MONTHS: [[u8; 12]; 91] = [
    [30, 32, 31, 32, 31, 30, 30, 30, 29, 30, 29, 31],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 32, 31, 30, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 31],
    [30, 32, 31, 32, 31, 30, 30, 30, 29, 30, 29, 31],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 32, 31, 30, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 31],
    [31, 31, 31, 32, 31, 31, 29, 30, 30, 29, 29, 31],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 32, 31, 30, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 31],
    [31, 31, 31, 32, 31, 31, 29, 30, 30, 29, 30, 30],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 32, 31, 30, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 31],
    [31, 31, 31, 32, 31, 31, 29, 30, 30, 29, 30, 30],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 30, 29, 31],
    [31, 31, 31, 32, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 30, 29, 31],
    [31, 31, 31, 32, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 31],
    [30, 32, 31, 32, 31, 30, 30, 30, 29, 30, 29, 31],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 31, 32, 30, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 31],
    [30, 32, 31, 32, 31, 30, 30, 30, 29, 30, 29, 31],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 32, 31, 30, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 31],
    [30, 32, 31, 32, 31, 31, 29, 30, 30, 29, 29, 31],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 32, 31, 30, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 31],
    [31, 31, 31, 32, 31, 31, 29, 30, 30, 29, 30, 30],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 32, 31, 30, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 31],
    [31, 31, 31, 32, 31, 31, 29, 30, 30, 29, 30, 30],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 31],
    [31, 31, 31, 32, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 30, 29, 31],
    [31, 31, 31, 32, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 30, 29, 31],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 31, 32, 30, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 31],
    [30, 32, 31, 32, 31, 30, 30, 30, 29, 30, 29, 31],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 32, 31, 30, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 31],
    [30, 32, 31, 32, 31, 31, 29, 30, 29, 30, 29, 31],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 32, 31, 30, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 31],
    [31, 31, 31, 32, 31, 31, 29, 30, 30, 29, 29, 31],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 32, 31, 30, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 31],
    [31, 31, 31, 32, 31, 31, 29, 30, 30, 29, 30, 30],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 31],
    [31, 31, 31, 32, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 30, 29, 31],
    [31, 31, 31, 32, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 29, 30, 30],
    [31, 32, 31, 32, 31, 30, 30, 30, 29, 30, 29, 31],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 31, 31, 31, 30, 29, 30, 29, 30, 30],
    [31, 31, 32, 31, 31, 30, 30, 30, 29, 30, 30, 30],
    [31, 32, 31, 32, 30, 31, 30, 30, 29, 30, 30, 30],
    [30, 32, 31, 32, 31, 30, 30, 30, 29, 30, 30, 30],
    [31, 31, 32, 31, 31, 31, 30, 30, 29, 30, 30, 30],
    [30, 31, 32, 32, 30, 31, 30, 30, 29, 30, 30, 30],
    [30, 32, 31, 32, 31, 30, 30, 30, 29, 30, 30, 30],
    [30, 32, 31, 32, 31, 30, 30, 30, 29, 30, 30, 30],
];
pub const MONTH_NAMES: [&str; 12] = [
    "Baisakh", "Jestha", "Ashadh", "Shrawan", "Bhadra", "Ashwin", "Kartik", "Mangsir", "Poush", "Magh", "Falgun", "Chaitra",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct BsDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl std::fmt::Display for BsDate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

fn epoch() -> NaiveDate {
    NaiveDate::from_ymd_opt(1943, 4, 14).unwrap_or_default()
}

/// Number of days in a BS month, or `None` outside the verified range.
pub fn days_in_month(year: i32, month: u32) -> Option<u32> {
    let y = usize::try_from(year - FIRST_YEAR).ok()?;
    let m = usize::try_from(month.checked_sub(1)?).ok()?;
    MONTHS.get(y)?.get(m).map(|d| u32::from(*d))
}

pub fn to_bs(ad: NaiveDate) -> Option<BsDate> {
    let mut left = u32::try_from((ad - epoch()).num_days()).ok()?;
    for (y, months) in MONTHS.iter().enumerate() {
        for (m, len) in months.iter().enumerate() {
            let len = u32::from(*len);
            if left < len {
                return Some(BsDate { year: FIRST_YEAR + i32::try_from(y).ok()?, month: u32::try_from(m).ok()? + 1, day: left + 1 });
            }
            left -= len;
        }
    }
    None
}

pub fn to_ad(bs: BsDate) -> Option<NaiveDate> {
    if bs.day == 0 || bs.day > days_in_month(bs.year, bs.month)? {
        return None;
    }
    let mut days = u64::from(bs.day - 1);
    for y in FIRST_YEAR..=bs.year {
        for m in 1..=12 {
            if y == bs.year && m == bs.month {
                return epoch().checked_add_days(Days::new(days));
            }
            days += u64::from(days_in_month(y, m)?);
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Period {
    pub name: String,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
}

/// Splits a fiscal year into monthly periods: BS months when `bs` is true, otherwise AD months.
pub fn periods(start: NaiveDate, end: NaiveDate, bs: bool) -> Option<Vec<Period>> {
    let mut out = Vec::new();
    let mut from = start;
    while from <= end {
        let (name, next) = if bs {
            let d = to_bs(from)?;
            let left = days_in_month(d.year, d.month)? - d.day + 1;
            (format!("{} {}", MONTH_NAMES.get(d.month as usize - 1)?, d.year), from.checked_add_days(Days::new(u64::from(left)))?)
        } else {
            let first = from.with_day(1)?;
            (from.format("%B %Y").to_string(), first.checked_add_months(chrono::Months::new(1))?)
        };
        let last = next.pred_opt()?.min(end);
        out.push(Period { name, starts_on: from, ends_on: last });
        from = next;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }
    #[test]
    fn known_anchor_dates() {
        for (ad, bs) in [("1943-04-14", "2000-01-01"), ("2023-04-14", "2080-01-01"), ("2024-04-13", "2081-01-01"), ("2024-07-16", "2081-04-01"), ("2025-04-14", "2082-01-01"), ("2026-04-14", "2083-01-01")] {
            assert_eq!(to_bs(d(ad)).unwrap().to_string(), bs, "{ad}");
        }
    }
    #[test]
    fn every_day_round_trips() {
        let mut day = epoch();
        let mut n = 0;
        while let Some(bs) = to_bs(day) {
            assert_eq!(to_ad(bs), Some(day));
            day = day.succ_opt().unwrap();
            n += 1;
        }
        assert_eq!(n, MONTHS.iter().flatten().map(|m| i32::from(*m)).sum::<i32>());
    }
    #[test]
    fn rejects_dates_that_do_not_exist() {
        assert_eq!(to_ad(BsDate { year: 2081, month: 1, day: 32 }), None);
        assert_eq!(to_ad(BsDate { year: 1999, month: 1, day: 1 }), None);
        assert_eq!(to_ad(BsDate { year: 2081, month: 13, day: 1 }), None);
    }
    #[test]
    fn nepali_fiscal_year_has_twelve_contiguous_periods() {
        let p = periods(d("2024-07-16"), d("2025-07-16"), true).unwrap();
        assert_eq!(p.len(), 12);
        assert_eq!(p[0].name, "Shrawan 2081");
        assert_eq!(p[11].name, "Ashadh 2082");
        for w in p.windows(2) {
            assert_eq!(w[0].ends_on.succ_opt().unwrap(), w[1].starts_on);
        }
        assert_eq!(periods(d("2024-01-01"), d("2024-12-31"), false).unwrap().len(), 12);
    }
}

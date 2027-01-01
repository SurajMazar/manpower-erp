//! Exact decimal money. Nothing in the platform uses floating point for amounts.
use rust_decimal::{Decimal, RoundingStrategy, prelude::ToPrimitive};

/// Minor-unit digits per ISO 4217 for the currencies that differ from two.
pub fn precision(currency: &str) -> u32 {
    match currency {
        "BHD" | "KWD" | "OMR" | "JOD" | "TND" | "IQD" | "LYD" => 3,
        "JPY" | "KRW" | "VND" => 0,
        _ => 2,
    }
}

pub fn round(amount: Decimal, currency: &str) -> Decimal {
    amount.round_dp_with_strategy(precision(currency), RoundingStrategy::MidpointAwayFromZero)
}

/// True when the amount has no more decimals than its currency allows.
pub fn fits(amount: Decimal, currency: &str) -> bool {
    round(amount, currency) == amount
}

/// Groups digits the South Asian way: 12,34,567.00
pub fn format_npr(amount: Decimal) -> String {
    let s = format!("{:.2}", amount.abs());
    let (int, frac) = s.split_once('.').unwrap_or((&s, "00"));
    let (head, tail) = int.split_at(int.len().saturating_sub(3));
    let mut groups: Vec<String> = Vec::new();
    let mut rest = head;
    while !rest.is_empty() {
        let (h, t) = rest.split_at(rest.len().saturating_sub(2));
        groups.insert(0, t.to_string());
        rest = h;
    }
    groups.push(tail.to_string());
    format!("{}{}.{frac}", if amount.is_sign_negative() && !amount.is_zero() { "-" } else { "" }, groups.join(","))
}

const ONES: [&str; 20] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen",
];
const TENS: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];

fn words(n: u64) -> String {
    let part = |n: u64, unit: u64, name: &str| {
        let rest = n % unit;
        format!("{} {name}{}", words(n / unit), if rest == 0 { String::new() } else { format!(" {}", words(rest)) })
    };
    match n {
        0..=19 => ONES[n as usize].to_string(),
        20..=99 => format!("{}{}", TENS[(n / 10) as usize], if n.is_multiple_of(10) { String::new() } else { format!("-{}", ONES[(n % 10) as usize]) }),
        100..=999 => part(n, 100, "hundred"),
        1_000..=99_999 => part(n, 1_000, "thousand"),
        100_000..=9_999_999 => part(n, 100_000, "lakh"),
        _ => part(n, 10_000_000, "crore"),
    }
}

/// Amount in words for receipts, using lakh and crore.
pub fn in_words(amount: Decimal, currency: &str) -> String {
    let whole = amount.trunc().abs().to_u64().unwrap_or(0);
    let minor = ((amount.abs() - amount.abs().trunc()) * Decimal::from(10u64.pow(precision(currency)))).round().to_u64().unwrap_or(0);
    let mut w = words(whole);
    if let Some(c) = w.get(..1) {
        w = format!("{}{}", c.to_uppercase(), &w[1..]);
    }
    if minor > 0 { format!("{currency} {w} and {minor}/{} only", 10u64.pow(precision(currency))) } else { format!("{currency} {w} only") }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(s: &str) -> Decimal {
        s.parse().unwrap()
    }
    #[test]
    fn currency_precision() {
        assert!(fits(d("10.55"), "NPR") && !fits(d("10.555"), "NPR"));
        assert!(fits(d("10.555"), "KWD") && !fits(d("1.5"), "JPY"));
        assert_eq!(round(d("2.345"), "NPR"), d("2.35"));
    }
    #[test]
    fn south_asian_grouping() {
        assert_eq!(format_npr(d("1234567.5")), "12,34,567.50");
        assert_eq!(format_npr(d("-999")), "-999.00");
        assert_eq!(format_npr(d("100000")), "1,00,000.00");
    }
    #[test]
    fn words_use_lakh_and_crore() {
        assert_eq!(in_words(d("125000.50"), "NPR"), "NPR One lakh twenty-five thousand and 50/100 only");
        assert_eq!(in_words(d("20000000"), "NPR"), "NPR Two crore only");
    }
}

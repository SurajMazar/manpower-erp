//! Machine-readable zone of a passport (ICAO 9303, TD3: two lines of 44 characters).
use chrono::{Datelike, NaiveDate};
use serde::Serialize;

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Mrz {
    pub number: String,
    pub surname: String,
    pub given_names: String,
    pub issuing_country: String,
    pub nationality: String,
    pub birth_date: NaiveDate,
    pub sex: String,
    pub expiry_date: NaiveDate,
}

fn value(c: u8) -> Option<u32> {
    match c {
        b'0'..=b'9' => Some(u32::from(c - b'0')),
        b'A'..=b'Z' => Some(u32::from(c - b'A') + 10),
        b'<' => Some(0),
        _ => None,
    }
}

fn check(s: &str, digit: &str) -> Result<(), String> {
    let mut sum = 0;
    for (i, c) in s.bytes().enumerate() {
        sum += value(c).ok_or("The machine-readable zone contains characters that are not allowed")? * [7, 3, 1][i % 3];
    }
    let want = if digit == "<" { Some(0) } else { digit.parse().ok() };
    if want == Some(sum % 10) { Ok(()) } else { Err("A check digit does not match. Check the scan or type the details by hand".into()) }
}

fn date(s: &str, future: bool, today: NaiveDate) -> Result<NaiveDate, String> {
    let bad = || "A date in the machine-readable zone is not valid".to_string();
    let n = |r: std::ops::Range<usize>| s.get(r).and_then(|x| x.parse::<u32>().ok()).ok_or_else(bad);
    let yy = i32::try_from(n(0..2)?).map_err(|_| bad())?;
    let century = today.year() / 100 * 100;
    let year = if future || century + yy <= today.year() { century + yy } else { century - 100 + yy };
    NaiveDate::from_ymd_opt(year, n(2..4)?, n(4..6)?).ok_or_else(bad)
}

pub fn parse(text: &str, today: NaiveDate) -> Result<Mrz, String> {
    let lines: Vec<String> = text.lines().map(|l| l.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase()).filter(|l| l.len() == 44 && l.is_ascii()).collect();
    let pair = lines.windows(2).find(|w| w[0].starts_with('P')).ok_or("Two lines of 44 characters starting with P were not found")?;
    let (a, b) = (&pair[0], &pair[1]);
    check(&b[0..9], &b[9..10])?;
    check(&b[13..19], &b[19..20])?;
    check(&b[21..27], &b[27..28])?;
    check(&b[28..42], &b[42..43])?;
    check(&format!("{}{}{}", &b[0..10], &b[13..20], &b[21..43]), &b[43..44])?;
    let clean = |s: &str| s.replace('<', " ").split_whitespace().collect::<Vec<_>>().join(" ");
    let (surname, given) = a[5..].split_once("<<").unwrap_or((&a[5..], ""));
    Ok(Mrz {
        number: b[0..9].trim_end_matches('<').to_string(),
        surname: clean(surname),
        given_names: clean(given),
        issuing_country: clean(&a[2..5]),
        nationality: clean(&b[10..13]),
        birth_date: date(&b[13..19], false, today)?,
        sex: match &b[20..21] { "M" => "male", "F" => "female", _ => "other" }.to_string(),
        expiry_date: date(&b[21..27], true, today)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    // The specimen printed in ICAO Doc 9303 part 4.
    const SPECIMEN: &str = "P<UTOERIKSSON<<ANNA<MARIA<<<<<<<<<<<<<<<<<<<\nL898902C36UTO7408122F1204159ZE184226B<<<<<10";
    #[test]
    fn icao_specimen() {
        let m = parse(SPECIMEN, "2026-01-01".parse().unwrap()).unwrap();
        assert_eq!((m.number.as_str(), m.surname.as_str(), m.given_names.as_str()), ("L898902C3", "ERIKSSON", "ANNA MARIA"));
        assert_eq!(m.birth_date.to_string(), "1974-08-12");
        assert_eq!(m.expiry_date.to_string(), "2012-04-15");
    }
    #[test]
    fn a_misread_character_is_caught() {
        assert!(parse(&SPECIMEN.replace("L898902C3", "L898902C8"), "2026-01-01".parse().unwrap()).is_err());
        assert!(parse("nothing here", "2026-01-01".parse().unwrap()).is_err());
    }
}

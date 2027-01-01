//! Field definitions and the validation derived from them. Unknown fields are rejected, so a request
//! can never set a column that was not declared as editable.
use chrono::{DateTime, NaiveDate};
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind { Text, LongText, Email, Phone, Url, Int, Decimal, Money, Date, DateTime, Bool, Enum, Tags, Ref, Country, Currency, Scores }

#[derive(Debug, Clone, Serialize)]
pub struct Opt { pub value: &'static str, pub label: &'static str }

#[derive(Debug, Clone, Serialize)]
pub struct Field {
    pub name: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub required: bool,
    /// Shown as a table column.
    pub list: bool,
    pub search: bool,
    pub filter: bool,
    pub options: Vec<Opt>,
    pub reference: Option<&'static str>,
    /// Permission needed to see or set the value. Everyone else gets a masked value.
    pub sensitive: Option<&'static str>,
    /// Stored encrypted.
    pub encrypted: bool,
    /// Can be set when the record is created but not changed afterwards.
    pub fixed: bool,
    /// Maintained by the system; never accepted from a request.
    pub system: bool,
    pub help: Option<&'static str>,
    pub section: Option<&'static str>,
    pub default: Option<&'static str>,
    pub min: Option<i64>,
    pub max: Option<i64>,
}

impl Field {
    pub fn new(name: &'static str, label: &'static str, kind: Kind) -> Self {
        Self { name, label, kind, required: false, list: false, search: false, filter: false, options: vec![], reference: None, sensitive: None, encrypted: false, fixed: false, system: false, help: None, section: None, default: None, min: None, max: None }
    }
    pub fn req(mut self) -> Self { self.required = true; self }
    pub fn list(mut self) -> Self { self.list = true; self }
    pub fn search(mut self) -> Self { self.search = true; self }
    pub fn filter(mut self) -> Self { self.filter = true; self }
    pub fn fixed(mut self) -> Self { self.fixed = true; self }
    pub fn system(mut self) -> Self { self.system = true; self }
    pub fn secret(mut self, permission: &'static str) -> Self { self.sensitive = Some(permission); self }
    pub fn encrypted(mut self) -> Self { self.encrypted = true; self }
    pub fn help(mut self, s: &'static str) -> Self { self.help = Some(s); self }
    pub fn section(mut self, s: &'static str) -> Self { self.section = Some(s); self }
    pub fn default(mut self, s: &'static str) -> Self { self.default = Some(s); self }
    pub fn range(mut self, min: i64, max: i64) -> Self { self.min = Some(min); self.max = Some(max); self }
    /// PostgreSQL type used when binding a text parameter.
    pub fn sql_type(&self) -> &'static str {
        match self.kind {
            Kind::Int => "int4", Kind::Decimal | Kind::Money => "numeric", Kind::Date => "date", Kind::DateTime => "timestamptz",
            Kind::Bool => "bool", Kind::Ref => "uuid", Kind::Tags => "text[]", Kind::Scores => "jsonb", _ => "text",
        }
    }
}

pub type Errors = BTreeMap<String, String>;

fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn check(f: &Field, v: &Value) -> Result<Value, String> {
    if f.kind == Kind::Tags {
        let Value::Array(a) = v else { return Err("Enter a list".into()) };
        if a.len() > 50 { return Err("At most 50 entries".into()); }
        return a.iter().map(|x| text(x).filter(|t| !t.is_empty() && t.chars().count() <= 100).map(Value::String).ok_or_else(|| "Each entry needs 1 to 100 characters".to_string())).collect::<Result<Vec<_>, _>>().map(Value::Array);
    }
    if f.kind == Kind::Scores {
        let Value::Object(m) = v else { return Err("Enter a score for each criterion".into()) };
        if m.len() > 30 || !m.iter().all(|(k, x)| k.chars().count() <= 80 && x.as_i64().is_some_and(|n| (1..=5).contains(&n))) { return Err("Scores go from 1 to 5".into()); }
        return Ok(v.clone());
    }
    let s = text(v).ok_or("This value has the wrong type")?;
    if s.chars().any(|c| c.is_control() && !(f.kind == Kind::LongText && (c == '\n' || c == '\t' || c == '\r'))) { return Err("Remove the control characters".into()); }
    let max = match f.kind { Kind::LongText => 20_000, Kind::Url => 500, _ => 300 };
    if s.chars().count() > max { return Err(format!("At most {max} characters")); }
    let range = |n: Decimal| -> Result<(), String> {
        if f.min.is_some_and(|m| n < m.into()) { return Err(format!("Must be at least {}", f.min.unwrap_or_default())); }
        if f.max.is_some_and(|m| n > m.into()) { return Err(format!("Must be at most {}", f.max.unwrap_or_default())); }
        Ok(())
    };
    match f.kind {
        Kind::Email => {
            let ok = s.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.') && !b.starts_with('.') && !b.ends_with('.') && !s.contains(char::is_whitespace) && !b.contains('@'));
            if ok { Ok(s.to_lowercase().into()) } else { Err("Enter an email address like name@example.com".into()) }
        }
        Kind::Phone => {
            let digits = s.chars().filter(char::is_ascii_digit).count();
            if (6..=15).contains(&digits) && s.chars().all(|c| c.is_ascii_digit() || "+-() ".contains(c)) { Ok(s.into()) } else { Err("Enter a phone number with 6 to 15 digits".into()) }
        }
        Kind::Url => if (s.starts_with("https://") || s.starts_with("http://")) && !s.contains(char::is_whitespace) { Ok(s.into()) } else { Err("Enter a full address starting with https://".into()) },
        Kind::Int => { let n: i32 = s.parse().map_err(|_| "Enter a whole number")?; range(n.into())?; Ok(n.into()) }
        Kind::Decimal | Kind::Money => {
            let n: Decimal = s.parse().map_err(|_| "Enter a number")?;
            if n.normalize().scale() > 4 { return Err("At most 4 decimals".into()); }
            if n.abs() >= Decimal::from(10_000_000_000_000_i64) { return Err("This amount is too large".into()); }
            if f.kind == Kind::Money && n.is_sign_negative() && !n.is_zero() { return Err("Cannot be negative".into()); }
            range(n)?;
            Ok(n.to_string().into())
        }
        Kind::Date => { let d: NaiveDate = s.parse().map_err(|_| "Enter a date as YYYY-MM-DD")?; Ok(d.to_string().into()) }
        Kind::DateTime => { let d = DateTime::parse_from_rfc3339(&s).map_err(|_| "Enter a date and time")?; Ok(d.to_rfc3339().into()) }
        Kind::Bool => match s.as_str() { "true" => Ok(true.into()), "false" => Ok(false.into()), _ => Err("Choose yes or no".into()) },
        Kind::Enum => if f.options.iter().any(|o| o.value == s) { Ok(s.into()) } else { Err("Choose one of the listed options".into()) },
        Kind::Ref => { let u: uuid::Uuid = s.parse().map_err(|_| "Choose a record")?; Ok(u.to_string().into()) }
        Kind::Country => if s.len() == 2 && s.chars().all(|c| c.is_ascii_uppercase()) { Ok(s.into()) } else { Err("Choose a country".into()) },
        Kind::Currency => if s.len() == 3 && s.chars().all(|c| c.is_ascii_uppercase()) { Ok(s.into()) } else { Err("Choose a currency".into()) },
        _ => Ok(s.into()),
    }
}

/// Validates a request body. `creating` enforces required fields; otherwise only the sent fields are checked.
pub fn validate(fields: &[Field], body: &Map<String, Value>, creating: bool) -> Result<Map<String, Value>, Errors> {
    let (mut out, mut errors) = (Map::new(), Errors::new());
    for (k, v) in body {
        match fields.iter().find(|f| f.name == k) {
            None => { errors.insert(k.clone(), "This field does not exist".into()); }
            Some(f) if f.system => { errors.insert(k.clone(), "This field is set by the system".into()); }
            Some(f) if f.fixed && !creating => { errors.insert(k.clone(), "This cannot be changed after the record is created".into()); }
            Some(f) => {
                let empty = v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty());
                if empty {
                    if f.required { errors.insert(k.clone(), format!("{} is required", f.label)); } else { out.insert(k.clone(), Value::Null); }
                } else {
                    match check(f, v) { Ok(v) => { out.insert(k.clone(), v); } Err(e) => { errors.insert(k.clone(), e); } }
                }
            }
        }
    }
    if creating {
        for f in fields.iter().filter(|f| f.required && !f.system && !body.contains_key(f.name)) {
            if f.default.is_none() { errors.insert(f.name.into(), format!("{} is required", f.label)); }
        }
    }
    if errors.is_empty() { Ok(out) } else { Err(errors) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn fields() -> Vec<Field> {
        vec![Field::new("name", "Name", Kind::Text).req(), Field::new("email", "Email", Kind::Email), Field::new("pay", "Pay", Kind::Money), Field::new("age", "Age", Kind::Int).range(18, 60), Field::new("code", "Code", Kind::Text).fixed(), Field::new("total", "Total", Kind::Money).system()]
    }
    fn run(v: Value, creating: bool) -> Result<Map<String, Value>, Errors> { validate(&fields(), v.as_object().unwrap(), creating) }
    #[test]
    fn accepts_and_normalises() {
        let v = run(json!({"name": "  Sita ", "email": "S@X.COM", "pay": "1200.50", "age": "30"}), true).unwrap();
        assert_eq!((v["name"].as_str(), v["email"].as_str(), v["pay"].as_str(), v["age"].as_i64()), (Some("Sita"), Some("s@x.com"), Some("1200.50"), Some(30)));
    }
    #[test]
    fn rejects_unknown_system_and_fixed_fields() {
        let e = run(json!({"name": "a", "org_id": "x", "total": 5}), true).unwrap_err();
        assert!(e.contains_key("org_id") && e.contains_key("total"));
        assert!(run(json!({"code": "b"}), false).unwrap_err().contains_key("code"));
    }
    #[test]
    fn rejects_bad_values() {
        let e = run(json!({"name": "", "email": "a@b", "pay": "-5", "age": 12}), true).unwrap_err();
        assert_eq!(e.len(), 4, "{e:?}");
        assert!(run(json!({"name": "a\u{0}b"}), true).is_err());
        assert!(run(json!({}), true).unwrap_err().contains_key("name"));
        assert!(run(json!({}), false).is_ok());
    }
}

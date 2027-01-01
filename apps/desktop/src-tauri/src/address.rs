//! Which addresses the window may open. Kept apart from the window code so that it can be tested.
use url::Url;

/// The address of the office server, as the person typed it. Only encrypted connections, except to this computer.
pub fn parse_office(text: &str) -> Result<Url, &'static str> {
    let text = text.trim();
    let text = if text.contains("://") { text.to_string() } else { format!("https://{text}") };
    let u = Url::parse(&text).map_err(|_| "This is not a web address")?;
    let host = u.host_str().ok_or("This is not a web address")?;
    if !u.username().is_empty() || u.password().is_some() { return Err("Leave out the name and password"); }
    let here = ["localhost", "127.0.0.1", "[::1]"].contains(&host);
    if !(u.scheme() == "https" || (u.scheme() == "http" && here)) { return Err("The address has to start with https://"); }
    if !here && !host.contains('.') { return Err("This is not a complete web address"); }
    Url::parse(&u.origin().ascii_serialization()).map_err(|_| "This is not a web address")
}

pub fn same_office(office: Option<&Url>, u: &Url) -> bool { office.is_some_and(|o| o.origin() == u.origin()) }

/// `manpower-erp://open/app/passports` opens that page of the configured office. A link can never choose the server.
pub fn from_link(office: &Url, link: &Url) -> Option<Url> {
    if link.scheme() != "manpower-erp" || link.host_str() != Some("open") { return None; }
    let path = link.path();
    if !(path == "/app" || path.starts_with("/app/") || path == "/portal" || path.starts_with("/portal/")) || path.contains("//") { return None; }
    let mut to = office.clone(); to.set_path(path); to.set_query(link.query());
    same_office(Some(office), &to).then_some(to)
}

/// A file name from the server, made safe for the downloads folder.
pub fn file_name(text: &str) -> String {
    let clean: String = text.chars().filter(|c| !c.is_control() && !r#"/\:*?"<>|"#.contains(*c)).take(150).collect();
    let clean = clean.trim_matches(|c: char| c == '.' || c.is_whitespace()).to_string();
    if clean.is_empty() { "download".into() } else { clean }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn u(s: &str) -> Url { Url::parse(s).unwrap() }
    #[test]
    fn office_addresses() {
        assert_eq!(parse_office(" erp.example.com/login?x=1 ").unwrap().as_str(), "https://erp.example.com/");
        assert_eq!(parse_office("http://localhost:3220/app").unwrap().as_str(), "http://localhost:3220/");
        for bad in ["http://erp.example.com", "file:///etc/passwd", "javascript://x.y/%0aalert(1)", "https://a:b@erp.example.com", "erp", "", "http://localhost.evil.com"] { assert!(parse_office(bad).is_err(), "{bad}"); }
    }
    #[test]
    fn links_stay_in_the_office() {
        let o = u("https://erp.example.com/");
        assert_eq!(from_link(&o, &u("manpower-erp://open/app/passports?state=lost")).unwrap().as_str(), "https://erp.example.com/app/passports?state=lost");
        for bad in ["manpower-erp://evil.com/app", "manpower-erp://open/api/v1/auth/logout", "manpower-erp://open//evil.com/app", "https://erp.example.com/app", "manpower-erp://open/app//evil.com", "manpower-erp://open/application"] { assert!(from_link(&o, &u(bad)).is_none(), "{bad}"); }
        assert!(!same_office(Some(&o), &u("https://erp.example.com.evil.com/app")) && !same_office(Some(&o), &u("http://erp.example.com/app")) && !same_office(None, &o));
    }
    #[test]
    fn file_names() {
        assert_eq!(file_name("../../.zshrc"), "zshrc"); assert_eq!(file_name("राहदानी सूची.pdf"), "राहदानी सूची.pdf"); assert_eq!(file_name("..."), "download"); assert_eq!(file_name("C:\\x\\a.pdf"), "Cxa.pdf");
    }
}

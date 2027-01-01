//! Upload checks: real type from the content, active content in PDFs, and ClamAV when configured.
use crate::config::Config;
use anyhow::{Result, bail};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// What people may upload. The type is read from the content; the name and the browser's claim are ignored.
pub fn real_type(bytes: &[u8]) -> Option<&'static str> {
    let t = infer::get(bytes)?.mime_type();
    ["application/pdf", "image/jpeg", "image/png", "image/webp", "image/tiff", "image/bmp", "application/vnd.openxmlformats-officedocument.wordprocessingml.document", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"].into_iter().find(|x| *x == t)
}
pub fn extension(mime: &str) -> &'static str {
    match mime { "application/pdf" => "pdf", "image/jpeg" => "jpg", "image/png" => "png", "image/webp" => "webp", "image/tiff" => "tiff", "image/bmp" => "bmp", m if m.ends_with("wordprocessingml.document") => "docx", m if m.ends_with("spreadsheetml.sheet") => "xlsx", _ => "bin" }
}
/// Keeps letters, digits and a few safe marks; drops paths and control characters.
pub fn safe_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let s: String = base.chars().map(|c| if c.is_alphanumeric() || " .-_()".contains(c) { c } else { '_' }).collect();
    let s = s.trim_matches(|c: char| c == '.' || c == ' ').chars().take(120).collect::<String>();
    if s.is_empty() { "file".into() } else { s }
}
fn pdf_problem(bytes: &[u8]) -> Option<&'static str> {
    let Ok(Ok(doc)) = std::panic::catch_unwind(|| lopdf::Document::load_mem(bytes)) else { return Some("The PDF is damaged or protected") };
    if doc.is_encrypted() { return Some("The PDF is password protected"); }
    fn active(o: &lopdf::Object, depth: u8) -> bool {
        if depth > 12 { return false; }
        let dict = |d: &lopdf::Dictionary| d.iter().any(|(k, v)| ["JS", "JavaScript", "Launch", "EmbeddedFiles", "RichMedia", "XFA", "AA"].iter().any(|b| k == b.as_bytes()) || active(v, depth + 1));
        match o { lopdf::Object::Dictionary(d) => dict(d), lopdf::Object::Stream(s) => dict(&s.dict), lopdf::Object::Array(a) => a.iter().any(|x| active(x, depth + 1)), lopdf::Object::Name(n) => n == b"JavaScript" || n == b"Launch", _ => false }
    }
    doc.objects.values().any(|o| active(o, 0)).then_some("The PDF contains scripts or embedded files")
}
fn office_problem(bytes: &[u8]) -> Option<&'static str> {
    // Macro-enabled parts have a fixed name inside the package.
    bytes.windows(14).any(|w| w.eq_ignore_ascii_case(b"vbaProject.bin")).then_some("The document contains macros")
}
#[derive(Debug, PartialEq, Eq)]
pub enum Verdict { Clean(String), Quarantine(String), Infected(String) }

pub async fn check(cfg: &Config, bytes: &[u8], mime: &str) -> Result<Verdict> {
    let (b, m) = (bytes.to_vec(), mime.to_string());
    let p = tokio::task::spawn_blocking(move || match m.as_str() { "application/pdf" => pdf_problem(&b), m if m.contains("openxml") => office_problem(&b), _ => None }).await?;
    if let Some(p) = p { return Ok(Verdict::Quarantine(p.into())); }
    match &cfg.clamav {
        Some(addr) => match clamd(addr, bytes).await {
            Ok(r) if r.ends_with("OK") => Ok(Verdict::Clean("ClamAV".into())),
            Ok(r) if r.contains("FOUND") => Ok(Verdict::Infected(r.trim_start_matches("stream: ").to_string())),
            Ok(r) => Ok(Verdict::Quarantine(format!("The virus scanner answered: {r}"))),
            Err(e) => { tracing::error!(error = ?e, "virus scanner unavailable"); Ok(Verdict::Quarantine("The virus scanner is not available".into())) }
        },
        None if cfg.production => Ok(Verdict::Quarantine("No virus scanner is configured".into())),
        None => Ok(Verdict::Clean("Structure checks only".into())),
    }
}
async fn clamd(addr: &str, bytes: &[u8]) -> Result<String> {
    let work = async {
        let mut s = tokio::net::TcpStream::connect(addr).await?;
        s.write_all(b"zINSTREAM\0").await?;
        for c in bytes.chunks(64 * 1024) { s.write_all(&u32::try_from(c.len())?.to_be_bytes()).await?; s.write_all(c).await?; }
        s.write_all(&0u32.to_be_bytes()).await?;
        let mut out = String::new();
        s.take(1000).read_to_string(&mut out).await?;
        Ok::<_, anyhow::Error>(out.trim_end_matches('\0').trim().to_string())
    };
    match tokio::time::timeout(std::time::Duration::from_secs(60), work).await { Ok(r) => r, Err(_) => bail!("timeout") }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn type_comes_from_the_content() {
        assert_eq!(real_type(b"%PDF-1.7\n"), Some("application/pdf"));
        assert_eq!(real_type(b"<html><script>alert(1)</script></html>"), None);
        assert_eq!(real_type(b"MZ\x90\0\x03\0\0\0"), None);
        assert_eq!(real_type(b"<svg xmlns='http://www.w3.org/2000/svg'/>"), None);
    }
    #[test]
    fn names_cannot_leave_their_folder() {
        assert_eq!(safe_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_name("C:\\x\\pass port.pdf"), "pass port.pdf");
        assert_eq!(safe_name("a\u{0}\"<b>.pdf"), "a___b_.pdf");
        assert_eq!(safe_name(".."), "file");
    }
    #[tokio::test]
    async fn clamd_protocol() {
        // A stand-in that answers like clamd does for the EICAR test file.
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap().to_string();
        tokio::spawn(async move {
            loop {
                let (mut s, _) = l.accept().await.unwrap();
                let mut cmd = [0u8; 10]; s.read_exact(&mut cmd).await.unwrap();
                let mut data = Vec::new();
                loop { let n = s.read_u32().await.unwrap() as usize; if n == 0 { break; } let mut b = vec![0; n]; s.read_exact(&mut b).await.unwrap(); data.extend(b); }
                let _ = s.write_all(if data.windows(5).any(|w| w == b"EICAR") { b"stream: Eicar-Test-Signature FOUND\0" } else { b"stream: OK\0" }).await;
            }
        });
        let c = Config { clamav: Some(addr), ..crate::crypto::test_config() };
        assert_eq!(check(&c, b"fine", "image/png").await.unwrap(), Verdict::Clean("ClamAV".into()));
        assert!(matches!(check(&c, b"..EICAR..", "image/png").await.unwrap(), Verdict::Infected(_)));
        let down = Config { clamav: Some("127.0.0.1:1".into()), ..c };
        assert!(matches!(check(&down, b"fine", "image/png").await.unwrap(), Verdict::Quarantine(_)), "fails closed");
        let prod = Config { production: true, clamav: None, ..crate::crypto::test_config() };
        assert!(matches!(check(&prod, b"fine", "image/png").await.unwrap(), Verdict::Quarantine(_)));
    }
}

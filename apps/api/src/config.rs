//! Environment configuration. Production refuses to start with weak or missing values.
use anyhow::{Context, Result, bail};
use base64::{Engine, engine::general_purpose::STANDARD};

#[derive(Clone)]
pub struct Oidc { pub issuer: String, pub client_id: String, pub client_secret: String }

#[derive(Clone)]
pub struct Config {
    pub production: bool,
    pub bind: String,
    pub public_url: String,
    pub public_org: String,
    pub database_url: String,
    pub system_url: String,
    pub owner_url: Option<String>,
    pub redis_url: String,
    /// Newest first. The id is stored with each value so old keys keep decrypting after a rotation.
    pub data_keys: Vec<(String, [u8; 32])>,
    pub index_key: [u8; 32],
    pub signing_key: [u8; 32],
    pub storage_dir: std::path::PathBuf,
    pub clamav: Option<String>,
    pub oidc: Option<Oidc>,
    pub gmail: Option<(String, String)>,
    /// Overridden in tests by a local stand-in.
    pub gmail_api: String,
    pub google_token_url: String,
    pub captcha: Option<(String, String, String)>,
}

/// Values from a `.env` file next to the project, used when the real environment does not set them.
static FILE: std::sync::OnceLock<std::collections::HashMap<String, String>> = std::sync::OnceLock::new();
pub fn load_file() {
    let text = std::fs::read_to_string(".env").unwrap_or_default();
    let _ = FILE.set(text.lines().filter(|l| !l.trim_start().starts_with('#')).filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect());
}
pub fn opt(k: &str) -> Option<String> { std::env::var(k).ok().or_else(|| FILE.get().and_then(|f| f.get(k).cloned())).filter(|v| !v.trim().is_empty()) }
fn need(k: &str) -> Result<String> { opt(k).with_context(|| format!("{k} is not set")) }
fn key(k: &str, v: &str) -> Result<[u8; 32]> {
    STANDARD.decode(v.trim()).ok().and_then(|b| b.try_into().ok()).with_context(|| format!("{k} must be 32 random bytes in base64"))
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let env = opt("APP_ENV").unwrap_or_else(|| "production".into());
        let production = match env.as_str() { "development" | "test" => false, "staging" | "production" => true, _ => bail!("APP_ENV must be development, staging or production") };
        let public_url = need("PUBLIC_URL")?.trim_end_matches('/').to_string();
        if production && !public_url.starts_with("https://") { bail!("PUBLIC_URL must use https outside development"); }
        let data_keys = need("DATA_KEYS")?.split(',').map(|p| {
            let (id, k) = p.trim().split_once(':').context("DATA_KEYS entries look like id:key")?;
            Ok((id.to_string(), key("DATA_KEYS", k)?))
        }).collect::<Result<Vec<_>>>()?;
        let c = Self {
            production, public_url,
            bind: opt("API_BIND").unwrap_or_else(|| "127.0.0.1:3210".into()),
            public_org: need("PUBLIC_ORG")?,
            database_url: need("DATABASE_URL")?, system_url: need("DATABASE_SYSTEM_URL")?, owner_url: opt("DATABASE_OWNER_URL"), redis_url: need("REDIS_URL")?,
            data_keys, index_key: key("INDEX_KEY", &need("INDEX_KEY")?)?, signing_key: key("SIGNING_KEY", &need("SIGNING_KEY")?)?,
            storage_dir: opt("STORAGE_DIR").unwrap_or_else(|| ".data/files".into()).into(),
            clamav: opt("CLAMAV_ADDR"),
            oidc: match (opt("OIDC_ISSUER"), opt("OIDC_CLIENT_ID"), opt("OIDC_CLIENT_SECRET")) { (Some(issuer), Some(client_id), Some(client_secret)) => Some(Oidc { issuer: issuer.trim_end_matches('/').into(), client_id, client_secret }), _ => None },
            gmail: opt("GMAIL_CLIENT_ID").zip(opt("GMAIL_CLIENT_SECRET")),
            gmail_api: "https://gmail.googleapis.com".into(), google_token_url: "https://oauth2.googleapis.com/token".into(),
            captcha: match (opt("CAPTCHA_SITE_KEY"), opt("CAPTCHA_SECRET"), opt("CAPTCHA_VERIFY_URL")) { (Some(a), Some(b), Some(c)) => Some((a, b, c)), _ => None },
        };
        if c.index_key == c.signing_key || c.data_keys.iter().any(|(_, k)| *k == c.index_key || *k == c.signing_key) { bail!("DATA_KEYS, INDEX_KEY and SIGNING_KEY must all be different"); }
        Ok(c)
    }
}

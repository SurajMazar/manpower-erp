//! Encryption, keyed hashes, tokens and passwords. Only established libraries and standard constructions.
use crate::config::Config;
use aes_gcm::{Aes256Gcm, Nonce, aead::{Aead, KeyInit, Payload}};
use anyhow::{Context, Result, anyhow};
use argon2::{Algorithm, Argon2, Params, Version, password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash}};
use base64::{Engine, engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD}};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

pub fn random<const N: usize>() -> [u8; N] { let mut b = [0u8; N]; rand::fill(&mut b); b }
pub fn token() -> String { URL_SAFE_NO_PAD.encode(random::<32>()) }
pub fn sha256(data: &[u8]) -> Vec<u8> { Sha256::digest(data).to_vec() }

pub fn hmac(key: &[u8; 32], data: &[u8]) -> Result<Vec<u8>> {
    let mut m = <Hmac<Sha256> as hmac::KeyInit>::new_from_slice(key).map_err(|_| anyhow!("bad key length"))?;
    m.update(data);
    Ok(m.finalize().into_bytes().to_vec())
}
pub fn same(a: &[u8], b: &[u8]) -> bool { subtle::ConstantTimeEq::ct_eq(a, b).into() }

/// AES-256-GCM. `context` binds the value to its place, so a ciphertext copied to another row fails to open.
pub fn seal(cfg: &Config, context: &str, plain: &str) -> Result<String> {
    let (id, key) = cfg.data_keys.first().context("no data key")?;
    let nonce = random::<12>();
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| anyhow!("bad key"))?;
    let out = cipher.encrypt(&Nonce::from(nonce), Payload { msg: plain.as_bytes(), aad: context.as_bytes() }).map_err(|_| anyhow!("encryption failed"))?;
    Ok(format!("v1:{id}:{}:{}", STANDARD.encode(nonce), STANDARD.encode(out)))
}
pub fn open(cfg: &Config, context: &str, sealed: &str) -> Result<String> {
    let parts: Vec<&str> = sealed.split(':').collect();
    let ["v1", id, nonce, data] = parts[..] else { return Err(anyhow!("unknown ciphertext format")) };
    let (_, key) = cfg.data_keys.iter().find(|(k, _)| k == id).context("the key for this value is not configured")?;
    let nonce: [u8; 12] = STANDARD.decode(nonce)?.try_into().map_err(|_| anyhow!("bad nonce"))?;
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| anyhow!("bad key"))?;
    let out = cipher.decrypt(&Nonce::from(nonce), Payload { msg: &STANDARD.decode(data)?, aad: context.as_bytes() }).map_err(|_| anyhow!("decryption failed"))?;
    Ok(String::from_utf8(out)?)
}

/// Letters and digits only, upper case, so spacing and case cannot hide a duplicate.
pub fn normal_passport(number: &str) -> String { number.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_uppercase() }
pub fn passport_index(cfg: &Config, number: &str) -> Result<Vec<u8>> { hmac(&cfg.index_key, format!("passport:{}", normal_passport(number)).as_bytes()) }

/// Short-lived signed value: payload.expiry.signature
pub fn sign_link(cfg: &Config, purpose: &str, payload: &str, seconds: i64) -> Result<(String, chrono::DateTime<chrono::Utc>)> {
    let until = chrono::Utc::now() + chrono::Duration::seconds(seconds);
    let body = format!("{}.{}", URL_SAFE_NO_PAD.encode(payload), until.timestamp());
    let sig = hmac(&cfg.signing_key, format!("{purpose}:{body}").as_bytes())?;
    Ok((format!("{body}.{}", URL_SAFE_NO_PAD.encode(sig)), until))
}
pub fn check_link(cfg: &Config, purpose: &str, token: &str) -> Option<String> {
    let (body, sig) = token.rsplit_once('.')?;
    let want = hmac(&cfg.signing_key, format!("{purpose}:{body}").as_bytes()).ok()?;
    if !same(&want, &URL_SAFE_NO_PAD.decode(sig).ok()?) { return None; }
    let (payload, until) = body.split_once('.')?;
    if until.parse::<i64>().ok()? < chrono::Utc::now().timestamp() { return None; }
    String::from_utf8(URL_SAFE_NO_PAD.decode(payload).ok()?).ok()
}

/// Argon2id with 19 MiB, 2 passes: the OWASP baseline.
fn argon() -> Result<Argon2<'static>> { Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::new(19_456, 2, 1, None).map_err(|e| anyhow!("{e}"))?)) }
pub async fn hash_password(password: String) -> Result<String> {
    tokio::task::spawn_blocking(move || Ok(argon()?.hash_password(password.as_bytes()).map_err(|e| anyhow!("{e}"))?.to_string())).await?
}
/// Verifies against a stored hash, or does the same work against nothing so timing does not reveal unknown accounts.
pub async fn verify_password(password: String, hash: Option<String>) -> Result<bool> {
    tokio::task::spawn_blocking(move || {
        let Some(h) = hash else { let _ = argon()?.hash_password(password.as_bytes()); return Ok(false) };
        let parsed = PasswordHash::new(&h).map_err(|e| anyhow!("{e}"))?;
        Ok(argon()?.verify_password(password.as_bytes(), &parsed).is_ok())
    }).await?
}
/// Length over composition rules, plus a screen for the most guessed patterns and the user's own details.
pub fn password_problem(password: &str, email: &str) -> Option<&'static str> {
    let lower = password.to_lowercase();
    if password.chars().count() < 12 { return Some("Use at least 12 characters"); }
    if password.len() > 200 { return Some("Use at most 200 characters"); }
    let common = ["password", "qwerty", "123456", "letmein", "welcome", "nepal123", "admin", "iloveyou", "abc123", "kathmandu"];
    let core: String = lower.chars().filter(|c| c.is_alphabetic()).collect();
    if common.iter().any(|c| lower.starts_with(c) && lower.len() - c.len() < 8) || lower.chars().collect::<std::collections::HashSet<_>>().len() < 5 { return Some("This password is too easy to guess"); }
    if email.split('@').next().is_some_and(|n| n.len() > 3 && core.contains(n)) { return Some("Do not use your email address in the password"); }
    None
}

#[cfg(test)]
pub fn test_config() -> Config {
    Config { production: false, bind: String::new(), public_url: "http://localhost:3200".into(), public_org: "x".into(), database_url: String::new(), system_url: String::new(), owner_url: None, redis_url: String::new(), data_keys: vec![("k2".into(), [2; 32]), ("k1".into(), [1; 32])], index_key: [3; 32], signing_key: [4; 32], storage_dir: "".into(), clamav: None, oidc: None, gmail: None, gmail_api: String::new(), google_token_url: String::new(), captcha: None }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sealed_values_are_bound_to_their_place_and_survive_rotation() {
        let c = test_config();
        let s = seal(&c, "passport:1", "N1234567").unwrap();
        assert!(!s.contains("N1234567") && s.starts_with("v1:k2:"));
        assert_eq!(open(&c, "passport:1", &s).unwrap(), "N1234567");
        assert!(open(&c, "passport:2", &s).is_err());
        let old = Config { data_keys: vec![("k1".into(), [1; 32])], ..c.clone() };
        assert_eq!(open(&c, "x", &seal(&old, "x", "kept").unwrap()).unwrap(), "kept");
    }
    #[test]
    fn passport_index_ignores_spacing_and_case() {
        let c = test_config();
        assert_eq!(passport_index(&c, "n 123-4567").unwrap(), passport_index(&c, "N1234567").unwrap());
        assert_ne!(passport_index(&c, "N1234568").unwrap(), passport_index(&c, "N1234567").unwrap());
    }
    #[test]
    fn links_expire_and_resist_tampering() {
        let c = test_config();
        let (t, _) = sign_link(&c, "file", "abc", 60).unwrap();
        assert_eq!(check_link(&c, "file", &t).as_deref(), Some("abc"));
        assert_eq!(check_link(&c, "export", &t), None, "purpose is part of the signature");
        assert_eq!(check_link(&c, "file", &format!("x{t}")), None);
        assert_eq!(check_link(&c, "file", &sign_link(&c, "file", "abc", -1).unwrap().0), None);
    }
    #[tokio::test]
    async fn passwords() {
        let h = hash_password("correct horse battery".into()).await.unwrap();
        assert!(h.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
        assert!(verify_password("correct horse battery".into(), Some(h.clone())).await.unwrap());
        assert!(!verify_password("wrong".into(), Some(h)).await.unwrap() && !verify_password("x".into(), None).await.unwrap());
        assert!(password_problem("short", "a@b.c").is_some() && password_problem("Password1234", "a@b.c").is_some() && password_problem("aaaaaaaaaaaaaa", "a@b.c").is_some());
        assert!(password_problem("sitaram-blue-88x", "sitaram@x.com").is_some() && password_problem("river stone lamp 42", "a@b.c").is_none());
    }
}

use anyhow::{anyhow, Result};
use argon2::password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use axum::http::{header, HeaderMap};
use rand::RngCore;
use sha2::{Digest, Sha256};

use crate::db::Database;

pub const SESSION_COOKIE_NAME: &str = "rustbooth_session";
const BASE62_ALPHABET: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

#[derive(Debug, Clone)]
pub struct AuthPrincipal {
    pub user_id: String,
    pub username: String,
    pub role: String,
    pub is_device_token: bool,
}

impl AuthPrincipal {
    pub fn is_admin(&self) -> bool {
        !self.is_device_token && self.role == "admin"
    }
}

pub fn hash_password(password: &str) -> Result<String> {
    if password.len() < 4 {
        return Err(anyhow!("Password minimal 4 karakter"));
    }
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    let hash = argon2
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| anyhow!("Gagal hash password: {e}"))?
        .to_string();
    Ok(hash)
}

pub fn verify_password(password: &str, password_hash: &str) -> bool {
    let parsed = match PasswordHash::new(password_hash) {
        Ok(h) => h,
        Err(_) => return false,
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

pub fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn generate_hex_token(num_bytes: usize) -> String {
    let mut buf = vec![0u8; num_bytes];
    OsRng.fill_bytes(&mut buf);
    hex::encode(buf)
}

/// Cryptographically secure Base62 token (e.g., 12 chars ≈ 71.4 bits of entropy).
pub fn generate_base62_token(length: usize) -> String {
    let mut out = String::with_capacity(length);
    let mut byte = [0u8; 1];
    // Rejection sampling to avoid modulo bias (62 * 4 = 248)
    while out.len() < length {
        OsRng.fill_bytes(&mut byte);
        if byte[0] < 248 {
            let idx = (byte[0] % 62) as usize;
            out.push(BASE62_ALPHABET[idx] as char);
        }
    }
    out
}

pub fn extract_cookie_token(headers: &HeaderMap) -> Option<String> {
    let cookie_header = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in cookie_header.split(';') {
        let trimmed = part.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim() == SESSION_COOKIE_NAME {
                let val = v.trim();
                if !val.is_empty() && val.len() <= 256 {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

pub fn extract_bearer_or_device_token(headers: &HeaderMap) -> Option<String> {
    if let Some(auth) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(token) = auth.strip_prefix("Bearer ").or_else(|| auth.strip_prefix("bearer ")) {
            let t = token.trim();
            if !t.is_empty() && t.len() <= 256 {
                return Some(t.to_string());
            }
        }
    }
    if let Some(tok) = headers.get("x-device-token").and_then(|v| v.to_str().ok()) {
        let t = tok.trim();
        if !t.is_empty() && t.len() <= 256 {
            return Some(t.to_string());
        }
    }
    None
}

pub fn authenticate_request(db: &Database, headers: &HeaderMap) -> Option<AuthPrincipal> {
    // 1. Check device/API bearer token first (immune to CSRF)
    if let Some(raw_token) = extract_bearer_or_device_token(headers) {
        let hash = sha256_hex(&raw_token);
        if let Ok(Some(label)) = db.validate_and_touch_device_token(&hash) {
            return Some(AuthPrincipal {
                user_id: format!("device:{label}"),
                username: label,
                role: "operator".to_string(),
                is_device_token: true,
            });
        }
        return None;
    }

    // 2. Check session cookie
    let raw_cookie = extract_cookie_token(headers)?;
    let hash = sha256_hex(&raw_cookie);
    db.validate_auth_session(&hash).ok().flatten().map(|(uid, uname, role)| AuthPrincipal {
        user_id: uid,
        username: uname,
        role,
        is_device_token: false,
    })
}

/// Basic CSRF mitigation for cookie-authenticated mutating requests.
/// Accepts when using device token, or when Origin/Referer matches Host (or absent for non-browser CLI curl).
pub fn passes_csrf_check(headers: &HeaderMap, principal: &AuthPrincipal) -> bool {
    if principal.is_device_token {
        return true;
    }
    let mut allowed_hosts: Vec<String> = Vec::new();
    for hdr in [header::HOST.as_str(), "x-forwarded-host"] {
        if let Some(val) = headers.get(hdr).and_then(|v| v.to_str().ok()) {
            for part in val.split(',') {
                let h = part.trim().to_ascii_lowercase();
                if !h.is_empty() {
                    allowed_hosts.push(h.clone());
                    if let Some((no_port, _)) = h.rsplit_once(':') {
                        if !no_port.contains(']') && !no_port.is_empty() {
                            allowed_hosts.push(no_port.to_string());
                        }
                    }
                }
            }
        }
    }
    if allowed_hosts.is_empty() {
        return true;
    }
    let matches_any = |candidate: &str| {
        let c = strip_scheme(candidate).split('/').next().unwrap_or("").trim().to_ascii_lowercase();
        let c_no_port = c.rsplit_once(':').map(|(h, _)| h).unwrap_or(&c);
        allowed_hosts.iter().any(|h| h == &c || h == c_no_port)
    };
    if let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        if !matches_any(origin) {
            return false;
        }
    } else if let Some(referer) = headers.get(header::REFERER).and_then(|v| v.to_str().ok()) {
        if !matches_any(referer) {
            return false;
        }
    }
    true
}

fn strip_scheme(url: &str) -> &str {
    url.strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url)
}

pub fn build_session_cookie(raw_token: &str, max_age_secs: i64, secure: bool) -> String {
    let mut s = format!(
        "{SESSION_COOKIE_NAME}={raw_token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age_secs}"
    );
    if secure {
        s.push_str("; Secure");
    }
    s
}

pub fn clear_session_cookie(secure: bool) -> String {
    let mut s = format!("{SESSION_COOKIE_NAME}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0");
    if secure {
        s.push_str("; Secure");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_and_tokens() {
        let h = hash_password("secret123").unwrap();
        assert!(verify_password("secret123", &h));
        assert!(!verify_password("wrong", &h));
        let t = generate_base62_token(12);
        assert_eq!(t.len(), 12);
        assert!(t.bytes().all(|b| b.is_ascii_alphanumeric()));
    }
}

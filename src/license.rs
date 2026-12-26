//! License client: keys are issued and checked by the Cloudflare Worker.
//! The app only verifies the server's Ed25519-signed token, so there is no
//! secret in the binary and a self-invented key cannot activate the app.

use crate::dpapi::{dpapi_decrypt, dpapi_encrypt};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use ed25519_dalek::{Signature, Verifier as _, VerifyingKey};
use serde::Deserialize;
use sha2::{Digest as _, Sha256};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const API_BASE: &str = "https://tanka-license.tronglqpk04467.workers.dev";
const GET_KEY_URL: &str = "https://getkey-web-free-yanfeii-9999.vercel.app/";
/// Public key of the license server (safe to ship in the binary).
const ED25519_PUBLIC_KEY_HEX: &str =
    "b46313d77c20b61470dcd06fad216440360f3774c914928d40d054ba2681413e";
/// How long the app may run offline after the last server validation.
const OFFLINE_GRACE_SECS: u64 = 2 * 3600;
const CLOCK_SKEW_SECS: u64 = 300;

#[derive(Debug, Deserialize)]
struct Claims {
    v: u32,
    #[allow(dead_code)]
    license_id: String,
    machine_hash: String,
    iat: u64,
    exp: u64,
}

#[derive(Debug, Deserialize)]
struct ActivateResponse {
    ok: bool,
    token: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ValidateResponse {
    ok: bool,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn machine_guid() -> Option<String> {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Cryptography")
        .ok()?
        .get_value::<String, _>("MachineGuid")
        .ok()
}

/// SHA-256 fingerprint of this machine. Only the hash leaves the PC.
pub fn machine_hash() -> String {
    static CACHE: OnceLock<String> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            let raw = machine_guid().unwrap_or_else(|| {
                format!(
                    "{}-{}",
                    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into()),
                    std::env::var("USERNAME").unwrap_or_else(|_| "USER".into())
                )
            });
            let mut hasher = Sha256::new();
            hasher.update(b"tanka-machine-v1:");
            hasher.update(raw.as_bytes());
            hex_encode(&hasher.finalize())
        })
        .clone()
}

fn verify_token(token: &str) -> Option<Claims> {
    let (payload_b64, sig_b64) = token.split_once('.')?;
    let mut key_bytes = [0u8; 32];
    for i in 0..32 {
        key_bytes[i] =
            u8::from_str_radix(ED25519_PUBLIC_KEY_HEX.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    let verifying_key = VerifyingKey::from_bytes(&key_bytes).ok()?;
    let sig_bytes = URL_SAFE_NO_PAD.decode(sig_b64).ok()?;
    let sig_array: [u8; 64] = sig_bytes.try_into().ok()?;
    // The Worker signs the base64url payload string itself.
    verifying_key
        .verify(payload_b64.as_bytes(), &Signature::from_bytes(&sig_array))
        .ok()?;
    let payload = URL_SAFE_NO_PAD.decode(payload_b64).ok()?;
    let claims: Claims = serde_json::from_slice(&payload).ok()?;
    let now = now_secs();
    if claims.v != 1
        || claims.machine_hash != machine_hash()
        || claims.iat > now + CLOCK_SKEW_SECS
        || claims.exp <= now
    {
        return None;
    }
    Some(claims)
}

fn http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent("Tanka")
        .build()
        .map_err(|e| e.to_string())
}

fn friendly_error(code: &str) -> String {
    match code {
        "invalid_key" => "Key không đúng định dạng. Hãy sao chép nguyên key từ trang Get Key.".into(),
        "invalid_or_used_key" => {
            "Key không tồn tại, đã hết hạn nhận, đã dùng ở máy khác hoặc đã bị thu hồi. Hãy lấy key mới.".into()
        }
        "rate_limited" => "Bạn thử quá nhiều lần. Vui lòng đợi vài phút rồi thử lại.".into(),
        _ => format!("Máy chủ key từ chối yêu cầu ({code})."),
    }
}

/// Activate a key on the server and return the DPAPI-encrypted token to store.
pub fn activate_key(input_key: &str) -> Result<(String, u64), String> {
    let key = input_key.trim().to_lowercase();
    let valid_format = key.strip_prefix("tanka_").is_some_and(|suffix| {
        suffix.len() == 32 && suffix.bytes().all(|b| b.is_ascii_hexdigit())
    });
    if !valid_format {
        return Err(
            "Key không hợp lệ! Hãy bấm Lấy chìa khóa, hoàn thành nhiệm vụ rồi dán nguyên key được cấp."
                .to_string(),
        );
    }

    let resp: ActivateResponse = http_client()?
        .post(format!("{API_BASE}/activate"))
        .json(&serde_json::json!({
            "key": key,
            "machine_hash": machine_hash(),
        }))
        .send()
        .map_err(|_| {
            "Không kết nối được máy chủ key. Kiểm tra mạng rồi thử lại.".to_string()
        })?
        .json()
        .map_err(|_| "Máy chủ key trả dữ liệu không hợp lệ.".to_string())?;

    if !resp.ok {
        return Err(friendly_error(resp.error.as_deref().unwrap_or("unknown")));
    }
    let token = resp
        .token
        .ok_or_else(|| "Máy chủ key không trả token.".to_string())?;
    // Never trust the response blindly: verify the server signature locally.
    let claims = verify_token(&token)
        .ok_or_else(|| "Token máy chủ trả về không hợp lệ.".to_string())?;
    let stored = format!("v2|{}|{}", token, now_secs());
    let encrypted = dpapi_encrypt(&stored)?;
    Ok((encrypted, claims.exp.saturating_sub(now_secs())))
}

struct ValidateCache {
    token: String,
    validated_until: u64,
    last_failed_attempt: u64,
}

fn validate_cache() -> &'static Mutex<ValidateCache> {
    static CACHE: OnceLock<Mutex<ValidateCache>> = OnceLock::new();
    CACHE.get_or_init(|| {
        Mutex::new(ValidateCache {
            token: String::new(),
            validated_until: 0,
            last_failed_attempt: 0,
        })
    })
}

fn validate_online(token: &str) -> bool {
    let now = now_secs();
    {
        let cache = validate_cache().lock().unwrap();
        if cache.token == token && cache.validated_until > now {
            return true;
        }
        // Avoid hammering the network from the per-frame settings UI.
        if cache.token == token && now.saturating_sub(cache.last_failed_attempt) < 60 {
            return false;
        }
    }
    let ok = http_client()
        .and_then(|client| {
            client
                .post(format!("{API_BASE}/validate"))
                .json(&serde_json::json!({
                    "token": token,
                    "machine_hash": machine_hash(),
                }))
                .send()
                .map_err(|e| e.to_string())
        })
        .and_then(|res| res.json::<ValidateResponse>().map_err(|e| e.to_string()))
        .map(|resp| resp.ok)
        .unwrap_or(false);

    let mut cache = validate_cache().lock().unwrap();
    cache.token = token.to_string();
    if ok {
        cache.validated_until = now + OFFLINE_GRACE_SECS;
        cache.last_failed_attempt = 0;
    } else {
        cache.validated_until = 0;
        cache.last_failed_attempt = now;
    }
    ok
}

/// Check the saved (DPAPI-encrypted) server token. Returns remaining seconds.
/// Old-format local licenses are rejected: users must activate a server key.
pub fn check_saved_license(encrypted_license: &str) -> Option<u64> {
    if encrypted_license.is_empty() {
        return None;
    }
    let decrypted = dpapi_decrypt(encrypted_license).ok()?;
    let mut parts = decrypted.split('|');
    if parts.next()? != "v2" {
        return None;
    }
    let token = parts.next()?;
    let last_validated: u64 = parts.next()?.parse().ok()?;
    let claims = verify_token(token)?;
    let now = now_secs();
    // Clock moved backwards: do not let that extend offline use.
    if last_validated > now + CLOCK_SKEW_SECS {
        return None;
    }
    if now.saturating_sub(last_validated) > OFFLINE_GRACE_SECS && !validate_online(token) {
        return None;
    }
    Some(claims.exp.saturating_sub(now))
}

pub fn open_get_key_provider(provider: &str) {
    let url = format!("{GET_KEY_URL}?start={provider}");
    let _ = crate::win_utils::open_uri(&url);
}

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Deserialize)]
struct VersionResponse {
    min_version: Option<String>,
    latest_version: Option<String>,
    discord_url: Option<String>,
    update_note: Option<String>,
    force_update: Option<bool>,
    update_required: Option<bool>,
}

/// Returns Some((min, latest, discord, note)) only when forced update applies.
pub fn check_update_required() -> Option<(String, String, String, String)> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(5))
        .user_agent("Tanka")
        .build()
        .ok()?;
    let resp: VersionResponse = client
        .get(format!("{API_BASE}/version?v={APP_VERSION}"))
        .send()
        .ok()?
        .json()
        .ok()?;
    if resp.force_update == Some(true) && resp.update_required == Some(true) {
        Some((
            resp.min_version.unwrap_or_default(),
            resp.latest_version.unwrap_or_default(),
            resp.discord_url.filter(|u| !u.is_empty()).unwrap_or_else(|| "https://discord.gg/EYa7xjFQ9Q".into()),
            resp.update_note.unwrap_or_default(),
        ))
    } else {
        None
    }
}

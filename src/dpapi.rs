use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::ptr;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB,
};
use windows::Win32::Security::Credentials::{
    CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
    CRED_TYPE_GENERIC,
};
use windows::core::PCWSTR;

const LICENSE_CREDENTIAL_TARGET: &str = "Tanka.Launcher.License";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Account {
    pub user_id: u64,
    pub username: String,
    pub encrypted_cookie: String,
}

#[derive(Serialize, Deserialize, Default)]
pub struct AppConfig {
    pub accounts: Vec<Account>,
    pub last_place_id: String,
    pub last_job_id: String,
    #[serde(default)]
    #[serde(skip_serializing)]
    pub encrypted_license: String,
}

fn config_path() -> PathBuf {
    if let Some(proj_dirs) = ProjectDirs::from("com", "rbx", "MultiLauncher") {
        let dir = proj_dirs.config_dir();
        let _ = fs::create_dir_all(dir);
        return dir.join("accounts.json");
    }
    PathBuf::from("accounts.json")
}

pub fn load_config() -> AppConfig {
    let path = config_path();
    if let Ok(data) = fs::read_to_string(path) {
        if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&data) {
            if cfg.encrypted_license.is_empty() {
                cfg.encrypted_license = load_license_credential().unwrap_or_default();
            } else {
                // Migrate older releases that kept the encrypted license in accounts.json.
                if save_license_credential(&cfg.encrypted_license).is_ok() {
                    let _ = save_config(&cfg);
                }
            }
            return cfg;
        }
    }
    AppConfig {
        encrypted_license: load_license_credential().unwrap_or_default(),
        ..AppConfig::default()
    }
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    if !cfg.encrypted_license.is_empty() {
        save_license_credential(&cfg.encrypted_license)?;
    }
    let path = config_path();
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

fn save_license_credential(value: &str) -> Result<(), String> {
    let target: Vec<u16> = LICENSE_CREDENTIAL_TARGET.encode_utf16().chain(Some(0)).collect();
    let username: Vec<u16> = "TANKA".encode_utf16().chain(Some(0)).collect();
    let mut blob = value.as_bytes().to_vec();
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: windows::core::PWSTR(target.as_ptr() as *mut u16),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: windows::core::PWSTR(username.as_ptr() as *mut u16),
        ..Default::default()
    };
    unsafe { CredWriteW(&credential, 0) }.map_err(|e| format!("Could not save license to Windows Credential Manager: {e}"))
}

fn load_license_credential() -> Option<String> {
    let target: Vec<u16> = LICENSE_CREDENTIAL_TARGET.encode_utf16().chain(Some(0)).collect();
    let mut credential: *mut CREDENTIALW = std::ptr::null_mut();
    unsafe { CredReadW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, 0, &mut credential) }.ok()?;
    if credential.is_null() {
        return None;
    }
    let value = unsafe {
        let entry = &*credential;
        let bytes = std::slice::from_raw_parts(entry.CredentialBlob, entry.CredentialBlobSize as usize);
        String::from_utf8(bytes.to_vec()).ok()
    };
    unsafe { CredFree(credential as *const std::ffi::c_void) };
    value
}

pub fn dpapi_encrypt(plaintext: &str) -> Result<String, String> {
    let mut data = plaintext.as_bytes().to_vec();
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_mut_ptr(),
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();

    unsafe {
        CryptProtectData(&in_blob, None, None, None, None, 0, &mut out_blob)
            .map_err(|e| format!("DPAPI Encrypt failed: {}", e))?;

        let encrypted_slice =
            std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let encoded = BASE64.encode(encrypted_slice);
        let _ = LocalFree(HLOCAL(out_blob.pbData as _));
        Ok(encoded)
    }
}

pub fn dpapi_decrypt(encoded: &str) -> Result<String, String> {
    let mut encrypted = BASE64.decode(encoded).map_err(|e| e.to_string())?;
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: encrypted.len() as u32,
        pbData: encrypted.as_mut_ptr(),
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();

    unsafe {
        CryptUnprotectData(&in_blob, Some(ptr::null_mut()), None, None, None, 0, &mut out_blob)
            .map_err(|e| format!("DPAPI Decrypt failed: {}", e))?;

        let decrypted_slice =
            std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let result = String::from_utf8_lossy(decrypted_slice).to_string();
        let _ = LocalFree(HLOCAL(out_blob.pbData as _));
        Ok(result)
    }
}

use rand::Rng;
use reqwest::blocking::Client;
use reqwest::header::{CONTENT_TYPE, COOKIE, HeaderMap, HeaderValue, REFERER};
use serde::Deserialize;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Deserialize)]
pub struct RobloxUser {
    pub id: u64,
    pub name: String,
}

fn build_client() -> Result<Client, String> {
    build_client_with_proxy(None)
}

fn build_client_with_proxy(proxy: Option<&str>) -> Result<Client, String> {
    let mut builder = Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
        .timeout(Duration::from_secs(20));
    builder = match proxy {
        Some(p) => builder.proxy(reqwest::Proxy::all(p).map_err(|e| e.to_string())?),
        None => builder,
    };
    builder.build().map_err(|e| e.to_string())
}

/// Lấy thông tin User từ cookie .ROBLOSECURITY
pub fn fetch_authenticated_user(cookie: &str, proxy: Option<&str>) -> Result<RobloxUser, String> {
    let client = build_client_with_proxy(proxy)?;
    let res = client
        .get("https://users.roblox.com/v1/users/authenticated")
        .header(COOKIE, format!(".ROBLOSECURITY={}", cookie))
        .send()
        .map_err(|e| e.to_string())?;

    if !res.status().is_success() {
        return Err(format!("Cookie không hợp lệ (HTTP {})", res.status()));
    }
    res.json::<RobloxUser>().map_err(|e| e.to_string())
}

/// Lấy rbx-authentication-ticket với cơ chế tự động xử lý x-csrf-token khi gặp 403
pub fn fetch_auth_ticket(cookie: &str) -> Result<String, String> {
    let client = build_client()?;
    let url = "https://auth.roblox.com/v1/authentication-ticket";

    let mut headers = HeaderMap::new();
    headers.insert(
        COOKIE,
        HeaderValue::from_str(&format!(".ROBLOSECURITY={}", cookie)).map_err(|e| e.to_string())?,
    );
    headers.insert(REFERER, HeaderValue::from_static("https://www.roblox.com/"));
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

    let res = client
        .post(url)
        .headers(headers.clone())
        .body("")
        .send()
        .map_err(|e| e.to_string())?;

    let final_res = if res.status().as_u16() == 403 {
        let csrf = res
            .headers()
            .get("x-csrf-token")
            .and_then(|v| v.to_str().ok())
            .ok_or("Không tìm thấy x-csrf-token trong phản hồi 403")?
            .to_string();

        headers.insert(
            "x-csrf-token",
            HeaderValue::from_str(&csrf).map_err(|e| e.to_string())?,
        );

        client
            .post(url)
            .headers(headers)
            .body("")
            .send()
            .map_err(|e| e.to_string())?
    } else {
        res
    };

    if !final_res.status().is_success() {
        return Err("Phiên đăng nhập đã hết hạn hoặc không còn hợp lệ (401). Tài khoản vẫn được giữ, vui lòng đăng nhập lại để tiếp tục.".to_string());
    }

    final_res
        .headers()
        .get("rbx-authentication-ticket")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
        .ok_or_else(|| "Không tìm thấy header rbx-authentication-ticket".to_string())
}

/// Tạo URI roblox-player: và khởi chạy client
pub fn launch_roblox(cookie: &str, place_id: &str, job_id: &str) -> Result<(), String> {
    let ticket = fetch_auth_ticket(cookie)?;
    let timestamp_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let browser_tracker_id: u64 = rand::thread_rng().gen_range(10_000_000_000..99_999_999_999);

    let job = job_id.trim();
    let job = job.split("jobId=").nth(1).map(|v| v.split('&').next().unwrap_or(v)).unwrap_or(job);
    let job = if job.starts_with("http") { "" } else { job };
    let place_launcher_url = if job.is_empty() {
        format!(
            "https://assetgame.roblox.com/game/PlaceLauncher.ashx?request=RequestGame&placeId={}&isPlayTogetherGame=false",
            place_id.trim()
        )
    } else {
        format!(
            "https://assetgame.roblox.com/game/PlaceLauncher.ashx?request=RequestGameJob&placeId={}&gameId={}&isPlayTogetherGame=false",
            place_id.trim(),
            job
        )
    };

    let encoded_launcher = urlencoding::encode(&place_launcher_url);
    let uri = format!(
        "roblox-player:1+launchmode:play+gameinfo:{}+launchtime:{}+placelauncherurl:{}+browsertrackerid:{}+robloxLocale:en_us+gameLocale:en_us",
        ticket, timestamp_ms, encoded_launcher, browser_tracker_id
    );

    if crate::win_utils::open_uri(&uri).is_ok() {
        return Ok(());
    }
    // Fallback: mở thẳng RobloxPlayerBeta.exe mới nhất
    let local = std::env::var("LOCALAPPDATA").map_err(|e| e.to_string())?;
    let versions = std::path::Path::new(&local).join("Roblox").join("Versions");
    let mut exes: Vec<_> = std::fs::read_dir(&versions)
        .map_err(|e| format!("Không tìm thấy Roblox: {}", e))?
        .flatten()
        .map(|e| e.path().join("RobloxPlayerBeta.exe"))
        .filter(|p| p.is_file())
        .collect();
    exes.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    let exe = exes.pop().ok_or("Không tìm thấy RobloxPlayerBeta.exe")?;
    std::process::Command::new(exe)
        .args(["--play", "-a", "https://www.roblox.com/Login/Negotiate.ashx", "-t", &ticket, "-j", &place_launcher_url])
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Không mở được Roblox: {}", e))
}

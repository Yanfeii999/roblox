use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AiProfile {
    pub name: String,
    pub base_url: String,
    pub model: String,
    pub encrypted_api_key: String,
    #[serde(default)]
    pub account_id: String,
}

fn profiles_path() -> std::path::PathBuf {
    let dir = crate::app_data::theme_dir();
    let _ = std::fs::create_dir_all(&dir);
    dir.join("ai_profiles.json")
}

pub fn load_profiles() -> Vec<AiProfile> {
    std::fs::read(profiles_path()).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

pub fn save_profiles(profiles: &[AiProfile]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(profiles).map_err(|e| e.to_string())?;
    std::fs::write(profiles_path(), bytes).map_err(|e| e.to_string())
}

pub fn decrypt_profile_key(profile: &AiProfile) -> Result<String, String> {
    crate::dpapi::dpapi_decrypt(&profile.encrypted_api_key)
}

pub fn list_models(cfg: &AiConfig) -> Result<Vec<String>, String> {
    let client = Client::builder().timeout(Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
    let endpoint = cfg.base_url.trim();
    let response = if endpoint.contains("api.cloudflare.com") {
        if cfg.account_id.trim().is_empty() { return Err("Cloudflare cần Account ID.".to_string()); }
        let url = format!("https://api.cloudflare.com/client/v4/accounts/{}/ai/models/search", cfg.account_id.trim());
        client.get(url).query(&[("task", "Text Generation"), ("per_page", "100")]).bearer_auth(cfg.api_key.trim()).send()
    } else if endpoint.contains("api.anthropic.com") {
        client.get("https://api.anthropic.com/v1/models").header("x-api-key", cfg.api_key.trim())
            .header("anthropic-version", "2023-06-01").send()
    } else if endpoint.contains("generativelanguage.googleapis.com") {
        client.get("https://generativelanguage.googleapis.com/v1beta/models").query(&[("key", cfg.api_key.trim())]).send()
    } else {
        let clean = endpoint.split('?').next().unwrap_or(endpoint).trim_end_matches('/');
        let base = clean.strip_suffix("/chat/completions").unwrap_or(clean);
        client.get(format!("{}/models", base.trim_end_matches('/'))).bearer_auth(cfg.api_key.trim()).send()
    }.map_err(|e| format!("Không tải được danh sách model: {e}"))?;
    if !response.status().is_success() { return Err(format!("Provider trả HTTP {} khi lấy danh sách model.", response.status())); }
    let json: serde_json::Value = response.json().map_err(|e| format!("Phản hồi model không hợp lệ: {e}"))?;
    let mut models: Vec<String> = if endpoint.contains("api.cloudflare.com") {
        json["result"].as_array().into_iter().flatten().filter_map(|v| {
            v["name"].as_str().or_else(|| v["id"].as_str()).or_else(|| v["model"].as_str()).map(str::to_owned)
        }).filter(|name| name.starts_with("@cf/")).collect()
    } else if endpoint.contains("api.anthropic.com") {
        json["data"].as_array().into_iter().flatten().filter_map(|v| v["id"].as_str().map(str::to_owned)).collect()
    } else if endpoint.contains("generativelanguage.googleapis.com") {
        json["models"].as_array().into_iter().flatten()
            .filter(|v| v["supportedGenerationMethods"].as_array().map_or(true, |methods| methods.iter().any(|m| m.as_str() == Some("generateContent"))))
            .filter_map(|v| v["name"].as_str().map(|s| s.strip_prefix("models/").unwrap_or(s).to_owned())).collect()
    } else {
        json["data"].as_array().into_iter().flatten().filter_map(|v| v["id"].as_str().map(str::to_owned)).collect()
    };
    models.sort();
    models.dedup();
    if models.is_empty() { return Err("Provider không trả model nào khả dụng cho key này.".to_string()); }
    Ok(models)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Clone, Debug)]
pub struct AiConfig {
    pub api_key: String,
    pub account_id: String,
    pub base_url: String,
    pub model: String,
    pub mcp_enabled: bool,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            account_id: String::new(),
            base_url: "https://api.openai.com/v1/chat/completions".to_string(),
            model: "gpt-6.2-sol".to_string(),
            mcp_enabled: true,
        }
    }
}

pub fn send_chat(
    cfg: &AiConfig,
    history: &[ChatMessage],
    mcp_context: Option<&str>,
) -> Result<String, String> {
    if cfg.api_key.trim().is_empty() {
        return Err("Chưa nhập API Key.".to_string());
    }

    let client = Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("Lỗi HTTP client: {}", e))?;

    let mut messages = Vec::new();
    if cfg.mcp_enabled {
        let ctx = mcp_context.unwrap_or("Không có dữ liệu MCP.");
        messages.push(serde_json::json!({
            "role": "system",
            "content": format!("Bạn là trợ lý AI tích hợp trong Roblox Multi-Account Launcher (hỗ trợ MCP). Ngữ cảnh hệ thống hiện tại:\n{}", ctx)
        }));
    }
    for m in history {
        messages.push(serde_json::json!({
            "role": m.role,
            "content": m.content
        }));
    }

    let body = serde_json::json!({
        "model": cfg.model.trim(),
        "messages": messages,
    });

    let resp = if cfg.base_url.contains("api.anthropic.com") {
        let messages: Vec<serde_json::Value> = history.iter().map(|m| serde_json::json!({"role": m.role, "content": m.content})).collect();
        let system = cfg.mcp_enabled.then(|| format!("Bạn là trợ lý AI tích hợp trong Tanka. Ngữ cảnh hiện tại: {}", mcp_context.unwrap_or("Không có dữ liệu MCP.")));
        let mut payload = serde_json::json!({"model": cfg.model.trim(), "max_tokens": 2048, "messages": messages});
        if let Some(system) = system { payload["system"] = serde_json::Value::String(system); }
        client.post(cfg.base_url.trim()).header("x-api-key", cfg.api_key.trim()).header("anthropic-version", "2023-06-01").json(&payload).send()
    } else {
        let url = cfg.base_url.replace("{account_id}", cfg.account_id.trim());
        client.post(url).bearer_auth(cfg.api_key.trim()).json(&body).send()
    }.map_err(|e| format!("Lỗi kết nối API: {}", e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().unwrap_or_default();
        return Err(format!("API trả về lỗi {}: {}", status, text));
    }

    let json: serde_json::Value = resp
        .json()
        .map_err(|e| format!("Lỗi đọc JSON từ API: {}", e))?;

    if cfg.base_url.contains("api.anthropic.com") {
        return json["content"].as_array().and_then(|items| items.iter().find_map(|item| item["text"].as_str()))
            .map(|text| text.trim().to_string()).ok_or_else(|| "Claude không trả nội dung hợp lệ.".to_string());
    }
    json["choices"][0]["message"]["content"]
        .as_str()
        .map(|s| s.replace("**", "").trim().to_string())
        .ok_or_else(|| "API không trả về nội dung hợp lệ.".to_string())
}

/// Checks a key against the provider's model-list endpoint and reports token-rate headers
/// only when the provider actually supplies them. This avoids claiming a fake account quota.
pub fn check_api_key(cfg: &AiConfig) -> Result<String, String> {
    if cfg.api_key.trim().is_empty() {
        return Err("Chưa nhập API Key.".to_string());
    }
    let endpoint = cfg.base_url.trim();
    if endpoint.contains("api.cloudflare.com") {
        if cfg.account_id.trim().is_empty() { return Err("Cloudflare cần Account ID.".to_string()); }
        let client = Client::builder().timeout(Duration::from_secs(15)).build().map_err(|e| e.to_string())?;
        let url = format!("https://api.cloudflare.com/client/v4/accounts/{}/ai/models/search", cfg.account_id.trim());
        let response = client.get(url).query(&[("task", "Text Generation"), ("per_page", "100")])
            .bearer_auth(cfg.api_key.trim()).send().map_err(|e| format!("Lỗi kết nối: {e}"))?;
        if !response.status().is_success() { return Err(format!("Cloudflare trả HTTP {}. Kiểm tra Account ID và quyền Workers AI Read.", response.status())); }
        return Ok("Cloudflare API token và Account ID hợp lệ. Workers AI usage tính bằng Neurons; API này không trả % quota còn lại.".to_string());
    }
    if endpoint.contains("api.anthropic.com") {
        let client = Client::builder().timeout(Duration::from_secs(15)).build().map_err(|e| e.to_string())?;
        let response = client.get("https://api.anthropic.com/v1/models").header("x-api-key", cfg.api_key.trim())
            .header("anthropic-version", "2023-06-01").send().map_err(|e| format!("Lỗi kết nối: {e}"))?;
        if !response.status().is_success() { return Err(format!("Key/provider trả về HTTP {}.", response.status())); }
        return Ok("Claude API key hợp lệ. Anthropic hiển thị usage trong Console; endpoint này không trả % quota tài khoản.".to_string());
    }
    if endpoint.contains("generativelanguage.googleapis.com") {
        let client = Client::builder().timeout(Duration::from_secs(15)).build().map_err(|e| e.to_string())?;
        let response = client.get("https://generativelanguage.googleapis.com/v1beta/models").query(&[("key", cfg.api_key.trim())])
            .send().map_err(|e| format!("Lỗi kết nối: {e}"))?;
        if !response.status().is_success() { return Err(format!("Key/provider trả về HTTP {}.", response.status())); }
        return Ok("Gemini API key hợp lệ. Quota theo model được hiển thị trong AI Studio; endpoint này không trả % quota tài khoản.".to_string());
    }
    let models_url = endpoint
        .split('?').next().unwrap_or(endpoint)
        .trim_end_matches('/')
        .strip_suffix("/chat/completions")
        .map(|base| format!("{}/models", base.trim_end_matches('/')))
        .unwrap_or_else(|| format!("{}/models", endpoint.trim_end_matches('/')));
    let client = Client::builder().timeout(Duration::from_secs(15)).build().map_err(|e| e.to_string())?;
    let response = client.get(models_url).bearer_auth(cfg.api_key.trim()).send().map_err(|e| format!("Lỗi kết nối: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("Key/provider trả về HTTP {}.", response.status()));
    }
    let headers = response.headers();
    let remaining = headers.get("x-ratelimit-remaining-tokens").and_then(|v| v.to_str().ok()).and_then(|s| s.parse::<f64>().ok());
    let limit = headers.get("x-ratelimit-limit-tokens").and_then(|v| v.to_str().ok()).and_then(|s| s.parse::<f64>().ok());
    match (remaining, limit) {
        (Some(remaining), Some(limit)) if limit > 0.0 => {
            let pct = (remaining / limit * 100.0).clamp(0.0, 100.0).round() as u8;
            Ok(format!("API key hợp lệ · giới hạn tốc độ token hiện tại còn {pct}% (không phải số dư quota tài khoản)."))
        }
        _ => Ok("API key hợp lệ. Nhà cung cấp không gửi thông tin quota/token trong API này.".to_string()),
    }
}

/// MCP stdio host embedded in the launcher binary. MCP clients launch this same EXE
/// with `--mcp-server`; no Python runtime, sidecar server, or extracted script is needed.
pub fn run_embedded_mcp() {
    use std::io::{BufRead, Write};

    let _ = crate::app_data::initialize();
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut output = stdout.lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(request) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
        let id = request.get("id").cloned();
        let method = request.get("method").and_then(|v| v.as_str()).unwrap_or_default();
        let Some(id) = id else { continue };
        let result = match method {
            "initialize" => serde_json::json!({
                "protocolVersion": request["params"]["protocolVersion"].as_str().unwrap_or("2025-03-26"),
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "tanka-launcher", "version": env!("CARGO_PKG_VERSION")}
            }),
            "ping" => serde_json::json!({}),
            "tools/list" => serde_json::json!({"tools": [
                {"name":"get_launcher_status","description":"Get Tanka launcher status and resource counts.","inputSchema":{"type":"object","properties":{}}},
                {"name":"list_accounts","description":"List Roblox usernames saved in Tanka. Never returns cookies or credentials.","inputSchema":{"type":"object","properties":{}}},
                {"name":"list_themes","description":"List theme image files available in Tanka.","inputSchema":{"type":"object","properties":{}}},
                {"name":"list_music","description":"List music tracks in Tanka's playlist.","inputSchema":{"type":"object","properties":{}}}
            ]}),
            "tools/call" => {
                let tool = request["params"]["name"].as_str().unwrap_or_default();
                match embedded_mcp_tool(tool) {
                    Ok(text) => serde_json::json!({"content":[{"type":"text","text":text}],"isError":false}),
                    Err(error) => serde_json::json!({"content":[{"type":"text","text":error}],"isError":true}),
                }
            }
            _ => {
                let error = serde_json::json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}});
                if writeln!(output, "{error}").is_err() || output.flush().is_err() { break; }
                continue;
            }
        };
        let response = serde_json::json!({"jsonrpc":"2.0","id":id,"result":result});
        if writeln!(output, "{response}").is_err() || output.flush().is_err() { break; }
    }
}

pub fn probe_embedded_mcp() -> Result<Vec<String>, String> {
    use std::io::{BufRead, BufReader, Write};
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut child = Command::new(exe).arg("--mcp-server").stdin(Stdio::piped()).stdout(Stdio::piped())
        .stderr(Stdio::null()).creation_flags(0x0800_0000).spawn().map_err(|e| format!("Không khởi chạy MCP nhúng: {e}"))?;
    let result = (|| {
        let mut stdin = child.stdin.take().ok_or_else(|| "Không mở được MCP stdin".to_string())?;
        let mut stdout = BufReader::new(child.stdout.take().ok_or_else(|| "Không mở được MCP stdout".to_string())?);
        stdin.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-03-26\",\"capabilities\":{},\"clientInfo\":{\"name\":\"Tanka\",\"version\":\"1\"}}}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\",\"params\":{}}\n")
            .and_then(|_| stdin.flush()).map_err(|e| format!("Không gửi MCP handshake: {e}"))?;
        let mut line = String::new();
        stdout.read_line(&mut line).map_err(|e| e.to_string())?;
        let mut line = String::new();
        stdout.read_line(&mut line).map_err(|e| e.to_string())?;
        let response: serde_json::Value = serde_json::from_str(&line).map_err(|e| format!("MCP handshake không hợp lệ: {e}"))?;
        response["result"]["tools"].as_array().map(|tools| tools.iter().filter_map(|tool| tool["name"].as_str().map(str::to_owned)).collect())
            .ok_or_else(|| "MCP không trả danh sách tools.".to_string())
    })();
    let _ = child.kill();
    let _ = child.wait();
    result
}

fn embedded_mcp_tool(name: &str) -> Result<String, String> {
    let config = crate::dpapi::load_config();
    let music = std::fs::read(crate::app_data::music_dir().join("playlist.json"))
        .ok().and_then(|data| serde_json::from_slice::<serde_json::Value>(&data).ok())
        .and_then(|value| value.as_array().cloned()).unwrap_or_default();
    let themes = std::fs::read_dir(crate::app_data::theme_dir()).ok().into_iter().flatten()
        .flatten().filter_map(|entry| {
            let path = entry.path();
            path.is_file().then(|| path.file_name().map(|n| n.to_string_lossy().into_owned())).flatten()
        }).filter(|name| ["png", "jpg", "jpeg", "bmp", "gif", "mp4"].iter().any(|ext| name.to_lowercase().ends_with(&format!(".{ext}"))))
        .collect::<Vec<_>>();
    let result = match name {
        "get_launcher_status" => serde_json::json!({"status":"ready","accounts":config.accounts.len(),"themes":themes.len(),"music_tracks":music.len()}),
        "list_accounts" => serde_json::json!({"usernames":config.accounts.iter().map(|a| a.username.as_str()).collect::<Vec<_>>()}),
        "list_themes" => serde_json::json!({"themes":themes}),
        "list_music" => serde_json::json!({"tracks":music.iter().map(|track| track["title"].as_str().unwrap_or("(untitled)")).collect::<Vec<_>>()}),
        _ => return Err(format!("Unknown Tanka MCP tool: {name}")),
    };
    serde_json::to_string_pretty(&result).map_err(|e| e.to_string())
}

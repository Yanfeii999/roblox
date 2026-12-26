//! Fresh, verifiable web sources for the in-app AI.
//!
//! Uses Tavily Search in keyless mode (header `X-Tavily-Access-Mode: keyless`),
//! so no extra API key and no cost to the user. Keyless mode is rate limited;
//! on any failure this returns an empty list and the caller must tell the
//! model that no verified source was found instead of letting it invent one.
//!
//! Freshness: search the last week first; if that yields fewer than 3
//! sources, widen to the last month. Every source carries its published
//! date (when Tavily detects one) and URL so the answer can cite it.

use serde_json::{json, Value};
use std::collections::HashSet;
use std::time::Duration;

pub struct WebSource {
    pub title: String,
    pub url: String,
    pub published_date: String,
    pub content: String,
}

/// Greetings / small talk do not need a web search.
pub fn needs_web_search(prompt: &str) -> bool {
    let p = prompt.trim().to_lowercase();
    if p.chars().count() < 4 {
        return false;
    }
    let small_talk = [
        "chào", "xin chào", "hello", "hi", "hey", "cảm ơn", "thank", "ok", "oke",
        "tạm biệt", "bye",
    ];
    !small_talk.iter().any(|w| p == *w || p.starts_with(&format!("{w} ")))
}

fn fetch(query: &str, time_range: &str) -> Vec<WebSource> {
    let client = match reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
    {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    let body = json!({
        "query": query,
        "search_depth": "basic",
        "topic": "general",
        "time_range": time_range,
        "max_results": 8,
        "include_published_date": true,
        "include_answer": false,
    });
    let resp = client
        .post("https://api.tavily.com/search")
        .header("X-Tavily-Access-Mode", "keyless")
        .json(&body)
        .send();
    let resp = match resp {
        Ok(r) if r.status().is_success() => r,
        _ => return Vec::new(),
    };
    let data: Value = match resp.json() {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    if let Some(results) = data.get("results").and_then(|r| r.as_array()) {
        for item in results {
            let url = item.get("url").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            if url.is_empty() || !seen.insert(url.clone()) {
                continue;
            }
            let title = item.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            let published_date = item
                .get("published_date")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let content: String = item
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .chars()
                .take(500)
                .collect();
            if title.is_empty() && content.is_empty() {
                continue;
            }
            out.push(WebSource { title, url, published_date, content });
            if out.len() >= 6 {
                break;
            }
        }
    }
    out
}

/// Search fresh sources for `query`: last week first, then last month.
pub fn search_fresh_sources(query: &str) -> Vec<WebSource> {
    let week = fetch(query, "week");
    if week.len() >= 3 {
        return week;
    }
    let month = fetch(query, "month");
    if month.len() > week.len() {
        month
    } else {
        week
    }
}

/// Render sources as a grounding block for the model, or an explicit
/// "no verified source" instruction when the search found nothing.
pub fn grounding_block(sources: &[WebSource], vi: bool) -> String {
    if sources.is_empty() {
        return if vi {
            "KHÔNG tìm được nguồn ngoài mới đã kiểm chứng cho câu hỏi này. \
             Phải nói rõ chưa có nguồn kiểm chứng, không bịa thông tin, \
             không bịa link hay ngày tháng."
                .to_string()
        } else {
            "NO fresh verified external source was found for this question. \
             Say clearly that there is no verified source yet; do not invent \
             facts, links, or dates."
                .to_string()
        };
    }
    let mut block = if vi {
        String::from(
            "Nguồn ngoài mới nhất đã tìm được (chỉ trả lời dựa trên các nguồn này, \
             trích dẫn link kèm ngày đăng của nguồn đã dùng, nguồn nào không có ngày \
             thì ghi rõ chưa rõ ngày; thông tin nào nguồn không nói thì nói chưa chắc):\n",
        )
    } else {
        String::from(
            "Fresh external sources found (answer only from these sources, cite the \
             link and published date of each source you use, say the date is unknown \
             when a source has none, and say you are unsure about anything the \
             sources do not state):\n",
        )
    };
    for (i, s) in sources.iter().enumerate() {
        let date = if s.published_date.is_empty() {
            if vi { "chưa rõ ngày" } else { "date unknown" }
        } else {
            s.published_date.as_str()
        };
        block.push_str(&format!(
            "[{}] {} | {} | {}\n{}\n",
            i + 1,
            s.title,
            date,
            s.url,
            s.content
        ));
    }
    block
}

use anyhow::{Result, anyhow};
use serde::Deserialize;
use serde_json::json;

use super::config::{ApiKind, ModelEndpoint};

const LOCAL_TIMEOUT_SECS: u64 = 600;
// A full draft can take minutes to generate without streaming
const ONLINE_TIMEOUT_SECS: u64 = 300;
const ANTHROPIC_MAX_TOKENS: u32 = 16_000;

#[derive(Debug, Clone)]
pub struct ChatCompletion {
    pub content: String,
    pub backend_label: String,
}

#[derive(Debug, Deserialize)]
struct ChatResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Debug, Deserialize)]
struct ChatChoice {
    message: ChatMessage,
}

#[derive(Debug, Deserialize)]
struct ChatMessage {
    content: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GeminiResponse {
    candidates: Vec<GeminiCandidate>,
}

#[derive(Debug, Deserialize)]
struct GeminiCandidate {
    content: GeminiContent,
}

#[derive(Debug, Deserialize)]
struct GeminiContent {
    parts: Vec<GeminiPart>,
}

#[derive(Debug, Deserialize)]
struct GeminiPart {
    text: Option<String>,
}

fn http_client() -> &'static reqwest::Client {
    use std::sync::OnceLock;
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(ONLINE_TIMEOUT_SECS))
            .build()
            .expect("reqwest client")
    })
}

/// True only when the host is this machine. Uses the same URL parser that makes the request.
pub(crate) fn is_local_base(base_url: &str) -> bool {
    let url = if base_url.contains("://") {
        base_url.to_string()
    } else {
        format!("http://{}", base_url)
    };
    reqwest::Url::parse(&url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .is_some_and(|host| {
            host == "localhost"
                || host
                    .trim_matches(['[', ']'])
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback())
        })
}

/// Client for local URLs: a proxy or redirect could carry the prompt off this machine.
fn loopback_client() -> &'static reqwest::Client {
    use std::sync::OnceLock;
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("reqwest client")
    })
}

fn client_for(base_url: &str) -> &'static reqwest::Client {
    if is_local_base(base_url) {
        loopback_client()
    } else {
        http_client()
    }
}

fn resolve_api_key(endpoint: &ModelEndpoint) -> Result<Option<String>> {
    let api_key = endpoint
        .api_key_env
        .as_ref()
        .and_then(|var| std::env::var(var).ok())
        .filter(|s| !s.is_empty());

    if endpoint.api_key_env.is_some() && api_key.is_none() {
        return Err(anyhow!(
            "API key env '{}' is not set for model '{}'",
            endpoint.api_key_env.as_deref().unwrap_or("?"),
            endpoint.id
        ));
    }
    Ok(api_key)
}

pub async fn chat_completion(
    endpoint: &ModelEndpoint,
    user_prompt: &str,
) -> Result<ChatCompletion> {
    match endpoint.api {
        ApiKind::OpenAi => openai_chat_completion(endpoint, user_prompt).await,
        ApiKind::Gemini => gemini_generate_content(endpoint, user_prompt).await,
        ApiKind::Anthropic => anthropic_messages(endpoint, user_prompt).await,
    }
}

async fn openai_chat_completion(
    endpoint: &ModelEndpoint,
    user_prompt: &str,
) -> Result<ChatCompletion> {
    let url = format!(
        "{}/chat/completions",
        endpoint.base_url.trim_end_matches('/')
    );
    let api_key = resolve_api_key(endpoint)?;

    let body = json!({
        "model": endpoint.model,
        "messages": [{"role": "user", "content": user_prompt}],
        "stream": false
    });

    let timeout = request_timeout(&endpoint.base_url);
    let mut req = client_for(&endpoint.base_url)
        .post(&url)
        .timeout(timeout)
        .header("Content-Type", "application/json")
        .json(&body);

    if let Some(key) = api_key {
        req = req.header("Authorization", format!("Bearer {}", key));
    }

    let raw = send_and_read(endpoint, req).await?;
    let parsed: ChatResponse = serde_json::from_str(&raw).map_err(|e| {
        anyhow!(
            "parse JSON from {}: {} — body: {}",
            endpoint.id,
            e,
            truncate(&raw, 120)
        )
    })?;

    let content = parsed
        .choices
        .into_iter()
        .next()
        .and_then(|c| c.message.content)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| anyhow!("{} returned empty completion", endpoint.id))?;

    Ok(ChatCompletion {
        content,
        backend_label: format!("{} ({})", endpoint.id, endpoint.model),
    })
}

async fn gemini_generate_content(
    endpoint: &ModelEndpoint,
    user_prompt: &str,
) -> Result<ChatCompletion> {
    let api_key = resolve_api_key(endpoint)?;
    let key = api_key.ok_or_else(|| {
        anyhow!(
            "Gemini endpoint '{}' requires api_key_env (e.g. GEMINI_API_KEY)",
            endpoint.id
        )
    })?;

    let url = format!(
        "{}/models/{}:generateContent",
        endpoint.base_url.trim_end_matches('/'),
        endpoint.model
    );

    let body = json!({
        "contents": [{
            "parts": [{"text": user_prompt}]
        }]
    });

    let timeout = request_timeout(&endpoint.base_url);
    let req = client_for(&endpoint.base_url)
        .post(&url)
        .timeout(timeout)
        .header("Content-Type", "application/json")
        .header("x-goog-api-key", key)
        .json(&body);

    let raw = send_and_read(endpoint, req).await?;
    let parsed: GeminiResponse = serde_json::from_str(&raw).map_err(|e| {
        anyhow!(
            "parse Gemini JSON from {}: {} — body: {}",
            endpoint.id,
            e,
            truncate(&raw, 120)
        )
    })?;

    let content = parsed
        .candidates
        .into_iter()
        .next()
        .and_then(|c| c.content.parts.into_iter().next())
        .and_then(|p| p.text)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| anyhow!("{} returned empty Gemini completion", endpoint.id))?;

    Ok(ChatCompletion {
        content,
        backend_label: format!("{} ({}, gemini)", endpoint.id, endpoint.model),
    })
}

async fn anthropic_messages(endpoint: &ModelEndpoint, user_prompt: &str) -> Result<ChatCompletion> {
    let key = resolve_api_key(endpoint)?.ok_or_else(|| {
        anyhow!(
            "Anthropic endpoint '{}' requires api_key_env (e.g. ANTHROPIC_API_KEY)",
            endpoint.id
        )
    })?;
    let url = format!("{}/messages", endpoint.base_url.trim_end_matches('/'));
    let body = json!({
        "model": endpoint.model,
        "max_tokens": ANTHROPIC_MAX_TOKENS,
        "messages": [{"role": "user", "content": user_prompt}]
    });

    let req = client_for(&endpoint.base_url)
        .post(&url)
        .timeout(request_timeout(&endpoint.base_url))
        .header("x-api-key", key)
        .header("anthropic-version", "2023-06-01")
        .json(&body);

    let raw = send_and_read(endpoint, req).await?;
    let parsed: serde_json::Value = serde_json::from_str(&raw).map_err(|e| {
        anyhow!(
            "parse JSON from {}: {} — body: {}",
            endpoint.id,
            e,
            truncate(&raw, 120)
        )
    })?;
    if parsed["stop_reason"] == "max_tokens" {
        return Err(anyhow!(
            "{} reply was cut off at {} tokens",
            endpoint.id,
            ANTHROPIC_MAX_TOKENS
        ));
    }
    // Thinking blocks can come before the text, so collect text blocks only
    let content: String = parsed["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .collect();
    if content.trim().is_empty() {
        return Err(anyhow!("{} returned empty completion", endpoint.id));
    }

    Ok(ChatCompletion {
        content,
        backend_label: format!("{} ({})", endpoint.id, endpoint.model),
    })
}

async fn send_and_read(endpoint: &ModelEndpoint, req: reqwest::RequestBuilder) -> Result<String> {
    let resp = req
        .send()
        .await
        .map_err(|e| anyhow!("HTTP to {}: {}", endpoint.id, e))?;
    let status = resp.status();
    let raw = resp
        .text()
        .await
        .map_err(|e| anyhow!("read body from {}: {}", endpoint.id, e))?;
    if !status.is_success() {
        return Err(anyhow!(
            "{} returned HTTP {}: {}",
            endpoint.id,
            status.as_u16(),
            truncate(&raw, 200)
        ));
    }
    Ok(raw)
}

fn request_timeout(base_url: &str) -> std::time::Duration {
    if is_local_base(base_url) {
        std::time::Duration::from_secs(LOCAL_TIMEOUT_SECS)
    } else {
        std::time::Duration::from_secs(ONLINE_TIMEOUT_SECS)
    }
}

fn truncate(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        None => s.to_string(),
        Some((end, _)) => format!("{}…", &s[..end]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gemini_response_shape() {
        let raw = r#"{"candidates":[{"content":{"parts":[{"text":"hello gemini"}]}}]}"#;
        let parsed: GeminiResponse = serde_json::from_str(raw).unwrap();
        let text = parsed.candidates[0].content.parts[0]
            .text
            .as_deref()
            .unwrap();
        assert_eq!(text, "hello gemini");
    }

    #[test]
    fn is_local_base_handles_hosts_and_spoofs() {
        // True locals
        assert!(is_local_base("http://127.0.0.1:8080/v1"));
        assert!(is_local_base("http://localhost:11434"));
        assert!(is_local_base("http://localhost"));
        assert!(is_local_base("http://[::1]:8080/v1"));
        assert!(is_local_base("localhost:8080/v1")); // no scheme

        // Userinfo must not spoof the host
        assert!(is_local_base("http://evil.example@127.0.0.1:8080/"));

        // Spoof attempts that previously matched via substring
        assert!(!is_local_base("https://evil.example/127.0.0.1"));
        assert!(!is_local_base("https://evil.example/localhost"));
        assert!(!is_local_base("https://127.0.0.1.evil.example/"));
        assert!(!is_local_base("https://localhost.evil.example/"));
        assert!(!is_local_base("http://evil.example:8080/?x=127.0.0.1"));
        assert!(!is_local_base("http://evil.example#127.0.0.1"));
        assert!(!is_local_base("http://evil.example\\@127.0.0.1/v1")); // backslash ends the host
    }
}

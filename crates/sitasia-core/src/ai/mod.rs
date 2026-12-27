use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv6Addr};

use reqwest::header::{HeaderName, HeaderValue};
use reqwest::{Client, RequestBuilder, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::error::{CoreError, CoreResult};

/// Supported AI inference backends (local offline Ollama or BYOK APIs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiProvider {
    Ollama,
    OpenaiCompatible,
    Gemini,
    Custom,
}

/// Runtime AI configuration supplied by the user (never persisted server-side).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiConfig {
    pub provider: AiProvider,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embeddings_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_header: Option<String>,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedding_model: Option<String>,
}

/// Paper representation used for library-wide hybrid semantic search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticCandidate {
    pub item_id: Uuid,
    pub title: String,
    pub text: String,
}

/// Ranked semantic search result for a single library item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SemanticSearchHit {
    pub item_id: Uuid,
    pub score: f64,
    pub mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
}

/// Response returned by hybrid semantic search (or BM25 fallback).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SemanticSearchResponse {
    pub query: String,
    pub mode: String,
    pub hits: Vec<SemanticSearchHit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

/// Grounded passage extracted from a PDF, abstract, or note.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContextChunk {
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_number: Option<i32>,
    pub text: String,
    pub score: f64,
}

/// Answer returned from grounded Chat-with-PDF Q&A.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiAnswer {
    pub answer: String,
    pub citations: Vec<ContextChunk>,
    pub model: String,
    pub provider: AiProvider,
}

/// Structured research summary extracted from a publication.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructuredPaperSummary {
    pub problem: String,
    pub method: String,
    pub dataset: String,
    pub results: String,
    pub limitations: String,
    pub markdown: String,
}

fn tokenize(raw: &str) -> Vec<String> {
    raw.split(|c: char| !c.is_alphanumeric())
        .filter(|tok| tok.len() >= 2)
        .map(|tok| tok.to_ascii_lowercase())
        .collect()
}

/// Split extracted PDF text into page-aware chunks using form-feed (`\x0c`) breaks.
pub fn chunk_pdf_pages(extracted_text: &str, max_chunk_chars: usize) -> Vec<ContextChunk> {
    let limit = max_chunk_chars.max(200);
    let mut chunks = Vec::new();
    let pages: Vec<&str> = if extracted_text.contains('\x0c') {
        extracted_text.split('\x0c').collect()
    } else {
        vec![extracted_text]
    };

    for (idx, page_raw) in pages.into_iter().enumerate() {
        let page_num = (idx + 1) as i32;
        let normalized = page_raw.split_whitespace().collect::<Vec<_>>().join(" ");
        if normalized.is_empty() {
            continue;
        }
        let chars: Vec<char> = normalized.chars().collect();
        let mut start = 0usize;
        while start < chars.len() {
            let mut end = (start + limit).min(chars.len());
            if end < chars.len() {
                if let Some(space_rel) = chars[start..end].iter().rposition(|c| c.is_whitespace()) {
                    if space_rel > limit / 2 {
                        end = start + space_rel;
                    }
                }
            }
            let slice: String = chars[start..end].iter().collect();
            let trimmed = slice.trim();
            if !trimmed.is_empty() {
                chunks.push(ContextChunk {
                    source: format!("PDF p. {page_num}"),
                    page_number: Some(page_num),
                    text: trimmed.to_string(),
                    score: 0.0,
                });
            }
            if end >= chars.len() {
                break;
            }
            start = end;
        }
    }

    chunks
}

/// Rank passages against `query` using BM25-inspired IDF-weighted lexical scoring.
/// Falls back to the leading `top_k` chunks when `query` has no overlapping terms.
pub fn rank_relevant_chunks(
    query: &str,
    chunks: &[ContextChunk],
    top_k: usize,
) -> Vec<ContextChunk> {
    if chunks.is_empty() || top_k == 0 {
        return Vec::new();
    }

    let query_terms: HashSet<String> = tokenize(query).into_iter().collect();
    if query_terms.is_empty() {
        return chunks.iter().take(top_k).cloned().collect();
    }

    let n = chunks.len() as f64;
    let tokenized: Vec<Vec<String>> = chunks.iter().map(|c| tokenize(&c.text)).collect();
    let avg_dl = (tokenized.iter().map(Vec::len).sum::<usize>() as f64 / n).max(1.0);

    let mut df: HashMap<&str, usize> = HashMap::new();
    for tokens in &tokenized {
        let unique: HashSet<&str> = tokens.iter().map(String::as_str).collect();
        for term in unique {
            if query_terms.contains(term) {
                *df.entry(term).or_insert(0) += 1;
            }
        }
    }

    let k1 = 1.2_f64;
    let b = 0.75_f64;
    let mut scored: Vec<ContextChunk> = chunks
        .iter()
        .zip(tokenized.iter())
        .map(|(chunk, tokens)| {
            let mut tf: HashMap<&str, usize> = HashMap::new();
            for tok in tokens {
                if query_terms.contains(tok) {
                    *tf.entry(tok.as_str()).or_insert(0) += 1;
                }
            }
            let dl = tokens.len() as f64;
            let mut score = 0.0_f64;
            for (term, count) in tf {
                let doc_freq = *df.get(term).unwrap_or(&0) as f64;
                let idf = ((n - doc_freq + 0.5) / (doc_freq + 0.5) + 1.0).ln();
                let f = count as f64;
                let num = f * (k1 + 1.0);
                let den = f + k1 * (1.0 - b + b * (dl / avg_dl));
                score += idf * (num / den);
            }
            let mut c = chunk.clone();
            c.score = score;
            c
        })
        .collect();

    scored.sort_by(|a, b| b.score.total_cmp(&a.score));
    let has_positive = scored.iter().any(|c| c.score > 0.0);
    if !has_positive {
        return chunks.iter().take(top_k).cloned().collect();
    }
    scored
        .into_iter()
        .filter(|c| c.score > 0.0)
        .take(top_k)
        .collect()
}

/// Build a grounded prompt embedding explicit `[p. N]` / `[{source}]` evidence labels.
pub fn build_grounded_prompt(question: &str, title: &str, chunks: &[ContextChunk]) -> String {
    let mut context_block = String::new();
    for (idx, chunk) in chunks.iter().enumerate() {
        let label = match chunk.page_number {
            Some(p) => format!("[p. {p}]"),
            None => format!("[{}]", chunk.source),
        };
        context_block.push_str(&format!("Passage {} {label}:\n{}\n\n", idx + 1, chunk.text));
    }

    format!(
        "Paper title: \"{title}\"\n\n\
         Evidence passages:\n{context_block}\
         Instructions:\n\
         - Answer strictly using the evidence passages above.\n\
         - Cite page labels like [p. 3] directly after every factual claim.\n\
         - If the passages do not contain the answer, say so clearly instead of guessing.\n\n\
         Question: {question}"
    )
}

fn is_cloud_metadata_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.octets() == [169, 254, 169, 254] || v4.is_unspecified(),
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_cloud_metadata_ip(IpAddr::V4(mapped));
            }
            v6 == Ipv6Addr::UNSPECIFIED
        }
    }
}

fn is_loopback_host(host: &str) -> bool {
    let clean = host
        .trim_matches(|c| c == '[' || c == ']')
        .to_ascii_lowercase();
    if clean == "localhost" || clean.ends_with(".localhost") {
        return true;
    }
    clean
        .parse::<IpAddr>()
        .map(|ip| ip.is_loopback())
        .unwrap_or(false)
}

/// Validate AI endpoint URLs: allow loopback HTTP for local Ollama / LM Studio
/// and require HTTPS for remote endpoints while blocking metadata IPs.
pub fn validate_ai_endpoint_url(provider: AiProvider, raw_url: &str) -> CoreResult<Url> {
    let parsed = Url::parse(raw_url.trim())
        .map_err(|e| CoreError::Ai(format!("Invalid AI endpoint URL '{raw_url}': {e}")))?;

    let host = parsed
        .host_str()
        .ok_or_else(|| CoreError::Ai("AI endpoint URL is missing a host".to_string()))?;
    let clean_host = host
        .trim_matches(|c| c == '[' || c == ']')
        .to_ascii_lowercase();

    if let Ok(ip) = clean_host.parse::<IpAddr>() {
        if is_cloud_metadata_ip(ip) {
            return Err(CoreError::Ai(format!(
                "Disallowed AI endpoint address '{ip}'"
            )));
        }
    }

    match provider {
        AiProvider::Gemini => {
            if parsed.scheme() != "https" {
                return Err(CoreError::Ai(
                    "Gemini endpoint URL must use https://".to_string(),
                ));
            }
        }
        AiProvider::Ollama | AiProvider::OpenaiCompatible | AiProvider::Custom => match parsed.scheme() {
            "https" => {}
            "http" if is_loopback_host(host) => {}
            "http" => {
                return Err(CoreError::Ai(
                    "Remote AI endpoint URLs must use https:// (http:// is allowed only for localhost/127.0.0.1)"
                        .to_string(),
                ));
            }
            other => {
                return Err(CoreError::Ai(format!(
                    "Disallowed AI endpoint scheme '{other}'"
                )));
            }
        },
    }

    Ok(parsed)
}

fn format_summary_markdown(
    problem: &str,
    method: &str,
    dataset: &str,
    results: &str,
    limitations: &str,
) -> String {
    format!(
        "- **Problem**: {problem}\n\
         - **Method**: {method}\n\
         - **Dataset**: {dataset}\n\
         - **Results**: {results}\n\
         - **Limitations**: {limitations}"
    )
}

fn extract_json_object(raw: &str) -> Option<Value> {
    let trimmed = raw.trim();
    if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
        if val.is_object() {
            return Some(val);
        }
    }
    if let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if end > start {
            if let Ok(val) = serde_json::from_str::<Value>(&trimmed[start..=end]) {
                if val.is_object() {
                    return Some(val);
                }
            }
        }
    }
    None
}

fn field_str(obj: &Value, key: &str) -> Option<String> {
    obj.get(key)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn fallback_line_value(raw: &str, prefix: &str) -> Option<String> {
    let target = prefix.to_ascii_lowercase();
    for line in raw.lines() {
        let stripped = line.trim().trim_start_matches(['-', '*', ' ']);
        let clean = stripped.replace("**", "");
        let lower = clean.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix(&target) {
            if let Some(after_colon) = rest.strip_prefix(':') {
                let offset = clean.len() - after_colon.len();
                let val = clean[offset..].trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

/// Parse a structured summary returned by an LLM (JSON, fenced JSON, or key-value text).
pub fn parse_structured_summary_text(raw: &str) -> StructuredPaperSummary {
    let (problem, method, dataset, results, limitations) =
        if let Some(obj) = extract_json_object(raw) {
            (
                field_str(&obj, "problem").unwrap_or_else(|| "Not stated".to_string()),
                field_str(&obj, "method").unwrap_or_else(|| "Not stated".to_string()),
                field_str(&obj, "dataset").unwrap_or_else(|| "Not stated".to_string()),
                field_str(&obj, "results").unwrap_or_else(|| "Not stated".to_string()),
                field_str(&obj, "limitations").unwrap_or_else(|| "Not stated".to_string()),
            )
        } else {
            (
                fallback_line_value(raw, "problem")
                    .unwrap_or_else(|| raw.trim().chars().take(240).collect()),
                fallback_line_value(raw, "method").unwrap_or_else(|| "Not stated".to_string()),
                fallback_line_value(raw, "dataset").unwrap_or_else(|| "Not stated".to_string()),
                fallback_line_value(raw, "results").unwrap_or_else(|| "Not stated".to_string()),
                fallback_line_value(raw, "limitations").unwrap_or_else(|| "Not stated".to_string()),
            )
        };

    let markdown = format_summary_markdown(&problem, &method, &dataset, &results, &limitations);
    StructuredPaperSummary {
        problem,
        method,
        dataset,
        results,
        limitations,
        markdown,
    }
}

/// Resolve a custom AI endpoint URL from a base URL, optional explicit path, and default `/v1/{suffix}`.
pub fn resolve_custom_endpoint(
    base_url: &str,
    custom_path: Option<&str>,
    default_v1_suffix: &str,
) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if let Some(path) = custom_path.map(str::trim).filter(|s| !s.is_empty()) {
        return format!("{trimmed}/{}", path.trim_start_matches('/'));
    }
    let suffix = default_v1_suffix.trim_start_matches('/');
    if trimmed.ends_with(&format!("/{suffix}")) {
        return trimmed.to_string();
    }
    if trimmed.ends_with("/v1") {
        format!("{trimmed}/{suffix}")
    } else {
        format!("{trimmed}/v1/{suffix}")
    }
}

fn apply_ai_auth_header(
    req: RequestBuilder,
    api_key: Option<&str>,
    custom_header: Option<&str>,
) -> CoreResult<RequestBuilder> {
    let Some(key) = api_key.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(req);
    };
    if let Some(header_raw) = custom_header.map(str::trim).filter(|s| !s.is_empty()) {
        if header_raw.eq_ignore_ascii_case("authorization") {
            return Ok(req.bearer_auth(key));
        }
        let name = HeaderName::from_bytes(header_raw.as_bytes()).map_err(|_| {
            CoreError::Ai(format!("Invalid custom API key header name '{header_raw}'"))
        })?;
        let val = HeaderValue::from_str(key)
            .map_err(|_| CoreError::Ai("Invalid characters in API key header value".to_string()))?;
        return Ok(req.header(name, val));
    }
    Ok(req.bearer_auth(key))
}

async fn call_chat_completion(
    client: &Client,
    config: &AiConfig,
    system_prompt: &str,
    user_prompt: &str,
) -> CoreResult<String> {
    let model = config.model.trim();
    if model.is_empty() {
        return Err(CoreError::Ai("AI model name cannot be empty".to_string()));
    }

    match config.provider {
        AiProvider::Ollama => {
            let base = config
                .base_url
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("http://127.0.0.1:11434");
            let valid = validate_ai_endpoint_url(AiProvider::Ollama, base)?;
            let endpoint = format!("{}/api/chat", valid.as_str().trim_end_matches('/'));
            let body = json!({
                "model": model,
                "stream": false,
                "messages": [
                    { "role": "system", "content": system_prompt },
                    { "role": "user", "content": user_prompt }
                ]
            });
            let resp = client.post(endpoint).json(&body).send().await?.error_for_status()?;
            let data: Value = resp.json().await?;
            data.get("message")
                .and_then(|m| m.get("content"))
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| CoreError::Ai("Ollama returned an empty response".to_string()))
        }
        AiProvider::OpenaiCompatible | AiProvider::Custom => {
            let base = config
                .base_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    if config.provider == AiProvider::Custom {
                        ""
                    } else {
                        "https://api.openai.com"
                    }
                });
            if base.is_empty() {
                return Err(CoreError::Ai(
                    "Custom AI provider requires an endpoint URL".to_string(),
                ));
            }
            let valid = validate_ai_endpoint_url(config.provider, base)?;
            let endpoint = resolve_custom_endpoint(
                valid.as_str(),
                config.chat_path.as_deref(),
                "chat/completions",
            );
            let body = json!({
                "model": model,
                "messages": [
                    { "role": "system", "content": system_prompt },
                    { "role": "user", "content": user_prompt }
                ]
            });
            let req = apply_ai_auth_header(
                client.post(endpoint).json(&body),
                config.api_key.as_deref(),
                config.api_key_header.as_deref(),
            )?;
            let resp = req.send().await?.error_for_status()?;
            let data: Value = resp.json().await?;
            data.get("choices")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|c| c.get("message"))
                .and_then(|m| m.get("content"))
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    CoreError::Ai("AI endpoint returned an empty response".to_string())
                })
        }
        AiProvider::Gemini => {
            let key = config
                .api_key
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| CoreError::Ai("Gemini requires an API key".to_string()))?;
            let base = config
                .base_url
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("https://generativelanguage.googleapis.com");
            let valid = validate_ai_endpoint_url(AiProvider::Gemini, base)?;
            let endpoint = format!(
                "{}/v1beta/models/{}:generateContent?key={}",
                valid.as_str().trim_end_matches('/'),
                urlencoding::encode(model),
                urlencoding::encode(key.trim())
            );
            let body = json!({
                "system_instruction": { "parts": [{ "text": system_prompt }] },
                "contents": [{ "role": "user", "parts": [{ "text": user_prompt }] }]
            });
            let resp = client.post(endpoint).json(&body).send().await?.error_for_status()?;
            let data: Value = resp.json().await?;
            data.get("candidates")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|c| c.get("content"))
                .and_then(|c| c.get("parts"))
                .and_then(Value::as_array)
                .and_then(|parts| parts.first())
                .and_then(|p| p.get("text"))
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| CoreError::Ai("Gemini returned an empty response".to_string()))
        }
    }
}

/// Answer a question grounded strictly in the provided paper passages.
pub async fn ask_paper_question(
    client: &Client,
    config: &AiConfig,
    title: &str,
    question: &str,
    chunks: &[ContextChunk],
) -> CoreResult<AiAnswer> {
    let q = question.trim();
    if q.is_empty() {
        return Err(CoreError::Ai("Question cannot be empty".to_string()));
    }
    if chunks.is_empty() {
        return Err(CoreError::Ai(
            "No abstract, notes, or extracted PDF text available to answer from".to_string(),
        ));
    }
    let ranked = rank_relevant_chunks(q, chunks, 5);
    let user_prompt = build_grounded_prompt(q, title, &ranked);
    let system_prompt = "You are a rigorous academic research assistant. Cite passage page labels such as [p. 2] and never fabricate claims unsupported by the text.";
    let answer = call_chat_completion(client, config, system_prompt, &user_prompt).await?;

    Ok(AiAnswer {
        answer,
        citations: ranked,
        model: config.model.trim().to_string(),
        provider: config.provider,
    })
}

/// Extract a structured research summary (`Problem, Method, Dataset, Results, Limitations`).
pub async fn extract_structured_summary(
    client: &Client,
    config: &AiConfig,
    title: &str,
    chunks: &[ContextChunk],
) -> CoreResult<StructuredPaperSummary> {
    if chunks.is_empty() {
        return Err(CoreError::Ai(
            "No abstract, notes, or extracted PDF text available to summarize".to_string(),
        ));
    }
    let selected = rank_relevant_chunks(
        "problem objective method architecture dataset benchmark results metrics limitations",
        chunks,
        6,
    );
    let mut context_block = String::new();
    for (idx, chunk) in selected.iter().enumerate() {
        let label = match chunk.page_number {
            Some(p) => format!("[p. {p}]"),
            None => format!("[{}]", chunk.source),
        };
        context_block.push_str(&format!("Passage {} {label}:\n{}\n\n", idx + 1, chunk.text));
    }

    let system_prompt = "You extract structured literature review summaries. Reply with ONLY valid JSON containing keys: problem, method, dataset, results, limitations.";
    let user_prompt = format!(
        "Paper title: \"{title}\"\n\n{context_block}\
         Extract concise values for each JSON field strictly from the text above:\n\
         {{\"problem\":\"...\",\"method\":\"...\",\"dataset\":\"...\",\"results\":\"...\",\"limitations\":\"...\"}}"
    );
    let raw = call_chat_completion(client, config, system_prompt, &user_prompt).await?;
    Ok(parse_structured_summary_text(&raw))
}

/// Compute cosine similarity between two embedding vectors (`0.0` on mismatch or zero norm).
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f64 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let mut dot = 0.0_f64;
    let mut norm_a = 0.0_f64;
    let mut norm_b = 0.0_f64;
    for (x, y) in a.iter().zip(b.iter()) {
        let xf = *x as f64;
        let yf = *y as f64;
        dot += xf * yf;
        norm_a += xf * xf;
        norm_b += yf * yf;
    }
    let denom = norm_a.sqrt() * norm_b.sqrt();
    if denom == 0.0 || !denom.is_finite() {
        0.0
    } else {
        (dot / denom).clamp(-1.0, 1.0)
    }
}

fn make_snippet(text: &str) -> Option<String> {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() {
        return None;
    }
    let chars: Vec<char> = clean.chars().collect();
    if chars.len() <= 180 {
        Some(clean)
    } else {
        Some(format!("{}…", chars[..179].iter().collect::<String>().trim()))
    }
}

fn bm25_score_candidates(query: &str, candidates: &[SemanticCandidate]) -> Vec<f64> {
    if candidates.is_empty() {
        return Vec::new();
    }
    let query_terms: HashSet<String> = tokenize(query).into_iter().collect();
    if query_terms.is_empty() {
        return vec![0.0; candidates.len()];
    }

    let n = candidates.len() as f64;
    let tokenized: Vec<Vec<String>> = candidates
        .iter()
        .map(|c| tokenize(&format!("{} {}", c.title, c.text)))
        .collect();
    let avg_dl = (tokenized.iter().map(Vec::len).sum::<usize>() as f64 / n).max(1.0);

    let mut df: HashMap<&str, usize> = HashMap::new();
    for tokens in &tokenized {
        let unique: HashSet<&str> = tokens.iter().map(String::as_str).collect();
        for term in unique {
            if query_terms.contains(term) {
                *df.entry(term).or_insert(0) += 1;
            }
        }
    }

    let k1 = 1.2_f64;
    let b = 0.75_f64;
    tokenized
        .iter()
        .map(|tokens| {
            let mut tf: HashMap<&str, usize> = HashMap::new();
            for tok in tokens {
                if query_terms.contains(tok) {
                    *tf.entry(tok.as_str()).or_insert(0) += 1;
                }
            }
            let dl = tokens.len() as f64;
            let mut score = 0.0_f64;
            for (term, count) in tf {
                let doc_freq = *df.get(term).unwrap_or(&0) as f64;
                let idf = ((n - doc_freq + 0.5) / (doc_freq + 0.5) + 1.0).ln();
                let f = count as f64;
                let num = f * (k1 + 1.0);
                let den = f + k1 * (1.0 - b + b * (dl / avg_dl));
                score += idf * (num / den);
            }
            score
        })
        .collect()
}

/// Rank library candidates using pure BM25 lexical scoring (offline fallback).
pub fn rank_semantic_candidates_bm25(
    query: &str,
    candidates: &[SemanticCandidate],
    top_k: usize,
) -> Vec<SemanticSearchHit> {
    if candidates.is_empty() || top_k == 0 {
        return Vec::new();
    }
    let scores = bm25_score_candidates(query, candidates);
    let max_score = scores.iter().copied().fold(0.0_f64, f64::max).max(1.0);
    let mut hits: Vec<SemanticSearchHit> = candidates
        .iter()
        .zip(scores)
        .filter(|(_, s)| *s > 0.0)
        .map(|(c, s)| SemanticSearchHit {
            item_id: c.item_id,
            score: (s / max_score).clamp(0.0, 1.0),
            mode: "bm25_fallback".to_string(),
            snippet: make_snippet(&c.text),
        })
        .collect();
    hits.sort_by(|a, b| b.score.total_cmp(&a.score));
    hits.truncate(top_k);
    hits
}

/// Rank candidates using a hybrid score: `0.75 * cosine + 0.25 * normalized_bm25`.
pub fn rank_semantic_candidates_with_embeddings(
    query: &str,
    query_vec: &[f32],
    candidates: &[(SemanticCandidate, Vec<f32>)],
    top_k: usize,
) -> Vec<SemanticSearchHit> {
    if candidates.is_empty() || top_k == 0 {
        return Vec::new();
    }
    let raw_items: Vec<SemanticCandidate> = candidates.iter().map(|(c, _)| c.clone()).collect();
    let bm25_scores = bm25_score_candidates(query, &raw_items);
    let max_bm25 = bm25_scores.iter().copied().fold(0.0_f64, f64::max).max(1.0);

    let mut hits: Vec<SemanticSearchHit> = candidates
        .iter()
        .zip(bm25_scores)
        .map(|((cand, vec), bm25)| {
            let cos = cosine_similarity(query_vec, vec).max(0.0);
            let norm_bm25 = (bm25 / max_bm25).clamp(0.0, 1.0);
            let score = (0.75 * cos + 0.25 * norm_bm25).clamp(0.0, 1.0);
            SemanticSearchHit {
                item_id: cand.item_id,
                score,
                mode: "hybrid".to_string(),
                snippet: make_snippet(&cand.text),
            }
        })
        .collect();
    hits.sort_by(|a, b| b.score.total_cmp(&a.score));
    hits.truncate(top_k);
    hits
}

fn default_embedding_model(provider: AiProvider) -> &'static str {
    match provider {
        AiProvider::Ollama => "nomic-embed-text",
        AiProvider::OpenaiCompatible | AiProvider::Custom => "text-embedding-3-small",
        AiProvider::Gemini => "text-embedding-004",
    }
}

fn parse_float_vec(val: &Value) -> Option<Vec<f32>> {
    val.as_array().map(|arr| {
        arr.iter()
            .filter_map(|x| x.as_f64().map(|f| f as f32))
            .collect()
    })
}

/// Generate dense vector embeddings via Ollama, OpenAI-compatible, or Gemini endpoints.
pub async fn embed_texts(
    client: &Client,
    config: &AiConfig,
    texts: &[String],
) -> CoreResult<Vec<Vec<f32>>> {
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    let embed_model = config
        .embedding_model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default_embedding_model(config.provider));

    match config.provider {
        AiProvider::Ollama => {
            let base = config
                .base_url
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("http://127.0.0.1:11434");
            let valid = validate_ai_endpoint_url(AiProvider::Ollama, base)?;
            let base_trimmed = valid.as_str().trim_end_matches('/');
            let embed_url = format!("{base_trimmed}/api/embed");
            let body = json!({
                "model": embed_model,
                "input": texts
            });
            let resp = client.post(&embed_url).json(&body).send().await?;
            if resp.status().as_u16() == 404 {
                // Legacy Ollama `/api/embeddings` fallback
                let mut out = Vec::with_capacity(texts.len());
                let legacy_url = format!("{base_trimmed}/api/embeddings");
                for text in texts {
                    let lr = client
                        .post(&legacy_url)
                        .json(&json!({ "model": embed_model, "prompt": text }))
                        .send()
                        .await?
                        .error_for_status()?;
                    let data: Value = lr.json().await?;
                    let vec = data
                        .get("embedding")
                        .and_then(parse_float_vec)
                        .ok_or_else(|| CoreError::Ai("Ollama returned invalid embedding".to_string()))?;
                    out.push(vec);
                }
                return Ok(out);
            }
            let data: Value = resp.error_for_status()?.json().await?;
            let embeddings = data
                .get("embeddings")
                .and_then(Value::as_array)
                .ok_or_else(|| CoreError::Ai("Ollama /api/embed missing embeddings".to_string()))?;
            let mut out = Vec::with_capacity(embeddings.len());
            for item in embeddings {
                out.push(
                    parse_float_vec(item)
                        .ok_or_else(|| CoreError::Ai("Ollama returned malformed embedding vector".to_string()))?,
                );
            }
            Ok(out)
        }
        AiProvider::OpenaiCompatible | AiProvider::Custom => {
            let base = config
                .base_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    if config.provider == AiProvider::Custom {
                        ""
                    } else {
                        "https://api.openai.com"
                    }
                });
            if base.is_empty() {
                return Err(CoreError::Ai(
                    "Custom AI provider requires an endpoint URL".to_string(),
                ));
            }
            let valid = validate_ai_endpoint_url(config.provider, base)?;
            let endpoint = resolve_custom_endpoint(
                valid.as_str(),
                config.embeddings_path.as_deref(),
                "embeddings",
            );
            let req = apply_ai_auth_header(
                client.post(endpoint).json(&json!({
                    "model": embed_model,
                    "input": texts
                })),
                config.api_key.as_deref(),
                config.api_key_header.as_deref(),
            )?;
            let data: Value = req.send().await?.error_for_status()?.json().await?;
            let items = data
                .get("data")
                .and_then(Value::as_array)
                .ok_or_else(|| CoreError::Ai("Embeddings response missing data array".to_string()))?;
            let mut out = Vec::with_capacity(items.len());
            for entry in items {
                let vec = entry
                    .get("embedding")
                    .and_then(parse_float_vec)
                    .ok_or_else(|| CoreError::Ai("Malformed embedding vector in response".to_string()))?;
                out.push(vec);
            }
            Ok(out)
        }
        AiProvider::Gemini => {
            let key = config
                .api_key
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| CoreError::Ai("Gemini embeddings require an API key".to_string()))?;
            let base = config
                .base_url
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("https://generativelanguage.googleapis.com");
            let valid = validate_ai_endpoint_url(AiProvider::Gemini, base)?;
            let model_path = if embed_model.starts_with("models/") {
                embed_model.to_string()
            } else {
                format!("models/{embed_model}")
            };
            let endpoint = format!(
                "{}/v1beta/{}:batchEmbedContents?key={}",
                valid.as_str().trim_end_matches('/'),
                model_path,
                urlencoding::encode(key.trim())
            );
            let requests: Vec<Value> = texts
                .iter()
                .map(|t| {
                    json!({
                        "model": model_path,
                        "content": { "parts": [{ "text": t }] }
                    })
                })
                .collect();
            let data: Value = client
                .post(endpoint)
                .json(&json!({ "requests": requests }))
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let embeddings = data
                .get("embeddings")
                .and_then(Value::as_array)
                .ok_or_else(|| CoreError::Ai("Gemini missing embeddings array".to_string()))?;
            let mut out = Vec::with_capacity(embeddings.len());
            for entry in embeddings {
                let vec = entry
                    .get("values")
                    .and_then(parse_float_vec)
                    .ok_or_else(|| CoreError::Ai("Malformed Gemini embedding vector".to_string()))?;
                out.push(vec);
            }
            Ok(out)
        }
    }
}

/// Run hybrid semantic search over `candidates`, gracefully falling back to BM25
/// when embeddings are unconfigured or unreachable.
pub async fn hybrid_semantic_search(
    client: &Client,
    config: Option<&AiConfig>,
    query: &str,
    candidates: &[SemanticCandidate],
    top_k: usize,
) -> SemanticSearchResponse {
    let q = query.trim();
    if q.is_empty() || candidates.is_empty() || top_k == 0 {
        return SemanticSearchResponse {
            query: q.to_string(),
            mode: "bm25_fallback".to_string(),
            hits: Vec::new(),
            warning: None,
        };
    }

    // Pre-filter to at most 40 candidates for snappy embedding latency
    let shortlist: Vec<SemanticCandidate> = if candidates.len() <= 40 {
        candidates.to_vec()
    } else {
        let mut bm25_ranked: Vec<(usize, f64)> = bm25_score_candidates(q, candidates)
            .into_iter()
            .enumerate()
            .collect();
        bm25_ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut picked = HashSet::new();
        let mut out = Vec::with_capacity(40);
        for (idx, _) in bm25_ranked.into_iter().take(25) {
            if picked.insert(idx) {
                out.push(candidates[idx].clone());
            }
        }
        for (idx, cand) in candidates.iter().enumerate() {
            if out.len() >= 40 {
                break;
            }
            if picked.insert(idx) {
                out.push(cand.clone());
            }
        }
        out
    };

    if let Some(cfg) = config {
        let mut batch = Vec::with_capacity(shortlist.len() + 1);
        batch.push(q.to_string());
        for cand in &shortlist {
            let truncated: String = cand.text.chars().take(1200).collect();
            batch.push(format!("{}\n{truncated}", cand.title));
        }

        match embed_texts(client, cfg, &batch).await {
            Ok(vecs) if vecs.len() == batch.len() => {
                let mut iter = vecs.into_iter();
                let query_vec = iter.next().unwrap_or_default();
                let pairs: Vec<(SemanticCandidate, Vec<f32>)> =
                    shortlist.into_iter().zip(iter).collect();
                let hits = rank_semantic_candidates_with_embeddings(q, &query_vec, &pairs, top_k);
                return SemanticSearchResponse {
                    query: q.to_string(),
                    mode: "hybrid".to_string(),
                    hits,
                    warning: None,
                };
            }
            Ok(_) => {
                return SemanticSearchResponse {
                    query: q.to_string(),
                    mode: "bm25_fallback".to_string(),
                    hits: rank_semantic_candidates_bm25(q, candidates, top_k),
                    warning: Some("Embedding count mismatch; fell back to local BM25 ranking.".to_string()),
                };
            }
            Err(err) => {
                return SemanticSearchResponse {
                    query: q.to_string(),
                    mode: "bm25_fallback".to_string(),
                    hits: rank_semantic_candidates_bm25(q, candidates, top_k),
                    warning: Some(format!("Embeddings unavailable ({err}); using local BM25 fallback.")),
                };
            }
        }
    }

    SemanticSearchResponse {
        query: q.to_string(),
        mode: "bm25_fallback".to_string(),
        hits: rank_semantic_candidates_bm25(q, candidates, top_k),
        warning: Some("No AI embedding provider configured; using local BM25 ranking.".to_string()),
    }
}

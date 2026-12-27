use std::net::{IpAddr, Ipv6Addr};

use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{CoreError, CoreResult};
use crate::models::normalize_doi;

/// Discovered legal Open Access PDF source for a scholarly item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OaPdfCandidate {
    pub url: String,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
}

fn is_forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_unspecified()
                || v4.is_multicast()
                || v4.is_documentation()
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_forbidden_ip(IpAddr::V4(mapped));
            }
            let seg0 = v6.segments()[0];
            let is_unique_local = (seg0 & 0xfe00) == 0xfc00;
            let is_link_local = (seg0 & 0xffc0) == 0xfe80;
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || is_unique_local
                || is_link_local
                || v6 == Ipv6Addr::LOCALHOST
        }
    }
}

/// Validate that an Open Access PDF URL uses `http`/`https` and does not target
/// loopback, private, link-local, or internal hosts (SSRF guard).
pub fn validate_oa_pdf_url(raw: &str) -> CoreResult<Url> {
    let trimmed = raw.trim();
    let parsed = Url::parse(trimmed)
        .map_err(|e| CoreError::Lookup(format!("Invalid Open Access PDF URL '{trimmed}': {e}")))?;

    match parsed.scheme() {
        "http" | "https" => {}
        other => {
            return Err(CoreError::Lookup(format!(
                "Disallowed Open Access PDF URL scheme '{other}'"
            )));
        }
    }

    let host_str = parsed
        .host_str()
        .ok_or_else(|| CoreError::Lookup("Open Access PDF URL is missing host".to_string()))?;
    let lower_host = host_str
        .trim_matches(|c| c == '[' || c == ']')
        .to_ascii_lowercase();

    if lower_host == "localhost"
        || lower_host.ends_with(".localhost")
        || lower_host.ends_with(".local")
        || lower_host.ends_with(".internal")
    {
        return Err(CoreError::Lookup(format!(
            "Disallowed internal Open Access PDF host '{host_str}'"
        )));
    }

    if let Ok(ip) = lower_host.parse::<IpAddr>() {
        if is_forbidden_ip(ip) {
            return Err(CoreError::Lookup(format!(
                "Disallowed private or loopback Open Access PDF IP '{ip}'"
            )));
        }
    }

    Ok(parsed)
}

fn non_empty_str(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn clean_arxiv_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let stripped = lower
        .strip_prefix("https://arxiv.org/abs/")
        .or_else(|| lower.strip_prefix("http://arxiv.org/abs/"))
        .or_else(|| lower.strip_prefix("https://arxiv.org/pdf/"))
        .or_else(|| lower.strip_prefix("http://arxiv.org/pdf/"))
        .or_else(|| lower.strip_prefix("arxiv:"))
        .map(|rest| &trimmed[trimmed.len() - rest.len()..])
        .unwrap_or(trimmed)
        .trim();
    let no_pdf = stripped
        .strip_suffix(".pdf")
        .or_else(|| stripped.strip_suffix(".PDF"))
        .unwrap_or(stripped)
        .trim();
    if no_pdf.is_empty()
        || !no_pdf
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '/'))
    {
        return None;
    }
    Some(no_pdf.to_string())
}

/// Build a direct arXiv Open Access PDF candidate URL from an arXiv identifier.
pub fn arxiv_pdf_candidate(arxiv_id: &str) -> Option<OaPdfCandidate> {
    let cleaned = clean_arxiv_id(arxiv_id)?;
    let url = format!("https://arxiv.org/pdf/{cleaned}.pdf");
    validate_oa_pdf_url(&url).ok()?;
    Some(OaPdfCandidate {
        url,
        source: "arxiv".to_string(),
        version: Some("submittedVersion".to_string()),
        license: None,
    })
}

fn openalex_location_to_candidate(loc: &Value) -> Option<OaPdfCandidate> {
    let pdf_url = non_empty_str(loc.get("pdf_url"))?;
    let valid = validate_oa_pdf_url(&pdf_url).ok()?;
    Some(OaPdfCandidate {
        url: valid.to_string(),
        source: "openalex".to_string(),
        version: non_empty_str(loc.get("version")),
        license: non_empty_str(loc.get("license")),
    })
}

fn is_likely_direct_pdf_oa_url(url: &Url) -> bool {
    let path_lower = url.path().to_ascii_lowercase();
    if path_lower.ends_with(".pdf") {
        return true;
    }
    matches!(
        url.host_str().map(|h| h.to_ascii_lowercase()).as_deref(),
        Some("arxiv.org" | "www.arxiv.org" | "europepmc.org" | "ncbi.nlm.nih.gov" | "pmc.ncbi.nlm.nih.gov")
    )
}

/// Parse an OpenAlex `/works/...` JSON payload to extract a legal OA PDF URL.
pub fn parse_openalex_oa_json(body: &str) -> Option<OaPdfCandidate> {
    let root: Value = serde_json::from_str(body).ok()?;

    if let Some(best) = root.get("best_oa_location").and_then(openalex_location_to_candidate) {
        return Some(best);
    }
    if let Some(primary) = root
        .get("primary_location")
        .and_then(openalex_location_to_candidate)
    {
        return Some(primary);
    }
    if let Some(locations) = root.get("locations").and_then(Value::as_array) {
        for loc in locations {
            if let Some(cand) = openalex_location_to_candidate(loc) {
                return Some(cand);
            }
        }
    }
    if let Some(oa_url) = root
        .get("open_access")
        .and_then(|oa| non_empty_str(oa.get("oa_url")))
    {
        if let Ok(parsed) = validate_oa_pdf_url(&oa_url) {
            if is_likely_direct_pdf_oa_url(&parsed) {
                return Some(OaPdfCandidate {
                    url: parsed.to_string(),
                    source: "openalex".to_string(),
                    version: None,
                    license: None,
                });
            }
        }
    }

    None
}

fn unpaywall_location_to_candidate(loc: &Value) -> Option<OaPdfCandidate> {
    let pdf_url = non_empty_str(loc.get("url_for_pdf"))?;
    let valid = validate_oa_pdf_url(&pdf_url).ok()?;
    Some(OaPdfCandidate {
        url: valid.to_string(),
        source: "unpaywall".to_string(),
        version: non_empty_str(loc.get("version")),
        license: non_empty_str(loc.get("license")),
    })
}

/// Parse an Unpaywall `/v2/{doi}` JSON payload to extract a legal OA PDF URL.
pub fn parse_unpaywall_json(body: &str) -> Option<OaPdfCandidate> {
    let root: Value = serde_json::from_str(body).ok()?;

    if let Some(best) = root
        .get("best_oa_location")
        .and_then(unpaywall_location_to_candidate)
    {
        return Some(best);
    }
    if let Some(locations) = root.get("oa_locations").and_then(Value::as_array) {
        for loc in locations {
            if let Some(cand) = unpaywall_location_to_candidate(loc) {
                return Some(cand);
            }
        }
    }
    None
}

/// Discover a legal Open Access PDF candidate using arXiv, OpenAlex, and Unpaywall.
pub async fn find_open_access_pdf(
    client: &Client,
    doi: Option<&str>,
    arxiv_id: Option<&str>,
) -> CoreResult<Option<OaPdfCandidate>> {
    if let Some(raw_arxiv) = arxiv_id.filter(|s| !s.trim().is_empty()) {
        if let Some(cand) = arxiv_pdf_candidate(raw_arxiv) {
            return Ok(Some(cand));
        }
    }

    let Some(normalized_doi) = doi.map(normalize_doi).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let encoded_doi = urlencoding::encode(&normalized_doi);

    let openalex_url = format!("https://api.openalex.org/works/https://doi.org/{encoded_doi}");
    if let Ok(resp) = client.get(openalex_url).send().await {
        if resp.status().is_success() {
            if let Ok(body) = resp.text().await {
                if let Some(cand) = parse_openalex_oa_json(&body) {
                    return Ok(Some(cand));
                }
            }
        }
    }

    let unpaywall_url = format!(
        "https://api.unpaywall.org/v2/{encoded_doi}?email=sitasia-client@sitasia.org"
    );
    if let Ok(resp) = client.get(unpaywall_url).send().await {
        if resp.status().is_success() {
            if let Ok(body) = resp.text().await {
                if let Some(cand) = parse_unpaywall_json(&body) {
                    return Ok(Some(cand));
                }
            }
        }
    }

    Ok(None)
}

fn has_pdf_header(bytes: &[u8]) -> bool {
    let prefix = &bytes[..bytes.len().min(1024)];
    prefix.windows(5).any(|w| w == b"%PDF-")
}

fn looks_like_html(bytes: &[u8], content_type: Option<&str>) -> bool {
    if let Some(ct) = content_type {
        let lower = ct.to_ascii_lowercase();
        if lower.contains("text/html") || lower.contains("application/xhtml") {
            return true;
        }
    }
    let prefix = &bytes[..bytes.len().min(512)];
    let text = String::from_utf8_lossy(prefix).to_ascii_lowercase();
    text.contains("<!doctype html") || text.contains("<html") || text.contains("citation_pdf_url")
}

/// Extract a direct PDF URL from an OJS / journal HTML landing or viewer page
/// (supports `<meta name="citation_pdf_url" ...>` and `/article/download/` links).
pub fn extract_ojs_pdf_url_from_html(html: &str, base_url: &str) -> Option<String> {
    let base = Url::parse(base_url).ok();
    let resolve = |raw: &str| -> Option<String> {
        let cleaned = raw
            .trim()
            .replace("&amp;", "&");
        if cleaned.is_empty() {
            return None;
        }
        if let Ok(abs) = Url::parse(&cleaned) {
            return Some(abs.to_string());
        }
        base.as_ref()?.join(&cleaned).ok().map(|u| u.to_string())
    };

    // 1. Highwire / OJS <meta name="citation_pdf_url" content="...">
    let meta_re = regex::Regex::new(
        r#"(?is)<meta\b[^>]*\bname\s*=\s*["']citation_pdf_url["'][^>]*\bcontent\s*=\s*["']([^"']+)["']"#,
    )
    .ok()?;
    if let Some(cap) = meta_re.captures(html) {
        if let Some(resolved) = resolve(&cap[1]) {
            return Some(resolved);
        }
    }
    let meta_rev_re = regex::Regex::new(
        r#"(?is)<meta\b[^>]*\bcontent\s*=\s*["']([^"']+)["'][^>]*\bname\s*=\s*["']citation_pdf_url["']"#,
    )
    .ok()?;
    if let Some(cap) = meta_rev_re.captures(html) {
        if let Some(resolved) = resolve(&cap[1]) {
            return Some(resolved);
        }
    }

    // 2. Direct OJS article download link
    let href_re = regex::Regex::new(
        r#"(?is)<a\b[^>]*\bhref\s*=\s*["']([^"']*?/article/download/[^"'#]+)["']"#,
    )
    .ok()?;
    if let Some(cap) = href_re.captures(html) {
        if let Some(resolved) = resolve(&cap[1]) {
            return Some(resolved);
        }
    }

    None
}

const OA_BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Sitasia/0.5";

async fn send_oa_request(client: &Client, url: &Url) -> CoreResult<reqwest::Response> {
    let build_req = |c: &Client| {
        c.get(url.clone())
            .timeout(std::time::Duration::from_secs(45))
            .header(reqwest::header::USER_AGENT, OA_BROWSER_UA)
            .header(
                reqwest::header::ACCEPT,
                "application/pdf,application/octet-stream;q=0.9,text/html;q=0.5,*/*;q=0.3",
            )
    };

    match build_req(client).send().await {
        Ok(resp) => Ok(resp.error_for_status()?),
        Err(err) => {
            // Indonesian campus OJS journals (*.ac.id) often omit intermediate CA certs.
            // Only retry on transport/TLS errors for an already SSRF-validated public HTTPS URL.
            if url.scheme() == "https" && (err.is_connect() || err.is_request()) {
                let fallback_client = Client::builder()
                    .danger_accept_invalid_certs(true)
                    .timeout(std::time::Duration::from_secs(45))
                    .user_agent(OA_BROWSER_UA)
                    .build()
                    .map_err(CoreError::from)?;
                let resp = build_req(&fallback_client).send().await?.error_for_status()?;
                Ok(resp)
            } else {
                Err(CoreError::from(err))
            }
        }
    }
}

async fn read_response_capped(
    mut resp: reqwest::Response,
    max_bytes: usize,
) -> CoreResult<(Vec<u8>, Url, Option<String>)> {
    let final_url = validate_oa_pdf_url(resp.url().as_str())?;
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    if let Some(len) = resp.content_length() {
        if len > max_bytes as u64 {
            return Err(CoreError::Lookup(format!(
                "Open Access PDF exceeds maximum allowed size ({max_bytes} bytes)"
            )));
        }
    }

    let mut buf = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err(CoreError::Lookup(format!(
                "Open Access PDF exceeds maximum allowed size ({max_bytes} bytes)"
            )));
        }
        buf.extend_from_slice(&chunk);
    }

    Ok((buf, final_url, content_type))
}

/// Safely download an Open Access PDF candidate, verifying scheme/host before and
/// after redirects, retrying incomplete TLS chains on validated public OJS servers,
/// following OJS HTML landing pages once, enforcing `max_bytes`, and validating `%PDF-`.
pub async fn download_open_access_pdf(
    client: &Client,
    candidate: &OaPdfCandidate,
    max_bytes: usize,
) -> CoreResult<Vec<u8>> {
    let url = validate_oa_pdf_url(&candidate.url)?;
    let resp = send_oa_request(client, &url).await?;
    let (buf, final_url, content_type) = read_response_capped(resp, max_bytes).await?;

    if has_pdf_header(&buf) {
        return Ok(buf);
    }

    if looks_like_html(&buf, content_type.as_deref()) {
        let html = String::from_utf8_lossy(&buf);
        if let Some(pdf_link) = extract_ojs_pdf_url_from_html(&html, final_url.as_str()) {
            let next_url = validate_oa_pdf_url(&pdf_link)?;
            let next_resp = send_oa_request(client, &next_url).await?;
            let (next_buf, _, _) = read_response_capped(next_resp, max_bytes).await?;
            if has_pdf_header(&next_buf) {
                return Ok(next_buf);
            }
        }
    }

    Err(CoreError::Lookup(
        "Remote Open Access URL did not return a valid PDF document".to_string(),
    ))
}

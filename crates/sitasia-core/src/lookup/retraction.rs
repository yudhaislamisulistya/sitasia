use chrono::Utc;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::{CoreError, CoreResult};
use crate::models::normalize_doi;

/// Retraction status metadata resolved from Crossref and/or OpenAlex.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetractionStatus {
    pub retracted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice_doi: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    pub source: String,
    pub checked_at: String,
}

fn non_empty_str(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn format_date_parts(val: Option<&Value>) -> Option<String> {
    let parts = val
        .and_then(|d| d.get("date-parts"))
        .and_then(Value::as_array)
        .and_then(|rows| rows.first())
        .and_then(Value::as_array)?;
    let year = parts.first().and_then(Value::as_i64)?;
    let month = parts.get(1).and_then(Value::as_i64);
    let day = parts.get(2).and_then(Value::as_i64);
    match (month, day) {
        (Some(m), Some(d)) => Some(format!("{year:04}-{m:02}-{d:02}")),
        (Some(m), None) => Some(format!("{year:04}-{m:02}")),
        _ => Some(format!("{year:04}")),
    }
}

/// Inspect a Crossref work `message` object for retraction signals.
pub fn detect_crossref_retraction_value(msg: &Value) -> RetractionStatus {
    let checked_at = Utc::now().to_rfc3339();

    // 1. relation.is-retracted-by
    if let Some(items) = msg
        .get("relation")
        .and_then(|r| r.get("is-retracted-by"))
        .and_then(Value::as_array)
    {
        if let Some(first) = items.first() {
            let notice_doi = non_empty_str(first.get("id")).map(|d| normalize_doi(&d));
            return RetractionStatus {
                retracted: true,
                reason: Some("Retracted per Crossref relation (is-retracted-by)".to_string()),
                notice_doi,
                updated_at: None,
                source: "crossref".to_string(),
                checked_at,
            };
        }
    }

    // 2. update-to entries mentioning retraction
    if let Some(updates) = msg.get("update-to").and_then(Value::as_array) {
        for upd in updates {
            let upd_type = non_empty_str(upd.get("type")).unwrap_or_default();
            let upd_label = non_empty_str(upd.get("label")).unwrap_or_default();
            if upd_type.to_ascii_lowercase().contains("retract")
                || upd_label.to_ascii_lowercase().contains("retract")
            {
                return RetractionStatus {
                    retracted: true,
                    reason: Some(if !upd_label.is_empty() {
                        upd_label
                    } else {
                        "Retracted per Crossref update notice".to_string()
                    }),
                    notice_doi: non_empty_str(upd.get("DOI")).map(|d| normalize_doi(&d)),
                    updated_at: format_date_parts(upd.get("updated")),
                    source: "crossref".to_string(),
                    checked_at,
                };
            }
        }
    }

    // 3. assertion entries mentioning retraction
    if let Some(assertions) = msg.get("assertion").and_then(Value::as_array) {
        for assertion in assertions {
            let name = non_empty_str(assertion.get("name")).unwrap_or_default();
            let value = non_empty_str(assertion.get("value")).unwrap_or_default();
            let label = non_empty_str(assertion.get("label")).unwrap_or_default();
            if name.to_ascii_lowercase().contains("retract")
                || value.to_ascii_lowercase().contains("retract")
                || label.to_ascii_lowercase().contains("retract")
            {
                let reason = if !value.is_empty() {
                    value
                } else if !label.is_empty() {
                    label
                } else {
                    "Retracted per Crossref publisher assertion".to_string()
                };
                return RetractionStatus {
                    retracted: true,
                    reason: Some(reason),
                    notice_doi: None,
                    updated_at: None,
                    source: "crossref".to_string(),
                    checked_at,
                };
            }
        }
    }

    // 4. Title explicitly prefixed with "Retracted:" or "Retracted Article:"
    if let Some(title) = msg
        .get("title")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(Value::as_str)
    {
        let lower = title.trim().to_ascii_lowercase();
        if lower.starts_with("retracted:") || lower.starts_with("retracted article:") {
            return RetractionStatus {
                retracted: true,
                reason: Some("Title marked as retracted in Crossref".to_string()),
                notice_doi: None,
                updated_at: None,
                source: "crossref".to_string(),
                checked_at,
            };
        }
    }

    RetractionStatus {
        retracted: false,
        reason: None,
        notice_doi: None,
        updated_at: None,
        source: "crossref".to_string(),
        checked_at,
    }
}

/// Parse a Crossref `/works/{doi}` JSON payload into a `RetractionStatus`.
pub fn parse_crossref_retraction_json(body: &str) -> CoreResult<RetractionStatus> {
    let root: Value = serde_json::from_str(body)
        .map_err(|e| CoreError::Lookup(format!("Crossref retraction JSON: {e}")))?;
    let msg = root.get("message").unwrap_or(&root);
    Ok(detect_crossref_retraction_value(msg))
}

/// Parse an OpenAlex `/works/...` JSON payload into a `RetractionStatus`.
pub fn parse_openalex_retraction_json(body: &str) -> CoreResult<RetractionStatus> {
    let root: Value = serde_json::from_str(body)
        .map_err(|e| CoreError::Lookup(format!("OpenAlex retraction JSON: {e}")))?;
    let retracted = root
        .get("is_retracted")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Ok(RetractionStatus {
        retracted,
        reason: retracted.then(|| "Marked as retracted in OpenAlex".to_string()),
        notice_doi: None,
        updated_at: non_empty_str(root.get("updated_date")),
        source: "openalex".to_string(),
        checked_at: Utc::now().to_rfc3339(),
    })
}

/// Persist retraction check fields inside `items.extra_json` without requiring
/// a breaking database schema migration.
pub fn apply_retraction_to_extra(extra: &mut Value, status: &RetractionStatus) {
    if !extra.is_object() {
        *extra = Value::Object(Map::new());
    }
    let Some(map) = extra.as_object_mut() else {
        return;
    };

    map.insert("retracted".to_string(), Value::Bool(status.retracted));
    map.insert(
        "retraction_source".to_string(),
        Value::String(status.source.clone()),
    );
    map.insert(
        "retraction_checked_at".to_string(),
        Value::String(status.checked_at.clone()),
    );

    if let Some(reason) = &status.reason {
        map.insert("retraction_reason".to_string(), Value::String(reason.clone()));
    } else {
        map.remove("retraction_reason");
    }

    if let Some(notice_doi) = &status.notice_doi {
        map.insert(
            "retraction_notice_doi".to_string(),
            Value::String(notice_doi.clone()),
        );
    } else {
        map.remove("retraction_notice_doi");
    }
}

/// Check retraction status for a DOI using Crossref first, then OpenAlex.
pub async fn check_retraction(client: &Client, doi: &str) -> CoreResult<RetractionStatus> {
    let normalized = normalize_doi(doi);
    if normalized.is_empty() {
        return Err(CoreError::InvalidIdentifier(
            "DOI is empty for retraction check".to_string(),
        ));
    }
    let encoded = urlencoding::encode(&normalized);

    let crossref_url = format!("https://api.crossref.org/works/{encoded}");
    let mut crossref_status: Option<RetractionStatus> = None;
    let mut crossref_err: Option<String> = None;

    match client.get(crossref_url).send().await {
        Ok(resp) if resp.status().is_success() => match resp.text().await {
            Ok(body) => match parse_crossref_retraction_json(&body) {
                Ok(status) => {
                    if status.retracted {
                        return Ok(status);
                    }
                    crossref_status = Some(status);
                }
                Err(e) => crossref_err = Some(e.to_string()),
            },
            Err(e) => crossref_err = Some(e.to_string()),
        },
        Ok(resp) => crossref_err = Some(format!("Crossref HTTP {}", resp.status())),
        Err(e) => crossref_err = Some(e.to_string()),
    }

    let openalex_url =
        format!("https://api.openalex.org/works/https://doi.org/{encoded}?select=id,doi,is_retracted,updated_date");
    let openalex_err: Option<String>;
    match client.get(openalex_url).send().await {
        Ok(resp) if resp.status().is_success() => match resp.text().await {
            Ok(body) => match parse_openalex_retraction_json(&body) {
                Ok(status) => {
                    if status.retracted {
                        return Ok(status);
                    }
                    return Ok(crossref_status.unwrap_or(status));
                }
                Err(e) => openalex_err = Some(e.to_string()),
            },
            Err(e) => openalex_err = Some(e.to_string()),
        },
        Ok(resp) => openalex_err = Some(format!("OpenAlex HTTP {}", resp.status())),
        Err(e) => openalex_err = Some(e.to_string()),
    }

    if let Some(status) = crossref_status {
        return Ok(status);
    }

    Err(CoreError::Lookup(format!(
        "Retraction check failed (Crossref: {}; OpenAlex: {})",
        crossref_err.unwrap_or_else(|| "unavailable".to_string()),
        openalex_err.unwrap_or_else(|| "unavailable".to_string())
    )))
}

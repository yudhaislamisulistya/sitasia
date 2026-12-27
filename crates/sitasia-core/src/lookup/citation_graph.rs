use std::collections::HashSet;

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{CoreError, CoreResult};
use crate::models::normalize_doi;

/// Compact scholarly paper node returned in an OpenAlex citation graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphPaper {
    pub id: String,
    pub openalex_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doi: Option<String>,
    pub title: String,
    pub authors: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub venue: Option<String>,
    pub cited_by_count: u64,
    pub relation: String,
}

/// Directed relationship between two citation graph nodes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphEdge {
    pub source: String,
    pub target: String,
    pub kind: String,
}

/// Journal / venue impact metrics resolved from OpenAlex `/sources`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JournalMetrics {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issn: Option<String>,
    pub cited_by_count: u64,
    pub works_count: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub h_index: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub two_yr_mean_citedness: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimated_quartile: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_oa: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_doaj: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country_code: Option<String>,
}

/// Full citation discovery graph around a seed publication.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CitationGraph {
    pub seed: GraphPaper,
    pub nodes: Vec<GraphPaper>,
    pub edges: Vec<GraphEdge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub journal_metrics: Option<JournalMetrics>,
}

fn non_empty_str(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn short_openalex_id(raw: &str) -> String {
    raw.trim()
        .rsplit('/')
        .next()
        .unwrap_or(raw.trim())
        .to_string()
}

fn estimate_quartile(two_yr_mean: Option<f64>, h_index: Option<u64>) -> Option<String> {
    if two_yr_mean.is_none() && h_index.is_none() {
        return None;
    }
    let mean = two_yr_mean.unwrap_or(0.0);
    let h = h_index.unwrap_or(0);
    let q = if mean >= 4.0 || h >= 100 {
        "Q1"
    } else if mean >= 2.0 || h >= 50 {
        "Q2"
    } else if mean >= 0.8 || h >= 20 {
        "Q3"
    } else {
        "Q4"
    };
    Some(q.to_string())
}

/// Parse an OpenAlex work JSON object into a compact `GraphPaper`.
pub fn parse_openalex_work_summary(val: &Value, relation: &str) -> Option<GraphPaper> {
    let openalex_id = non_empty_str(val.get("id"))?;
    let id = short_openalex_id(&openalex_id);
    if id.is_empty() {
        return None;
    }

    let title = non_empty_str(val.get("display_name"))
        .or_else(|| non_empty_str(val.get("title")))
        .unwrap_or_else(|| "Untitled".to_string());

    let doi = non_empty_str(val.get("doi"))
        .map(|d| normalize_doi(&d))
        .filter(|d| !d.is_empty());

    let authors = val
        .get("authorships")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    a.get("author")
                        .and_then(|au| non_empty_str(au.get("display_name")))
                        .or_else(|| non_empty_str(a.get("raw_author_name")))
                })
                .take(6)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let year = val
        .get("publication_year")
        .and_then(Value::as_i64)
        .map(|y| y as i32);

    let venue = val
        .get("primary_location")
        .and_then(|pl| pl.get("source"))
        .and_then(|src| non_empty_str(src.get("display_name")));

    let cited_by_count = val
        .get("cited_by_count")
        .and_then(Value::as_u64)
        .unwrap_or(0);

    Some(GraphPaper {
        id,
        openalex_id,
        doi,
        title,
        authors,
        year,
        venue,
        cited_by_count,
        relation: relation.to_string(),
    })
}

/// Parse an OpenAlex `/works?filter=...` JSON list response.
pub fn parse_openalex_works_list(body: &str, relation: &str) -> CoreResult<Vec<GraphPaper>> {
    let root: Value = serde_json::from_str(body)
        .map_err(|e| CoreError::Lookup(format!("OpenAlex works list JSON: {e}")))?;
    let results = root
        .get("results")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|w| parse_openalex_work_summary(w, relation))
                .collect()
        })
        .unwrap_or_default();
    Ok(results)
}

/// Parse an OpenAlex `/sources/{id}` JSON response into `JournalMetrics`.
pub fn parse_openalex_source_metrics(body: &str) -> CoreResult<JournalMetrics> {
    let root: Value = serde_json::from_str(body)
        .map_err(|e| CoreError::Lookup(format!("OpenAlex source metrics JSON: {e}")))?;

    let stats = root.get("summary_stats");
    let h_index = stats.and_then(|s| s.get("h_index")).and_then(Value::as_u64);
    let two_yr_mean_citedness = stats
        .and_then(|s| s.get("2yr_mean_citedness"))
        .and_then(Value::as_f64);

    Ok(JournalMetrics {
        source_name: non_empty_str(root.get("display_name")),
        issn: non_empty_str(root.get("issn_l")),
        cited_by_count: root
            .get("cited_by_count")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        works_count: root
            .get("works_count")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        h_index,
        two_yr_mean_citedness,
        estimated_quartile: estimate_quartile(two_yr_mean_citedness, h_index),
        is_oa: root.get("is_oa").and_then(Value::as_bool),
        is_doaj: root.get("is_in_doaj").and_then(Value::as_bool),
        country_code: non_empty_str(root.get("country_code")),
    })
}

/// Assemble a deduplicated `CitationGraph` with directed edges around `seed`.
pub fn build_citation_graph(
    seed: GraphPaper,
    references: Vec<GraphPaper>,
    cited_by: Vec<GraphPaper>,
    related: Vec<GraphPaper>,
    journal_metrics: Option<JournalMetrics>,
) -> CitationGraph {
    let mut seen_nodes = HashSet::new();
    let mut seen_edges = HashSet::new();
    let mut nodes = Vec::new();
    let mut edges = Vec::new();

    seen_nodes.insert(seed.id.clone());
    nodes.push(seed.clone());

    let mut push_edge = |source: String, target: String, kind: &str| {
        if source == target {
            return;
        }
        let key = (source.clone(), target.clone(), kind.to_string());
        if seen_edges.insert(key) {
            edges.push(GraphEdge {
                source,
                target,
                kind: kind.to_string(),
            });
        }
    };

    for paper in references {
        push_edge(seed.id.clone(), paper.id.clone(), "cites");
        if seen_nodes.insert(paper.id.clone()) {
            nodes.push(paper);
        }
    }

    for paper in cited_by {
        push_edge(paper.id.clone(), seed.id.clone(), "cites");
        if seen_nodes.insert(paper.id.clone()) {
            nodes.push(paper);
        }
    }

    for paper in related {
        push_edge(seed.id.clone(), paper.id.clone(), "related");
        if seen_nodes.insert(paper.id.clone()) {
            nodes.push(paper);
        }
    }

    CitationGraph {
        seed,
        nodes,
        edges,
        journal_metrics,
    }
}

fn extract_short_id_list(work: &Value, field: &str, limit: usize) -> Vec<String> {
    work.get(field)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(short_openalex_id)
                .filter(|id| !id.is_empty())
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
}

async fn fetch_works_by_ids(
    client: &Client,
    ids: &[String],
    relation: &str,
    limit: usize,
) -> Vec<GraphPaper> {
    if ids.is_empty() {
        return Vec::new();
    }
    let joined = ids.join("|");
    let url = format!(
        "https://api.openalex.org/works?filter=openalex:{}&per-page={}",
        urlencoding::encode(&joined),
        limit
    );
    match client.get(url).send().await {
        Ok(resp) if resp.status().is_success() => match resp.text().await {
            Ok(body) => parse_openalex_works_list(&body, relation).unwrap_or_default(),
            Err(_) => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// Fetch a citation graph, related papers, and journal metrics from OpenAlex.
pub async fn fetch_citation_graph(
    client: &Client,
    doi: Option<&str>,
    title: Option<&str>,
    max_per_group: usize,
) -> CoreResult<CitationGraph> {
    let limit = max_per_group.clamp(1, 15);
    let normalized_doi = doi.map(normalize_doi).filter(|d| !d.is_empty());
    let clean_title = title.map(str::trim).filter(|t| !t.is_empty());

    let seed_value: Value = if let Some(d) = normalized_doi {
        let url = format!(
            "https://api.openalex.org/works/https://doi.org/{}",
            urlencoding::encode(&d)
        );
        let resp = client.get(url).send().await?.error_for_status()?;
        let body = resp.text().await?;
        serde_json::from_str(&body)
            .map_err(|e| CoreError::Lookup(format!("OpenAlex seed work JSON: {e}")))?
    } else if let Some(t) = clean_title {
        let url = format!(
            "https://api.openalex.org/works?search={}&per-page=1",
            urlencoding::encode(t)
        );
        let resp = client.get(url).send().await?.error_for_status()?;
        let body = resp.text().await?;
        let root: Value = serde_json::from_str(&body)
            .map_err(|e| CoreError::Lookup(format!("OpenAlex search JSON: {e}")))?;
        root.get("results")
            .and_then(Value::as_array)
            .and_then(|arr| arr.first())
            .cloned()
            .ok_or_else(|| {
                CoreError::Lookup(format!("No OpenAlex paper found matching '{t}'"))
            })?
    } else {
        return Err(CoreError::InvalidIdentifier(
            "Provide a DOI or title to build a citation graph".to_string(),
        ));
    };

    let seed = parse_openalex_work_summary(&seed_value, "seed")
        .ok_or_else(|| CoreError::Lookup("OpenAlex response missing seed work ID".to_string()))?;

    let ref_ids = extract_short_id_list(&seed_value, "referenced_works", limit);
    let rel_ids = extract_short_id_list(&seed_value, "related_works", limit);

    let references = fetch_works_by_ids(client, &ref_ids, "reference", limit).await;
    let related = fetch_works_by_ids(client, &rel_ids, "related", limit).await;

    let citing_url = format!(
        "https://api.openalex.org/works?filter=cites:{}&sort=cited_by_count:desc&per-page={}",
        urlencoding::encode(&seed.id),
        limit
    );
    let cited_by = match client.get(citing_url).send().await {
        Ok(resp) if resp.status().is_success() => match resp.text().await {
            Ok(body) => parse_openalex_works_list(&body, "cited_by").unwrap_or_default(),
            Err(_) => Vec::new(),
        },
        _ => Vec::new(),
    };

    let source_id = seed_value
        .get("primary_location")
        .and_then(|pl| pl.get("source"))
        .and_then(|src| non_empty_str(src.get("id")))
        .map(|s| short_openalex_id(&s));

    let journal_metrics = if let Some(sid) = source_id.filter(|s| !s.is_empty()) {
        let src_url = format!(
            "https://api.openalex.org/sources/{}",
            urlencoding::encode(&sid)
        );
        match client.get(src_url).send().await {
            Ok(resp) if resp.status().is_success() => match resp.text().await {
                Ok(body) => parse_openalex_source_metrics(&body).ok(),
                Err(_) => None,
            },
            _ => None,
        }
    } else {
        None
    };

    Ok(build_citation_graph(
        seed,
        references,
        cited_by,
        related,
        journal_metrics,
    ))
}

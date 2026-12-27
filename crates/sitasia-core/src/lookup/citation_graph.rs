use std::collections::{HashMap, HashSet};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{CoreError, CoreResult};
use crate::models::normalize_doi;

fn default_edge_weight() -> f32 {
    1.0
}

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
    #[serde(default)]
    pub cluster_id: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic: Option<String>,
    #[serde(default)]
    pub degree: u32,
}

/// Thematic cluster summary for VOSviewer-style node coloring and legend pills.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphCluster {
    pub id: u32,
    pub label: String,
    pub count: usize,
}

/// Weighted relationship between two citation graph nodes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphEdge {
    pub source: String,
    pub target: String,
    pub kind: String,
    #[serde(default = "default_edge_weight")]
    pub weight: f32,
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
    #[serde(default)]
    pub clusters: Vec<GraphCluster>,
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

fn extract_primary_topic(val: &Value) -> Option<String> {
    val.get("primary_topic")
        .and_then(|pt| non_empty_str(pt.get("display_name")))
        .or_else(|| {
            val.get("topics")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|t| non_empty_str(t.get("display_name")))
        })
        .or_else(|| {
            val.get("concepts")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|c| non_empty_str(c.get("display_name")))
        })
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

    let topic = extract_primary_topic(val);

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
        cluster_id: 0,
        topic,
        degree: 0,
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

fn parse_openalex_works_list_with_refs(
    body: &str,
    relation: &str,
) -> (Vec<GraphPaper>, HashMap<String, Vec<String>>) {
    let Ok(root) = serde_json::from_str::<Value>(body) else {
        return (Vec::new(), HashMap::new());
    };
    let mut papers = Vec::new();
    let mut ref_map = HashMap::new();
    if let Some(arr) = root.get("results").and_then(Value::as_array) {
        for w in arr {
            if let Some(paper) = parse_openalex_work_summary(w, relation) {
                let refs = extract_short_id_list(w, "referenced_works", 80);
                ref_map.insert(paper.id.clone(), refs);
                papers.push(paper);
            }
        }
    }
    (papers, ref_map)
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

fn assign_clusters(nodes: &mut [GraphPaper]) -> Vec<GraphCluster> {
    let mut label_counts: HashMap<String, usize> = HashMap::new();
    let node_labels: Vec<String> = nodes
        .iter()
        .map(|n| {
            if let Some(topic) = n.topic.as_deref().filter(|t| !t.trim().is_empty()) {
                topic.trim().to_string()
            } else {
                match n.relation.as_str() {
                    "reference" => "Foundational References".to_string(),
                    "cited_by" => "Citing Works".to_string(),
                    "related" => "Related Works".to_string(),
                    _ => "Core Paper".to_string(),
                }
            }
        })
        .collect();

    for label in &node_labels {
        *label_counts.entry(label.clone()).or_insert(0) += 1;
    }

    // Order clusters largest-first, keeping seed's cluster readable at low index.
    let seed_label = node_labels.first().cloned();
    let mut sorted_labels: Vec<(String, usize)> = label_counts.into_iter().collect();
    sorted_labels.sort_by(|a, b| {
        let a_seed = seed_label.as_deref() == Some(a.0.as_str());
        let b_seed = seed_label.as_deref() == Some(b.0.as_str());
        b_seed
            .cmp(&a_seed)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.0.cmp(&b.0))
    });

    // Cap distinct visual clusters to 6 + "Other Topics" so colors stay crisp
    const MAX_CLUSTERS: usize = 6;
    let mut label_to_id: HashMap<String, u32> = HashMap::new();
    let mut clusters: Vec<GraphCluster> = Vec::new();
    let mut other_count = 0usize;

    for (idx, (label, count)) in sorted_labels.into_iter().enumerate() {
        if idx < MAX_CLUSTERS {
            let cid = idx as u32;
            label_to_id.insert(label.clone(), cid);
            clusters.push(GraphCluster {
                id: cid,
                label,
                count,
            });
        } else {
            other_count += count;
            label_to_id.insert(label, MAX_CLUSTERS as u32);
        }
    }
    if other_count > 0 {
        clusters.push(GraphCluster {
            id: MAX_CLUSTERS as u32,
            label: "Other Topics".to_string(),
            count: other_count,
        });
    }

    for (node, label) in nodes.iter_mut().zip(node_labels.into_iter()) {
        node.cluster_id = *label_to_id.get(&label).unwrap_or(&0);
    }

    clusters
}

/// Assemble a VOSviewer-inspired deduplicated `CitationGraph` with inter-node
/// citation, co-citation, shared-author, and shared-topic edges plus cluster labels.
pub fn build_enriched_citation_graph(
    seed: GraphPaper,
    references: Vec<GraphPaper>,
    cited_by: Vec<GraphPaper>,
    related: Vec<GraphPaper>,
    journal_metrics: Option<JournalMetrics>,
    ref_map: &HashMap<String, Vec<String>>,
) -> CitationGraph {
    let mut seen_nodes = HashSet::new();
    let mut seen_edges = HashSet::new();
    let mut nodes = Vec::new();
    let mut edges = Vec::new();

    seen_nodes.insert(seed.id.clone());
    nodes.push(seed.clone());

    let mut push_edge = |source: String, target: String, kind: &str, weight: f32| {
        if source == target {
            return;
        }
        let key = if kind == "cites" {
            (source.clone(), target.clone(), kind.to_string())
        } else if source < target {
            (source.clone(), target.clone(), kind.to_string())
        } else {
            (target.clone(), source.clone(), kind.to_string())
        };
        if seen_edges.insert(key) {
            edges.push(GraphEdge {
                source,
                target,
                kind: kind.to_string(),
                weight,
            });
        }
    };

    for paper in references {
        push_edge(seed.id.clone(), paper.id.clone(), "cites", 1.8);
        if seen_nodes.insert(paper.id.clone()) {
            nodes.push(paper);
        }
    }

    for paper in cited_by {
        push_edge(paper.id.clone(), seed.id.clone(), "cites", 1.8);
        if seen_nodes.insert(paper.id.clone()) {
            nodes.push(paper);
        }
    }

    for paper in related {
        push_edge(seed.id.clone(), paper.id.clone(), "related", 1.2);
        if seen_nodes.insert(paper.id.clone()) {
            nodes.push(paper);
        }
    }

    // 1. Direct inter-paper citations among all fetched nodes
    let node_id_set: HashSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
    for node in &nodes {
        if let Some(refs) = ref_map.get(&node.id) {
            for target_id in refs {
                if target_id != &node.id && node_id_set.contains(target_id.as_str()) {
                    push_edge(node.id.clone(), target_id.clone(), "cites", 1.5);
                }
            }
        }
    }

    // 2. Bibliographic coupling / co-citation edges (shared referenced works >= 2)
    let ref_sets: HashMap<&str, HashSet<&str>> = nodes
        .iter()
        .filter_map(|n| {
            let refs = ref_map.get(&n.id)?;
            if refs.is_empty() {
                return None;
            }
            Some((n.id.as_str(), refs.iter().map(String::as_str).collect()))
        })
        .collect();

    let mut coupling_per_node: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    for i in 1..nodes.len() {
        let Some(set_a) = ref_sets.get(nodes[i].id.as_str()) else {
            continue;
        };
        for j in (i + 1)..nodes.len() {
            let Some(set_b) = ref_sets.get(nodes[j].id.as_str()) else {
                continue;
            };
            let shared = set_a.intersection(set_b).count();
            if shared >= 2 {
                coupling_per_node.entry(i).or_default().push((j, shared));
                coupling_per_node.entry(j).or_default().push((i, shared));
            }
        }
    }
    for (i, mut peers) in coupling_per_node {
        peers.sort_by(|a, b| b.1.cmp(&a.1));
        for (j, shared) in peers.into_iter().take(4) {
            let w = (0.7 + (shared as f32) * 0.25).min(2.4);
            push_edge(nodes[i].id.clone(), nodes[j].id.clone(), "co_cited", w);
        }
    }

    // 3. Shared author edges between non-seed nodes
    let author_sets: Vec<HashSet<String>> = nodes
        .iter()
        .map(|n| {
            n.authors
                .iter()
                .map(|a| a.trim().to_ascii_lowercase())
                .filter(|a| a.contains(' ') && a.len() >= 5)
                .collect()
        })
        .collect();
    for i in 1..nodes.len() {
        if author_sets[i].is_empty() {
            continue;
        }
        let mut added = 0usize;
        for j in (i + 1)..nodes.len() {
            if added >= 3 {
                break;
            }
            if !author_sets[i].is_disjoint(&author_sets[j]) {
                push_edge(
                    nodes[i].id.clone(),
                    nodes[j].id.clone(),
                    "shared_author",
                    1.2,
                );
                added += 1;
            }
        }
    }

    // 4. Shared topic edges (keeps clusters visually knitted together like VOSviewer)
    let mut by_topic: HashMap<String, Vec<usize>> = HashMap::new();
    for (idx, n) in nodes.iter().enumerate().skip(1) {
        if let Some(topic) = n.topic.as_deref().map(|t| t.trim().to_ascii_lowercase()) {
            if !topic.is_empty() {
                by_topic.entry(topic).or_default().push(idx);
            }
        }
    }
    for (_, mut members) in by_topic {
        if members.len() < 2 {
            continue;
        }
        members.sort_by(|&a, &b| nodes[b].cited_by_count.cmp(&nodes[a].cited_by_count));
        for k in 1..members.len() {
            let a = members[0];
            let b = members[k];
            push_edge(nodes[a].id.clone(), nodes[b].id.clone(), "shared_topic", 0.75);
            if k + 1 < members.len() && k <= 6 {
                push_edge(
                    nodes[members[k]].id.clone(),
                    nodes[members[k + 1]].id.clone(),
                    "shared_topic",
                    0.65,
                );
            }
        }
    }

    // Compute clusters and node degree
    let clusters = assign_clusters(&mut nodes);
    let mut degree_map: HashMap<&str, u32> = HashMap::new();
    for e in &edges {
        *degree_map.entry(e.source.as_str()).or_insert(0) += 1;
        *degree_map.entry(e.target.as_str()).or_insert(0) += 1;
    }
    for n in &mut nodes {
        n.degree = *degree_map.get(n.id.as_str()).unwrap_or(&0);
    }
    let seed_updated = nodes[0].clone();

    CitationGraph {
        seed: seed_updated,
        nodes,
        edges,
        clusters,
        journal_metrics,
    }
}

/// Assemble a deduplicated `CitationGraph` with directed edges around `seed`.
pub fn build_citation_graph(
    seed: GraphPaper,
    references: Vec<GraphPaper>,
    cited_by: Vec<GraphPaper>,
    related: Vec<GraphPaper>,
    journal_metrics: Option<JournalMetrics>,
) -> CitationGraph {
    let empty = HashMap::new();
    build_enriched_citation_graph(seed, references, cited_by, related, journal_metrics, &empty)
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

async fn fetch_works_by_ids_with_refs(
    client: &Client,
    ids: &[String],
    relation: &str,
    limit: usize,
) -> (Vec<GraphPaper>, HashMap<String, Vec<String>>) {
    if ids.is_empty() {
        return (Vec::new(), HashMap::new());
    }
    let joined = ids.join("|");
    let url = format!(
        "https://api.openalex.org/works?filter=openalex:{}&per-page={}",
        urlencoding::encode(&joined),
        limit
    );
    match client.get(url).send().await {
        Ok(resp) if resp.status().is_success() => match resp.text().await {
            Ok(body) => parse_openalex_works_list_with_refs(&body, relation),
            Err(_) => (Vec::new(), HashMap::new()),
        },
        _ => (Vec::new(), HashMap::new()),
    }
}

/// Fetch a rich VOSviewer-style citation graph, related papers, inter-paper links,
/// topic clusters, and journal metrics from OpenAlex.
pub async fn fetch_citation_graph(
    client: &Client,
    doi: Option<&str>,
    title: Option<&str>,
    max_per_group: usize,
) -> CoreResult<CitationGraph> {
    let limit = max_per_group.clamp(1, 25);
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

    let mut ref_map: HashMap<String, Vec<String>> = HashMap::new();
    let seed_refs = extract_short_id_list(&seed_value, "referenced_works", 80);
    let ref_ids: Vec<String> = seed_refs.iter().take(limit).cloned().collect();
    ref_map.insert(seed.id.clone(), seed_refs);

    let rel_ids = extract_short_id_list(&seed_value, "related_works", limit);

    let (references, ref_children) =
        fetch_works_by_ids_with_refs(client, &ref_ids, "reference", limit).await;
    let (related, rel_children) =
        fetch_works_by_ids_with_refs(client, &rel_ids, "related", limit).await;
    ref_map.extend(ref_children);
    ref_map.extend(rel_children);

    let citing_url = format!(
        "https://api.openalex.org/works?filter=cites:{}&sort=cited_by_count:desc&per-page={}",
        urlencoding::encode(&seed.id),
        limit
    );
    let (cited_by, citing_children) = match client.get(citing_url).send().await {
        Ok(resp) if resp.status().is_success() => match resp.text().await {
            Ok(body) => parse_openalex_works_list_with_refs(&body, "cited_by"),
            Err(_) => (Vec::new(), HashMap::new()),
        },
        _ => (Vec::new(), HashMap::new()),
    };
    ref_map.extend(citing_children);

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

    Ok(build_enriched_citation_graph(
        seed,
        references,
        cited_by,
        related,
        journal_metrics,
        &ref_map,
    ))
}

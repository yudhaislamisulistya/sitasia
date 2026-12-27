use std::collections::HashSet;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use strsim::{jaro_winkler, normalized_levenshtein};
use uuid::Uuid;

use crate::models::{normalize_doi, normalize_title, Item};

/// Configuration for fuzzy duplicate detection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DedupConfig {
    pub title_similarity_threshold: f64,
}

impl Default for DedupConfig {
    fn default() -> Self {
        Self {
            title_similarity_threshold: 0.88,
        }
    }
}

/// Explanation for why two items were flagged as potential duplicates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DuplicateReason {
    ExactDoi,
    ExactArxivId,
    ExactIsbn,
    ExactPmid,
    FuzzyTitleMatch {
        title_similarity: f64,
        year_match: bool,
        author_overlap: f64,
    },
}

/// A detected pair of potential duplicate items.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DuplicateCandidate {
    pub primary_id: Uuid,
    pub duplicate_id: Uuid,
    pub confidence: f64,
    pub reason: DuplicateReason,
}

fn normalized_opt(val: Option<&str>) -> Option<String> {
    val.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
}

fn author_family_set(item: &Item) -> HashSet<String> {
    item.authors
        .iter()
        .map(|a| a.family_or_literal().trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

fn compute_author_overlap(a: &Item, b: &Item) -> (bool, f64) {
    let set_a = author_family_set(a);
    let set_b = author_family_set(b);
    if set_a.is_empty() || set_b.is_empty() {
        return (false, 0.0);
    }
    let intersection = set_a.intersection(&set_b).count();
    let min_len = set_a.len().min(set_b.len());
    (true, intersection as f64 / min_len as f64)
}

fn normalized_isbn(val: Option<&str>) -> Option<String> {
    let compact: String = val?
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_uppercase();
    (!compact.is_empty()).then_some(compact)
}

/// Detect potential duplicate pairs among active (non-trashed, non-deleted) items.
pub fn find_duplicates(items: &[Item], config: &DedupConfig) -> Vec<DuplicateCandidate> {
    let active: Vec<&Item> = items
        .iter()
        .filter(|item| !item.is_trashed && item.deleted_at.is_none())
        .collect();

    let mut candidates = Vec::new();

    for i in 0..active.len() {
        let a = active[i];
        let a_doi = a.doi.as_deref().map(normalize_doi).filter(|s| !s.is_empty());
        let a_arxiv = normalized_opt(a.arxiv_id.as_deref());
        let a_isbn = normalized_isbn(a.isbn.as_deref());
        let a_pmid = normalized_opt(a.pmid.as_deref());
        let a_title = normalize_title(&a.title);

        for b in active.iter().skip(i + 1) {
            let b_doi = b.doi.as_deref().map(normalize_doi).filter(|s| !s.is_empty());
            if a_doi.is_some() && a_doi == b_doi {
                candidates.push(DuplicateCandidate {
                    primary_id: a.id,
                    duplicate_id: b.id,
                    confidence: 1.0,
                    reason: DuplicateReason::ExactDoi,
                });
                continue;
            }

            let b_arxiv = normalized_opt(b.arxiv_id.as_deref());
            if a_arxiv.is_some() && a_arxiv == b_arxiv {
                candidates.push(DuplicateCandidate {
                    primary_id: a.id,
                    duplicate_id: b.id,
                    confidence: 0.98,
                    reason: DuplicateReason::ExactArxivId,
                });
                continue;
            }

            let b_isbn = normalized_isbn(b.isbn.as_deref());
            if a_isbn.is_some() && a_isbn == b_isbn {
                candidates.push(DuplicateCandidate {
                    primary_id: a.id,
                    duplicate_id: b.id,
                    confidence: 0.98,
                    reason: DuplicateReason::ExactIsbn,
                });
                continue;
            }

            let b_pmid = normalized_opt(b.pmid.as_deref());
            if a_pmid.is_some() && a_pmid == b_pmid {
                candidates.push(DuplicateCandidate {
                    primary_id: a.id,
                    duplicate_id: b.id,
                    confidence: 0.98,
                    reason: DuplicateReason::ExactPmid,
                });
                continue;
            }

            let b_title = normalize_title(&b.title);
            if a_title.is_empty() || b_title.is_empty() {
                continue;
            }

            let lev = normalized_levenshtein(&a_title, &b_title);
            let jw = jaro_winkler(&a_title, &b_title);
            let title_similarity = lev.max(jw);

            if title_similarity < config.title_similarity_threshold {
                continue;
            }

            let year_match = match (a.year, b.year) {
                (Some(ya), Some(yb)) => ya == yb,
                _ => true,
            };
            if !year_match {
                continue;
            }

            let (both_have_authors, author_overlap) = compute_author_overlap(a, b);
            if both_have_authors && author_overlap == 0.0 && title_similarity < 0.94 {
                continue;
            }

            let confidence = (title_similarity * 0.75 + author_overlap * 0.25).clamp(0.0, 0.97);
            candidates.push(DuplicateCandidate {
                primary_id: a.id,
                duplicate_id: b.id,
                confidence,
                reason: DuplicateReason::FuzzyTitleMatch {
                    title_similarity,
                    year_match,
                    author_overlap,
                },
            });
        }
    }

    candidates
}

fn fill_opt(target: &mut Option<String>, source: &Option<String>) {
    let missing = target
        .as_deref()
        .map(|s| s.trim().is_empty())
        .unwrap_or(true);
    if missing {
        if let Some(val) = source.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            *target = Some(val.to_string());
        }
    }
}

/// Merge metadata from `secondary` into `primary` without overwriting existing
/// non-empty values on `primary`. Increments `version`, updates `updated_at`,
/// and refreshes `csl_json`.
pub fn merge_items(primary: &Item, secondary: &Item) -> Item {
    let mut merged = primary.clone();

    if merged.title.trim().is_empty() && !secondary.title.trim().is_empty() {
        merged.title = secondary.title.clone();
    }
    if merged.authors.is_empty() && !secondary.authors.is_empty() {
        merged.authors = secondary.authors.clone();
    }
    if merged.year.is_none() {
        merged.year = secondary.year;
    }

    fill_opt(&mut merged.abstract_text, &secondary.abstract_text);
    fill_opt(&mut merged.date_issued, &secondary.date_issued);
    fill_opt(&mut merged.venue, &secondary.venue);
    fill_opt(&mut merged.volume, &secondary.volume);
    fill_opt(&mut merged.issue, &secondary.issue);
    fill_opt(&mut merged.pages, &secondary.pages);
    fill_opt(&mut merged.publisher, &secondary.publisher);
    fill_opt(&mut merged.doi, &secondary.doi);
    fill_opt(&mut merged.isbn, &secondary.isbn);
    fill_opt(&mut merged.issn, &secondary.issn);
    fill_opt(&mut merged.arxiv_id, &secondary.arxiv_id);
    fill_opt(&mut merged.pmid, &secondary.pmid);
    fill_opt(&mut merged.url, &secondary.url);
    fill_opt(&mut merged.language, &secondary.language);

    if let (Value::Object(dst), Value::Object(src)) =
        (&mut merged.extra_json, &secondary.extra_json)
    {
        for (k, v) in src {
            dst.entry(k.clone()).or_insert_with(|| v.clone());
        }
    } else if !merged.extra_json.is_object() && secondary.extra_json.is_object() {
        merged.extra_json = secondary.extra_json.clone();
    }

    merged.is_favorite = primary.is_favorite || secondary.is_favorite;
    merged.is_read = primary.is_read || secondary.is_read;
    merged.version = primary.version.saturating_add(1);
    merged.updated_at = Utc::now();
    merged.refresh_csl_json();

    merged
}

use std::collections::{HashMap, HashSet};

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

/// Summary returned after a batch "Merge All Duplicates" operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeAllResult {
    pub merged_groups: usize,
    pub removed_count: usize,
    pub remaining_duplicates: usize,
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

fn author_overlap_sets(set_a: &HashSet<String>, set_b: &HashSet<String>) -> (bool, f64) {
    if set_a.is_empty() || set_b.is_empty() {
        return (false, 0.0);
    }
    let intersection = set_a.intersection(set_b).count();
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

struct PreparedItem {
    id: Uuid,
    doi: Option<String>,
    arxiv_id: Option<String>,
    isbn: Option<String>,
    pmid: Option<String>,
    norm_title: String,
    title_char_len: usize,
    year: Option<i32>,
    authors: HashSet<String>,
    tokens: Vec<String>,
}

fn title_tokens(norm_title: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for tok in norm_title.split_whitespace() {
        if tok.len() >= 3 && seen.insert(tok) {
            out.push(tok.to_string());
            if out.len() >= 8 {
                break;
            }
        }
    }
    out
}

fn evaluate_fuzzy_pair(
    a: &PreparedItem,
    b: &PreparedItem,
    threshold: f64,
) -> Option<DuplicateCandidate> {
    if a.norm_title.is_empty() || b.norm_title.is_empty() {
        return None;
    }

    let year_match = match (a.year, b.year) {
        (Some(ya), Some(yb)) => ya == yb,
        _ => true,
    };
    if !year_match {
        return None;
    }

    let title_similarity = if a.norm_title == b.norm_title {
        1.0
    } else {
        let min_len = a.title_char_len.min(b.title_char_len) as f64;
        let max_len = a.title_char_len.max(b.title_char_len) as f64;
        if max_len == 0.0 || (min_len / max_len) < (threshold - 0.15).max(0.0) {
            return None;
        }
        let jw = jaro_winkler(&a.norm_title, &b.norm_title);
        if jw >= threshold {
            if (min_len / max_len) >= threshold {
                jw.max(normalized_levenshtein(&a.norm_title, &b.norm_title))
            } else {
                jw
            }
        } else if (min_len / max_len) >= threshold {
            jw.max(normalized_levenshtein(&a.norm_title, &b.norm_title))
        } else {
            return None;
        }
    };

    if title_similarity < threshold {
        return None;
    }

    let (both_have_authors, author_overlap) = author_overlap_sets(&a.authors, &b.authors);
    if both_have_authors && author_overlap == 0.0 && title_similarity < 0.94 {
        return None;
    }

    let confidence = (title_similarity * 0.75 + author_overlap * 0.25).clamp(0.0, 0.97);
    Some(DuplicateCandidate {
        primary_id: a.id,
        duplicate_id: b.id,
        confidence,
        reason: DuplicateReason::FuzzyTitleMatch {
            title_similarity,
            year_match,
            author_overlap,
        },
    })
}

/// Detect potential duplicate pairs among active (non-trashed, non-deleted) items
/// using O(N) exact identifier maps plus prefix/token blocking for fast fuzzy matching.
pub fn find_duplicates(items: &[Item], config: &DedupConfig) -> Vec<DuplicateCandidate> {
    let threshold = config.title_similarity_threshold.clamp(0.5, 1.0);
    let prepared: Vec<PreparedItem> = items
        .iter()
        .filter(|item| !item.is_trashed && item.deleted_at.is_none())
        .map(|item| {
            let norm_title = normalize_title(&item.title);
            let title_char_len = norm_title.chars().count();
            let tokens = title_tokens(&norm_title);
            PreparedItem {
                id: item.id,
                doi: item.doi.as_deref().map(normalize_doi).filter(|s| !s.is_empty()),
                arxiv_id: normalized_opt(item.arxiv_id.as_deref()),
                isbn: normalized_isbn(item.isbn.as_deref()),
                pmid: normalized_opt(item.pmid.as_deref()),
                norm_title,
                title_char_len,
                year: item.year,
                authors: author_family_set(item),
                tokens,
            }
        })
        .collect();

    let n = prepared.len();
    if n < 2 {
        return Vec::new();
    }

    let mut seen_pairs: HashSet<(usize, usize)> = HashSet::new();
    let mut candidates: Vec<DuplicateCandidate> = Vec::new();

    let mut record_exact_groups = |groups: HashMap<&str, Vec<usize>>,
                                   confidence: f64,
                                   reason: DuplicateReason| {
        for indices in groups.into_values() {
            if indices.len() < 2 {
                continue;
            }
            for x in 0..indices.len() {
                for y in (x + 1)..indices.len() {
                    let (i, j) = if indices[x] < indices[y] {
                        (indices[x], indices[y])
                    } else {
                        (indices[y], indices[x])
                    };
                    if seen_pairs.insert((i, j)) {
                        candidates.push(DuplicateCandidate {
                            primary_id: prepared[i].id,
                            duplicate_id: prepared[j].id,
                            confidence,
                            reason: reason.clone(),
                        });
                    }
                }
            }
        }
    };

    // 1. O(N) exact identifier grouping
    let mut doi_groups: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut arxiv_groups: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut isbn_groups: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut pmid_groups: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut title_groups: HashMap<&str, Vec<usize>> = HashMap::new();

    for (idx, p) in prepared.iter().enumerate() {
        if let Some(d) = p.doi.as_deref() {
            doi_groups.entry(d).or_default().push(idx);
        }
        if let Some(ax) = p.arxiv_id.as_deref() {
            arxiv_groups.entry(ax).or_default().push(idx);
        }
        if let Some(isbn) = p.isbn.as_deref() {
            isbn_groups.entry(isbn).or_default().push(idx);
        }
        if let Some(pmid) = p.pmid.as_deref() {
            pmid_groups.entry(pmid).or_default().push(idx);
        }
        if !p.norm_title.is_empty() {
            title_groups.entry(p.norm_title.as_str()).or_default().push(idx);
        }
    }

    record_exact_groups(doi_groups, 1.0, DuplicateReason::ExactDoi);
    record_exact_groups(arxiv_groups, 0.98, DuplicateReason::ExactArxivId);
    record_exact_groups(isbn_groups, 0.98, DuplicateReason::ExactIsbn);
    record_exact_groups(pmid_groups, 0.98, DuplicateReason::ExactPmid);

    // 2. O(N) exact normalized title matches
    for indices in title_groups.into_values() {
        if indices.len() < 2 {
            continue;
        }
        for x in 0..indices.len() {
            for y in (x + 1)..indices.len() {
                let (i, j) = if indices[x] < indices[y] {
                    (indices[x], indices[y])
                } else {
                    (indices[y], indices[x])
                };
                if seen_pairs.contains(&(i, j)) {
                    continue;
                }
                if let Some(cand) = evaluate_fuzzy_pair(&prepared[i], &prepared[j], threshold) {
                    seen_pairs.insert((i, j));
                    candidates.push(cand);
                }
            }
        }
    }

    // 3. Fuzzy title matching (direct for small libraries, blocked index for large libraries)
    if n <= 120 || threshold < 0.75 {
        for i in 0..n {
            for j in (i + 1)..n {
                if seen_pairs.contains(&(i, j)) {
                    continue;
                }
                if let Some(cand) = evaluate_fuzzy_pair(&prepared[i], &prepared[j], threshold) {
                    seen_pairs.insert((i, j));
                    candidates.push(cand);
                }
            }
        }
    } else {
        let mut prefix_blocks: HashMap<String, Vec<usize>> = HashMap::new();
        let mut token_blocks: HashMap<&str, Vec<usize>> = HashMap::new();
        let mut token_freq: HashMap<&str, usize> = HashMap::new();

        for (idx, p) in prepared.iter().enumerate() {
            let prefix: String = p.norm_title.chars().take(4).collect();
            if prefix.chars().count() >= 3 {
                prefix_blocks.entry(prefix).or_default().push(idx);
            }
            for tok in &p.tokens {
                *token_freq.entry(tok.as_str()).or_insert(0) += 1;
                token_blocks.entry(tok.as_str()).or_default().push(idx);
            }
        }

        let mut check_block = |bucket: &[usize]| {
            if bucket.len() < 2 || bucket.len() > 250 {
                return;
            }
            for x in 0..bucket.len() {
                for y in (x + 1)..bucket.len() {
                    let (i, j) = if bucket[x] < bucket[y] {
                        (bucket[x], bucket[y])
                    } else {
                        (bucket[y], bucket[x])
                    };
                    if seen_pairs.contains(&(i, j)) {
                        continue;
                    }
                    if let Some(cand) = evaluate_fuzzy_pair(&prepared[i], &prepared[j], threshold) {
                        seen_pairs.insert((i, j));
                        candidates.push(cand);
                    }
                }
            }
        };

        for bucket in prefix_blocks.values() {
            check_block(bucket);
        }

        // Only expand the rarest tokens per item (skip mega-buckets like "learning")
        for (idx, p) in prepared.iter().enumerate() {
            let mut ranked: Vec<(&str, usize)> = p
                .tokens
                .iter()
                .map(|t| (t.as_str(), *token_freq.get(t.as_str()).unwrap_or(&usize::MAX)))
                .collect();
            ranked.sort_by_key(|&(_, freq)| freq);
            for (tok, _) in ranked.into_iter().take(4) {
                if let Some(bucket) = token_blocks.get(tok) {
                    if bucket.len() > 250 {
                        continue;
                    }
                    for &other in bucket {
                        if other == idx {
                            continue;
                        }
                        let (i, j) = if idx < other { (idx, other) } else { (other, idx) };
                        if seen_pairs.contains(&(i, j)) {
                            continue;
                        }
                        if let Some(cand) =
                            evaluate_fuzzy_pair(&prepared[i], &prepared[j], threshold)
                        {
                            seen_pairs.insert((i, j));
                            candidates.push(cand);
                        }
                    }
                }
            }
        }
    }

    candidates
}

fn item_richness_score(item: &Item) -> (usize, usize, usize) {
    let mut score = 0usize;
    if item.doi.as_deref().is_some_and(|s| !s.trim().is_empty()) {
        score += 4;
    }
    if item.abstract_text.as_deref().is_some_and(|s| !s.trim().is_empty()) {
        score += 3;
    }
    if !item.authors.is_empty() {
        score += 2;
    }
    if item.venue.as_deref().is_some_and(|s| !s.trim().is_empty()) {
        score += 2;
    }
    if item.year.is_some() {
        score += 1;
    }
    if item.pages.as_deref().is_some_and(|s| !s.trim().is_empty()) {
        score += 1;
    }
    if item.volume.as_deref().is_some_and(|s| !s.trim().is_empty()) {
        score += 1;
    }
    if item.issue.as_deref().is_some_and(|s| !s.trim().is_empty()) {
        score += 1;
    }
    if item.publisher.as_deref().is_some_and(|s| !s.trim().is_empty()) {
        score += 1;
    }
    if item.url.as_deref().is_some_and(|s| !s.trim().is_empty()) {
        score += 1;
    }
    if item.arxiv_id.as_deref().is_some_and(|s| !s.trim().is_empty()) {
        score += 2;
    }
    if item.isbn.as_deref().is_some_and(|s| !s.trim().is_empty()) {
        score += 1;
    }
    let abs_len = item.abstract_text.as_deref().map_or(0, str::len);
    (score, item.authors.len(), abs_len)
}

/// Group overlapping/transitive duplicate pairs via Union-Find into canonical
/// `(primary_id, duplicate_ids)` clusters, picking the richest metadata item as primary.
pub fn group_duplicate_clusters(
    items: &[Item],
    candidates: &[DuplicateCandidate],
) -> Vec<(Uuid, Vec<Uuid>)> {
    if candidates.is_empty() {
        return Vec::new();
    }

    let item_map: HashMap<Uuid, &Item> = items.iter().map(|i| (i.id, i)).collect();
    let mut parent: HashMap<Uuid, Uuid> = HashMap::new();

    fn find(parent: &mut HashMap<Uuid, Uuid>, x: Uuid) -> Uuid {
        let p = *parent.get(&x).unwrap_or(&x);
        if p == x {
            return x;
        }
        let root = find(parent, p);
        parent.insert(x, root);
        root
    }

    for cand in candidates {
        if !item_map.contains_key(&cand.primary_id) || !item_map.contains_key(&cand.duplicate_id) {
            continue;
        }
        parent.entry(cand.primary_id).or_insert(cand.primary_id);
        parent.entry(cand.duplicate_id).or_insert(cand.duplicate_id);
        let ra = find(&mut parent, cand.primary_id);
        let rb = find(&mut parent, cand.duplicate_id);
        if ra != rb {
            parent.insert(rb, ra);
        }
    }

    let all_ids: Vec<Uuid> = parent.keys().copied().collect();
    let mut groups: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for id in all_ids {
        let root = find(&mut parent, id);
        groups.entry(root).or_default().push(id);
    }

    let mut out = Vec::new();
    for (_, mut members) in groups {
        if members.len() < 2 {
            continue;
        }
        members.sort_by(|a, b| {
            let ia = item_map[a];
            let ib = item_map[b];
            item_richness_score(ib)
                .cmp(&item_richness_score(ia))
                .then_with(|| ia.created_at.cmp(&ib.created_at))
                .then_with(|| ia.id.cmp(&ib.id))
        });
        let primary = members[0];
        let dups = members[1..].to_vec();
        out.push((primary, dups));
    }
    out.sort_by_key(|(primary, _)| *primary);
    out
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

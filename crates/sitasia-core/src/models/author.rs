use serde::{Deserialize, Serialize};

/// Structured author name aligned with CSL-JSON and Section 5 DB schema.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Author {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub given: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub literal: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orcid: Option<String>,
}

impl Author {
    /// Construct a personal author with family and optional given name.
    pub fn person(family: impl Into<String>, given: Option<String>) -> Self {
        let family = family.into().trim().to_string();
        let given = given
            .map(|g| g.trim().to_string())
            .filter(|g| !g.is_empty());
        Self {
            given,
            family: (!family.is_empty()).then_some(family),
            literal: None,
            orcid: None,
        }
    }

    /// Construct an institutional or literal author name.
    pub fn institutional(name: impl Into<String>) -> Self {
        Self {
            given: None,
            family: None,
            literal: Some(name.into().trim().to_string()),
            orcid: None,
        }
    }

    /// Parse a free-form author string in `"Family, Given"`, `"Given Family"`,
    /// or single-name institutional form.
    pub fn from_full_name(raw: &str) -> Self {
        let cleaned = raw.trim().trim_matches(|c| c == '{' || c == '}').trim();
        if cleaned.is_empty() {
            return Self::default();
        }

        if let Some((family, given)) = cleaned.split_once(',') {
            let family = family.trim();
            let given = given.trim();
            return Self {
                family: (!family.is_empty()).then(|| family.to_string()),
                given: (!given.is_empty()).then(|| given.to_string()),
                literal: None,
                orcid: None,
            };
        }

        let parts: Vec<&str> = cleaned.split_whitespace().collect();
        match parts.len() {
            0 => Self::default(),
            1 => Self {
                family: Some(parts[0].to_string()),
                given: None,
                literal: None,
                orcid: None,
            },
            _ => {
                let family = parts[parts.len() - 1].to_string();
                let given = parts[..parts.len() - 1].join(" ");
                Self {
                    given: Some(given),
                    family: Some(family),
                    literal: None,
                    orcid: None,
                }
            }
        }
    }

    /// Return the human-readable display name (`"Given Family"` or literal).
    pub fn display_name(&self) -> String {
        if let Some(literal) = &self.literal {
            if !literal.trim().is_empty() {
                return literal.trim().to_string();
            }
        }
        match (&self.given, &self.family) {
            (Some(g), Some(f)) if !g.is_empty() && !f.is_empty() => format!("{g} {f}"),
            (_, Some(f)) if !f.is_empty() => f.clone(),
            (Some(g), _) if !g.is_empty() => g.clone(),
            _ => String::new(),
        }
    }

    /// Format the author in `"Family, Given"` order for BibTeX/RIS export.
    pub fn family_first(&self) -> String {
        if let Some(literal) = &self.literal {
            if !literal.trim().is_empty() {
                return literal.trim().to_string();
            }
        }
        match (&self.family, &self.given) {
            (Some(f), Some(g)) if !f.is_empty() && !g.is_empty() => format!("{f}, {g}"),
            (Some(f), _) if !f.is_empty() => f.clone(),
            (_, Some(g)) if !g.is_empty() => g.clone(),
            _ => String::new(),
        }
    }

    /// Return the family name, falling back to literal or given name.
    pub fn family_or_literal(&self) -> &str {
        self.family
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| self.literal.as_deref().filter(|s| !s.is_empty()))
            .or_else(|| self.given.as_deref().filter(|s| !s.is_empty()))
            .unwrap_or("")
    }
}

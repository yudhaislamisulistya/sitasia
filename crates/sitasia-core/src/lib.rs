//! Core domain logic for Sitasia.
//!
//! Shared by both the self-hosted Axum server (`apps/server`) and the
//! Tauri v2 desktop application (`apps/desktop`).

pub mod ai;
pub mod citation;
pub mod dedup;
pub mod error;
pub mod lookup;
pub mod models;
pub mod parsers;
pub mod pdf;
pub mod plugins;

pub use citation::{format_citation_clusters, CitationClusterEntry};
pub use error::{CoreError, CoreResult};
pub use models::{
    disambiguate_citation_key, generate_citation_key, normalize_doi, normalize_title, Annotation,
    AnnotationType, Attachment, Author, Collection, Item, ItemDraft, ItemType, Note, Tag, User,
    Workspace, WorkspaceMember, WorkspaceRole, WorkspaceType,
};

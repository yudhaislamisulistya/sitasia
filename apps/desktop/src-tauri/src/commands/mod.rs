use std::path::PathBuf;

use serde::Serialize;
use serde_json::json;
use sitasia_core::ai::{
    ask_paper_question, chunk_pdf_pages, extract_structured_summary, hybrid_semantic_search,
    AiAnswer, AiConfig, ContextChunk, SemanticCandidate, SemanticSearchResponse,
    StructuredPaperSummary,
};
use sitasia_core::dedup::{DuplicateCandidate, MergeAllResult};
use sitasia_core::lookup::author_profile::{AuthorProfileSummary, AuthorWorksResponse};
use sitasia_core::lookup::citation_graph::CitationGraph;
use sitasia_core::lookup::paper_search::{PaperSearchQuery, PaperSearchResponse};
use sitasia_core::lookup::retraction::{apply_retraction_to_extra, RetractionStatus};
use sitasia_core::models::{
    format_pdf_filename, Annotation, Attachment, Collection, Item, ItemDraft, Note, Tag, User,
    Workspace, WorkspaceType, DEFAULT_PDF_FILENAME_TEMPLATE,
};
use sitasia_core::parsers::{render_obsidian_note_markdown, ReferenceFormat};
use sitasia_core::plugins::{google_docs_bundle, GoogleDocsBundle};
use sitasia_sync::{SyncReport, SyncStatus};
use tauri::{Manager, State};
use uuid::Uuid;

use crate::db::{
    CitationStyleEntry, CreateAnnotationInput, CreateCollectionInput, CreateNoteInput,
    CreateTagInput, CustomStyleResponse, FormatCitationsInput, FormatCitationsResponse,
    ImportResult, ListItemsParams, SearchParams, SearchResponse, UpdateAnnotationInput,
    UpdateCollectionInput, UpdateItemInput, UpdateNoteInput, UpdateTagInput,
    UploadAttachmentResponse, UploadStyleInput,
};
use crate::plugin_installer::{
    get_plugin_install_status as read_plugin_status,
    install_libreoffice_plugin as run_install_libreoffice,
    install_word_plugin as run_install_word,
    uninstall_word_plugin as run_uninstall_word,
    PluginActionResult, PluginInstallStatus,
};
use crate::state::DesktopState;
use crate::updater::{check_github_updates, UpdateInfo};
use crate::watcher::{export_workspace_bibtex_to_file, WatchFolderHandle};

#[tauri::command(rename_all = "snake_case")]
pub async fn get_local_user(state: State<'_, DesktopState>) -> Result<User, String> {
    state.db.get_local_user().await.map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn auth_login(
    state: State<'_, DesktopState>,
    _email: String,
    _password: String,
) -> Result<serde_json::Value, String> {
    let user = state.db.get_local_user().await.map_err(String::from)?;
    let workspaces = state.db.list_workspaces().await.map_err(String::from)?;
    Ok(json!({
        "user": user,
        "workspace": workspaces.first(),
        "access_token": "local-offline-session",
        "refresh_token": "local-offline-session",
        "token_type": "Bearer"
    }))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn auth_register(
    state: State<'_, DesktopState>,
    _input: serde_json::Value,
) -> Result<serde_json::Value, String> {
    auth_login(state, String::new(), String::new()).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn list_workspaces(state: State<'_, DesktopState>) -> Result<Vec<Workspace>, String> {
    state.db.list_workspaces().await.map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn create_workspace(
    state: State<'_, DesktopState>,
    name: String,
    workspace_type: Option<WorkspaceType>,
) -> Result<Workspace, String> {
    state
        .db
        .create_workspace(&name, workspace_type.unwrap_or(WorkspaceType::Group))
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn delete_workspace(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
) -> Result<(), String> {
    state
        .db
        .delete_workspace(workspace_id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn list_items(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    params: Option<ListItemsParams>,
) -> Result<Vec<Item>, String> {
    state
        .db
        .list_items(workspace_id, params.unwrap_or_default())
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn create_item(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    draft: ItemDraft,
) -> Result<Item, String> {
    state
        .db
        .create_item(workspace_id, draft)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_item(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<Item, String> {
    state
        .db
        .get_item(workspace_id, id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn update_item(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    id: Uuid,
    input: UpdateItemInput,
) -> Result<Item, String> {
    state
        .db
        .update_item(workspace_id, id, input)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn delete_item(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<(), String> {
    state
        .db
        .delete_item(workspace_id, id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn import_items(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    format: ReferenceFormat,
    content: String,
    collection_id: Option<Uuid>,
) -> Result<ImportResult, String> {
    state
        .db
        .import_items(workspace_id, format, &content, collection_id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn export_items(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    format: ReferenceFormat,
    collection_id: Option<Uuid>,
) -> Result<String, String> {
    state
        .db
        .export_items(workspace_id, format, collection_id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn find_duplicates(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    threshold: Option<f64>,
) -> Result<Vec<DuplicateCandidate>, String> {
    state
        .db
        .find_duplicates(workspace_id, threshold.unwrap_or(0.88))
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn merge_items(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    primary_id: Uuid,
    duplicate_id: Uuid,
) -> Result<Item, String> {
    state
        .db
        .merge_items(workspace_id, primary_id, duplicate_id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn merge_all_duplicates(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    threshold: Option<f64>,
) -> Result<MergeAllResult, String> {
    state
        .db
        .merge_all_duplicates(workspace_id, threshold.unwrap_or(0.88))
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn lookup_identifier(
    state: State<'_, DesktopState>,
    identifier: String,
) -> Result<ItemDraft, String> {
    state
        .lookup
        .lookup_identifier(&identifier)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn lookup_by_title(
    state: State<'_, DesktopState>,
    title: String,
) -> Result<Option<ItemDraft>, String> {
    state
        .lookup
        .lookup_by_title(&title)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn search_papers(
    state: State<'_, DesktopState>,
    query: PaperSearchQuery,
) -> Result<PaperSearchResponse, String> {
    state
        .lookup
        .search_papers(&query)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn search_author_profiles(
    state: State<'_, DesktopState>,
    query: String,
) -> Result<Vec<AuthorProfileSummary>, String> {
    state
        .lookup
        .search_author_profiles(&query)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn fetch_author_works(
    state: State<'_, DesktopState>,
    openalex_id: Option<String>,
    orcid: Option<String>,
    sinta_id: Option<String>,
) -> Result<AuthorWorksResponse, String> {
    state
        .lookup
        .fetch_author_works(
            openalex_id.as_deref(),
            orcid.as_deref(),
            sinta_id.as_deref(),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn list_collections(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
) -> Result<Vec<Collection>, String> {
    state
        .db
        .list_collections(workspace_id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn create_collection(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    input: CreateCollectionInput,
) -> Result<Collection, String> {
    state
        .db
        .create_collection(workspace_id, input)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn update_collection(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    id: Uuid,
    input: UpdateCollectionInput,
) -> Result<Collection, String> {
    state
        .db
        .update_collection(workspace_id, id, input)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn delete_collection(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<(), String> {
    state
        .db
        .delete_collection(workspace_id, id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn add_item_to_collection(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    collection_id: Uuid,
    item_id: Uuid,
) -> Result<(), String> {
    state
        .db
        .add_item_to_collection(workspace_id, collection_id, item_id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn remove_item_from_collection(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    collection_id: Uuid,
    item_id: Uuid,
) -> Result<(), String> {
    state
        .db
        .remove_item_from_collection(workspace_id, collection_id, item_id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn list_tags(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
) -> Result<Vec<Tag>, String> {
    state.db.list_tags(workspace_id).await.map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn create_tag(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    input: CreateTagInput,
) -> Result<Tag, String> {
    state
        .db
        .create_tag(workspace_id, input)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn update_tag(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    id: Uuid,
    input: UpdateTagInput,
) -> Result<Tag, String> {
    state
        .db
        .update_tag(workspace_id, id, input)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn delete_tag(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<(), String> {
    state
        .db
        .delete_tag(workspace_id, id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn add_tag_to_item(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    tag_id: Uuid,
    item_id: Uuid,
) -> Result<(), String> {
    state
        .db
        .add_tag_to_item(workspace_id, tag_id, item_id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn remove_tag_from_item(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    tag_id: Uuid,
    item_id: Uuid,
) -> Result<(), String> {
    state
        .db
        .remove_tag_from_item(workspace_id, tag_id, item_id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn list_attachments(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    item_id: Uuid,
) -> Result<Vec<Attachment>, String> {
    state
        .db
        .list_attachments(workspace_id, item_id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn upload_attachment(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    item_id: Uuid,
    file_name: String,
    mime_type: String,
    bytes: Vec<u8>,
) -> Result<UploadAttachmentResponse, String> {
    state
        .db
        .upload_attachment(workspace_id, item_id, file_name, mime_type, bytes)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn rename_attachment(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    id: Uuid,
    file_name: String,
) -> Result<Attachment, String> {
    state
        .db
        .rename_attachment(workspace_id, id, file_name)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn delete_attachment(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<(), String> {
    state
        .db
        .delete_attachment(workspace_id, id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn read_attachment_bytes(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<Vec<u8>, String> {
    state
        .db
        .read_attachment_bytes(workspace_id, id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn list_annotations(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    attachment_id: Uuid,
) -> Result<Vec<Annotation>, String> {
    state
        .db
        .list_annotations(workspace_id, attachment_id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn create_annotation(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    attachment_id: Uuid,
    input: CreateAnnotationInput,
) -> Result<Annotation, String> {
    state
        .db
        .create_annotation(workspace_id, attachment_id, input)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn update_annotation(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    id: Uuid,
    input: UpdateAnnotationInput,
) -> Result<Annotation, String> {
    state
        .db
        .update_annotation(workspace_id, id, input)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn delete_annotation(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<(), String> {
    state
        .db
        .delete_annotation(workspace_id, id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn export_annotations_markdown(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    attachment_id: Uuid,
) -> Result<String, String> {
    state
        .db
        .export_annotations_markdown(workspace_id, attachment_id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn list_notes(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    item_id: Option<Uuid>,
) -> Result<Vec<Note>, String> {
    state
        .db
        .list_notes(workspace_id, item_id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn create_note(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    input: CreateNoteInput,
) -> Result<Note, String> {
    state
        .db
        .create_note(workspace_id, input)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn update_note(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    id: Uuid,
    input: UpdateNoteInput,
) -> Result<Note, String> {
    state
        .db
        .update_note(workspace_id, id, input)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn delete_note(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<(), String> {
    state
        .db
        .delete_note(workspace_id, id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn list_citation_styles(
    state: State<'_, DesktopState>,
    workspace_id: Option<Uuid>,
) -> Result<Vec<CitationStyleEntry>, String> {
    state
        .db
        .list_styles(workspace_id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn upload_custom_csl_style(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    input: UploadStyleInput,
) -> Result<CustomStyleResponse, String> {
    state
        .db
        .upload_custom_style(workspace_id, input)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn format_citations(
    state: State<'_, DesktopState>,
    input: FormatCitationsInput,
) -> Result<FormatCitationsResponse, String> {
    state.db.format_citations(input).await.map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn search_items(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    params: SearchParams,
) -> Result<SearchResponse, String> {
    state
        .db
        .search_items(workspace_id, params)
        .await
        .map_err(Into::into)
}

// ---- Desktop automation & sync commands ----

#[derive(Debug, Clone, serde::Serialize)]
pub struct DesktopSettingsSnapshot {
    pub watch_folder: Option<String>,
    pub auto_export_bib: Option<String>,
    pub obsidian_vault: Option<String>,
    pub sync_server_url: Option<String>,
    pub sync_configured: bool,
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_desktop_settings(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
) -> Result<DesktopSettingsSnapshot, String> {
    let watch_folder = state
        .db
        .get_setting(&format!("watch_folder:{workspace_id}"))
        .await
        .map_err(String::from)?
        .filter(|s| !s.trim().is_empty());
    let auto_export_bib = state
        .db
        .get_setting(&format!("auto_export_bib:{workspace_id}"))
        .await
        .map_err(String::from)?
        .filter(|s| !s.trim().is_empty());
    let obsidian_vault = state
        .db
        .get_setting(&format!("obsidian_vault:{workspace_id}"))
        .await
        .map_err(String::from)?
        .filter(|s| !s.trim().is_empty());
    let sync_server_url = state
        .db
        .get_setting("sync.server_url")
        .await
        .map_err(String::from)?
        .filter(|s| !s.trim().is_empty());
    let has_token = state
        .db
        .get_setting("sync.token")
        .await
        .map_err(String::from)?
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);

    Ok(DesktopSettingsSnapshot {
        watch_folder,
        auto_export_bib,
        obsidian_vault,
        sync_configured: sync_server_url.is_some() && has_token,
        sync_server_url,
    })
}

#[tauri::command(rename_all = "snake_case")]
pub async fn check_for_updates() -> Result<UpdateInfo, String> {
    check_github_updates().await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn export_obsidian_vault(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    vault_dir: String,
) -> Result<usize, String> {
    let trimmed = vault_dir.trim();
    if trimmed.is_empty() {
        return Err("Obsidian vault directory cannot be empty".to_string());
    }
    let dir = PathBuf::from(trimmed);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create vault directory '{trimmed}': {e}"))?;
    state
        .db
        .set_setting(&format!("obsidian_vault:{workspace_id}"), trimmed)
        .await
        .map_err(String::from)?;

    let items = state
        .db
        .list_items(
            workspace_id,
            ListItemsParams {
                is_trashed: Some(false),
                limit: Some(5000),
                offset: Some(0),
                ..Default::default()
            },
        )
        .await
        .map_err(String::from)?;

    let mut exported = 0usize;
    for item in &items {
        let notes = state
            .db
            .list_notes(workspace_id, Some(item.id))
            .await
            .unwrap_or_default();
        let attachments = state
            .db
            .list_attachments(workspace_id, item.id)
            .await
            .unwrap_or_default();
        let mut annotations = Vec::new();
        for att in attachments {
            if let Ok(mut anns) = state.db.list_annotations(workspace_id, att.id).await {
                annotations.append(&mut anns);
            }
        }

        let md = render_obsidian_note_markdown(item, &notes, &annotations);
        let safe_stem: String = item
            .citation_key
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
            .collect();
        let stem = if safe_stem.is_empty() {
            item.id.to_string()
        } else {
            safe_stem
        };
        let path = dir.join(format!("{stem}.md"));
        std::fs::write(&path, md)
            .map_err(|e| format!("Failed writing '{}': {e}", path.display()))?;
        exported += 1;
    }

    Ok(exported)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn configure_watch_folder(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    folder_path: Option<String>,
) -> Result<(), String> {
    let mut guard = state.watcher.lock().await;
    *guard = None;
    if let Some(raw) = folder_path.filter(|s| !s.trim().is_empty()) {
        let path = PathBuf::from(raw.trim());
        let handle = WatchFolderHandle::start(state.db.clone(), workspace_id, path)
            .map_err(String::from)?;
        state
            .db
            .set_setting(&format!("watch_folder:{workspace_id}"), raw.trim())
            .await
            .map_err(String::from)?;
        *guard = Some(handle);
    } else {
        state
            .db
            .set_setting(&format!("watch_folder:{workspace_id}"), "")
            .await
            .map_err(String::from)?;
    }
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn configure_auto_export_bib(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    output_path: Option<String>,
) -> Result<usize, String> {
    let key = format!("auto_export_bib:{workspace_id}");
    if let Some(raw) = output_path.filter(|s| !s.trim().is_empty()) {
        let trimmed = raw.trim();
        state
            .db
            .set_setting(&key, trimmed)
            .await
            .map_err(String::from)?;
        export_workspace_bibtex_to_file(&state.db, workspace_id, &PathBuf::from(trimmed))
            .await
            .map_err(String::from)
    } else {
        state
            .db
            .set_setting(&key, "")
            .await
            .map_err(String::from)?;
        Ok(0)
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn configure_sync_server(
    state: State<'_, DesktopState>,
    server_url: String,
    token: String,
) -> Result<(), String> {
    state
        .sync_worker
        .configure(server_url, token)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn trigger_sync_now(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
) -> Result<SyncReport, String> {
    state
        .sync_worker
        .sync_now(workspace_id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_sync_status(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
) -> Result<SyncStatus, String> {
    state
        .sync_worker
        .status(workspace_id)
        .await
        .map_err(Into::into)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn fetch_open_access_pdf(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    item_id: Uuid,
) -> Result<UploadAttachmentResponse, String> {
    let item = state
        .db
        .get_item(workspace_id, item_id)
        .await
        .map_err(|e| e.to_string())?;
    let has_doi = item.doi.as_deref().is_some_and(|s| !s.trim().is_empty());
    let has_arxiv = item
        .arxiv_id
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    if !has_doi && !has_arxiv {
        return Err(
            "Reference has no DOI or arXiv ID to look up an Open Access PDF".to_string(),
        );
    }

    let candidate = state
        .lookup
        .find_open_access_pdf(item.doi.as_deref(), item.arxiv_id.as_deref())
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| {
            "No legal Open Access PDF found via arXiv, OpenAlex, or Unpaywall".to_string()
        })?;

    let pdf_bytes = state
        .lookup
        .download_open_access_pdf(&candidate, 50 * 1024 * 1024)
        .await
        .map_err(|e| e.to_string())?;

    let file_name = format_pdf_filename(
        DEFAULT_PDF_FILENAME_TEMPLATE,
        &item.authors,
        item.year,
        &item.title,
        item.venue.as_deref(),
    );
    let mut res = state
        .db
        .upload_attachment(
            workspace_id,
            item_id,
            file_name,
            "application/pdf".to_string(),
            pdf_bytes,
        )
        .await
        .map_err(|e| e.to_string())?;
    res.oa_source = Some(candidate.source);
    res.oa_url = Some(candidate.url);
    Ok(res)
}

#[derive(Debug, Serialize)]
pub struct CheckRetractionResponse {
    pub item: Item,
    pub status: RetractionStatus,
}

#[tauri::command(rename_all = "snake_case")]
pub async fn check_item_retraction(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    item_id: Uuid,
) -> Result<CheckRetractionResponse, String> {
    let item = state
        .db
        .get_item(workspace_id, item_id)
        .await
        .map_err(|e| e.to_string())?;
    let doi = item
        .doi
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "Reference has no DOI to check retraction status".to_string())?
        .to_string();

    let status = state
        .lookup
        .check_retraction(&doi)
        .await
        .map_err(|e| e.to_string())?;

    let mut extra = item.extra_json.clone();
    apply_retraction_to_extra(&mut extra, &status);
    let updated = state
        .db
        .update_item(
            workspace_id,
            item_id,
            UpdateItemInput {
                extra_json: Some(extra),
                ..Default::default()
            },
        )
        .await
        .map_err(|e| e.to_string())?;

    Ok(CheckRetractionResponse {
        item: updated,
        status,
    })
}

#[tauri::command(rename_all = "snake_case")]
pub async fn fetch_citation_graph(
    state: State<'_, DesktopState>,
    doi: Option<String>,
    title: Option<String>,
    max_per_group: Option<usize>,
) -> Result<CitationGraph, String> {
    state
        .lookup
        .fetch_citation_graph(
            doi.as_deref(),
            title.as_deref(),
            max_per_group.unwrap_or(14),
        )
        .await
        .map_err(|e| e.to_string())
}

async fn collect_item_ai_chunks(
    state: &DesktopState,
    workspace_id: Uuid,
    item_id: Uuid,
    abstract_text: Option<&str>,
) -> Vec<ContextChunk> {
    let mut chunks = Vec::new();
    if let Some(abs) = abstract_text.filter(|s| !s.trim().is_empty()) {
        chunks.push(ContextChunk {
            source: "Abstract".to_string(),
            page_number: None,
            text: abs.trim().to_string(),
            score: 0.0,
        });
    }

    if let Ok(attachments) = state.db.list_attachments(workspace_id, item_id).await {
        for att in attachments {
            if let Some(text) = att.extracted_text.as_deref().filter(|s| !s.trim().is_empty()) {
                chunks.extend(chunk_pdf_pages(text, 1400));
            }
        }
    }

    if let Ok(notes) = state.db.list_notes(workspace_id, Some(item_id)).await {
        for note in notes {
            if !note.content_md.trim().is_empty() {
                chunks.push(ContextChunk {
                    source: format!("Note: {}", note.title),
                    page_number: None,
                    text: note.content_md.trim().to_string(),
                    score: 0.0,
                });
            }
        }
    }

    chunks
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ai_ask_paper(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    item_id: Uuid,
    question: String,
    config: AiConfig,
) -> Result<AiAnswer, String> {
    let item = state
        .db
        .get_item(workspace_id, item_id)
        .await
        .map_err(|e| e.to_string())?;
    let chunks =
        collect_item_ai_chunks(&state, workspace_id, item_id, item.abstract_text.as_deref()).await;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(90))
        .build()
        .unwrap_or_default();
    ask_paper_question(&client, &config, &item.title, &question, &chunks)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ai_summarize_paper(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    item_id: Uuid,
    config: AiConfig,
    save_as_note: Option<bool>,
) -> Result<StructuredPaperSummary, String> {
    let item = state
        .db
        .get_item(workspace_id, item_id)
        .await
        .map_err(|e| e.to_string())?;
    let chunks =
        collect_item_ai_chunks(&state, workspace_id, item_id, item.abstract_text.as_deref()).await;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(90))
        .build()
        .unwrap_or_default();
    let summary = extract_structured_summary(&client, &config, &item.title, &chunks)
        .await
        .map_err(|e| e.to_string())?;

    if save_as_note.unwrap_or(false) {
        let _ = state
            .db
            .create_note(
                workspace_id,
                CreateNoteInput {
                    item_id: Some(item_id),
                    title: format!("AI Summary: {}", item.title.chars().take(48).collect::<String>()),
                    content_md: summary.markdown.clone(),
                },
            )
            .await;
    }

    Ok(summary)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ai_semantic_search(
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    query: String,
    config: Option<AiConfig>,
    limit: Option<usize>,
) -> Result<SemanticSearchResponse, String> {
    let items = state
        .db
        .list_items(
            workspace_id,
            ListItemsParams {
                is_trashed: Some(false),
                limit: Some(300),
                offset: Some(0),
                ..Default::default()
            },
        )
        .await
        .map_err(String::from)?;

    let mut candidates = Vec::with_capacity(items.len());
    for item in items {
        let mut text = item.abstract_text.clone().unwrap_or_default();
        if let Ok(notes) = state.db.list_notes(workspace_id, Some(item.id)).await {
            for note in notes.into_iter().take(2) {
                if !note.content_md.trim().is_empty() {
                    text.push('\n');
                    text.extend(note.content_md.chars().take(400));
                }
            }
        }
        if let Ok(atts) = state.db.list_attachments(workspace_id, item.id).await {
            for att in atts.into_iter().take(1) {
                if let Some(ext) = att.extracted_text.as_deref() {
                    text.push('\n');
                    text.extend(ext.chars().take(600));
                }
            }
        }
        candidates.push(SemanticCandidate {
            item_id: item.id,
            title: item.title,
            text,
        });
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(45))
        .build()
        .unwrap_or_default();

    Ok(hybrid_semantic_search(
        &client,
        config.as_ref(),
        &query,
        &candidates,
        limit.unwrap_or(25).clamp(1, 100),
    )
    .await)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_plugin_install_status(
    state: State<'_, DesktopState>,
) -> Result<PluginInstallStatus, String> {
    let data_dir = state.db.data_dir();
    Ok(read_plugin_status(&data_dir))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn install_word_plugin(
    state: State<'_, DesktopState>,
    server_origin: Option<String>,
) -> Result<PluginActionResult, String> {
    let data_dir = state.db.data_dir();
    run_install_word(&data_dir, server_origin.as_deref())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn uninstall_word_plugin(
    state: State<'_, DesktopState>,
) -> Result<PluginActionResult, String> {
    let data_dir = state.db.data_dir();
    run_uninstall_word(&data_dir)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn install_libreoffice_plugin(
    state: State<'_, DesktopState>,
) -> Result<PluginActionResult, String> {
    let data_dir = state.db.data_dir();
    tokio::task::spawn_blocking(move || run_install_libreoffice(&data_dir))
        .await
        .map_err(|e| format!("Plugin installer task failed: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_google_docs_bundle() -> Result<GoogleDocsBundle, String> {
    Ok(google_docs_bundle())
}

/// Strictly validate an external URL before handing it to the OS opener without a shell.
pub fn validate_external_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL cannot be empty".to_string());
    }
    if trimmed.len() > 2048 {
        return Err("URL exceeds maximum allowed length".to_string());
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err("URL contains invalid control characters".to_string());
    }
    let parsed = reqwest::Url::parse(trimmed).map_err(|e| format!("Invalid URL: {e}"))?;
    match parsed.scheme().to_ascii_lowercase().as_str() {
        "http" | "https" | "mailto" => Ok(parsed.as_str().to_string()),
        scheme => Err(format!("Unsupported URL scheme: {scheme}")),
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn open_external_url(url: String) -> Result<(), String> {
    let clean = validate_external_url(&url)?;
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&clean)
            .spawn()
            .map_err(|e| format!("Failed to open link via macOS open: {e}"))?;
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", &clean])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed to open link via Windows handler: {e}"))?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&clean)
            .spawn()
            .map_err(|e| format!("Failed to open link via xdg-open: {e}"))?;
    }
    Ok(())
}

fn sanitize_download_filename(raw: &str) -> String {
    let base = std::path::Path::new(raw)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("paper.pdf");
    let cleaned: String = base
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "paper.pdf".to_string()
    } else if !trimmed.to_ascii_lowercase().ends_with(".pdf") {
        format!("{trimmed}.pdf")
    } else {
        trimmed.to_string()
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn save_attachment_to_downloads(
    app: tauri::AppHandle,
    state: State<'_, DesktopState>,
    workspace_id: Uuid,
    id: Uuid,
    file_name: Option<String>,
) -> Result<String, String> {
    let bytes = state
        .db
        .read_attachment_bytes(workspace_id, id)
        .await
        .map_err(String::from)?;

    let downloads_dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().desktop_dir())
        .or_else(|_| app.path().home_dir())
        .map_err(|e| format!("Failed to resolve Downloads folder: {e}"))?;

    std::fs::create_dir_all(&downloads_dir)
        .map_err(|e| format!("Failed to access Downloads folder: {e}"))?;

    let safe_name = sanitize_download_filename(file_name.as_deref().unwrap_or("paper.pdf"));
    let mut target = downloads_dir.join(&safe_name);
    if target.exists() {
        let stem = std::path::Path::new(&safe_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("paper");
        let ext = std::path::Path::new(&safe_name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("pdf");
        let mut idx = 2usize;
        while target.exists() && idx < 1000 {
            target = downloads_dir.join(format!("{stem} ({idx}).{ext}"));
            idx += 1;
        }
    }

    std::fs::write(&target, &bytes)
        .map_err(|e| format!("Failed to write PDF to {}: {e}", target.display()))?;

    Ok(target.to_string_lossy().to_string())
}

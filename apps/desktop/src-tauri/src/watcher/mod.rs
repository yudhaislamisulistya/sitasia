use std::path::{Path, PathBuf};
use std::sync::mpsc;

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use sitasia_core::models::{Item, ItemDraft, ItemType};
use sitasia_core::parsers::ReferenceFormat;
use sitasia_core::pdf::{extract_pdf_bytes, sha256_bytes};
use tokio::sync::mpsc as tokio_mpsc;
use uuid::Uuid;

use crate::db::DesktopDb;
use crate::error::{DesktopError, DesktopResult};

/// Atomically export all non-trashed workspace references into a local `.bib` file
/// suitable for LaTeX and Overleaf synchronization.
pub async fn export_workspace_bibtex_to_file(
    db: &DesktopDb,
    workspace_id: Uuid,
    output_path: &Path,
) -> DesktopResult<usize> {
    let bib = db
        .export_items(workspace_id, ReferenceFormat::BibTeX, None)
        .await?;
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            tokio::fs::create_dir_all(parent).await?;
        }
    }
    let tmp = output_path.with_extension(format!("bib.tmp-{}", Uuid::now_v7()));
    tokio::fs::write(&tmp, bib.as_bytes()).await?;
    tokio::fs::rename(&tmp, output_path).await?;
    Ok(bib.matches("\n@").count() + usize::from(bib.starts_with('@')))
}

const MAX_WATCHED_PDF_BYTES: u64 = 100 * 1024 * 1024;

/// Import a PDF file from disk into a workspace, skipping files whose SHA-256 hash
/// is already attached in the same workspace.
pub async fn import_pdf_path(
    db: &DesktopDb,
    workspace_id: Uuid,
    pdf_path: &Path,
) -> DesktopResult<Option<Item>> {
    let is_pdf = pdf_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("pdf"))
        .unwrap_or(false);
    if !is_pdf || !pdf_path.is_file() {
        return Ok(None);
    }

    let meta = tokio::fs::metadata(pdf_path).await?;
    if meta.len() == 0 || meta.len() > MAX_WATCHED_PDF_BYTES {
        return Ok(None);
    }

    let bytes = tokio::fs::read(pdf_path).await?;
    if bytes.is_empty() {
        return Ok(None);
    }

    let hash = sha256_bytes(&bytes);
    if db.attachment_hash_exists(workspace_id, &hash).await? {
        return Ok(None);
    }

    let file_name = pdf_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("imported.pdf")
        .to_string();
    let fallback_title = pdf_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled PDF")
        .replace(['_', '-'], " ")
        .trim()
        .to_string();

    let extraction = {
        let copy = bytes.clone();
        tokio::task::spawn_blocking(move || extract_pdf_bytes(&copy))
            .await
            .ok()
            .and_then(Result::ok)
    };

    let title = extraction
        .as_ref()
        .and_then(|e| e.title_hint.clone())
        .filter(|t| !t.trim().is_empty())
        .unwrap_or(fallback_title);
    let doi = extraction.as_ref().and_then(|e| e.detected_doi.clone());
    let arxiv_id = extraction.as_ref().and_then(|e| e.detected_arxiv_id.clone());

    let item = db
        .create_item(
            workspace_id,
            ItemDraft {
                item_type: ItemType::ArticleJournal,
                title,
                doi,
                arxiv_id,
                ..Default::default()
            },
        )
        .await?;

    db.upload_attachment(
        workspace_id,
        item.id,
        file_name,
        "application/pdf".to_string(),
        bytes,
    )
    .await?;

    Ok(Some(item))
}

/// Active filesystem watcher handle that auto-imports new PDFs dropped in a folder.
pub struct WatchFolderHandle {
    _watcher: RecommendedWatcher,
    pub path: PathBuf,
    _stop_tx: tokio_mpsc::Sender<()>,
}

impl WatchFolderHandle {
    pub fn start(db: DesktopDb, workspace_id: Uuid, folder: PathBuf) -> DesktopResult<Self> {
        if !folder.exists() {
            std::fs::create_dir_all(&folder)?;
        }

        let (fs_tx, fs_rx) = mpsc::channel::<PathBuf>();
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(event) = res {
                if matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_)) {
                    for path in event.paths {
                        let _ = fs_tx.send(path);
                    }
                }
            }
        })
        .map_err(|e| DesktopError::Internal(format!("Failed to start watcher: {e}")))?;

        watcher
            .watch(&folder, RecursiveMode::NonRecursive)
            .map_err(|e| DesktopError::Internal(format!("Failed to watch folder: {e}")))?;

        let (stop_tx, mut stop_rx) = tokio_mpsc::channel::<()>(1);
        let fut = async move {
            loop {
                tokio::select! {
                    _ = stop_rx.recv() => break,
                    _ = tokio::time::sleep(std::time::Duration::from_millis(400)) => {
                        let mut paths = Vec::new();
                        while let Ok(p) = fs_rx.try_recv() {
                            paths.push(p);
                        }
                        for p in paths {
                            if let Err(err) = import_pdf_path(&db, workspace_id, &p).await {
                                tracing::warn!("Watch folder import failed for {}: {err}", p.display());
                            }
                        }
                    }
                }
            }
        };
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(fut);
        } else {
            tauri::async_runtime::spawn(fut);
        }

        Ok(Self {
            _watcher: watcher,
            path: folder,
            _stop_tx: stop_tx,
        })
    }
}

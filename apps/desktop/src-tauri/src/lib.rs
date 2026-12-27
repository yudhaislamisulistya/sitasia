//! Sitasia Tauri v2 desktop backend library.

pub mod bridge;
pub mod commands;
pub mod db;
pub mod error;
pub mod plugin_installer;
pub mod state;
pub mod sync_client;
pub mod updater;
pub mod watcher;

use std::path::PathBuf;

use tauri::Manager;
use tracing_subscriber::EnvFilter;

use crate::bridge::{spawn_bridge_server, DEFAULT_BRIDGE_PORT};
use crate::db::DesktopDb;
use crate::state::DesktopState;
use crate::watcher::WatchFolderHandle;

pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,sitasia_desktop=debug")),
        )
        .try_init();

    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("Failed to resolve app data dir: {e}"))?;

            let db = tauri::async_runtime::block_on(DesktopDb::open(&data_dir))
                .map_err(|e| format!("Failed to initialize SQLite database: {e}"))?;
            let state = DesktopState::new(db.clone());

            // Auto-refresh an already-installed Word Add-in manifest when Desktop updates
            match crate::plugin_installer::auto_refresh_installed_word_manifest(&data_dir) {
                Ok(true) => tracing::info!(
                    "Auto-refreshed installed Word Add-in manifest to v{}",
                    env!("CARGO_PKG_VERSION")
                ),
                Ok(false) => {}
                Err(err) => tracing::warn!("Could not auto-refresh Word Add-in manifest: {err}"),
            }

            // Start Local Bridge on 127.0.0.1:23119 for Browser Connector & Word/LibreOffice
            let bridge_db = db.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(err) = spawn_bridge_server(bridge_db, DEFAULT_BRIDGE_PORT).await {
                    tracing::warn!("Local Bridge failed to bind port {DEFAULT_BRIDGE_PORT}: {err}");
                }
            });

            // Restore persisted watch folder if configured
            let watch_state = state.clone();
            tauri::async_runtime::spawn(async move {
                if let Ok(workspaces) = watch_state.db.list_workspaces().await {
                    if let Some(ws) = workspaces.first() {
                        if let Ok(Some(folder)) = watch_state
                            .db
                            .get_setting(&format!("watch_folder:{}", ws.id))
                            .await
                        {
                            if !folder.trim().is_empty() {
                                if let Ok(handle) = WatchFolderHandle::start(
                                    watch_state.db.clone(),
                                    ws.id,
                                    PathBuf::from(folder),
                                ) {
                                    *watch_state.watcher.lock().await = Some(handle);
                                }
                            }
                        }
                    }
                }
            });

            // Start background delta sync loop (every 5 minutes when configured)
            state.sync_worker.spawn_background_loop(300);

            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_local_user,
            commands::auth_login,
            commands::auth_register,
            commands::list_workspaces,
            commands::create_workspace,
            commands::delete_workspace,
            commands::list_items,
            commands::create_item,
            commands::get_item,
            commands::update_item,
            commands::check_item_retraction,
            commands::delete_item,
            commands::import_items,
            commands::export_items,
            commands::find_duplicates,
            commands::merge_items,
            commands::merge_all_duplicates,
            commands::lookup_identifier,
            commands::lookup_by_title,
            commands::search_papers,
            commands::search_author_profiles,
            commands::fetch_author_works,
            commands::fetch_citation_graph,
            commands::ai_ask_paper,
            commands::ai_summarize_paper,
            commands::ai_semantic_search,
            commands::list_collections,
            commands::create_collection,
            commands::update_collection,
            commands::delete_collection,
            commands::add_item_to_collection,
            commands::remove_item_from_collection,
            commands::list_tags,
            commands::create_tag,
            commands::update_tag,
            commands::delete_tag,
            commands::add_tag_to_item,
            commands::remove_tag_from_item,
            commands::list_attachments,
            commands::upload_attachment,
            commands::fetch_open_access_pdf,
            commands::rename_attachment,
            commands::delete_attachment,
            commands::read_attachment_bytes,
            commands::save_attachment_to_downloads,
            commands::list_annotations,
            commands::create_annotation,
            commands::update_annotation,
            commands::delete_annotation,
            commands::export_annotations_markdown,
            commands::list_notes,
            commands::create_note,
            commands::update_note,
            commands::delete_note,
            commands::list_citation_styles,
            commands::upload_custom_csl_style,
            commands::format_citations,
            commands::search_items,
            commands::get_desktop_settings,
            commands::check_for_updates,
            commands::configure_watch_folder,
            commands::configure_auto_export_bib,
            commands::export_obsidian_vault,
            commands::configure_sync_server,
            commands::trigger_sync_now,
            commands::get_sync_status,
            commands::get_plugin_install_status,
            commands::install_word_plugin,
            commands::uninstall_word_plugin,
            commands::install_libreoffice_plugin,
            commands::get_google_docs_bundle,
            commands::open_external_url,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Sitasia desktop application");
}

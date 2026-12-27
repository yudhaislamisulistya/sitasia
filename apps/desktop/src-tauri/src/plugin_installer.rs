//! 1-click installer helpers for Microsoft Word and LibreOffice Writer plugins.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};
use sitasia_core::plugins::{
    build_libreoffice_oxt_bytes, normalize_office_version, render_word_manifest_xml,
    sanitize_plugin_origin, DEFAULT_DESKTOP_BRIDGE_ORIGIN,
};
use uuid::Uuid;

pub const WORD_MANIFEST_FILENAME: &str = "sitasia-word-manifest.xml";
pub const LIBREOFFICE_OXT_FILENAME: &str = "sitasia-writer.oxt";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginInstallStatus {
    pub os: String,
    pub bridge_word_url: String,
    pub word_manifest_path: String,
    pub word_installed: bool,
    pub word_source_url: Option<String>,
    pub word_auto_sideload_supported: bool,
    pub libreoffice_oxt_path: String,
    pub libreoffice_oxt_saved: bool,
    pub libreoffice_unopkg_path: Option<String>,
    pub libreoffice_installed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginActionResult {
    pub ok: bool,
    pub installed: bool,
    pub path: String,
    pub source_url: Option<String>,
    pub message: String,
    pub next_step: String,
}

fn current_home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

pub fn resolve_word_manifest_path(
    os: &str,
    home_dir: Option<&Path>,
    app_data_dir: &Path,
) -> PathBuf {
    if os == "macos" {
        if let Some(home) = home_dir {
            return home
                .join("Library")
                .join("Containers")
                .join("com.microsoft.Word")
                .join("Data")
                .join("Documents")
                .join("wef")
                .join(WORD_MANIFEST_FILENAME);
        }
    }
    app_data_dir
        .join("plugins")
        .join("word-addin")
        .join(WORD_MANIFEST_FILENAME)
}

pub fn resolve_libreoffice_oxt_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir
        .join("plugins")
        .join("libreoffice")
        .join(LIBREOFFICE_OXT_FILENAME)
}

fn find_in_path(names: &[&str]) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn find_unopkg_binary(os: &str) -> Option<PathBuf> {
    let candidates: &[&str] = match os {
        "macos" => &[
            "/Applications/LibreOffice.app/Contents/MacOS/unopkg",
            "/usr/local/bin/unopkg",
        ],
        "windows" => &[
            r"C:\Program Files\LibreOffice\program\unopkg.com",
            r"C:\Program Files (x86)\LibreOffice\program\unopkg.com",
        ],
        _ => &[
            "/usr/bin/unopkg",
            "/usr/lib/libreoffice/program/unopkg",
            "/snap/bin/libreoffice.unopkg",
        ],
    };

    for path in candidates {
        let pb = PathBuf::from(path);
        if pb.is_file() {
            return Some(pb);
        }
    }

    let names: &[&str] = if os == "windows" {
        &["unopkg.com", "unopkg.exe"]
    } else {
        &["unopkg"]
    };
    find_in_path(names)
}

fn libreoffice_uno_cache_dir(os: &str, home_dir: Option<&Path>) -> Option<PathBuf> {
    let home = home_dir?;
    let base = match os {
        "macos" => home.join("Library/Application Support/LibreOffice/4/user/uno_packages/cache"),
        "windows" => std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .map(|p| p.join(r"LibreOffice\4\user\uno_packages\cache"))?,
        _ => home.join(".config/libreoffice/4/user/uno_packages/cache"),
    };
    Some(base)
}

fn dir_contains_sitasia_oxt(dir: &Path, depth: usize) -> bool {
    if depth == 0 || !dir.is_dir() {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name.contains("sitasia-writer") || name.contains("org.sitasia.writer") {
            return true;
        }
        let path = entry.path();
        if path.is_dir() && dir_contains_sitasia_oxt(&path, depth - 1) {
            return true;
        }
    }
    false
}

fn extract_manifest_source_url(manifest_xml: &str) -> Option<String> {
    let marker = r#"<SourceLocation DefaultValue=""#;
    let start = manifest_xml.find(marker)? + marker.len();
    let rest = &manifest_xml[start..];
    let end = rest.find('"')?;
    Some(
        rest[..end]
            .replace("&amp;", "&")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'"),
    )
}

fn extract_manifest_version(manifest_xml: &str) -> Option<String> {
    let start_tag = "<Version>";
    let end_tag = "</Version>";
    let start = manifest_xml.find(start_tag)? + start_tag.len();
    let rest = &manifest_xml[start..];
    let end = rest.find(end_tag)?;
    let v = rest[..end].trim();
    if v.is_empty() {
        None
    } else {
        Some(v.to_string())
    }
}

fn extract_manifest_origin(manifest_xml: &str) -> Option<String> {
    let source = extract_manifest_source_url(manifest_xml)?;
    let origin = source
        .split("/word-addin/index.html")
        .next()
        .unwrap_or(&source)
        .trim_end_matches('/');
    sanitize_plugin_origin(origin).ok()
}

/// Upgrade an already-installed Word Add-in manifest when `<Version>` lags behind
/// `target_version` or `<IconUrl>` is missing, while preserving the configured origin.
pub fn auto_refresh_installed_word_manifest_with(
    os: &str,
    home_dir: Option<&Path>,
    app_data_dir: &Path,
    target_version: &str,
) -> Result<bool, String> {
    let target_path = resolve_word_manifest_path(os, home_dir, app_data_dir);
    if !target_path.is_file() {
        return Ok(false);
    }
    let existing_xml = std::fs::read_to_string(&target_path)
        .map_err(|e| format!("Failed reading Word manifest {}: {e}", target_path.display()))?;
    let expected_version = normalize_office_version(target_version);
    let current_version = extract_manifest_version(&existing_xml);
    let has_icon = existing_xml.contains("<IconUrl ");

    if current_version.as_deref() == Some(expected_version.as_str()) && has_icon {
        return Ok(false);
    }

    let origin = extract_manifest_origin(&existing_xml)
        .unwrap_or_else(|| DEFAULT_DESKTOP_BRIDGE_ORIGIN.to_string());
    let source_url = format!("{origin}/word-addin/index.html");
    let refreshed_xml = render_word_manifest_xml(&source_url, target_version);
    write_file_atomic(&target_path, refreshed_xml.as_bytes())?;
    Ok(true)
}

/// Check and auto-refresh an installed Word manifest against the current Desktop version.
pub fn auto_refresh_installed_word_manifest(app_data_dir: &Path) -> Result<bool, String> {
    let os = std::env::consts::OS;
    let home = current_home_dir();
    auto_refresh_installed_word_manifest_with(
        os,
        home.as_deref(),
        app_data_dir,
        env!("CARGO_PKG_VERSION"),
    )
}

fn write_file_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create directory {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension(format!("tmp-{}", Uuid::now_v7()));
    std::fs::write(&tmp, bytes)
        .map_err(|e| format!("Failed to write temporary file {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Failed to finalize file {}: {e}", path.display())
    })
}

pub fn get_plugin_install_status_with(
    os: &str,
    home_dir: Option<&Path>,
    app_data_dir: &Path,
    unopkg_path: Option<PathBuf>,
) -> PluginInstallStatus {
    let word_path = resolve_word_manifest_path(os, home_dir, app_data_dir);
    let word_content = std::fs::read_to_string(&word_path).ok();
    let word_installed = word_content.is_some();
    let word_source_url = word_content.as_deref().and_then(extract_manifest_source_url);

    let oxt_path = resolve_libreoffice_oxt_path(app_data_dir);
    let oxt_saved = oxt_path.is_file();
    let libreoffice_installed = libreoffice_uno_cache_dir(os, home_dir)
        .map(|d| dir_contains_sitasia_oxt(&d, 3))
        .unwrap_or(false);

    PluginInstallStatus {
        os: os.to_string(),
        bridge_word_url: format!("{DEFAULT_DESKTOP_BRIDGE_ORIGIN}/word-addin/index.html"),
        word_manifest_path: word_path.to_string_lossy().to_string(),
        word_installed,
        word_source_url,
        word_auto_sideload_supported: os == "macos" && home_dir.is_some(),
        libreoffice_oxt_path: oxt_path.to_string_lossy().to_string(),
        libreoffice_oxt_saved: oxt_saved,
        libreoffice_unopkg_path: unopkg_path.map(|p| p.to_string_lossy().to_string()),
        libreoffice_installed,
    }
}

pub fn get_plugin_install_status(app_data_dir: &Path) -> PluginInstallStatus {
    let os = std::env::consts::OS;
    let home = current_home_dir();
    let unopkg = find_unopkg_binary(os);
    get_plugin_install_status_with(os, home.as_deref(), app_data_dir, unopkg)
}

pub fn install_word_plugin_with(
    os: &str,
    home_dir: Option<&Path>,
    app_data_dir: &Path,
    server_origin: Option<&str>,
) -> Result<PluginActionResult, String> {
    let origin = match server_origin.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => sanitize_plugin_origin(raw)?,
        None => DEFAULT_DESKTOP_BRIDGE_ORIGIN.to_string(),
    };
    let source_url = format!("{origin}/word-addin/index.html");
    let manifest_xml = render_word_manifest_xml(&source_url, env!("CARGO_PKG_VERSION"));
    let target = resolve_word_manifest_path(os, home_dir, app_data_dir);
    write_file_atomic(&target, manifest_xml.as_bytes())?;

    let (message, next_step) = if os == "macos" && home_dir.is_some() {
        (
            "Word add-in manifest installed to Microsoft Word's sideload folder.".to_string(),
            "Restart Microsoft Word, then open Insert → Add-ins → My Add-ins → Sitasia Cite."
                .to_string(),
        )
    } else if os == "windows" {
        (
            "Word add-in manifest saved locally.".to_string(),
            format!(
                "Share the folder containing {} in Word → Options → Trust Center → Trusted Add-in Catalogs, or upload it in Word on the Web (Insert → Add-ins → Upload My Add-in).",
                target.display()
            ),
        )
    } else {
        (
            "Word add-in manifest saved locally.".to_string(),
            format!(
                "Upload {} in Word on the Web (Insert → Add-ins → Upload My Add-in). For Word on the Web, set an HTTPS Sitasia Server URL above first.",
                target.display()
            ),
        )
    };

    Ok(PluginActionResult {
        ok: true,
        installed: true,
        path: target.to_string_lossy().to_string(),
        source_url: Some(source_url),
        message,
        next_step,
    })
}

pub fn install_word_plugin(
    app_data_dir: &Path,
    server_origin: Option<&str>,
) -> Result<PluginActionResult, String> {
    let os = std::env::consts::OS;
    let home = current_home_dir();
    install_word_plugin_with(os, home.as_deref(), app_data_dir, server_origin)
}

pub fn uninstall_word_plugin_with(
    os: &str,
    home_dir: Option<&Path>,
    app_data_dir: &Path,
) -> Result<PluginActionResult, String> {
    let target = resolve_word_manifest_path(os, home_dir, app_data_dir);
    let existed = target.is_file();
    if existed {
        std::fs::remove_file(&target)
            .map_err(|e| format!("Failed to remove {}: {e}", target.display()))?;
    }

    Ok(PluginActionResult {
        ok: true,
        installed: false,
        path: target.to_string_lossy().to_string(),
        source_url: None,
        message: if existed {
            "Word add-in manifest removed.".to_string()
        } else {
            "Word add-in manifest was not installed.".to_string()
        },
        next_step: "Restart Microsoft Word to refresh the Add-ins list.".to_string(),
    })
}

pub fn uninstall_word_plugin(app_data_dir: &Path) -> Result<PluginActionResult, String> {
    let os = std::env::consts::OS;
    let home = current_home_dir();
    uninstall_word_plugin_with(os, home.as_deref(), app_data_dir)
}

pub fn install_libreoffice_plugin_with(
    app_data_dir: &Path,
    unopkg_path: Option<&Path>,
) -> Result<PluginActionResult, String> {
    let oxt_path = resolve_libreoffice_oxt_path(app_data_dir);
    let bytes = build_libreoffice_oxt_bytes();
    write_file_atomic(&oxt_path, &bytes)?;

    if let Some(unopkg) = unopkg_path {
        let output = Command::new(unopkg)
            .args(["add", "--force"])
            .arg(&oxt_path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| format!("Failed to execute unopkg ({}): {e}", unopkg.display()))?;

        if output.status.success() {
            return Ok(PluginActionResult {
                ok: true,
                installed: true,
                path: oxt_path.to_string_lossy().to_string(),
                source_url: Some(format!("{DEFAULT_DESKTOP_BRIDGE_ORIGIN}/plugins/sitasia-writer.oxt")),
                message: "Sitasia Writer extension installed via LibreOffice unopkg.".to_string(),
                next_step: "Restart LibreOffice Writer to see the Sitasia menu in the top bar."
                    .to_string(),
            });
        }

        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        return Ok(PluginActionResult {
            ok: false,
            installed: false,
            path: oxt_path.to_string_lossy().to_string(),
            source_url: Some(format!("{DEFAULT_DESKTOP_BRIDGE_ORIGIN}/plugins/sitasia-writer.oxt")),
            message: if detail.is_empty() {
                "LibreOffice unopkg exited with an error. Close LibreOffice and retry.".to_string()
            } else {
                format!("LibreOffice unopkg failed: {detail}")
            },
            next_step: format!(
                "You can also install manually via LibreOffice → Tools → Extension Manager → Add… and pick {}.",
                oxt_path.display()
            ),
        });
    }

    Ok(PluginActionResult {
        ok: true,
        installed: false,
        path: oxt_path.to_string_lossy().to_string(),
        source_url: Some(format!("{DEFAULT_DESKTOP_BRIDGE_ORIGIN}/plugins/sitasia-writer.oxt")),
        message: "Extension package sitasia-writer.oxt saved (LibreOffice unopkg not found on PATH)."
            .to_string(),
        next_step: format!(
            "Open LibreOffice Writer → Tools → Extension Manager → Add… and select {}.",
            oxt_path.display()
        ),
    })
}

pub fn install_libreoffice_plugin(app_data_dir: &Path) -> Result<PluginActionResult, String> {
    let os = std::env::consts::OS;
    let unopkg = find_unopkg_binary(os);
    install_libreoffice_plugin_with(app_data_dir, unopkg.as_deref())
}

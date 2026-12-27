//! Embedded office plugin assets and archive builders shared by Sitasia Server and Desktop.

use serde::{Deserialize, Serialize};

pub const WORD_ADDIN_ID: &str = "8d45a7c0-6e91-4b5a-9b34-7a2c1d0f0211";
pub const DEFAULT_DESKTOP_BRIDGE_ORIGIN: &str = "http://127.0.0.1:23119";

pub const WORD_ADDIN_HTML: &str = include_str!("assets/word-addin/index.html");
pub const WORD_ADDIN_CSS: &str = include_str!("assets/word-addin/taskpane.css");
pub const WORD_ADDIN_JS: &str = include_str!("assets/word-addin/taskpane.js");
pub const WORD_ADDIN_LOGO_SVG: &str = include_str!("assets/word-addin/logo.svg");
pub const WORD_ADDIN_ICON_32: &[u8] = include_bytes!("assets/word-addin/icon-32.png");
pub const WORD_ADDIN_ICON_64: &[u8] = include_bytes!("assets/word-addin/icon-64.png");
pub const WORD_ADDIN_ICON_128: &[u8] = include_bytes!("assets/word-addin/icon-128.png");

pub const LIBREOFFICE_MANIFEST_XML: &str =
    include_str!("assets/libreoffice/META-INF/manifest.xml");
pub const LIBREOFFICE_DESCRIPTION_XML: &str =
    include_str!("assets/libreoffice/description.xml");
pub const LIBREOFFICE_ADDONS_XCU: &str = include_str!("assets/libreoffice/Addons.xcu");
pub const LIBREOFFICE_WRITER_PY: &str =
    include_str!("assets/libreoffice/python/sitasia_writer.py");
pub const LIBREOFFICE_ICON_PNG: &[u8] = include_bytes!("assets/libreoffice/icon.png");

pub const GOOGLE_DOCS_APPSSCRIPT_JSON: &str =
    include_str!("assets/google-docs/appsscript.json");
pub const GOOGLE_DOCS_CODE_GS: &str = include_str!("assets/google-docs/Code.gs");
pub const GOOGLE_DOCS_SIDEBAR_HTML: &str = include_str!("assets/google-docs/Sidebar.html");

/// Bundle of Google Apps Script files for the Sitasia Google Docs add-on.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GoogleDocsBundle {
    pub appsscript_json: String,
    pub code_gs: String,
    pub sidebar_html: String,
}

/// Return the embedded Google Docs Apps Script bundle.
pub fn google_docs_bundle() -> GoogleDocsBundle {
    GoogleDocsBundle {
        appsscript_json: GOOGLE_DOCS_APPSSCRIPT_JSON.to_string(),
        code_gs: GOOGLE_DOCS_CODE_GS.to_string(),
        sidebar_html: GOOGLE_DOCS_SIDEBAR_HTML.to_string(),
    }
}

/// Validate and normalize an HTTP/HTTPS origin URL for plugin manifests.
pub fn sanitize_plugin_origin(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("Plugin origin URL cannot be empty".to_string());
    }
    if trimmed
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '"' | '\''))
    {
        return Err("Plugin origin URL contains invalid characters".to_string());
    }

    let rest = if let Some(r) = trimmed.strip_prefix("https://") {
        r
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        r
    } else {
        return Err("Plugin origin URL must start with http:// or https://".to_string());
    };

    let host_port = rest.split('/').next().unwrap_or("");
    if host_port.is_empty() {
        return Err("Plugin origin URL is missing a host".to_string());
    }

    Ok(trimmed.to_string())
}

fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn normalize_office_version(version: &str) -> String {
    let clean = version.trim().trim_start_matches('v');
    let mut parts: Vec<String> = clean
        .split('.')
        .take(4)
        .map(|p| {
            let digits: String = p.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.is_empty() {
                "0".to_string()
            } else {
                digits
            }
        })
        .collect();
    while parts.len() < 4 {
        parts.push("0".to_string());
    }
    parts.join(".")
}

/// Render the Word Add-in taskpane HTML with a version meta tag and cache-busting asset URLs.
pub fn render_word_addin_html(version: &str) -> String {
    let safe_version: String = version
        .trim()
        .trim_start_matches(['v', 'V'])
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    let v = if safe_version.is_empty() {
        "0.0.0"
    } else {
        safe_version.as_str()
    };
    let meta_tag = format!(r#"    <meta name="sitasia-version" content="{v}" />"#);
    let with_meta = WORD_ADDIN_HTML.replace("</head>", &format!("{meta_tag}\n  </head>"));
    with_meta
        .replace(r#"href="./taskpane.css""#, &format!(r#"href="./taskpane.css?v={v}""#))
        .replace(r#"src="./taskpane.js""#, &format!(r#"src="./taskpane.js?v={v}""#))
}

/// Render a Microsoft Word TaskPaneApp `manifest.xml` pointing to `source_location_url`.
pub fn render_word_manifest_xml(source_location_url: &str, version: &str) -> String {
    let trimmed_url = source_location_url.trim();
    let escaped_url = xml_escape(trimmed_url);
    let icon_base = trimmed_url
        .split("/index.html")
        .next()
        .unwrap_or(trimmed_url)
        .trim_end_matches('/');
    let escaped_icon_64 = xml_escape(&format!("{icon_base}/icon-64.png"));
    let escaped_icon_128 = xml_escape(&format!("{icon_base}/icon-128.png"));
    let office_version = normalize_office_version(version);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<OfficeApp
  xmlns="http://schemas.microsoft.com/office/appforoffice/1.1"
  xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
  xsi:type="TaskPaneApp">
  <Id>{WORD_ADDIN_ID}</Id>
  <Version>{office_version}</Version>
  <ProviderName>Sitasia</ProviderName>
  <DefaultLocale>en-US</DefaultLocale>
  <DisplayName DefaultValue="Sitasia Cite" />
  <Description DefaultValue="Insert scientific citations and bibliographies from Sitasia Desktop (127.0.0.1:23119) or Sitasia Self-Hosted Server." />
  <IconUrl DefaultValue="{escaped_icon_64}" />
  <HighResolutionIconUrl DefaultValue="{escaped_icon_128}" />
  <Hosts>
    <Host Name="Document" />
  </Hosts>
  <DefaultSettings>
    <SourceLocation DefaultValue="{escaped_url}" />
  </DefaultSettings>
  <Permissions>ReadWriteDocument</Permissions>
</OfficeApp>
"#
    )
}

/// Compute standard IEEE 802.3 CRC-32 checksum.
pub fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

/// Build a valid Stored (compression method 0) ZIP archive from `(path, bytes)` entries.
fn build_stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut archive = Vec::new();
    let mut central_dir = Vec::new();
    let mut entry_count: u16 = 0;

    for &(name, data) in entries {
        let name_bytes = name.as_bytes();
        let name_len = u16::try_from(name_bytes.len()).unwrap_or(u16::MAX);
        let data_len = u32::try_from(data.len()).unwrap_or(u32::MAX);
        let crc = crc32_ieee(data);
        let local_offset = u32::try_from(archive.len()).unwrap_or(u32::MAX);

        // Local file header (PK\x03\x04)
        archive.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        archive.extend_from_slice(&20u16.to_le_bytes()); // version needed: 2.0
        archive.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 filename flag
        archive.extend_from_slice(&0u16.to_le_bytes()); // compression: stored (0)
        archive.extend_from_slice(&0u16.to_le_bytes()); // mod time
        archive.extend_from_slice(&0x5421u16.to_le_bytes()); // mod date (2022-01-01)
        archive.extend_from_slice(&crc.to_le_bytes());
        archive.extend_from_slice(&data_len.to_le_bytes()); // compressed size
        archive.extend_from_slice(&data_len.to_le_bytes()); // uncompressed size
        archive.extend_from_slice(&name_len.to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes()); // extra field len
        archive.extend_from_slice(name_bytes);
        archive.extend_from_slice(data);

        // Central directory file header (PK\x01\x02)
        central_dir.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central_dir.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central_dir.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central_dir.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 filename flag
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // compression: stored (0)
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // mod time
        central_dir.extend_from_slice(&0x5421u16.to_le_bytes()); // mod date
        central_dir.extend_from_slice(&crc.to_le_bytes());
        central_dir.extend_from_slice(&data_len.to_le_bytes());
        central_dir.extend_from_slice(&data_len.to_le_bytes());
        central_dir.extend_from_slice(&name_len.to_le_bytes());
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // extra field len
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // file comment len
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // disk number start
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // internal file attrs
        central_dir.extend_from_slice(&0u32.to_le_bytes()); // external file attrs
        central_dir.extend_from_slice(&local_offset.to_le_bytes());
        central_dir.extend_from_slice(name_bytes);

        entry_count = entry_count.saturating_add(1);
    }

    let cd_offset = u32::try_from(archive.len()).unwrap_or(u32::MAX);
    let cd_size = u32::try_from(central_dir.len()).unwrap_or(u32::MAX);
    archive.extend_from_slice(&central_dir);

    // End of central directory record (PK\x05\x06)
    archive.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    archive.extend_from_slice(&0u16.to_le_bytes()); // disk number
    archive.extend_from_slice(&0u16.to_le_bytes()); // disk with central dir
    archive.extend_from_slice(&entry_count.to_le_bytes());
    archive.extend_from_slice(&entry_count.to_le_bytes());
    archive.extend_from_slice(&cd_size.to_le_bytes());
    archive.extend_from_slice(&cd_offset.to_le_bytes());
    archive.extend_from_slice(&0u16.to_le_bytes()); // archive comment len

    archive
}

/// Package the Sitasia LibreOffice Writer extension as an `.oxt` ZIP archive in pure Rust.
pub fn build_libreoffice_oxt_bytes() -> Vec<u8> {
    build_stored_zip(&[
        ("META-INF/manifest.xml", LIBREOFFICE_MANIFEST_XML.as_bytes()),
        ("description.xml", LIBREOFFICE_DESCRIPTION_XML.as_bytes()),
        ("Addons.xcu", LIBREOFFICE_ADDONS_XCU.as_bytes()),
        ("icon.png", LIBREOFFICE_ICON_PNG),
        ("python/sitasia_writer.py", LIBREOFFICE_WRITER_PY.as_bytes()),
    ])
}

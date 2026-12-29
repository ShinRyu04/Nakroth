//! FluxCode-grade VS Code Marketplace & local VSIX icon/metadata engine.
//! Queries the official VS Code Marketplace Gallery (`extensionquery`) via `curl.exe`,
//! caches real official extension PNG/SVG logos on disk, downloads real `.vsix` packages,
//! and reads `package.json` icons/metadata for every installed extension.

use crate::{install_checked_vsix, InstalledVsixExtension, MarketplaceSortBy};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const GALLERY_URL: &str =
    "https://marketplace.visualstudio.com/_apis/public/gallery/extensionquery";
const ACCEPT_HEADER: &str = "Accept: application/json;api-version=3.0-preview.1";
const ICON_SMALL: &str = "Microsoft.VisualStudio.Services.Icons.Small";
const ICON_DEFAULT: &str = "Microsoft.VisualStudio.Services.Icons.Default";
const VSIX_ASSET: &str = "Microsoft.VisualStudio.Services.VSIXPackage";
const DETAILS_ASSET: &str = "Microsoft.VisualStudio.Services.Content.Details";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarketplaceExtensionItem {
    pub id: String,
    pub publisher: String,
    pub publisher_display: String,
    pub verified: bool,
    pub name: String,
    pub display_name: String,
    pub description: String,
    pub version: String,
    #[serde(default)]
    pub last_updated: String,
    pub installs: u64,
    pub rating: Option<f32>,
    pub rating_count: u64,
    pub icon_url: Option<String>,
    pub vsix_url: Option<String>,
    #[serde(default)]
    pub readme_url: Option<String>,
    #[serde(default)]
    pub marketplace_url: String,
    pub local_icon_path: Option<PathBuf>,
    pub categories: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketplacePage {
    pub items: Vec<MarketplaceExtensionItem>,
    pub total_count: u64,
    pub page_number: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExtensionReadmeContent {
    pub raw_markdown: String,
    pub media_images: Vec<(String, PathBuf)>,
    pub video_links: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledExtensionInfo {
    pub id: String,
    pub folder_name: String,
    pub display_name: String,
    pub publisher: String,
    pub version: String,
    pub description: String,
    pub install_dir: PathBuf,
    pub icon_path: Option<PathBuf>,
    #[serde(default)]
    pub contributed_themes: Vec<(String, PathBuf)>,
    #[serde(default)]
    pub contributed_icon_themes: Vec<(String, String, PathBuf)>,
    #[serde(default)]
    pub contributed_languages: Vec<String>,
    #[serde(default)]
    pub contributed_grammars: usize,
    #[serde(default)]
    pub contributed_snippets: usize,
}

pub fn format_install_count(n: u64) -> String {
    let short = |v: f64, unit: &str| {
        let r = (v * 10.0).round() / 10.0;
        if r.fract() == 0.0 {
            format!("{}{unit}", r as u64)
        } else {
            format!("{r:.1}{unit}")
        }
    };
    match n {
        999_950_000.. => short(n as f64 / 1e9, "B"),
        999_950.. => short(n as f64 / 1e6, "M"),
        1_000.. => short(n as f64 / 1e3, "K"),
        _ => n.to_string(),
    }
}

fn safe_filename(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect()
}

fn current_target_platform() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "win32-x64",
        ("windows", "aarch64") => "win32-arm64",
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        ("macos", "x86_64") => "darwin-x64",
        ("macos", "aarch64") => "darwin-arm64",
        _ => "universal",
    }
}

fn curl_bin() -> &'static str {
    if cfg!(windows) {
        "curl.exe"
    } else {
        "curl"
    }
}

/// Scans all unpacked `.vsix` extensions in `extensions_root` and extracts their REAL
/// `displayName`, `publisher`, `version`, `description`, and `icon` PNG/SVG path from `package.json`.
pub fn scan_installed_extensions_detailed(extensions_root: &Path) -> Vec<InstalledExtensionInfo> {
    scan_directories(crate::installed_extension_dirs(extensions_root))
}

pub fn scan_extension_catalog(extensions_root:&Path)->Vec<InstalledExtensionInfo> {
    scan_directories(crate::catalog_dirs(extensions_root))
}

fn scan_directories(dirs:Vec<PathBuf>)->Vec<InstalledExtensionInfo> {
    let mut out = Vec::new();
    for dir in dirs {
        let folder_name = dir.file_name().unwrap().to_string_lossy().into_owned();
        if let Some(val) = crate::zed_manifest::manifest(&dir, true) {
            let name = val
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(&folder_name)
                .to_string();
            let publisher = val
                .get("publisher")
                .and_then(Value::as_str)
                .unwrap_or("local")
                .to_string();
            let version = val
                .get("version")
                .and_then(Value::as_str)
                .unwrap_or("0.0.1")
                .to_string();
            let display_raw = val
                .get("displayName")
                .and_then(Value::as_str)
                .unwrap_or(&name);
            let display_name = if display_raw.starts_with('%') && display_raw.ends_with('%') {
                // Resolve package.nls.json if localized placeholder like %displayName%
                let key = display_raw.trim_matches('%');
                fs::read_to_string(dir.join("package.nls.json"))
                    .ok()
                    .and_then(|nls| serde_json::from_str::<Value>(&nls).ok())
                    .and_then(|v| v.get(key).and_then(Value::as_str).map(String::from))
                    .unwrap_or_else(|| name.clone())
            } else {
                display_raw.to_string()
            };
            let desc_raw = val
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("Installed VS Code extension (.vsix)");
            let description = if desc_raw.starts_with('%') && desc_raw.ends_with('%') {
                let key = desc_raw.trim_matches('%');
                fs::read_to_string(dir.join("package.nls.json"))
                    .ok()
                    .and_then(|nls| serde_json::from_str::<Value>(&nls).ok())
                    .and_then(|v| v.get(key).and_then(Value::as_str).map(String::from))
                    .unwrap_or_else(|| "Installed VS Code extension (.vsix)".to_string())
            } else {
                desc_raw.to_string()
            };
            let icon_path = val
                .get("icon")
                .and_then(Value::as_str)
                .map(|rel| dir.join(rel.trim_start_matches("./")))
                .filter(|p| p.is_file());
            let mut contributed_themes = Vec::new();
            let mut contributed_icon_themes = Vec::new();
            let mut contributed_languages = Vec::new();
            let mut contributed_grammars = 0usize;
            let mut contributed_snippets = 0usize;
            let nls_json: Option<Value> = fs::read_to_string(dir.join("package.nls.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok());
            let resolve_nls = |raw_s: &str| -> String {
                if raw_s.starts_with('%') && raw_s.ends_with('%') {
                    let k = raw_s.trim_matches('%');
                    nls_json
                        .as_ref()
                        .and_then(|v| v.get(k).and_then(Value::as_str))
                        .unwrap_or(raw_s)
                        .to_string()
                } else {
                    raw_s.to_string()
                }
            };
            if let Some(c) = val.get("contributes") {
                if let Some(arr) = c.get("themes").and_then(Value::as_array) {
                    for th in arr {
                        if let Some(rel) = th.get("path").and_then(Value::as_str) {
                            let resolved = dir.join(rel.trim_start_matches("./"));
                            if resolved.is_file() {
                                let lbl = th
                                    .get("label")
                                    .or_else(|| th.get("id"))
                                    .and_then(Value::as_str)
                                    .map(resolve_nls)
                                    .unwrap_or_else(|| display_name.clone());
                                contributed_themes.push((lbl, resolved));
                            }
                        }
                    }
                }
                if let Some(arr) = c.get("iconThemes").and_then(Value::as_array) {
                    for ith in arr {
                        if let Some(rel) = ith.get("path").and_then(Value::as_str) {
                            let resolved = dir.join(rel.trim_start_matches("./"));
                            if resolved.is_file() {
                                let ith_id = ith
                                    .get("id")
                                    .and_then(Value::as_str)
                                    .unwrap_or(&name)
                                    .to_string();
                                let lbl = ith
                                    .get("label")
                                    .or_else(|| ith.get("id"))
                                    .and_then(Value::as_str)
                                    .map(resolve_nls)
                                    .unwrap_or_else(|| display_name.clone());
                                contributed_icon_themes.push((ith_id, lbl, resolved));
                            }
                        }
                    }
                }
                if let Some(arr) = c.get("languages").and_then(Value::as_array) {
                    for lang in arr {
                        if let Some(lid) = lang.get("id").and_then(Value::as_str) {
                            contributed_languages.push(lid.to_string());
                        }
                    }
                }
                contributed_grammars = c
                    .get("grammars")
                    .and_then(Value::as_array)
                    .map(|a| a.len())
                    .unwrap_or(0);
                contributed_snippets = c
                    .get("snippets")
                    .and_then(Value::as_array)
                    .map(|a| a.len())
                    .unwrap_or(0);
            }
            let id = format!("{publisher}.{name}").to_ascii_lowercase();
            out.push(InstalledExtensionInfo {
                id,
                folder_name,
                display_name,
                publisher,
                version,
                description,
                install_dir: dir,
                icon_path,
                contributed_themes,
                contributed_icon_themes,
                contributed_languages,
                contributed_grammars,
                contributed_snippets,
            });
            continue;
        }
        out.push(InstalledExtensionInfo {
            id: folder_name.to_ascii_lowercase(),
            folder_name: folder_name.clone(),
            display_name: folder_name,
            publisher: "local".to_string(),
            version: "1.0.0".to_string(),
            description: "Installed local extension".to_string(),
            install_dir: dir,
            icon_path: None,
            contributed_themes: Vec::new(),
            contributed_icon_themes: Vec::new(),
            contributed_languages: Vec::new(),
            contributed_grammars: 0,
            contributed_snippets: 0,
        });
    }
    out.sort_by(|a, b| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()));
    out
}

/// Queries the official VS Code Marketplace Gallery API (exact FluxCode protocol, flags=918).
pub fn query_vscode_marketplace(
    query_text: &str,
    sort: MarketplaceSortBy,
    page_size: u32,
    icon_cache_dir: &Path,
) -> Result<Vec<MarketplaceExtensionItem>> {
    query_vscode_marketplace_filtered(query_text, sort, None, 1, page_size, icon_cache_dir)
        .map(|p| p.items)
}

/// Paginated VS Code Marketplace query returning items + real `total_count` (e.g. 126,928 results).
pub fn query_vscode_marketplace_page(
    query_text: &str,
    sort: MarketplaceSortBy,
    page_number: u32,
    page_size: u32,
    icon_cache_dir: &Path,
) -> Result<MarketplacePage> {
    query_vscode_marketplace_filtered(
        query_text,
        sort,
        None,
        page_number,
        page_size,
        icon_cache_dir,
    )
}

/// Paginated + Category-filtered VS Code Marketplace query (filterType=5 for Category).
pub fn query_vscode_marketplace_filtered(
    query_text: &str,
    sort: MarketplaceSortBy,
    category: Option<&str>,
    page_number: u32,
    page_size: u32,
    icon_cache_dir: &Path,
) -> Result<MarketplacePage> {
    let trimmed = query_text.trim();
    let mut criteria = vec![json!({ "filterType": 8, "value": "Microsoft.VisualStudio.Code" })];
    if let Some(cat) = category.map(str::trim).filter(|c| !c.is_empty() && !c.eq_ignore_ascii_case("All categories")) {
        criteria.push(json!({ "filterType": 5, "value": cat }));
    }
    if !trimmed.is_empty() {
        criteria.push(json!({ "filterType": 10, "value": trimmed }));
    }
    criteria.push(json!({ "filterType": 12, "value": "4096" }));

    let (sort_by, sort_order) = match sort {
        MarketplaceSortBy::Relevance if trimmed.is_empty() => (4, 0),
        MarketplaceSortBy::Relevance => (0, 0),
        MarketplaceSortBy::InstallCount => (4, 0),
        MarketplaceSortBy::Rating => (12, 0),
        MarketplaceSortBy::UpdatedDate => (1, 0),
        MarketplaceSortBy::Name => (2, 1),
    };

    let page_num = page_number.max(1);
    let body = json!({
        "filters": [{
            "criteria": criteria,
            "pageNumber": page_num,
            "pageSize": page_size.clamp(1, 100),
            "sortBy": sort_by,
            "sortOrder": sort_order
        }],
        "flags": 918
    })
    .to_string();

    // Attempt 1: Official VS Code Marketplace
    // Attempt 2: Retry VS Code Marketplace forcing IPv4 (`--ipv4`, fixes Windows dual-stack DNS timeouts/errors)
    let mut last_err = String::new();
    for force_ipv4 in [false, true] {
        let mut cmd = Command::new(curl_bin());
        if force_ipv4 {
            cmd.arg("--ipv4");
        }
        cmd.args([
            "-sS",
            "--connect-timeout",
            "6",
            "--max-time",
            "12",
            "-X",
            "POST",
            GALLERY_URL,
            "-H",
            "Content-Type: application/json",
            "-H",
            ACCEPT_HEADER,
            "--data-binary",
            "@-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        if let Ok(mut child) = cmd.spawn() {
            if let Some(mut stdin) = child.stdin.take() {
                use std::io::Write;
                let _ = stdin.write_all(body.as_bytes());
            }
            if let Ok(output) = child.wait_with_output() {
                if output.status.success() {
                    let raw = String::from_utf8_lossy(&output.stdout);
                    if let Ok(items) = parse_marketplace_response(&raw, icon_cache_dir) {
                        let total_count = serde_json::from_str::<Value>(&raw)
                            .ok()
                            .and_then(|v| {
                                v.pointer("/results/0/resultMetadata")
                                    .and_then(Value::as_array)
                                    .and_then(|arr| {
                                        arr.iter()
                                            .find(|m| {
                                                m.get("metadataType").and_then(Value::as_str)
                                                    == Some("ResultCount")
                                            })
                                            .and_then(|m| {
                                                m.get("metadataItems").and_then(Value::as_array)
                                            })
                                            .and_then(|items| {
                                                items
                                                    .iter()
                                                    .find(|i| {
                                                        i.get("name").and_then(Value::as_str)
                                                            == Some("TotalCount")
                                                    })
                                                    .and_then(|i| {
                                                        i.get("count").and_then(Value::as_u64)
                                                    })
                                            })
                                    })
                            })
                            .unwrap_or(0);
                        let page = MarketplacePage {
                            total_count: if total_count == 0 {
                                items.len() as u64
                            } else {
                                total_count
                            },
                            items,
                            page_number: page_num,
                        };
                        save_marketplace_disk_cache(icon_cache_dir, &page);
                        return Ok(page);
                    }
                } else {
                    last_err = String::from_utf8_lossy(&output.stderr).trim().to_string();
                }
            }
        }
    }

    // Attempt 3: Automatic Open VSX Registry fallback (`https://open-vsx.org/api/-/search`)
    if let Ok(page) = query_openvsx_marketplace(trimmed, category, page_num, page_size, icon_cache_dir) {
        if !page.items.is_empty() {
            save_marketplace_disk_cache(icon_cache_dir, &page);
            return Ok(page);
        }
    }

    // Attempt 4: Local disk cache OR curated offline Popular Extensions catalog (never leaves a dead error wall!)
    if let Some(cached) = load_marketplace_disk_cache(icon_cache_dir, trimmed, category) {
        if !cached.items.is_empty() {
            return Ok(cached);
        }
    }
    let curated = curated_offline_marketplace_catalog(trimmed, category);
    if !curated.is_empty() {
        return Ok(MarketplacePage {
            total_count: curated.len() as u64,
            items: curated,
            page_number: 1,
        });
    }

    bail!("Marketplace query failed: {last_err}");
}

fn save_marketplace_disk_cache(icon_cache_dir: &Path, page: &MarketplacePage) {
    let _ = fs::create_dir_all(icon_cache_dir);
    if let Ok(json) = serde_json::to_string_pretty(page) {
        let _ = fs::write(icon_cache_dir.join("marketplace_last_ok.json"), json);
    }
}

fn load_marketplace_disk_cache(
    icon_cache_dir: &Path,
    query_text: &str,
    category: Option<&str>,
) -> Option<MarketplacePage> {
    let raw = fs::read_to_string(icon_cache_dir.join("marketplace_last_ok.json")).ok()?;
    let mut page: MarketplacePage = serde_json::from_str(&raw).ok()?;
    let q = query_text.trim().to_ascii_lowercase();
    let cat = category
        .map(|c| c.trim().to_ascii_lowercase())
        .filter(|c| !c.is_empty() && c != "all categories");
    if !q.is_empty() || cat.is_some() {
        page.items.retain(|it| {
            let q_ok = q.is_empty()
                || it.display_name.to_ascii_lowercase().contains(&q)
                || it.id.to_ascii_lowercase().contains(&q)
                || it.description.to_ascii_lowercase().contains(&q);
            let c_ok = cat.as_ref().map_or(true, |c| {
                it.categories
                    .iter()
                    .any(|x| x.to_ascii_lowercase().contains(c))
            });
            q_ok && c_ok
        });
        page.total_count = page.items.len() as u64;
    }
    Some(page)
}

/// Queries Open VSX Registry (`https://open-vsx.org/api/-/search`) as a real live fallback
/// when `marketplace.visualstudio.com` is unreachable or DNS-blocked.
pub fn query_openvsx_marketplace(
    query_text: &str,
    category: Option<&str>,
    page_number: u32,
    page_size: u32,
    icon_cache_dir: &Path,
) -> Result<MarketplacePage> {
    let offset = (page_number.saturating_sub(1)) * page_size.clamp(1, 100);
    let mut url = format!(
        "https://open-vsx.org/api/-/search?size={}&offset={}&sortBy=downloadCount&sortOrder=desc",
        page_size.clamp(1, 100),
        offset
    );
    if !query_text.trim().is_empty() {
        url.push_str("&query=");
        url.push_str(&url_encode_simple(query_text.trim()));
    }
    if let Some(cat) = category
        .map(str::trim)
        .filter(|c| !c.is_empty() && !c.eq_ignore_ascii_case("All categories"))
    {
        url.push_str("&category=");
        url.push_str(&url_encode_simple(cat));
    }

    let mut cmd = Command::new(curl_bin());
    cmd.args(["-sS", "--ipv4", "--connect-timeout", "6", "--max-time", "12", &url])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let output = cmd.output()?;
    if !output.status.success() {
        bail!("OpenVSX query failed");
    }
    let raw = String::from_utf8_lossy(&output.stdout);
    parse_openvsx_response(&raw, page_number, icon_cache_dir)
}

pub fn parse_openvsx_response(
    raw: &str,
    page_number: u32,
    icon_cache_dir: &Path,
) -> Result<MarketplacePage> {
    let v: Value = serde_json::from_str(raw).context("invalid OpenVSX JSON")?;
    let total_count = v.get("totalSize").and_then(Value::as_u64).unwrap_or(0);
    let arr = v
        .get("extensions")
        .and_then(Value::as_array)
        .context("OpenVSX response missing extensions")?;
    let mut items = Vec::new();
    for ext in arr {
        let publisher = ext
            .get("namespace")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let name = ext
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if publisher.is_empty() || name.is_empty() {
            continue;
        }
        let id = format!("{publisher}.{name}");
        let display_name = ext
            .get("displayName")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&name)
            .to_string();
        let description = ext
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let version = ext
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or("1.0.0")
            .to_string();
        let installs = ext.get("downloadCount").and_then(Value::as_u64).unwrap_or(0);
        let rating = ext
            .get("averageRating")
            .and_then(Value::as_f64)
            .map(|r| r as f32);
        let rating_count = ext.get("reviewCount").and_then(Value::as_u64).unwrap_or(0);
        let files = ext.get("files");
        let icon_url = files
            .and_then(|f| f.get("icon"))
            .and_then(Value::as_str)
            .map(String::from);
        let vsix_url = files
            .and_then(|f| f.get("download"))
            .and_then(Value::as_str)
            .map(String::from);
        let readme_url = files
            .and_then(|f| f.get("readme"))
            .and_then(Value::as_str)
            .map(String::from);
        let cache_file = icon_cache_dir.join(format!(
            "{}-{}.png",
            safe_filename(&id),
            safe_filename(&version)
        ));
        let local_icon_path = cache_file.is_file().then_some(cache_file);
        let categories = ext
            .get("categories")
            .and_then(Value::as_array)
            .map(|c| {
                c.iter()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default();

        items.push(MarketplaceExtensionItem {
            id: id.clone(),
            publisher_display: publisher.clone(),
            publisher,
            verified: ext.get("verified").and_then(Value::as_bool).unwrap_or(false),
            name,
            display_name,
            description,
            version,
            last_updated: ext
                .get("timestamp")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            installs,
            rating,
            rating_count,
            icon_url,
            vsix_url,
            readme_url,
            marketplace_url: format!("https://open-vsx.org/extension/{}", id.replace('.', "/")),
            local_icon_path,
            categories,
        });
    }
    Ok(MarketplacePage {
        total_count: if total_count == 0 {
            items.len() as u64
        } else {
            total_count
        },
        items,
        page_number,
    })
}

fn url_encode_simple(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push_str("%20");
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Curated offline catalog used only when BOTH VS Code Marketplace AND Open VSX are unreachable
/// (offline network / DNS block), so Extensions never degrades to an empty red error wall.
pub fn curated_offline_marketplace_catalog(
    query_text: &str,
    category: Option<&str>,
) -> Vec<MarketplaceExtensionItem> {
    let entries: &[(&str, &str, &str, &str, u64, &str)] = &[
        ("esbenp", "prettier-vscode", "Prettier - Code formatter", "Code formatter using prettier (Offline catalog — use + .vsix or retry online)", 54_000_000, "Formatters"),
        ("dbaeumer", "vscode-eslint", "ESLint", "Integrates ESLint JavaScript into your editor", 38_000_000, "Linters"),
        ("rust-lang", "rust-analyzer", "rust-analyzer", "Rust language support with completion, diagnostics & inlay hints", 5_800_000, "Programming Languages"),
        ("ms-python", "python", "Python", "Python IntelliSense, linting, debugging & Jupyter support", 160_000_000, "Programming Languages"),
        ("eamodio", "gitlens", "GitLens — Git supercharged", "Supercharge Git with blame annotations, history & comparisons", 36_000_000, "SCM Providers"),
        ("bradlc", "vscode-tailwindcss", "Tailwind CSS IntelliSense", "Intelligent Tailwind CSS tooling for classes & hover previews", 14_000_000, "Programming Languages"),
        ("pkief", "material-icon-theme", "Material Icon Theme", "Material Design icons for files and folders", 28_000_000, "Themes"),
        ("catppuccin", "catppuccin-vsc", "Catppuccin for VS Code", "Soothing pastel theme with Mocha, Macchiato, Frappe & Latte", 4_200_000, "Themes"),
        ("enkia", "tokyo-night", "Tokyo Night", "Clean dark theme inspired by Tokyo city lights", 3_100_000, "Themes"),
        ("zhuangtongfa", "material-theme", "One Dark Pro", "Atom's iconic One Dark theme", 11_000_000, "Themes"),
        ("usernamehw", "errorlens", "Error Lens", "Improve highlighting of errors, warnings and diagnostics inline", 9_400_000, "Linters"),
        ("tamasfe", "even-better-toml", "Even Better TOML", "Fully-featured TOML support for Cargo.toml & configs", 4_800_000, "Programming Languages"),
    ];
    let q = query_text.trim().to_ascii_lowercase();
    let cat = category
        .map(|c| c.trim().to_ascii_lowercase())
        .filter(|c| !c.is_empty() && c != "all categories");
    entries
        .iter()
        .filter(|(pub_n, name, disp, desc, _, c)| {
            let q_ok = q.is_empty()
                || disp.to_ascii_lowercase().contains(&q)
                || name.to_ascii_lowercase().contains(&q)
                || pub_n.to_ascii_lowercase().contains(&q)
                || desc.to_ascii_lowercase().contains(&q);
            let c_ok = cat
                .as_ref()
                .map_or(true, |cf| c.to_ascii_lowercase().contains(cf));
            q_ok && c_ok
        })
        .map(|(pub_n, name, disp, desc, _installs, c)| {
            let id = format!("{pub_n}.{name}");
            MarketplaceExtensionItem {
                id: id.clone(),
                publisher: (*pub_n).to_string(),
                publisher_display: (*pub_n).to_string(),
                verified: false,
                name: (*name).to_string(),
                display_name: (*disp).to_string(),
                description: (*desc).to_string(),
                version: "latest".to_string(),
                last_updated: String::new(),
                installs: 0,
                rating: None,
                rating_count: 0,
                icon_url: None,
                vsix_url: None,
                readme_url: None,
                marketplace_url: format!("https://open-vsx.org/extension/{pub_n}/{name}"),
                local_icon_path: None,
                categories: vec![(*c).to_string()],
            }
        })
        .collect()
}

pub fn parse_marketplace_response(
    raw: &str,
    icon_cache_dir: &Path,
) -> Result<Vec<MarketplaceExtensionItem>> {
    let v: Value = serde_json::from_str(raw).context("invalid Marketplace JSON")?;
    let list = v
        .pointer("/results/0/extensions")
        .and_then(Value::as_array)
        .context("Marketplace answer has no extensions")?;

    let target_plat = current_target_platform();
    let mut items = Vec::new();
    for ext in list {
        let Some(pub_obj) = ext.get("publisher") else {
            continue;
        };
        let publisher = pub_obj
            .get("publisherName")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let name = ext
            .get("extensionName")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if publisher.is_empty() || name.is_empty() {
            continue;
        }
        let publisher_display = pub_obj
            .get("displayName")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&publisher)
            .to_string();
        let verified = pub_obj
            .get("isDomainVerified")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || pub_obj
                .get("flags")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase()
                .contains("verified");
        let display_name = ext
            .get("displayName")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&name)
            .trim()
            .to_string();
        let description = ext
            .get("shortDescription")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();

        let versions = ext
            .get("versions")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let chosen_ver = versions
            .iter()
            .find(|v| v.get("targetPlatform").and_then(Value::as_str) == Some(target_plat))
            .or_else(|| {
                versions.iter().find(|v| {
                    matches!(
                        v.get("targetPlatform").and_then(Value::as_str),
                        None | Some("universal")
                    )
                })
            })
            .or_else(|| versions.first());
        let Some(ver) = chosen_ver else {
            continue;
        };
        let version = ver
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or("1.0.0")
            .to_string();
        let asset_uri = ver.get("assetUri").and_then(Value::as_str).unwrap_or("");
        let files = ver
            .get("files")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let find_asset = |kind: &str| -> Option<String> {
            files
                .iter()
                .find(|f| f.get("assetType").and_then(Value::as_str) == Some(kind))
                .and_then(|f| f.get("source").and_then(Value::as_str))
                .filter(|u| u.starts_with("https://"))
                .map(String::from)
                .or_else(|| {
                    (!asset_uri.is_empty()).then(|| format!("{asset_uri}/{kind}"))
                })
        };

        let icon_url = find_asset(ICON_SMALL).or_else(|| find_asset(ICON_DEFAULT));
        let vsix_url = find_asset(VSIX_ASSET);
        let readme_url = find_asset(DETAILS_ASSET);
        let last_updated = ver
            .get("lastUpdated")
            .or_else(|| ext.get("lastUpdated"))
            .and_then(Value::as_str)
            .map(|s| s.chars().take(10).collect::<String>())
            .unwrap_or_default();

        let stat = |key: &str| -> f64 {
            ext.get("statistics")
                .and_then(Value::as_array)
                .and_then(|arr| {
                    arr.iter().find(|s| {
                        s.get("statisticName").and_then(Value::as_str) == Some(key)
                    })
                })
                .and_then(|s| s.get("value").and_then(Value::as_f64))
                .unwrap_or(0.0)
        };
        let installs = stat("install").max(0.0) as u64;
        let rating_val = stat("averagerating");
        let rating = (rating_val > 0.0).then_some(rating_val as f32);
        let rating_count = stat("ratingcount").max(0.0) as u64;

        let id = format!("{publisher}.{name}").to_ascii_lowercase();
        let marketplace_url = format!("https://marketplace.visualstudio.com/items?itemName={id}");
        let cache_file = icon_cache_dir.join(format!("{}-{}.png", safe_filename(&id), safe_filename(&version)));
        let local_icon_path = cache_file.is_file().then_some(cache_file);

        let categories = ext
            .get("categories")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|c| c.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();

        items.push(MarketplaceExtensionItem {
            id,
            publisher,
            publisher_display,
            verified,
            name,
            display_name,
            description,
            version,
            last_updated,
            installs,
            rating,
            rating_count,
            icon_url,
            vsix_url,
            readme_url,
            marketplace_url,
            local_icon_path,
            categories,
        });
    }
    Ok(items)
}

/// Downloads missing official VS Code Marketplace icons in parallel (8 worker threads)
/// so large pages (100+ extensions) populate crisp official logos quickly.
pub fn cache_marketplace_icons_parallel(items: &mut [MarketplaceExtensionItem], cache_dir: &Path) {
    let _ = fs::create_dir_all(cache_dir);
    let jobs: Vec<(usize, String, String, String)> = items
        .iter()
        .enumerate()
        .filter_map(|(idx, it)| {
            if it.local_icon_path.is_some() {
                return None;
            }
            let url = it.icon_url.as_ref()?.clone();
            Some((idx, it.id.clone(), it.version.clone(), url))
        })
        .collect();
    if jobs.is_empty() {
        return;
    }
    let workers = 8usize.min(jobs.len());
    let chunk_size = jobs.len().div_ceil(workers);
    let mut results: Vec<(usize, Option<PathBuf>)> = Vec::with_capacity(jobs.len());
    std::thread::scope(|s| {
        let mut handles = Vec::new();
        for chunk in jobs.chunks(chunk_size) {
            handles.push(s.spawn(move || {
                chunk
                    .iter()
                    .map(|(idx, id, ver, url)| {
                        (*idx, ensure_extension_icon_cached(id, ver, url, cache_dir))
                    })
                    .collect::<Vec<_>>()
            }));
        }
        for h in handles {
            if let Ok(part) = h.join() {
                results.extend(part);
            }
        }
    });
    for (idx, path) in results {
        if let Some(p) = path {
            if let Some(it) = items.get_mut(idx) {
                it.local_icon_path = Some(p);
            }
        }
    }
}

/// Fast Stage-1 README text + video links fetcher (0ms for installed extensions, ~150ms online — ZERO blocking on image downloads!).
pub fn fetch_extension_readme_text_only(
    item: &MarketplaceExtensionItem,
    installed_dir: Option<&Path>,
) -> ExtensionReadmeContent {
    let mut raw_md = String::new();
    if let Some(dir) = installed_dir {
        for cand in ["README.md", "readme.md", "Readme.md"] {
            let p = dir.join(cand);
            if let Ok(s) = fs::read_to_string(&p) {
                if !s.trim().is_empty() {
                    raw_md = s;
                    break;
                }
            }
        }
    }
    if raw_md.trim().is_empty() {
        if let Some(url) = item.readme_url.as_deref() {
            let mut cmd = Command::new(curl_bin());
            cmd.args(["-sSL", "--max-time", "8", url]);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            if let Ok(out) = cmd.output() {
                if out.status.success() {
                    raw_md = String::from_utf8_lossy(&out.stdout).into_owned();
                }
            }
        }
    }
    let mut video_links: Vec<(String, String)> = Vec::new();
    for line in raw_md.lines() {
        let lower = line.to_ascii_lowercase();
        let is_video_line = lower.contains("http")
            && (lower.contains(".mp4")
                || lower.contains(".webm")
                || lower.contains(".mov")
                || lower.contains("youtube.com/watch")
                || lower.contains("youtu.be/")
                || lower.contains("vimeo.com/")
                || lower.contains("<video")
                || lower.contains("<source")
                || (lower.contains("github.com/user-attachments/assets/")
                    && !line.contains("![")
                    && !lower.contains("<img")));
        if is_video_line {
            if let Some(start) = line.find("https://").or_else(|| line.find("http://")) {
                let url: String = line[start..]
                    .chars()
                    .take_while(|c| !matches!(c, ')' | '"' | '\'' | ' ' | '<' | '>'))
                    .collect();
                if !url.is_empty() && !video_links.iter().any(|(_, u)| u == &url) && video_links.len() < 8 {
                    let label = if lower.contains("youtube") || lower.contains("youtu.be") {
                        "Watch Extension Demo Video (YouTube)".to_string()
                    } else if lower.contains("vimeo.com") {
                        "Watch Extension Demo Video (Vimeo)".to_string()
                    } else if lower.contains("user-attachments/assets") {
                        "Play Extension Demo Video (GitHub Asset)".to_string()
                    } else {
                        format!("Play Video ({})", url.rsplit('/').next().unwrap_or("demo.mp4"))
                    };
                    video_links.push((label, url));
                }
            }
        }
    }
    ExtensionReadmeContent {
        raw_markdown: raw_md,
        media_images: Vec::new(),
        video_links,
    }
}

/// Fetches the live VS Code Marketplace README.md for an extension, extracts & caches preview
/// images/GIFs (`gpui::img`) and video/demo links (`.mp4`, `.webm`, YouTube, GitHub video assets).
pub fn fetch_extension_readme_and_media(
    item: &MarketplaceExtensionItem,
    installed_dir: Option<&Path>,
    media_cache_dir: &Path,
) -> ExtensionReadmeContent {
    let mut raw_md = String::new();
    if let Some(dir) = installed_dir {
        for cand in ["README.md", "readme.md", "Readme.md"] {
            let p = dir.join(cand);
            if let Ok(s) = fs::read_to_string(&p) {
                raw_md = s;
                break;
            }
        }
    }
    if raw_md.is_empty() {
        if let Some(url) = item.readme_url.as_deref() {
            let mut cmd = Command::new(curl_bin());
            cmd.args(["-sSL", "--max-time", "12", url]);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            if let Ok(out) = cmd.output() {
                if out.status.success() {
                    raw_md = String::from_utf8_lossy(&out.stdout).into_owned();
                }
            }
        }
    }

    let mut media_images: Vec<(String, PathBuf)> = Vec::new();
    let mut video_links: Vec<(String, String)> = Vec::new();
    let _ = fs::create_dir_all(media_cache_dir);

    // Extract image URLs `![alt](https://...)` & `<img src="https://...">` + video links
    for line in raw_md.lines() {
        let lower = line.to_ascii_lowercase();
        // Video/demo links (.mp4 / .webm / .mov / youtube / youtu.be / vimeo / <video> / <source> / github user-attachments video)
        let is_video_line = lower.contains("http")
            && (lower.contains(".mp4")
                || lower.contains(".webm")
                || lower.contains(".mov")
                || lower.contains("youtube.com/watch")
                || lower.contains("youtu.be/")
                || lower.contains("vimeo.com/")
                || lower.contains("<video")
                || lower.contains("<source")
                || (lower.contains("github.com/user-attachments/assets/")
                    && !line.contains("![")
                    && !lower.contains("<img")));
        if is_video_line {
            if let Some(start) = line.find("https://").or_else(|| line.find("http://")) {
                let url: String = line[start..]
                    .chars()
                    .take_while(|c| !matches!(c, ')' | '"' | '\'' | ' ' | '<' | '>'))
                    .collect();
                if !url.is_empty() && !video_links.iter().any(|(_, u)| u == &url) && video_links.len() < 8 {
                    let label = if lower.contains("youtube") || lower.contains("youtu.be") {
                        "Watch Extension Demo Video (YouTube)".to_string()
                    } else if lower.contains("vimeo.com") {
                        "Watch Extension Demo Video (Vimeo)".to_string()
                    } else if lower.contains("user-attachments/assets") {
                        "Play Extension Demo Video (GitHub Asset)".to_string()
                    } else {
                        format!("Play Video ({})", url.rsplit('/').next().unwrap_or("demo.mp4"))
                    };
                    video_links.push((label, url));
                }
            }
        }
        // Preview images / animated GIFs (skip tiny shields.io / badge icons)
        if media_images.len() < 8
            && (line.contains("![") || lower.contains("<img"))
            && !lower.contains("shields.io")
            && !lower.contains("badgen.net")
            && !lower.contains("badge.svg")
            && !lower.contains("travis-ci")
            && !lower.contains("codecov.io")
            && !lower.contains("coveralls.io")
        {
            if let Some(start) = line.find("https://") {
                let url: String = line[start..]
                    .chars()
                    .take_while(|c| !matches!(c, ')' | '"' | '\'' | ' ' | '<' | '>'))
                    .collect();
                let ulow = url.to_ascii_lowercase();
                if (ulow.contains(".png")
                    || ulow.contains(".jpg")
                    || ulow.contains(".jpeg")
                    || ulow.contains(".gif")
                    || ulow.contains(".webp")
                    || ulow.contains("user-images.githubusercontent.com")
                    || ulow.contains("user-attachments/assets")
                    || ulow.contains("raw.githubusercontent.com"))
                    && !media_images.iter().any(|(u, _)| u == &url)
                {
                    let ext = if ulow.contains(".gif") {
                        "gif"
                    } else if ulow.contains(".jpg") || ulow.contains(".jpeg") {
                        "jpg"
                    } else if ulow.contains(".webp") {
                        "webp"
                    } else {
                        "png"
                    };
                    let dest = media_cache_dir.join(format!(
                        "{}-img-{}.{}",
                        safe_filename(&item.id),
                        media_images.len(),
                        ext
                    ));
                    if !dest.is_file() {
                        let mut cmd = Command::new(curl_bin());
                        cmd.args(["-sSL", "--max-time", "8", "-o", &dest.to_string_lossy(), &url]);
                        #[cfg(windows)]
                        {
                            use std::os::windows::process::CommandExt;
                            cmd.creation_flags(0x0800_0000);
                        }
                        let _ = cmd.status();
                    }
                    if dest.is_file() && fs::metadata(&dest).map(|m| m.len() > 512).unwrap_or(false) {
                        media_images.push((url, dest));
                    } else {
                        let _ = fs::remove_file(&dest);
                    }
                }
            }
        }
    }

    ExtensionReadmeContent {
        raw_markdown: raw_md,
        media_images,
        video_links,
    }
}

/// Downloads and caches the real official extension logo PNG on disk (skips if already cached).
pub fn ensure_extension_icon_cached(
    id: &str,
    version: &str,
    icon_url: &str,
    icon_cache_dir: &Path,
) -> Option<PathBuf> {
    let _ = fs::create_dir_all(icon_cache_dir);
    let dest = icon_cache_dir.join(format!(
        "{}-{}.png",
        safe_filename(id),
        safe_filename(version)
    ));
    if dest.is_file() && fs::metadata(&dest).map(|m| m.len() > 64).unwrap_or(false) {
        return Some(dest);
    }
    let tmp = dest.with_extension("png.part");
    let mut cmd = Command::new(curl_bin());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let status = cmd
        .args([
            "-sSL",
            "--max-time",
            "8",
            "-o",
            &tmp.to_string_lossy(),
            icon_url,
        ])
        .status()
        .ok()?;
    if status.success() && fs::metadata(&tmp).map(|m| m.len() > 64).unwrap_or(false) {
        let _ = fs::rename(&tmp, &dest);
        Some(dest)
    } else {
        let _ = fs::remove_file(&tmp);
        None
    }
}

#[derive(Debug, Clone)]
pub struct ExtensionUpdate {
    pub id: String,
    pub installed_version: String,
    pub version: String,
    pub automatic: bool,
    url: String,
}

#[derive(Default)]
pub struct UpdateCheck {
    pub available: Vec<ExtensionUpdate>,
    pub errors: Vec<String>,
    pub checked: usize,
}

pub(super) fn engine_compatible(engine: &str) -> bool {
    // Match the API version advertised by the upstream extension host.
    let host = semver::Version::new(1, 151, 0);
    engine.split("||").any(|range| {
        let range = range.trim();
        if let Ok(exact) = semver::Version::parse(range) {
            return exact == host;
        }
        semver::VersionReq::parse(range).is_ok_and(|req| req.matches(&host))
    })
}

fn compatible_update<'a>(
    versions: &'a [Value],
    installed: &str,
    platform: &str,
) -> Result<Option<&'a Value>> {
    let current = semver::Version::parse(installed).context("invalid installed version")?;
    let (latest, _, build) = versions.iter().filter_map(|build| {
        let version = semver::Version::parse(build["version"].as_str()?).ok()?;
        let target = match &build["targetPlatform"] {
            Value::Null => "universal",
            value => value.as_str()?,
        };
        if !version.pre.is_empty() || (target != platform && target != "universal") {
            return None;
        }
        let props = build["properties"].as_array()?;
        let property = |key: &str| props.iter().find(|p| p["key"] == key).map(|p| &p["value"]);
        if property("Microsoft.VisualStudio.Code.PreRelease").is_some_and(|v| {
            v.as_bool() != Some(false) && !v.as_str().is_some_and(|flag| flag.eq_ignore_ascii_case("false"))
        }) {
            return None;
        }
        let engine = property("Microsoft.VisualStudio.Code.Engine")?.as_str()?.trim();
        engine_compatible(engine).then_some((version, target == platform, build))
    }).max_by(|a, b| a.0.cmp_precedence(&b.0).then(a.1.cmp(&b.1)))
        .context("no stable build compatible with this platform and VS Code 1.151.0")?;
    Ok(latest.cmp_precedence(&current).is_gt().then_some(build))
}

fn query_updates(ids: &[(&InstalledExtensionInfo, bool)]) -> Result<Value> {
    let mut criteria = vec![json!({"filterType": 8, "value": "Microsoft.VisualStudio.Code"})];
    criteria.extend(ids.iter().map(|(ext, _)| json!({"filterType": 7, "value": ext.id})));
    criteria.push(json!({"filterType": 12, "value": "4096"}));
    let body = json!({
        "filters": [{"criteria": criteria, "pageNumber": 1, "pageSize": ids.len()}],
        // Include all versions and their properties, excluding unvalidated extensions.
        "flags": 1 | 16 | 256
    });
    let mut cmd = Command::new(curl_bin());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let output = cmd.args([
        "-q", "-fsS", "--compressed", "--connect-timeout", "6", "--max-time", "30",
        "--max-filesize", "33554432", "-H", "Content-Type: application/json", "-H",
        ACCEPT_HEADER, "--data-binary", &body.to_string(), GALLERY_URL,
    ]).output().context("could not start curl for Marketplace update check")?;
    if !output.status.success() {
        bail!("Marketplace check failed: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    serde_json::from_slice(&output.stdout).context("invalid Marketplace update response")
}

fn find_update(data: &Value, ext: &InstalledExtensionInfo, automatic: bool) -> Result<Option<ExtensionUpdate>> {
    let (publisher, name) = ext.id.split_once('.').context("invalid extension ID")?;
    let entry = data.pointer("/results/0/extensions").and_then(Value::as_array)
        .context("missing Marketplace results")?.iter().find(|entry| {
            entry["publisher"]["publisherName"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(publisher))
                && entry["extensionName"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(name))
        }).context("not listed in Marketplace")?;
    let versions = entry["versions"].as_array().context("missing Marketplace versions")?;
    let Some(build) = compatible_update(versions, &ext.version, current_target_platform())? else {
        return Ok(None);
    };
    let version = build["version"].as_str().context("missing Marketplace version")?;
    let mut url = format!("https://marketplace.visualstudio.com/_apis/public/gallery/publishers/{publisher}/vsextensions/{name}/{version}/vspackage");
    if let Some(target) = build["targetPlatform"].as_str() {
        url.push_str("?targetPlatform=");
        url.push_str(target);
    }
    Ok(Some(ExtensionUpdate {
        id: ext.id.clone(), installed_version: ext.version.clone(),
        version: version.to_owned(), automatic, url,
    }))
}

pub(super) fn marketplace_source(dir: &Path) -> Option<bool> {
    if !dir.symlink_metadata().ok()?.is_dir() || !dir.join("package.json").symlink_metadata().ok()?.is_file() {
        return None;
    }
    let marker = dir.join(".nakroth-source");
    match marker.symlink_metadata() {
        Ok(meta) if meta.is_file() && meta.len() == "marketplace".len() as u64 && fs::read_to_string(&marker).ok()? == "marketplace" => Some(true),
        // Older installations lack a source marker and require an explicit manual update.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(false),
        _ => None,
    }
}

fn update_source(ext: &InstalledExtensionInfo, automatic: bool) -> Option<bool> {
    let (publisher, name) = ext.id.split_once('.')?;
    if publisher.eq_ignore_ascii_case("local") || ![publisher, name].iter().all(|s| {
        !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    }) || !ext.folder_name.eq_ignore_ascii_case(&format!("{}-{}", ext.id, ext.version)) {
        return None;
    }
    marketplace_source(&ext.install_dir).filter(|verified| *verified || !automatic)
}

pub fn check_extension_updates(installed: &[InstalledExtensionInfo], automatic: bool) -> UpdateCheck {
    let mut report = UpdateCheck::default();
    let eligible: Vec<_> = installed.iter().filter_map(|ext| {
        update_source(ext, automatic).map(|verified| (ext, verified))
    }).collect();
    for batch in eligible.chunks(12) {
        let data = match query_updates(batch) {
            Ok(data) => data,
            Err(error) => {
                report.errors.push(format!("{error:#}"));
                break;
            }
        };
        for &(ext, verified) in batch {
            match find_update(&data, ext, verified) {
                Ok(update) => {
                    report.checked += 1;
                    report.available.extend(update);
                }
                Err(error) => report.errors.push(format!("{}: {error:#}", ext.id)),
            }
        }
    }
    report
}

/// Downloads a real `.vsix` package from VS Code Marketplace and unpacks it into `extensions_root`!
pub fn download_and_install_marketplace_vsix(
    item: &MarketplaceExtensionItem,
    extensions_root: &Path,
) -> Result<InstalledVsixExtension> {
    if item.version == "latest" && item.vsix_url.is_none() {
        bail!("Marketplace is offline; retry online or install a local .vsix file");
    }
    let url = item.vsix_url.clone().unwrap_or_else(|| {
        format!(
            "https://marketplace.visualstudio.com/_apis/public/gallery/publishers/{}/vsextensions/{}/{}/vspackage",
            item.publisher, item.name, item.version
        )
    });
    download_vsix(&url, &item.id, &item.version, extensions_root, None)
}

pub fn install_extension_update(update: &ExtensionUpdate, root: &Path) -> Result<InstalledVsixExtension> {
    download_vsix(&update.url, &update.id, &update.version, root, Some((&update.installed_version, update.automatic)))
}

fn marketplace_url(url: &str) -> bool {
    let Some((host, _)) = url.strip_prefix("https://").and_then(|rest| rest.split_once('/')) else {
        return false;
    };
    host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        && (host == "marketplace.visualstudio.com" || host.ends_with(".vsassets.io") || host.ends_with(".vsmarketplace.net"))
}

fn download_vsix(url: &str, id: &str, version: &str, extensions_root: &Path, previous: Option<(&str, bool)>) -> Result<InstalledVsixExtension> {
    anyhow::ensure!(url.starts_with("https://"), "VSIX download requires HTTPS");
    let temp = tempfile::tempdir()?;
    let tmp = temp.path().join("download.vsix");
    let mut cmd = Command::new(curl_bin());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd
        .args([
            "-q", "-fsSL",
            "--proto", "=https", "--proto-redir", "=https",
            "--compressed",
            "--connect-timeout", "20",
            "--max-time", "1200",
            "--speed-limit", "1024",
            "--speed-time", "60",
            "--retry", "2",
            "--retry-delay", "1",
            "-o",
            &tmp.to_string_lossy(),
            "--globoff", "--", url,
        ])
        .output()
        .context("failed to invoke curl to download VSIX")?;
    if !out.status.success() || !tmp.is_file() {
        bail!(
            "Failed to download VSIX for {}: {}",
            id,
            String::from_utf8_lossy(&out.stderr)
        );
    }
    install_checked_vsix(&tmp, extensions_root, Some((id, version, marketplace_url(url))), previous)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_choose_newest_stable_compatible_build_by_semver() {
        let build = |version: &str, platform: &str, engine: &str, preview: bool| json!({
            "version": version, "targetPlatform": platform,
            "properties": [
                {"key":"Microsoft.VisualStudio.Code.Engine", "value": engine},
                {"key":"Microsoft.VisualStudio.Code.PreRelease", "value": preview.to_string()}
            ]
        });
        let versions = vec![
            build("5.0.0", "web", "*", false),
            build("4.0.0", "universal", "^1.180.0", false),
            build("3.0.0", "universal", "*", true),
            build("2.0.0-beta", "universal", "*", false),
            build("1.10.0", "universal", "*", false),
            build("1.9.0", "win32-x64", "*", false),
            build("1.10.0", "win32-x64", "^1.100.0", false),
        ];
        let chosen = compatible_update(&versions, "1.9.0", "win32-x64").unwrap().unwrap();
        assert_eq!(chosen["version"], "1.10.0");
        assert_eq!(chosen["targetPlatform"], "win32-x64");
        assert_eq!(compatible_update(&versions, "1.9.0", "linux-x64").unwrap().unwrap()["targetPlatform"], "universal");
        assert!(compatible_update(&versions, "1.10.0", "win32-x64").unwrap().is_none());
        assert!(compatible_update(&versions, "2.0.0", "win32-x64").unwrap().is_none());
        assert!(compatible_update(&versions, "latest", "win32-x64").is_err());
        assert!(compatible_update(&versions[..4], "1.0.0", "win32-x64").is_err());
    }

    #[test]
    fn update_selects_new_patch_with_build_metadata() {
        let root = tempfile::tempdir().unwrap();
        for version in ["1.0.1", "1.0.2-beta.10", "1.0.2+stable"] {
            let dir = root.path().join(format!("demo.tool-{version}"));
            fs::create_dir(&dir).unwrap();
            let pkg = json!({"publisher":"Demo", "name":"Tool", "version": version});
            fs::write(dir.join("package.json"), pkg.to_string()).unwrap();
        }
        let installed = scan_installed_extensions_detailed(root.path());
        assert_eq!(installed.len(), 1);
        assert_eq!(installed[0].version, "1.0.2+stable");
        let mut data = json!({"results":[{"extensions":[{
            "publisher":{"publisherName":"Demo"}, "extensionName":"tool-other",
            "versions":[{"version":"1.1.0", "properties":[
                {"key":"Microsoft.VisualStudio.Code.Engine", "value":"^1.80.0"}
            ]}]
        }]}]});
        assert!(find_update(&data, &installed[0], true).is_err());
        data["results"][0]["extensions"][0]["extensionName"] = json!("Tool");
        let update = find_update(&data, &installed[0], true).unwrap().unwrap();
        assert_eq!(update.url, "https://marketplace.visualstudio.com/_apis/public/gallery/publishers/demo/vsextensions/tool/1.1.0/vspackage");
    }

    #[test]
    fn update_sources_require_explicit_marketplace_provenance_for_automatic_checks() {
        assert!(marketplace_url("https://marketplace.visualstudio.com/api/pkg"));
        assert!(marketplace_url("https://demo.gallerycdn.vsassets.io/pkg"));
        for url in ["http://marketplace.visualstudio.com/api", "https://open-vsx.org/pkg",
            "https://example.org?link=.vsassets.io/pkg", "https://marketplace.visualstudio.com.example.org/pkg"] {
            assert!(!marketplace_url(url));
        }
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("demo.tool-1.0.0");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("package.json"), br#"{"publisher":"demo","name":"tool","version":"1.0.0"}"#).unwrap();
        let installed = scan_installed_extensions_detailed(root.path());
        let ext = &installed[0];
        assert_eq!(update_source(ext, false), Some(false));
        assert_eq!(update_source(ext, true), None);
        for marker in ["local", "other", "", "marketplace "] {
            fs::write(dir.join(".nakroth-source"), marker).unwrap();
            assert_eq!(update_source(ext, true), None);
            assert_eq!(update_source(ext, false), None);
        }
        fs::write(dir.join(".nakroth-source"), "marketplace").unwrap();
        assert_eq!(update_source(ext, true), Some(true));
        assert_eq!(update_source(ext, false), Some(true));
    }

    #[test]
    fn installed_scan_ignores_transaction_dirs_and_old_versions() {
        let root = std::env::temp_dir().join(format!("nakroth-market-scan-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        for (folder, version) in [("demo.tool-1.0.0", "1.0.0"), ("demo.tool-2.0.0", "2.0.0"), (".nakroth-backup-demo-3", "3.0.0")] {
            let dir = root.join(folder);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("package.json"), format!(r#"{{"publisher":"demo","name":"tool","version":"{version}"}}"#)).unwrap();
        }
        let found = scan_installed_extensions_detailed(&root);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].version, "2.0.0");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn offline_catalog_does_not_claim_unverified_ratings() {
        let items = curated_offline_marketplace_catalog("prettier", None);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].rating, None);
        assert_eq!(items[0].rating_count, 0);
        assert_eq!(items[0].installs, 0);
        assert!(!items[0].verified);
        assert!(items[0].vsix_url.is_none());
    }

    #[test]
    fn formats_marketplace_install_counts() {
        assert_eq!(format_install_count(950), "950");
        assert_eq!(format_install_count(5_640), "5.6K");
        assert_eq!(format_install_count(48_400_000), "48.4M");
    }

    #[test]
    fn parses_gallery_extension_with_real_icon_and_vsix_urls() {
        let raw = r#"{
            "results": [{
                "extensions": [{
                    "publisher": { "publisherName": "rust-lang", "displayName": "The Rust Programming Language", "isDomainVerified": true },
                    "extensionName": "rust-analyzer",
                    "displayName": "rust-analyzer",
                    "shortDescription": "Rust language support for Visual Studio Code",
                    "versions": [{
                        "version": "0.3.2100",
                        "targetPlatform": "win32-x64",
                        "files": [
                            { "assetType": "Microsoft.VisualStudio.Services.Icons.Small", "source": "https://rust-lang.gallerycdn.vsassets.io/icon.png" },
                            { "assetType": "Microsoft.VisualStudio.Services.VSIXPackage", "source": "https://rust-lang.gallerycdn.vsassets.io/pkg.vsix" }
                        ]
                    }],
                    "statistics": [
                        { "statisticName": "install", "value": 4200000.0 },
                        { "statisticName": "averagerating", "value": 4.8 }
                    ]
                }]
            }]
        }"#;
        let items = parse_marketplace_response(raw, &std::env::temp_dir()).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "rust-lang.rust-analyzer");
        assert!(items[0].verified);
        assert!(items[0].icon_url.as_deref().unwrap().contains("icon.png"));
        assert!(items[0].vsix_url.as_deref().unwrap().contains("pkg.vsix"));
    }
}

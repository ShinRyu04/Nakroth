use crate::http_studio::hidden_cmd;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::path::Path;
use zip::ZipArchive;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InfraAuditFinding {
    pub rule: String,
    pub severity: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApkInspectionReport {
    pub file_name: String,
    pub total_entries: usize,
    pub has_manifest: bool,
    pub dex_files: Vec<String>,
    pub native_abis: Vec<String>,
    pub signatures: Vec<String>,
}

/// Lists GitHub Pull Requests via `gh pr list` (Fase 85).
pub fn fetch_github_prs(repo_dir: &Path) -> Vec<String> {
    hidden_cmd("gh")
        .args(["pr", "list", "--limit", "15"])
        .current_dir(repo_dir)
        .output()
        .ok()
        .map(|o| {
            if o.status.success() {
                let s = String::from_utf8_lossy(&o.stdout);
                let lines: Vec<String> = s.lines().map(|l| l.to_string()).collect();
                if lines.is_empty() {
                    vec!["No open pull requests.".into()]
                } else {
                    lines
                }
            } else {
                vec![format!(
                    "gh CLI status: {}",
                    String::from_utf8_lossy(&o.stderr).trim()
                )]
            }
        })
        .unwrap_or_else(|| vec!["GitHub CLI (`gh`) not found in PATH.".into()])
}

/// Lists Kubernetes pods via `kubectl get pods` (Fase 86).
pub fn fetch_k8s_pods() -> Vec<String> {
    hidden_cmd("kubectl")
        .args(["get", "pods", "-A", "--no-headers"])
        .output()
        .ok()
        .map(|o| {
            if o.status.success() {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .take(25)
                    .map(|l| l.to_string())
                    .collect()
            } else {
                vec![format!(
                    "kubectl: {}",
                    String::from_utf8_lossy(&o.stderr).trim()
                )]
            }
        })
        .unwrap_or_else(|| vec!["`kubectl` CLI not found in PATH.".into()])
}

/// Audits Kubernetes YAML or Terraform HCL manifests for high-risk misconfigurations (Fase 86).
pub fn audit_cloud_manifest(content: &str) -> Vec<InfraAuditFinding> {
    let mut out = Vec::new();
    if content.contains("privileged: true") {
        out.push(InfraAuditFinding {
            rule: "K8S-PRIV-01".into(),
            severity: "CRITICAL".into(),
            message: "Container runs in `privileged: true` mode — host breakout risk.".into(),
        });
    }
    if content.contains("runAsUser: 0") {
        out.push(InfraAuditFinding {
            rule: "K8S-ROOT-01".into(),
            severity: "HIGH".into(),
            message: "Pod configured with `runAsUser: 0` (root).".into(),
        });
    }
    if content.contains("0.0.0.0/0") {
        out.push(InfraAuditFinding {
            rule: "TF-CIDR-01".into(),
            severity: "HIGH".into(),
            message: "Unrestricted `0.0.0.0/0` network ingress rule detected.".into(),
        });
    }
    if content.contains("public-read") || content.contains("public-read-write") {
        out.push(InfraAuditFinding {
            rule: "TF-S3-ACL".into(),
            severity: "CRITICAL".into(),
            message: "Public S3 bucket ACL detected.".into(),
        });
    }
    out
}

/// Lists connected Android ADB devices via `adb devices -l` (Fase 87).
pub fn list_adb_devices() -> Vec<String> {
    hidden_cmd("adb")
        .args(["devices", "-l"])
        .output()
        .ok()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(|l| l.to_string())
                .collect()
        })
        .unwrap_or_else(|| vec!["Android `adb` CLI not found in PATH.".into()])
}

/// Native pure-Rust APK ZIP archive inspector (Fase 87).
pub fn inspect_apk_file(path: &Path) -> std::io::Result<ApkInspectionReport> {
    let f = File::open(path)?;
    let mut zip = ZipArchive::new(f)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
    let mut has_manifest = false;
    let mut dex_files = Vec::new();
    let mut native_abis = Vec::new();
    let mut signatures = Vec::new();

    for i in 0..zip.len() {
        if let Ok(entry) = zip.by_index(i) {
            let name = entry.name().to_string();
            if name == "AndroidManifest.xml" {
                has_manifest = true;
            } else if name.ends_with(".dex") {
                dex_files.push(name);
            } else if let Some(rest) = name.strip_prefix("lib/") {
                if let Some((abi, _)) = rest.split_once('/') {
                    let abi_s = abi.to_string();
                    if !native_abis.contains(&abi_s) {
                        native_abis.push(abi_s);
                    }
                }
            } else if name.starts_with("META-INF/")
                && (name.ends_with(".RSA") || name.ends_with(".DSA") || name.ends_with(".EC"))
            {
                signatures.push(name);
            }
        }
    }

    Ok(ApkInspectionReport {
        file_name: path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("app.apk")
            .to_string(),
        total_entries: zip.len(),
        has_manifest,
        dex_files,
        native_abis,
        signatures,
    })
}

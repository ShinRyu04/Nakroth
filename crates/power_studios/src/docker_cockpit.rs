use crate::http_studio::hidden_cmd;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DockerContainerRow {
    pub id: String,
    pub name: String,
    pub image: String,
    pub status: String,
    pub ports: String,
    pub running: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DockerImageRow {
    pub repository: String,
    pub tag: String,
    pub id: String,
    pub size: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DockerCockpitSnapshot {
    pub available: bool,
    pub status_message: String,
    pub containers: Vec<DockerContainerRow>,
    pub images: Vec<DockerImageRow>,
}

pub fn inspect_docker_environment() -> DockerCockpitSnapshot {
    let ps = hidden_cmd("docker")
        .args([
            "ps",
            "-a",
            "--format",
            "{{.ID}}\t{{.Names}}\t{{.Image}}\t{{.Status}}\t{{.Ports}}",
        ])
        .output();
    let Ok(ps_out) = ps else {
        return DockerCockpitSnapshot {
            available: false,
            status_message: "Docker CLI not found in PATH.".into(),
            ..Default::default()
        };
    };
    if !ps_out.status.success() {
        let err = String::from_utf8_lossy(&ps_out.stderr).trim().to_string();
        return DockerCockpitSnapshot {
            available: false,
            status_message: if err.is_empty() {
                "Docker daemon is not running.".into()
            } else {
                err
            },
            ..Default::default()
        };
    }

    let containers = parse_docker_ps(&String::from_utf8_lossy(&ps_out.stdout));
    let images = hidden_cmd("docker")
        .args([
            "images",
            "--format",
            "{{.Repository}}\t{{.Tag}}\t{{.ID}}\t{{.Size}}",
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| parse_docker_images(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default();

    DockerCockpitSnapshot {
        available: true,
        status_message: format!(
            "Docker Engine online · {} container(s), {} image(s)",
            containers.len(),
            images.len()
        ),
        containers,
        images,
    }
}

pub fn parse_docker_ps(raw: &str) -> Vec<DockerContainerRow> {
    raw.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let parts: Vec<&str> = l.split('\t').collect();
            let status = parts.get(3).copied().unwrap_or("").to_string();
            DockerContainerRow {
                id: parts.first().copied().unwrap_or("").to_string(),
                name: parts.get(1).copied().unwrap_or("").to_string(),
                image: parts.get(2).copied().unwrap_or("").to_string(),
                running: status.starts_with("Up "),
                status,
                ports: parts.get(4).copied().unwrap_or("").to_string(),
            }
        })
        .collect()
}

pub fn parse_docker_images(raw: &str) -> Vec<DockerImageRow> {
    raw.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let parts: Vec<&str> = l.split('\t').collect();
            DockerImageRow {
                repository: parts.first().copied().unwrap_or("").to_string(),
                tag: parts.get(1).copied().unwrap_or("").to_string(),
                id: parts.get(2).copied().unwrap_or("").to_string(),
                size: parts.get(3).copied().unwrap_or("").to_string(),
            }
        })
        .collect()
}

pub fn container_action(container_id: &str, action: &str) -> String {
    if !matches!(action, "start" | "stop" | "restart") {
        return format!("Unsupported action: {action}");
    }
    match hidden_cmd("docker").args([action, container_id]).output() {
        Ok(o) if o.status.success() => format!("docker {action} {container_id}: OK"),
        Ok(o) => format!(
            "docker {action} failed: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        ),
        Err(e) => format!("docker spawn failed: {e}"),
    }
}

pub fn fetch_container_logs(container_id: &str, tail: usize) -> Vec<String> {
    hidden_cmd("docker")
        .args(["logs", "--tail", &tail.to_string(), container_id])
        .output()
        .ok()
        .map(|o| {
            let mut out: Vec<String> = String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(|s| s.to_string())
                .collect();
            out.extend(
                String::from_utf8_lossy(&o.stderr)
                    .lines()
                    .map(|s| s.to_string()),
            );
            out
        })
        .unwrap_or_default()
}

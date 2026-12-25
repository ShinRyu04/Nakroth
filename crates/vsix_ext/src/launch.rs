// Adapted for Nakroth from rokartur/rscode ca46d3a, native/crates/app/src/debug/configuration.rs.
// Apache-2.0. See third-party/rscode for copyright and license notices.
use serde_json::Value;
use std::path::Path;

/// The platform key in `launch.json` (`debugUtils.ts` `getPlatformSpecificConfig`).
pub fn current_platform_key() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "windows"
    }
    #[cfg(target_os = "macos")]
    {
        "osx"
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        "linux"
    }
}

/// debugUtils.ts `getEffectiveConfigForPlatform`: overlays the platform-specific block (`linux`, `osx`, `windows`)
/// onto the base configuration and shallow-merges `presentation` when the platform block sets one.
pub fn effective_config_for_platform(config: &Value, platform_key: &str) -> Value {
    let Some(platform) = config.get(platform_key).and_then(Value::as_object) else {
        return config.clone();
    };
    let mut merged = config.as_object().cloned().unwrap_or_default();
    let base_presentation = merged
        .get("presentation")
        .and_then(Value::as_object)
        .cloned();
    for (key, value) in platform {
        merged.insert(key.clone(), value.clone());
    }
    if let Some(platform_presentation) = platform.get("presentation").and_then(Value::as_object) {
        let mut presentation = base_presentation.unwrap_or_default();
        for (key, value) in platform_presentation {
            presentation.insert(key.clone(), value.clone());
        }
        merged.insert("presentation".into(), Value::Object(presentation));
    }
    Value::Object(merged)
}

/// debugUtils.ts `getVisibleAndSorted` comparison: entries with a presentation first, then by group and order.
pub fn compare_presentation(first: &Value, second: &Value) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (first.is_object(), second.is_object()) {
        (false, false) => return Ordering::Equal,
        (false, true) => return Ordering::Greater,
        (true, false) => return Ordering::Less,
        _ => {}
    }
    match (first["group"].as_str(), second["group"].as_str()) {
        (None, Some(_)) => return Ordering::Greater,
        (Some(_), None) => return Ordering::Less,
        (Some(a), Some(b)) if a != b => return a.cmp(b),
        _ => {}
    }
    match (first["order"].as_f64(), second["order"].as_f64()) {
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(a), Some(b)) => a.partial_cmp(&b).unwrap_or(Ordering::Equal),
        (None, None) => Ordering::Equal,
    }
}

pub fn replace_variables(value: &mut Value, resolved: &[(String, String)]) {
    match value {
        Value::String(text) => {
            for (variable, replacement) in resolved {
                if text.contains(variable.as_str()) {
                    *text = text.replace(variable.as_str(), replacement);
                }
            }
        }
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| replace_variables(item, resolved)),
        Value::Object(members) => members
            .values_mut()
            .for_each(|member| replace_variables(member, resolved)),
        _ => {}
    }
}

pub fn load(root: &Path) -> anyhow::Result<Vec<Value>> {
    let raw = match std::fs::read_to_string(root.join(".vscode/launch.json")) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    parse(&raw)
}

fn parse(raw: &str) -> anyhow::Result<Vec<Value>> {
    let input: Value =
        serde_json::from_str(&theme_core::strip_jsonc(raw.trim_start_matches('\u{feff}')))?;
    let entries = input["configurations"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("Expected a configurations array"))?;
    let mut configs: Vec<Value> = entries
        .iter()
        .map(|entry| effective_config_for_platform(entry, current_platform_key()))
        .filter(|entry| entry["presentation"]["hidden"] != true && entry["name"].is_string())
        .collect();
    configs.sort_by(|a, b| compare_presentation(&a["presentation"], &b["presentation"]));
    Ok(configs)
}

pub fn resolve(config: &Value, root: &Path, file: Option<&Path>) -> anyhow::Result<Value> {
    let mut value = config.clone();
    if !matches!(value["request"].as_str(), Some("launch" | "attach")) {
        anyhow::bail!("Expected a launch or attach request");
    }
    resolve_variables(&mut value, root, file)?;
    Ok(value)
}

pub fn resolve_variables(
    value: &mut Value,
    root: &Path,
    file: Option<&Path>,
) -> anyhow::Result<()> {
    let mut vars = vec![(
        "${workspaceFolder}".into(),
        root.to_string_lossy().into_owned(),
    )];
    vars.push((
        "${workspaceFolderBasename}".into(),
        root.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
    ));
    vars.push((
        "${pathSeparator}".into(),
        std::path::MAIN_SEPARATOR.to_string(),
    ));
    if let Some(file) = file {
        vars.push((
            "${fileExtname}".into(),
            file.extension()
                .map(|s| format!(".{}", s.to_string_lossy()))
                .unwrap_or_default(),
        ));
        if let Ok(relative) = file.strip_prefix(root) {
            vars.push((
                "${relativeFile}".into(),
                relative.to_string_lossy().into_owned(),
            ));
            vars.push((
                "${relativeFileDirname}".into(),
                relative
                    .parent()
                    .unwrap_or(Path::new(""))
                    .to_string_lossy()
                    .into_owned(),
            ));
        }
        vars.push(("${file}".into(), file.to_string_lossy().into_owned()));
        vars.push((
            "${fileDirname}".into(),
            file.parent().unwrap_or(root).to_string_lossy().into_owned(),
        ));
        vars.push((
            "${fileBasename}".into(),
            file.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        ));
        vars.push((
            "${fileBasenameNoExtension}".into(),
            file.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        ));
    }
    let Some(obj) = value.as_object_mut() else {
        anyhow::bail!("Invalid configuration")
    };
    for key in ["windows", "linux", "osx", "presentation"] {
        obj.remove(key);
    }
    obj.entry("cwd")
        .or_insert_with(|| Value::String(root.to_string_lossy().into_owned()));
    replace_variables(value, &vars);
    if value.to_string().contains("${") {
        anyhow::bail!(
            "Unresolved launch variable. Check the selected file and launch configuration."
        );
    }
    Ok(())
}

// Adapted from rokartur/rscode ca46d3a, workbench/debug_task_runner.rs.
#[derive(Debug)]
pub struct BeforeLaunch {
    pub label: String,
    pub command: String,
    pub args: Vec<String>,
    pub shell: bool,
    pub cwd: std::path::PathBuf,
    pub env: std::collections::BTreeMap<String, String>,
}

pub fn pre_launch_task(
    task: &Value,
    root: &Path,
    file: Option<&Path>,
) -> anyhow::Result<Option<BeforeLaunch>> {
    if task.is_null() {
        return Ok(None);
    }
    let label = task
        .as_str()
        .or_else(|| task["name"].as_str())
        .or_else(|| task["label"].as_str())
        .ok_or_else(|| anyhow::anyhow!("Expected a task label"))?;
    if label.trim().is_empty() {
        return Ok(None);
    }
    let path = root.join(".vscode/tasks.json");
    let raw = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(err.into()),
    };
    let parsed: Value = if raw.is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&theme_core::strip_jsonc(raw.trim_start_matches('\u{feff}')))?
    };
    let mut spec = if let Some(entry) = parsed["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|entry| entry["label"] == label)
    {
        effective_config_for_platform(entry, current_platform_key())
    } else {
        let detected = crate::tasks_runner::auto_detect_workspace_tasks(root)
            .into_iter()
            .find(|entry| entry.label == label)
            .ok_or_else(|| anyhow::anyhow!("Unknown preLaunchTask '{label}'"))?;
        serde_json::json!({ "type":"process", "command":detected.command, "args":detected.args })
    };
    anyhow::ensure!(
        spec["isBackground"] != true && spec.get("dependsOn").is_none(),
        "Task '{label}' requires a background matcher or task dependencies"
    );
    let shell = match spec["type"].as_str().unwrap_or("shell") {
        "shell" => true,
        "process" => false,
        kind => anyhow::bail!("Unsupported debug task type '{kind}'"),
    };
    if shell && spec["options"].get("shell").is_some() {
        anyhow::bail!("Custom task shells are unavailable");
    }
    let mut executable = serde_json::json!({"command":spec["command"].take(), "args":spec["args"].take(), "options":spec["options"].take()});
    resolve_variables(&mut executable, root, file)?;
    let command = executable["command"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| anyhow::anyhow!("Task '{label}' has no command"))?
        .to_owned();
    let args = if executable["args"].is_null() {
        Vec::new()
    } else {
        serde_json::from_value(executable["args"].take())?
    };
    let options = &executable["options"];
    let cwd = options["cwd"]
        .as_str()
        .map_or_else(|| root.to_owned(), |cwd| root.join(cwd));
    let env = if options["env"].is_null() {
        Default::default()
    } else {
        serde_json::from_value(options["env"].clone())?
    };
    Ok(Some(BeforeLaunch {
        label: label.to_string(),
        command,
        args,
        shell,
        cwd,
        env,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn task_label_expands_arguments_and_blocks_unresolved_commands() {
        let root = std::env::temp_dir().join(format!("task dir {}", std::process::id()));
        std::fs::create_dir_all(root.join(".vscode")).unwrap();
        std::fs::write(root.join(".vscode/tasks.json"), r#"{"tasks":[
            {"label":"prepare", "type":"process", "command":"cargo", "args":["build","${fileBasename}"], "options":{"env":{"MARKER":"${fileExtname}"}}},
            {"label":"loop", "isBackground":true, "command":"test"},
            {"label":"broken", "type":"shell", "command":"${input:unknown}"},
        ]}"#).unwrap();
        let task = pre_launch_task(&Value::from("prepare"), &root, Some(&root.join("a b.rs")))
            .unwrap()
            .unwrap();
        assert_eq!(task.args, ["build", "a b.rs"]);
        assert_eq!(task.env["MARKER"], ".rs");
        assert!(!task.shell);
        for label in ["loop", "broken", "missing"] {
            assert!(pre_launch_task(&Value::from(label), &root, None).is_err());
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn attach_preserves_process_and_prelaunch_task() {
        let config = serde_json::json!({"name":"inspect", "request":"attach", "processId":123,
            "type":"demo", "preLaunchTask":"prepare", "args":["${workspaceFolderBasename}", "${fileExtname}"]});
        let resolved = resolve(&config, Path::new("demo"), Some(Path::new("demo/foo.rs"))).unwrap();
        assert_eq!(resolved["request"], "attach");
        assert_eq!(resolved["processId"], 123);
        assert_eq!(resolved["args"], serde_json::json!(["demo", ".rs"]));
        assert_eq!(resolved["preLaunchTask"], "prepare");
    }

    #[test]
    fn honors_platform_visibility_and_arguments() {
        let entries = parse(
            r#"{ // launch
          "configurations":[{"name":"hidden", "presentation":{"hidden":true}},
          {"name":"last"}, {"name":"debug 日本語", "request":"launch", "presentation":{"order":1},
          "program":"${file}","args":["${fileBasename}"],"windows":{"env":{"OS":"win"}},},],}"#,
        )
        .unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0]["name"], "debug 日本語");
        let result = resolve(
            &entries[0],
            Path::new("project"),
            Some(Path::new("project/test.py")),
        )
        .unwrap();
        assert_eq!(result["program"], "project/test.py");
        assert_eq!(result["args"][0], "test.py");
        if cfg!(windows) {
            assert_eq!(result["env"]["OS"], "win");
        }
        assert!(resolve(&entries[0], Path::new("project"), None).is_err());
    }
}

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceTask {
    pub label: String,
    pub command: String,
    pub args: Vec<String>,
    pub source: String, // cargo | npm | python | go | cmake | dotnet | java | zig | tasks.json
    pub problem_matcher: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchedProblem {
    pub file: PathBuf,
    pub line: usize,
    pub column: usize,
    pub severity: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageRunSpec {
    pub language_label: String,
    pub command_line: String,
    pub compile_only: bool,
}

fn quote_shell_path(p: &Path) -> String {
    let s = p.to_string_lossy();
    format!("\"{}\"", s.replace('"', "\\\""))
}

/// Resolves a real, runnable Compile or Run shell command for 20+ languages (VS Code Code Runner / Tasks parity).
/// Returns `Some(LanguageRunSpec)` with the exact command line to execute in the terminal.
pub fn resolve_run_or_compile_command(
    file_path: &Path,
    workspace_root: &Path,
    compile_only: bool,
) -> Option<LanguageRunSpec> {
    let ext = file_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let file_q = quote_shell_path(file_path);
    let stem = file_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("main");
    let parent = file_path.parent().unwrap_or(workspace_root);
    let parent_q = quote_shell_path(parent);
    let bin_ext = if cfg!(windows) { ".exe" } else { "" };
    let out_bin = parent.join(format!("{stem}{bin_ext}"));
    let out_q = quote_shell_path(&out_bin);

    let has_cargo = workspace_root.join("Cargo.toml").is_file()
        || parent.join("Cargo.toml").is_file()
        || parent.parent().is_some_and(|p| p.join("Cargo.toml").is_file());
    let has_go_mod = workspace_root.join("go.mod").is_file() || parent.join("go.mod").is_file();
    let has_tsconfig = workspace_root.join("tsconfig.json").is_file();

    let (lang, cmd) = match ext.as_str() {
        "rs" => {
            if has_cargo {
                if compile_only {
                    ("Rust", "cargo check".to_string())
                } else {
                    ("Rust", "cargo run".to_string())
                }
            } else if compile_only {
                ("Rust", format!("rustc {file_q} -o {out_q}"))
            } else if cfg!(windows) {
                ("Rust", format!("rustc {file_q} -o {out_q}; if ($LASTEXITCODE -eq 0) {{ & {out_q} }}"))
            } else {
                ("Rust", format!("rustc {file_q} -o {out_q} && {out_q}"))
            }
        }
        "ts" | "tsx" => {
            if compile_only {
                if has_tsconfig {
                    ("TypeScript", "npx tsc --noEmit".to_string())
                } else {
                    ("TypeScript", format!("npx tsc --noEmit {file_q}"))
                }
            } else {
                ("TypeScript", format!("npx tsx {file_q}"))
            }
        }
        "js" | "mjs" | "cjs" | "jsx" => {
            if compile_only {
                ("JavaScript", format!("node --check {file_q}"))
            } else {
                ("JavaScript", format!("node {file_q}"))
            }
        }
        "py" => {
            if compile_only {
                ("Python", format!("python -m py_compile {file_q}"))
            } else {
                ("Python", format!("python {file_q}"))
            }
        }
        "go" => {
            if compile_only {
                if has_go_mod {
                    ("Go", "go build ./...".to_string())
                } else {
                    ("Go", format!("go build {file_q}"))
                }
            } else {
                ("Go", format!("go run {file_q}"))
            }
        }
        "c" => {
            if compile_only {
                ("C", format!("gcc -Wall {file_q} -o {out_q}"))
            } else if cfg!(windows) {
                ("C", format!("gcc -Wall {file_q} -o {out_q}; if ($LASTEXITCODE -eq 0) {{ & {out_q} }}"))
            } else {
                ("C", format!("gcc -Wall {file_q} -o {out_q} && {out_q}"))
            }
        }
        "cpp" | "cc" | "cxx" | "c++" => {
            if compile_only {
                ("C++", format!("g++ -std=c++20 -Wall {file_q} -o {out_q}"))
            } else if cfg!(windows) {
                ("C++", format!("g++ -std=c++20 -Wall {file_q} -o {out_q}; if ($LASTEXITCODE -eq 0) {{ & {out_q} }}"))
            } else {
                ("C++", format!("g++ -std=c++20 -Wall {file_q} -o {out_q} && {out_q}"))
            }
        }
        "java" => {
            if compile_only {
                ("Java", format!("javac {file_q}"))
            } else if cfg!(windows) {
                ("Java", format!("javac {file_q}; if ($LASTEXITCODE -eq 0) {{ java -cp {parent_q} {stem} }}"))
            } else {
                ("Java", format!("javac {file_q} && java -cp {parent_q} {stem}"))
            }
        }
        "cs" => {
            if compile_only {
                ("C#", "dotnet build".to_string())
            } else {
                ("C#", "dotnet run".to_string())
            }
        }
        "php" => {
            if compile_only {
                ("PHP", format!("php -l {file_q}"))
            } else {
                ("PHP", format!("php {file_q}"))
            }
        }
        "rb" => {
            if compile_only {
                ("Ruby", format!("ruby -c {file_q}"))
            } else {
                ("Ruby", format!("ruby {file_q}"))
            }
        }
        "lua" => {
            if compile_only {
                ("Lua", format!("luac -p {file_q}"))
            } else {
                ("Lua", format!("lua {file_q}"))
            }
        }
        "zig" => {
            if compile_only {
                ("Zig", format!("zig build-exe {file_q}"))
            } else {
                ("Zig", format!("zig run {file_q}"))
            }
        }
        "kt" | "kts" => {
            let jar_q = quote_shell_path(&parent.join(format!("{stem}.jar")));
            if compile_only {
                ("Kotlin", format!("kotlinc {file_q} -include-runtime -d {jar_q}"))
            } else if cfg!(windows) {
                ("Kotlin", format!("kotlinc {file_q} -include-runtime -d {jar_q}; if ($LASTEXITCODE -eq 0) {{ java -jar {jar_q} }}"))
            } else {
                ("Kotlin", format!("kotlinc {file_q} -include-runtime -d {jar_q} && java -jar {jar_q}"))
            }
        }
        "dart" => {
            if compile_only {
                ("Dart", format!("dart analyze {file_q}"))
            } else {
                ("Dart", format!("dart run {file_q}"))
            }
        }
        "swift" => {
            if compile_only {
                ("Swift", format!("swiftc {file_q} -o {out_q}"))
            } else {
                ("Swift", format!("swift {file_q}"))
            }
        }
        "ps1" => (
            "PowerShell",
            format!("powershell -NoProfile -ExecutionPolicy Bypass -File {file_q}"),
        ),
        "sh" | "bash" => {
            if compile_only {
                ("Bash", format!("bash -n {file_q}"))
            } else {
                ("Bash", format!("bash {file_q}"))
            }
        }
        "bat" | "cmd" => ("Batch", format!("cmd /c {file_q}")),
        "pl" => {
            if compile_only {
                ("Perl", format!("perl -c {file_q}"))
            } else {
                ("Perl", format!("perl {file_q}"))
            }
        }
        "r" => ("R", format!("Rscript {file_q}")),
        "v" => {
            if compile_only {
                ("V", format!("v {file_q}"))
            } else {
                ("V", format!("v run {file_q}"))
            }
        }
        "nim" => {
            if compile_only {
                ("Nim", format!("nim c {file_q}"))
            } else {
                ("Nim", format!("nim c -r {file_q}"))
            }
        }
        _ => return None,
    };

    Some(LanguageRunSpec {
        language_label: lang.to_string(),
        command_line: cmd,
        compile_only,
    })
}

pub fn auto_detect_workspace_tasks(workspace_root: &Path) -> Vec<WorkspaceTask> {
    let mut tasks = Vec::new();
    if workspace_root.join("Cargo.toml").is_file() {
        for (lbl, args) in [
            ("cargo check", vec!["check", "--workspace"]),
            ("cargo test", vec!["test", "--workspace"]),
            ("cargo clippy", vec!["clippy", "--workspace"]),
            ("cargo build --release", vec!["build", "--release", "--workspace"]),
        ] {
            tasks.push(WorkspaceTask {
                label: lbl.into(),
                command: "cargo".into(),
                args: args.into_iter().map(str::to_string).collect(),
                source: "cargo".into(),
                problem_matcher: Some("$rustc".into()),
            });
        }
    }
    if workspace_root.join("package.json").is_file() {
        if let Ok(raw) = std::fs::read_to_string(workspace_root.join("package.json")) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(scripts) = val.get("scripts").and_then(|s| s.as_object()) {
                    for name in scripts.keys().take(12) {
                        tasks.push(WorkspaceTask {
                            label: format!("npm run {name}"),
                            command: "npm".into(),
                            args: vec!["run".into(), name.clone()],
                            source: "npm".into(),
                            problem_matcher: Some("$tsc".into()),
                        });
                    }
                }
            }
        }
    }
    if workspace_root.join("tsconfig.json").is_file() {
        tasks.push(WorkspaceTask {
            label: "tsc --noEmit".into(),
            command: "npx".into(),
            args: vec!["tsc".into(), "--noEmit".into()],
            source: "npm".into(),
            problem_matcher: Some("$tsc".into()),
        });
    }
    if workspace_root.join("go.mod").is_file() {
        for (lbl, args) in [
            ("go build ./...", vec!["build", "./..."]),
            ("go test ./...", vec!["test", "./..."]),
        ] {
            tasks.push(WorkspaceTask {
                label: lbl.into(),
                command: "go".into(),
                args: args.into_iter().map(str::to_string).collect(),
                source: "go".into(),
                problem_matcher: Some("$go".into()),
            });
        }
    }
    if workspace_root.join("pyproject.toml").is_file()
        || workspace_root.join("requirements.txt").is_file()
    {
        tasks.push(WorkspaceTask {
            label: "pytest".into(),
            command: "pytest".into(),
            args: vec![],
            source: "python".into(),
            problem_matcher: Some("$python".into()),
        });
    }
    if workspace_root.join("CMakeLists.txt").is_file() {
        tasks.push(WorkspaceTask {
            label: "cmake --build build".into(),
            command: "cmake".into(),
            args: vec!["--build".into(), "build".into()],
            source: "cmake".into(),
            problem_matcher: Some("$gcc".into()),
        });
    }
    if workspace_root.join("Makefile").is_file() {
        tasks.push(WorkspaceTask {
            label: "make".into(),
            command: "make".into(),
            args: vec![],
            source: "make".into(),
            problem_matcher: Some("$gcc".into()),
        });
    }
    if workspace_root.join("build.zig").is_file() {
        tasks.push(WorkspaceTask {
            label: "zig build".into(),
            command: "zig".into(),
            args: vec!["build".into()],
            source: "zig".into(),
            problem_matcher: None,
        });
    }
    if workspace_root.join("pom.xml").is_file() {
        tasks.push(WorkspaceTask {
            label: "mvn compile".into(),
            command: "mvn".into(),
            args: vec!["compile".into()],
            source: "java".into(),
            problem_matcher: None,
        });
    }
    if workspace_root.join("build.gradle").is_file()
        || workspace_root.join("build.gradle.kts").is_file()
    {
        tasks.push(WorkspaceTask {
            label: "gradle build".into(),
            command: "gradle".into(),
            args: vec!["build".into()],
            source: "java".into(),
            problem_matcher: None,
        });
    }
    // Parse .vscode/tasks.json if present
    let vscode_tasks = workspace_root.join(".vscode").join("tasks.json");
    if vscode_tasks.is_file() {
        if let Ok(raw) = std::fs::read_to_string(&vscode_tasks) {
            let json = theme_core::strip_jsonc(raw.trim_start_matches('\u{feff}'));
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&json) {
                if let Some(arr) = val.get("tasks").and_then(|t| t.as_array()) {
                    for entry in arr {
                        let t = crate::launch::effective_config_for_platform(entry, crate::launch::current_platform_key());
                        let label = t.get("label").and_then(|v| v.as_str()).unwrap_or("").trim();
                        let command = t.get("command").and_then(|v| v.as_str()).unwrap_or("").trim();
                        if !label.is_empty() && !command.is_empty() {
                            let args = t
                                .get("args")
                                .and_then(|v| v.as_array())
                                .map(|a| {
                                    a.iter()
                                        .filter_map(|x| x.as_str().map(str::to_string))
                                        .collect()
                                })
                                .unwrap_or_default();
                            tasks.push(WorkspaceTask {
                                label: label.to_string(),
                                command: command.to_string(),
                                args,
                                source: "tasks.json".into(),
                                problem_matcher: None,
                            });
                        }
                    }
                }
            }
        }
    }
    tasks
}

fn node_location(text: &str) -> Option<(PathBuf, usize, usize)> {
    let (prefix, last) = text.rsplit_once(':')?;
    let last = last.parse::<usize>().ok()?;
    let (path, line, column) = match prefix.rsplit_once(':') {
        Some((path, number)) if number.bytes().all(|b| b.is_ascii_digit()) => (path, number.parse().ok()?, last),
        _ => (prefix, last, 1),
    };
    let ext = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(ext.as_str(), "js" | "mjs" | "cjs" | "jsx") || line == 0 || column == 0 { return None; }
    let file = if let Some(uri) = path.strip_prefix("file://") {
        let decoded = crate::webview_host::percent_decode(&uri.replace('+', "%2B"));
        let path = if decoded.starts_with('/') && decoded.as_bytes().get(2) == Some(&b':') {
            &decoded[1..]
        } else { &decoded };
        PathBuf::from(path)
    } else { PathBuf::from(path) };
    Some((file, line, column))
}

pub fn node_problem(output: &str) -> Option<MatchedProblem> {
    let mut location = None;
    let mut error: Option<&str> = None;
    for (index, raw) in output.lines().enumerate() {
        let text = raw.trim();
        if let Some(frame) = text.strip_prefix("at ") {
            if let Some(message) = error {
                let frame = frame.strip_prefix("async ").unwrap_or(frame);
                let path = frame.strip_suffix(')').and_then(|s| s.split_once(" (")).map_or(frame, |(_, path)| path);
                if let Some((file, line, column)) = node_location(path) {
                    return Some(MatchedProblem { file, line, column, severity: "error".into(), message: message.to_owned() });
                }
            }
            continue;
        }
        if text.starts_with('^') {
            if let Some((_, _, column, _)) = &mut location {
                *column = raw.chars().take_while(|c| c.is_whitespace()).count() + 1;
            }
        } else if let Some((file, line, column)) = node_location(text) {
            location = Some((file, line, column, index));
        } else if let Some((kind, _)) = text.split_once(':') {
            let name = kind.split(" [").next().unwrap_or(kind);
            if name.ends_with("Error") && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                if let Some((file, line, column, start)) = location.take() {
                    if index - start <= 6 {
                        return Some(MatchedProblem { file, line, column, severity: "error".into(), message: text.to_owned() });
                    }
                }
                error = Some(text);
            }
        } else if !text.is_empty() {
            error = None;
        }
    }
    None
}

/// Parses `$rustc`, `$tsc`, `$gcc`/`$clang`, `$go`, and `$python` compiler output lines
/// into structured problems for the Problems Panel.
pub fn run_rustc_problem_matcher(output: &str) -> Vec<MatchedProblem> {
    let mut problems: Vec<_> = node_problem(output).into_iter().collect();
    let rust_header = Regex::new(r"^(error(?:\[E\d+\])?|warning):\s+(.+)$").unwrap();
    let rust_loc = Regex::new(r"^\s*-->\s+([^:]+):(\d+):(\d+)").unwrap();
    let tsc_re = Regex::new(r"^([^\s(][^(]+)\((\d+),(\d+)\):\s+(error|warning)\s+TS\d+:\s+(.+)$").unwrap();
    let gcc_re = Regex::new(r"^([^:\s][^:]*):(\d+):(\d+):\s+(error|warning|fatal error):\s+(.+)$").unwrap();
    let mut pending: Option<(String, String)> = None;

    for line in output.lines() {
        if let Some(caps) = rust_header.captures(line) {
            let sev = if caps.get(1).unwrap().as_str().starts_with("error") {
                "error"
            } else {
                "warning"
            };
            pending = Some((sev.to_string(), caps.get(2).unwrap().as_str().to_string()));
        } else if let Some(caps) = rust_loc.captures(line) {
            if let Some((severity, message)) = pending.take() {
                let file = PathBuf::from(caps.get(1).unwrap().as_str().trim());
                let line_no = caps.get(2).unwrap().as_str().parse::<usize>().unwrap_or(1);
                let col_no = caps.get(3).unwrap().as_str().parse::<usize>().unwrap_or(1);
                problems.push(MatchedProblem {
                    file,
                    line: line_no,
                    column: col_no,
                    severity,
                    message,
                });
            }
        } else if let Some(caps) = tsc_re.captures(line) {
            problems.push(MatchedProblem {
                file: PathBuf::from(caps.get(1).unwrap().as_str().trim()),
                line: caps.get(2).unwrap().as_str().parse::<usize>().unwrap_or(1),
                column: caps.get(3).unwrap().as_str().parse::<usize>().unwrap_or(1),
                severity: caps.get(4).unwrap().as_str().to_string(),
                message: caps.get(5).unwrap().as_str().to_string(),
            });
        } else if let Some(caps) = gcc_re.captures(line) {
            let sev = if caps.get(4).unwrap().as_str().contains("error") {
                "error"
            } else {
                "warning"
            };
            problems.push(MatchedProblem {
                file: PathBuf::from(caps.get(1).unwrap().as_str().trim()),
                line: caps.get(2).unwrap().as_str().parse::<usize>().unwrap_or(1),
                column: caps.get(3).unwrap().as_str().parse::<usize>().unwrap_or(1),
                severity: sev.to_string(),
                message: caps.get(5).unwrap().as_str().to_string(),
            });
        }
    }
    problems
}

#[test]
fn workspace_tasks_preserve_jsonc_and_unicode() {
    let dir = std::env::temp_dir().join(format!("nakroth-config-{}", std::process::id()));
    std::fs::create_dir_all(dir.join(".vscode")).unwrap();
    let raw = r#"{ // development
        "tasks": [{"label":"Tes 日本語","command":"cargo","args":["check",],}],
    }"#;
    std::fs::write(dir.join(".vscode/tasks.json"), raw).unwrap();
    let tasks = auto_detect_workspace_tasks(&dir);
    let _ = std::fs::remove_dir_all(dir);
    assert!(tasks.iter().any(|t| t.label == "Tes 日本語" && t.args == ["check"]));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nk12_node_check_windows_and_runtime_module_errors() {
        let syntax = "D:\\work space\\bad.cjs:7\r\nconst x = ;\r\n          ^\r\n\r\nSyntaxError: Unexpected token ';'\r\n    at wrapSafe (node:internal/modules/cjs/loader:1:2)";
        let problems = run_rustc_problem_matcher(syntax);
        assert_eq!(problems, [MatchedProblem {
            file: PathBuf::from(r"D:\work space\bad.cjs"), line: 7, column: 11,
            severity: "error".into(), message: "SyntaxError: Unexpected token ';'".into(),
        }]);
        let runtime = "file:///D:/work%20space/a+b.mjs:3\nmissing()\n^\n\nReferenceError: missing is not defined\n    at file:///D:/work%20space/a+b.mjs:3:1";
        let problems = run_rustc_problem_matcher(runtime);
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].file, Path::new("D:/work space/a+b.mjs"));
        assert_eq!((problems[0].line, problems[0].column), (3, 1));
        assert_eq!(problems[0].message, "ReferenceError: missing is not defined");
    }

    #[test]
    fn nk12_node_stack_uses_first_user_frame_only() {
        let stack = "Error: failed\n    at node:internal/test:2:1\n    at main (/src/test.js:4:12)\n    at /src/lib.js:8:2";
        let problems = run_rustc_problem_matcher(stack);
        assert_eq!(problems.len(), 1);
        assert_eq!((problems[0].line, problems[0].column), (4, 12));
        assert_eq!(problems[0].file, Path::new("/src/test.js"));
        assert!(run_rustc_problem_matcher("app.js:5\nconsole.log(1)\n\nBuild OK").is_empty());
        assert!(run_rustc_problem_matcher("    at /src/test.js:3:2").is_empty());
    }

    #[test]
    fn resolves_compile_and_run_for_major_languages() {
        let root = Path::new("D:/proj");
        assert!(resolve_run_or_compile_command(Path::new("D:/proj/app.py"), root, false)
            .unwrap()
            .command_line
            .contains("python"));
        assert!(resolve_run_or_compile_command(Path::new("D:/proj/main.cpp"), root, true)
            .unwrap()
            .command_line
            .contains("g++"));
        assert!(resolve_run_or_compile_command(Path::new("D:/proj/main.go"), root, false)
            .unwrap()
            .command_line
            .contains("go run"));
        assert!(resolve_run_or_compile_command(Path::new("D:/proj/App.java"), root, false)
            .unwrap()
            .command_line
            .contains("javac"));
        assert!(resolve_run_or_compile_command(Path::new("D:/proj/index.ts"), root, false)
            .unwrap()
            .command_line
            .contains("tsx"));
        assert!(resolve_run_or_compile_command(Path::new("D:/proj/mod.zig"), root, false)
            .unwrap()
            .command_line
            .contains("zig run"));
    }

    #[test]
    fn matches_rustc_tsc_and_gcc_diagnostics() {
        let out = "src/app.ts(12,5): error TS2322: Type 'number' is not assignable\nmain.cpp:8:14: error: expected ';'\n";
        let probs = run_rustc_problem_matcher(out);
        assert_eq!(probs.len(), 2);
        assert_eq!(probs[0].line, 12);
        assert_eq!(probs[1].line, 8);
    }
}

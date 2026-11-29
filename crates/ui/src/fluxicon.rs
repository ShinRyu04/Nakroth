use std::path::Path;

/// Maps any filename or extension to its embedded SVG icon path in `assets/fluxicon/`.
pub fn fluxicon_for_path(path: &Path, is_dir: bool) -> &'static str {
    if is_dir {
        return "fluxicon/folder.svg";
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match name.as_str() {
        "cargo.toml" => return "fluxicon/cargo.svg",
        "cargo.lock" | "package-lock.json" | "pnpm-lock.yaml" | "yarn.lock" => {
            return "fluxicon/lock.svg"
        }
        "dockerfile" | "docker-compose.yml" | "docker-compose.yaml" => {
            return "fluxicon/docker.svg"
        }
        ".gitignore" | ".gitattributes" | ".gitmodules" => return "fluxicon/git.svg",
        "changelog.md" => return "fluxicon/changelog.svg",
        "license" | "license.md" | "license.txt" => return "fluxicon/license.svg",
        "readme.md" => return "fluxicon/readme.svg",
        "tsconfig.json" => return "fluxicon/tsconfig.svg",
        "package.json" => return "fluxicon/json.svg",
        ".env" | ".env.local" | ".env.example" => return "fluxicon/env.svg",
        _ => {}
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match ext.as_str() {
        "rs" => "fluxicon/rust.svg",
        "ts" | "mts" | "cts" => "fluxicon/typescript.svg",
        "tsx" => "fluxicon/tsx.svg",
        "js" | "mjs" | "cjs" => "fluxicon/javascript.svg",
        "jsx" => "fluxicon/jsx.svg",
        "py" | "pyi" => "fluxicon/python.svg",
        "go" => "fluxicon/go.svg",
        "c" => "fluxicon/c.svg",
        "h" => "fluxicon/c-header.svg",
        "cpp" | "cc" | "cxx" => "fluxicon/cpp.svg",
        "hpp" | "hh" => "fluxicon/cpp-header.svg",
        "cs" => "fluxicon/csharp.svg",
        "java" => "fluxicon/java.svg",
        "kt" | "kts" => "fluxicon/kotlin.svg",
        "zig" => "fluxicon/zig.svg",
        "lua" => "fluxicon/lua.svg",
        "dart" => "fluxicon/dart.svg",
        "gd" => "fluxicon/gdscript.svg",
        "sql" => "fluxicon/sql.svg",
        "db" | "sqlite" | "sqlite3" => "fluxicon/sqlite.svg",
        "csv" | "tsv" => "fluxicon/csv.svg",
        "parquet" => "fluxicon/columnar.svg",
        "flux" => "fluxicon/markdown.svg",
        "md" | "mdx" => "fluxicon/markdown.svg",
        "json" | "jsonc" => "fluxicon/json.svg",
        "toml" => "fluxicon/toml.svg",
        "yml" | "yaml" => "fluxicon/yaml.svg",
        "xml" => "fluxicon/xml.svg",
        "html" | "htm" => "fluxicon/html.svg",
        "css" => "fluxicon/css.svg",
        "scss" | "sass" => "fluxicon/scss.svg",
        "svg" => "fluxicon/svg.svg",
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "ico" => "fluxicon/image.svg",
        "pdf" | "docx" | "doc" => "fluxicon/doc.svg",
        "xlsx" | "xls" => "fluxicon/sheet.svg",
        "zip" | "tar" | "gz" | "7z" | "vsix" | "jar" => "fluxicon/archive.svg",
        "exe" | "dll" | "so" | "dylib" | "bin" => "fluxicon/binary.svg",
        "wasm" => "fluxicon/wasm.svg",
        "hlsl" | "wgsl" | "glsl" => "fluxicon/shader.svg",
        "sh" | "bash" | "zsh" | "ps1" | "bat" | "cmd" => "fluxicon/shell.svg",
        "ipynb" => "fluxicon/jupyter.svg",
        "vue" => "fluxicon/vue.svg",
        "svelte" => "fluxicon/svelte.svg",
        "swift" => "fluxicon/swift.svg",
        "rb" => "fluxicon/ruby.svg",
        "php" => "fluxicon/php.svg",
        "ex" | "exs" => "fluxicon/elixir.svg",
        "hs" => "fluxicon/haskell.svg",
        "sol" => "fluxicon/solidity.svg",
        "tf" => "fluxicon/terraform.svg",
        _ => "fluxicon/file.svg",
    }
}

use super::*;
use rscode_diff::{DiffOptions, LineRange, LineRangeMapping, Position, Range};
use std::sync::Arc;

pub(super) struct Comparison {
    original: Arc<str>,
    modified: Arc<str>,
    options: DiffOptions,
    editor_lines: bool,
}

fn time_limit(requested: Option<u64>) -> u64 {
    match requested {
        Some(0) => 30_000,
        Some(ms) => ms.min(30_000),
        None => 5000,
    }
}

pub(crate) fn legacy_diff(request: &Value) -> Result<Value> {
    let text = |field: &str| -> Result<Arc<str>> {
        let s = request[field].as_str().ok_or_else(|| anyhow!("missing document text"))?;
        ensure!(s.len() <= 4 * 1024 * 1024, "Document exceeds 4 MiB diff limit");
        Ok(Arc::from(s))
    };
    let opts = &request["options"];
    let job = Comparison {
        original: text("original")?, modified: text("modified")?, editor_lines: false,
        options: DiffOptions {
            ignore_trim_whitespace: opts["ignoreTrimWhitespace"] == true,
            compute_moves: opts["computeMoves"] == true,
            max_computation_time_ms: time_limit(opts["maxComputationTimeMs"].as_u64()),
            ..Default::default()
        },
    };
    match job.run()? {
        Reply::Json(value) => Ok(value),
        _ => Err(anyhow!("Unexpected diff result")),
    }
}

impl Comparison {
    pub(super) fn saved(original: Arc<str>, modified: Arc<str>) -> Self {
        Self { original, modified, editor_lines:true, options:DiffOptions { max_computation_time_ms:5000, ..Default::default() } }
    }
    pub(super) fn new(editor: &editor::Editors, args: &[Value]) -> Option<Self> {
        Some(Self {
            editor_lines: false,
            original: editor.snapshot_for_diff(args.first()?)?,
            modified: editor.snapshot_for_diff(args.get(1)?)?,
            options: DiffOptions {
                ignore_trim_whitespace: args.get(2).and_then(Value::as_bool).unwrap_or(false),
                max_computation_time_ms: time_limit(args.get(3).and_then(Value::as_u64)),
                compute_moves: args.get(4).and_then(Value::as_bool).unwrap_or(false),
                ..Default::default()
            },
        })
    }

    pub(super) fn run(self) -> Result<Reply> {
        if self.original == self.modified {
            if self.editor_lines { return Ok(Reply::Json(json!([]))); }
            return Ok(Reply::Json(json!({"changes":[],"moves":[],"identical":true,"quitEarly":false})));
        }
        let original = Lines::new(&self.original)?;
        let modified = Lines::new(&self.modified)?;
        let diff = rscode_diff::compute_diff(&original.text, &modified.text, self.options);
        if self.editor_lines {
            let lines = |r: LineRange| if r.is_empty() { (r.start.saturating_sub(1), 0) } else { (r.start, r.end - 1) };
            let changes = diff.changes.iter().map(|mapping| {
                let (a, b) = lines(mapping.original);
                let (c, d) = lines(mapping.modified);
                json!({"originalStartLineNumber":a, "originalEndLineNumber":b,
                    "modifiedStartLineNumber":c, "modifiedEndLineNumber":d})
            }).collect();
            return Ok(Reply::Json(Value::Array(changes)));
        }
        let change = |mapping: &LineRangeMapping| {
            let inner = mapping.inner_changes.as_ref().map(|items| items.iter().map(|item| json!({
                "originalRange": original.range(item.original), "modifiedRange": modified.range(item.modified)
            })).collect::<Vec<_>>());
            json!({"originalRange": original.full(mapping.original), "modifiedRange": modified.full(mapping.modified), "innerChanges":inner})
        };
        let changes = diff.changes.iter().map(&change).collect::<Vec<_>>();
        let moves = diff.moves.iter().map(|moved| json!({
            "originalRange":original.full(moved.line_range_mapping.original),
            "modifiedRange":modified.full(moved.line_range_mapping.modified),
            "changes":moved.changes.iter().map(&change).collect::<Vec<_>>()
        })).collect::<Vec<_>>();
        Ok(Reply::Json(json!({"identical":false,"quitEarly":diff.hit_timeout,"changes":changes,"moves":moves})))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_diff_preserves_cr_lines_utf16_and_eof() {
        let lines = Lines::new("a\r🙂x\r\nlast\r").unwrap();
        assert_eq!(lines.text, ["a", "🙂x", "last", ""]);
        assert_eq!(lines.range(Range::new(2, 2, 5, 1)), json!({
            "startLineNumber":2, "startColumn":3, "endLineNumber":4, "endColumn":1
        }));
        let diff = legacy_diff(&json!({"original":"a\r🙂cat", "modified":"a\r🙂dog"})).unwrap();
        let change = &diff["changes"][0];
        assert_eq!(change["originalRange"]["startLineNumber"], 2);
        assert_eq!(change["innerChanges"][0]["originalRange"]["startColumn"], 3);
    }

    #[test]
    fn extension_diff_empty_insert_delete_whitespace_and_limits() {
        for (a,b) in [("", ""), ("", "🙂"), ("abc\n", ""), ("a", "a\n")] {
            let result = legacy_diff(&json!({"original":a,"modified":b})).unwrap();
            assert_eq!(result["identical"], a == b);
            assert_eq!(result["changes"].as_array().unwrap().is_empty(), a == b);
            assert_eq!(result["quitEarly"], false);
        }
        let result = legacy_diff(&json!({"original":" abc ","modified":"abc","options":{"ignoreTrimWhitespace":true}})).unwrap();
        assert_eq!(result["changes"], json!([]));
        assert!(legacy_diff(&json!({"original":"x".repeat(4 * 1024 * 1024 + 1),"modified":""})).is_err());
        assert_eq!(time_limit(Some(u64::MAX)), 30_000);
    }
}

struct Lines {
    text: Vec<String>,
    // A supplementary character occupies one extra UTF-16 unit in VS Code.
    supplementary: HashMap<usize, Vec<usize>>,
}

impl Lines {
    fn new(source: &str) -> Result<Self> {
        let mut text = Vec::new();
        let mut supplementary = HashMap::new();
        for (index, line) in editor::document_lines(source).enumerate() {
            ensure!(index < 250_000, "Too many lines for an extension diff");
            if !line.is_ascii() {
                let wide: Vec<_> = line.chars().enumerate().filter_map(|(i,c)| (c.len_utf16() == 2).then_some(i)).collect();
                if !wide.is_empty() { supplementary.insert(index + 1, wide); }
            }
            text.push(line.to_owned());
        }
        Ok(Self { text, supplementary })
    }

    fn position(&self, pos: Position) -> (usize, usize) {
        if pos.line > self.text.len() {
            return (self.text.len(), self.text.last().map_or(1, |s| s.encode_utf16().count() + 1));
        }
        let extra = self.supplementary.get(&pos.line).map_or(0, |points| points.partition_point(|&p| p < pos.column.saturating_sub(1)));
        (pos.line, pos.column + extra)
    }

    fn range(&self, range: Range) -> Value {
        let (start, col) = self.position(range.start);
        let (end, last) = self.position(range.end);
        json!({"startLineNumber":start,"startColumn":col,"endLineNumber":end,"endColumn":last})
    }

    fn full(&self, lines: LineRange) -> Value {
        self.range(Range::new(lines.start, 1, lines.end, 1))
    }
}

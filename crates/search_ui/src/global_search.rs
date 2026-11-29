use search::ripgrep::{GlobalSearchQuery, GlobalSearchReport, ReplaceUndoSnapshot};

#[derive(Debug, Default)]
pub struct GlobalSearchPanelState {
    pub query: GlobalSearchQuery,
    pub replace_text: String,
    pub last_report: Option<GlobalSearchReport>,
    pub last_undo: Vec<ReplaceUndoSnapshot>,
}

impl GlobalSearchPanelState {
    /// Formats search findings as clean markdown context for `[ ✳ Send Results to AI Thread ]`.
    pub fn format_results_for_ai_context(&self) -> String {
        let Some(report) = &self.last_report else {
            return String::new();
        };
        let mut out = format!(
            "Global Search Results for `{}` ({} matches in {} files, {}ms):\n",
            self.query.pattern,
            report.total_matches,
            report.files.len(),
            report.elapsed_ms
        );
        for f in report.files.iter().take(25) {
            out.push_str(&format!("\n- `{}` ({} matches)\n", f.path.display(), f.matches.len()));
            for m in f.matches.iter().take(5) {
                out.push_str(&format!("  - L{}: `{}`\n", m.line_number, m.line_text.trim()));
            }
        }
        out
    }
}

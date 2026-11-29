use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::process::Command;
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotebookCell {
    pub cell_type: String, // "code" | "markdown" | "raw"
    pub source: Vec<String>,
    #[serde(default)]
    pub execution_count: Option<u64>,
    #[serde(default)]
    pub outputs: Vec<Value>,
    #[serde(default)]
    pub metadata: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotebookDocument {
    pub nbformat: u32,
    pub nbformat_minor: u32,
    pub cells: Vec<NotebookCell>,
    #[serde(default)]
    pub metadata: Value,
}

#[derive(Debug, Clone)]
pub struct CellRunResult {
    pub stdout: String,
    pub stderr: String,
    pub exit_ok: bool,
    pub elapsed_ms: u128,
}

impl NotebookDocument {
    pub fn from_json_str(raw: &str) -> Result<Self> {
        Ok(serde_json::from_str(raw)?)
    }

    pub fn to_json_pretty(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn add_code_cell(&mut self, code: &str) {
        self.cells.push(NotebookCell {
            cell_type: "code".into(),
            source: code.lines().map(|l| format!("{l}\n")).collect(),
            execution_count: None,
            outputs: Vec::new(),
            metadata: serde_json::json!({}),
        });
    }

    pub fn clear_all_outputs(&mut self) {
        for c in &mut self.cells {
            c.outputs.clear();
            c.execution_count = None;
        }
    }

    /// Executes a Python code cell using the local Python kernel and records its stream output.
    pub fn execute_python_cell(&mut self, cell_idx: usize, python_bin: &str) -> Result<CellRunResult> {
        let cell = self
            .cells
            .get_mut(cell_idx)
            .ok_or_else(|| anyhow::anyhow!("cell {cell_idx} out of bounds"))?;
        let code = cell.source.concat();
        let t0 = Instant::now();
        let output = Command::new(python_bin).args(["-c", &code]).output()?;
        let elapsed_ms = t0.elapsed().as_millis();
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        let exit_ok = output.status.success();

        let next_count = cell.execution_count.unwrap_or(0) + 1;
        cell.execution_count = Some(next_count);
        cell.outputs.clear();
        if !stdout.is_empty() {
            cell.outputs.push(serde_json::json!({
                "output_type": "stream",
                "name": "stdout",
                "text": [stdout.clone()]
            }));
        }
        if !stderr.is_empty() {
            cell.outputs.push(serde_json::json!({
                "output_type": "stream",
                "name": "stderr",
                "text": [stderr.clone()]
            }));
        }

        Ok(CellRunResult {
            stdout,
            stderr,
            exit_ok,
            elapsed_ms,
        })
    }
}

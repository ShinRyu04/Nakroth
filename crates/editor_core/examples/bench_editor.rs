use editor_core::{BufferId, Selection, TextBuffer, TextEdit};
use std::time::Instant;

fn main() {
    let mut text = String::with_capacity(250_000 * 32);
    for i in 0..250_000 {
        text.push_str(&format!("let line_{i} = \"nakroth_crimson\";\n"));
    }
    let t0 = Instant::now();
    let mut buf = TextBuffer::from_str(BufferId(1), &text);
    let load_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = Instant::now();
    let mid = buf.len_bytes() / 2;
    buf.apply_edits(
        vec![TextEdit {
            range: mid..mid,
            new_text: "// inserted at 125k lines\n".to_string(),
        }],
        vec![Selection::caret(mid)],
        vec![Selection::caret(mid)],
        false,
    );
    let edit_ms = t1.elapsed().as_secs_f64() * 1000.0;

    println!(
        "bench_editor: lines={} load={load_ms:.2}ms edit={edit_ms:.3}ms",
        buf.len_lines()
    );
}

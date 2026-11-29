use crate::{Selection, TextBuffer, TextEdit};

pub fn line_comment_prefix(extension: &str) -> &'static str {
    match extension.to_ascii_lowercase().as_str() {
        "py" | "sh" | "bash" | "yaml" | "yml" | "toml" | "rb" | "ps1" => "#",
        "sql" | "lua" | "hs" => "--",
        _ => "//",
    }
}

pub fn toggle_line_comment(buf: &mut TextBuffer, row: usize, extension: &str) -> bool {
    if row >= buf.len_lines() {
        return false;
    }
    let prefix = line_comment_prefix(extension);
    let line = buf.line_text(row);
    let line_start = buf.rope.line_to_byte(row);
    let trimmed_start = line.len() - line.trim_start().len();
    let trimmed = &line[trimmed_start..];
    let with_space = format!("{prefix} ");

    let edit = if trimmed.starts_with(&with_space) {
        TextEdit {
            range: (line_start + trimmed_start)..(line_start + trimmed_start + with_space.len()),
            new_text: String::new(),
        }
    } else if trimmed.starts_with(prefix) {
        TextEdit {
            range: (line_start + trimmed_start)..(line_start + trimmed_start + prefix.len()),
            new_text: String::new(),
        }
    } else {
        TextEdit {
            range: (line_start + trimmed_start)..(line_start + trimmed_start),
            new_text: with_space,
        }
    };
    buf.apply_edits(
        vec![edit],
        vec![Selection::caret(line_start)],
        vec![Selection::caret(line_start)],
        false,
    )
}

pub fn duplicate_line_down(buf: &mut TextBuffer, row: usize) -> bool {
    if row >= buf.len_lines() {
        return false;
    }
    let line = buf.line_text(row);
    let line_start = buf.rope.line_to_byte(row);
    let insert_at = line_start + line.len();
    buf.apply_edits(
        vec![TextEdit {
            range: insert_at..insert_at,
            new_text: format!("\n{line}"),
        }],
        vec![Selection::caret(insert_at)],
        vec![Selection::caret(insert_at + 1 + line.len())],
        false,
    )
}

pub fn move_line_up(buf: &mut TextBuffer, row: usize) -> bool {
    if row == 0 || row >= buf.len_lines() {
        return false;
    }
    let prev = buf.line_text(row - 1);
    let curr = buf.line_text(row);
    let start = buf.rope.line_to_byte(row - 1);
    let end = buf.rope.line_to_byte(row) + curr.len();
    buf.apply_edits(
        vec![TextEdit {
            range: start..end,
            new_text: format!("{curr}\n{prev}"),
        }],
        vec![Selection::caret(start)],
        vec![Selection::caret(start)],
        false,
    )
}

pub fn delete_line(buf: &mut TextBuffer, row: usize) -> bool {
    if row >= buf.len_lines() {
        return false;
    }
    let start = buf.rope.line_to_byte(row);
    let raw_len = buf.rope.line(row).len_bytes();
    buf.apply_edits(
        vec![TextEdit {
            range: start..(start + raw_len),
            new_text: String::new(),
        }],
        vec![Selection::caret(start)],
        vec![Selection::caret(start)],
        false,
    )
}

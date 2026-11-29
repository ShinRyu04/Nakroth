use crate::{Selection, SelectionSet, TextBuffer, TextEdit};

pub const RAINBOW_BRACKET_HEX: [&str; 4] = [
    "#fbbf24", // Level 1: Molten Gold
    "#fb7185", // Level 2: Crimson Rose
    "#34d399", // Level 3: Emerald Mint
    "#c084fc", // Level 4: Amethyst
];

pub fn closing_pair(open: char) -> Option<char> {
    match open {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '"' => Some('"'),
        '\'' => Some('\''),
        '`' => Some('`'),
        _ => None,
    }
}

/// Auto-closes or surrounds active selections with the matching bracket/quote pair.
pub fn insert_auto_pair(buf: &mut TextBuffer, sels: &mut SelectionSet, open: char) -> bool {
    let Some(close) = closing_pair(open) else {
        return sels.insert_text_all(buf, &open.to_string());
    };
    let text = buf.rope.to_string();
    let before = sels.as_slice().to_vec();
    let mut edits = Vec::new();
    let mut after = Vec::new();
    let mut delta: isize = 0;

    for sel in sels.as_slice() {
        let r = sel.range();
        let inner = &text[r.clone()];
        let replacement = format!("{open}{inner}{close}");
        let new_start = (r.start as isize + delta).max(0) as usize;
        if r.is_empty() {
            after.push(Selection::caret(new_start + open.len_utf8()));
        } else {
            after.push(Selection {
                anchor: new_start + open.len_utf8(),
                head: new_start + open.len_utf8() + inner.len(),
                goal_column: None,
            });
        }
        delta += (open.len_utf8() + close.len_utf8()) as isize;
        edits.push(TextEdit {
            range: r,
            new_text: replacement,
        });
    }

    if buf.apply_edits(edits, before, after.clone(), false) {
        *sels = SelectionSet::from_vec(after);
        true
    } else {
        false
    }
}

/// Computes rainbow bracket depth colors (0..4) for every bracket byte offset in `text`.
pub fn rainbow_bracket_levels(text: &str) -> Vec<(usize, usize)> {
    let mut depth = 0usize;
    let mut out = Vec::new();
    for (idx, ch) in text.char_indices() {
        match ch {
            '(' | '[' | '{' => {
                out.push((idx, depth % RAINBOW_BRACKET_HEX.len()));
                depth += 1;
            }
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                out.push((idx, depth % RAINBOW_BRACKET_HEX.len()));
            }
            _ => {}
        }
    }
    out
}

pub fn find_matching_bracket(text: &str, byte_offset: usize) -> Option<usize> {
    let ch = text[byte_offset..].chars().next()?;
    let (target, forward) = match ch {
        '(' => (')', true),
        '[' => (']', true),
        '{' => ('}', true),
        ')' => ('(', false),
        ']' => ('[', false),
        '}' => ('{', false),
        _ => return None,
    };
    let mut depth = 0usize;
    if forward {
        for (rel, c) in text[byte_offset..].char_indices() {
            if c == ch {
                depth += 1;
            } else if c == target {
                depth -= 1;
                if depth == 0 {
                    return Some(byte_offset + rel);
                }
            }
        }
    } else {
        for (idx, c) in text[..=byte_offset].char_indices().rev() {
            if c == ch {
                depth += 1;
            } else if c == target {
                depth -= 1;
                if depth == 0 {
                    return Some(idx);
                }
            }
        }
    }
    None
}

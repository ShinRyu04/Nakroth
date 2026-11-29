use editor_core::{BufferId, Selection, TextBuffer, TextEdit};

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 16) as usize
    }
}

#[test]
fn ten_thousand_random_edits_undo_redo_exact_identity() {
    let initial = "fn nakroth() {\n    let blade = \"abyssal crimson\";\n}\n";
    let mut buf = TextBuffer::from_str(BufferId(1), initial);
    let mut rng = Lcg(0xDEAD_BEEF_CAFE_BABE);

    let tokens = ["a", "xy", "🦀", "\n", "pub ", "fn "];
    let mut applied = 0usize;

    for _ in 0..10_000 {
        let len = buf.len_bytes();
        let start = if len == 0 { 0 } else { buf.clamp_char_boundary(rng.next() % (len + 1)) };
        let end = if len == 0 {
            0
        } else {
            let max_del = (len - start).min(8);
            buf.clamp_char_boundary(start + (rng.next() % (max_del + 1)))
        };
        let ins = if rng.next() % 3 == 0 {
            String::new()
        } else {
            tokens[rng.next() % tokens.len()].to_string()
        };
        if buf.apply_edits(
            vec![TextEdit {
                range: start..end,
                new_text: ins,
            }],
            vec![Selection::caret(start)],
            vec![Selection::caret(start)],
            false,
        ) {
            applied += 1;
        }
    }

    let final_snapshot = buf.rope.to_string();
    for _ in 0..applied {
        assert!(buf.undo().is_some());
    }
    assert_eq!(buf.rope.to_string(), initial);

    for _ in 0..applied {
        assert!(buf.redo().is_some());
    }
    assert_eq!(buf.rope.to_string(), final_snapshot);
}

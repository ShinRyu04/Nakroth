use serde::{Deserialize, Serialize};

/// Atomic Operational Transform (OT) edit component (FluxCode `collab/ot.rs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OtOp {
    Insert { pos: usize, text: String },
    Delete { pos: usize, len: usize },
}

/// Applies an OT operation cleanly to a UTF-8 character vector.
pub fn apply_op(doc: &str, op: &OtOp) -> String {
    let mut chars: Vec<char> = doc.chars().collect();
    match op {
        OtOp::Insert { pos, text } => {
            let p = (*pos).min(chars.len());
            chars.splice(p..p, text.chars());
        }
        OtOp::Delete { pos, len } => {
            let start = (*pos).min(chars.len());
            let end = (start + *len).min(chars.len());
            chars.drain(start..end);
        }
    }
    chars.into_iter().collect()
}

pub fn apply_ops(doc: &str, ops: &[OtOp]) -> String {
    let mut cur = doc.to_string();
    for op in ops {
        cur = apply_op(&cur, op);
    }
    cur
}

/// Transforms concurrent operations `(a, b)` into `(a', b')` such that
/// `apply_ops(apply_op(doc, a), b') == apply_ops(apply_op(doc, b), a')` (exact TP1 convergence).
pub fn transform_ops(a: &OtOp, b: &OtOp) -> (Vec<OtOp>, Vec<OtOp>) {
    match (a, b) {
        (
            OtOp::Insert { pos: pa, text: ta },
            OtOp::Insert { pos: pb, text: tb },
        ) => {
            let la = ta.chars().count();
            let lb = tb.chars().count();
            if pa <= pb {
                (
                    vec![OtOp::Insert { pos: *pa, text: ta.clone() }],
                    vec![OtOp::Insert { pos: pb + la, text: tb.clone() }],
                )
            } else {
                (
                    vec![OtOp::Insert { pos: pa + lb, text: ta.clone() }],
                    vec![OtOp::Insert { pos: *pb, text: tb.clone() }],
                )
            }
        }
        (
            OtOp::Insert { pos: pa, text: ta },
            OtOp::Delete { pos: pb, len: lb },
        ) => {
            let la = ta.chars().count();
            if *pa <= *pb {
                (
                    vec![OtOp::Insert { pos: *pa, text: ta.clone() }],
                    vec![OtOp::Delete { pos: pb + la, len: *lb }],
                )
            } else if *pa >= pb + lb {
                (
                    vec![OtOp::Insert { pos: pa - lb, text: ta.clone() }],
                    vec![OtOp::Delete { pos: *pb, len: *lb }],
                )
            } else {
                // Insert falls strictly inside Delete range [pb .. pb+lb]:
                // Preserve inserted text at `pb`; split delete into right piece then left piece.
                let left_len = pa - pb;
                let right_len = lb - left_len;
                let mut b_prime = Vec::new();
                if right_len > 0 {
                    b_prime.push(OtOp::Delete { pos: pa + la, len: right_len });
                }
                if left_len > 0 {
                    b_prime.push(OtOp::Delete { pos: *pb, len: left_len });
                }
                (vec![OtOp::Insert { pos: *pb, text: ta.clone() }], b_prime)
            }
        }
        (OtOp::Delete { .. }, OtOp::Insert { .. }) => {
            let (b_prime, a_prime) = transform_ops(b, a);
            (a_prime, b_prime)
        }
        (
            OtOp::Delete { pos: pa, len: la },
            OtOp::Delete { pos: pb, len: lb },
        ) => {
            let a_end = pa + la;
            let b_end = pb + lb;
            if a_end <= *pb {
                (
                    vec![OtOp::Delete { pos: *pa, len: *la }],
                    vec![OtOp::Delete { pos: pb - la, len: *lb }],
                )
            } else if b_end <= *pa {
                (
                    vec![OtOp::Delete { pos: pa - lb, len: *la }],
                    vec![OtOp::Delete { pos: *pb, len: *lb }],
                )
            } else {
                let overlap_start = (*pa).max(*pb);
                let overlap_end = a_end.min(b_end);
                let overlap = overlap_end.saturating_sub(overlap_start);
                let new_a_pos = (*pa).min(*pb);
                let new_b_pos = (*pb).min(*pa);
                (
                    vec![OtOp::Delete {
                        pos: new_a_pos,
                        len: la.saturating_sub(overlap),
                    }],
                    vec![OtOp::Delete {
                        pos: new_b_pos,
                        len: lb.saturating_sub(overlap),
                    }],
                )
            }
        }
    }
}

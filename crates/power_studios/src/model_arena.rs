use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArenaContestantOutput {
    pub model_name: String,
    pub provider: String,
    pub latency_ms: u64,
    pub token_count: usize,
    pub response_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArenaTournamentRound {
    pub prompt: String,
    pub left: ArenaContestantOutput,
    pub right: ArenaContestantOutput,
    pub diff_lines: Vec<String>,
    pub winner: Option<String>,
}

/// Multi-Model AI Arena engine with side-by-side response diffing and ELO rating ledger (Fase 78).
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct MultiModelArena {
    pub rounds: Vec<ArenaTournamentRound>,
    pub elo_ratings: HashMap<String, f64>,
}

impl MultiModelArena {
    pub fn record_round(
        &mut self,
        prompt: &str,
        left: ArenaContestantOutput,
        right: ArenaContestantOutput,
    ) -> usize {
        let diff_lines = compute_side_by_side_diff(&left.response_text, &right.response_text);
        self.elo_ratings.entry(left.model_name.clone()).or_insert(1500.0);
        self.elo_ratings.entry(right.model_name.clone()).or_insert(1500.0);
        self.rounds.push(ArenaTournamentRound {
            prompt: prompt.to_string(),
            left,
            right,
            diff_lines,
            winner: None,
        });
        self.rounds.len() - 1
    }

    pub fn vote_winner(&mut self, round_idx: usize, left_wins: bool) {
        let Some(round) = self.rounds.get_mut(round_idx) else {
            return;
        };
        let ra = *self.elo_ratings.get(&round.left.model_name).unwrap_or(&1500.0);
        let rb = *self.elo_ratings.get(&round.right.model_name).unwrap_or(&1500.0);
        let ea = 1.0 / (1.0 + 10f64.powf((rb - ra) / 400.0));
        let eb = 1.0 - ea;
        let (sa, sb) = if left_wins { (1.0, 0.0) } else { (0.0, 1.0) };
        let k = 32.0;
        self.elo_ratings
            .insert(round.left.model_name.clone(), (ra + k * (sa - ea)).round());
        self.elo_ratings
            .insert(round.right.model_name.clone(), (rb + k * (sb - eb)).round());
        round.winner = Some(if left_wins {
            round.left.model_name.clone()
        } else {
            round.right.model_name.clone()
        });
    }
}

pub fn compute_side_by_side_diff(left: &str, right: &str) -> Vec<String> {
    let l_lines: Vec<&str> = left.lines().collect();
    let r_lines: Vec<&str> = right.lines().collect();
    let max_n = l_lines.len().max(r_lines.len());
    let mut out = Vec::with_capacity(max_n);
    for i in 0..max_n {
        let a = l_lines.get(i).copied().unwrap_or("");
        let b = r_lines.get(i).copied().unwrap_or("");
        if a == b {
            out.push(format!("  {a}"));
        } else {
            out.push(format!("- [L] {a}  |  + [R] {b}"));
        }
    }
    out
}

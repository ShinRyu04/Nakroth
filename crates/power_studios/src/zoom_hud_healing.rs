use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::Path;

/// Global UI Scale Zoom engine (Fase 110).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct UiZoomController {
    pub scale: f32,
}

impl Default for UiZoomController {
    fn default() -> Self {
        Self { scale: 1.0 }
    }
}

impl UiZoomController {
    pub fn zoom_in(&mut self) -> f32 {
        self.scale = (self.scale + 0.1).clamp(0.75, 2.0);
        self.scale
    }

    pub fn zoom_out(&mut self) -> f32 {
        self.scale = (self.scale - 0.1).clamp(0.75, 2.0);
        self.scale
    }

    pub fn reset(&mut self) -> f32 {
        self.scale = 1.0;
        self.scale
    }
}

/// Real-Time 120FPS Frame-Time Sparkline HUD Ring Buffer (Fase 111).
#[derive(Debug, Clone)]
pub struct FrameTimeHud {
    pub visible: bool,
    pub samples_ms: VecDeque<f32>,
}

impl Default for FrameTimeHud {
    fn default() -> Self {
        Self {
            visible: false,
            samples_ms: VecDeque::with_capacity(120),
        }
    }
}

impl FrameTimeHud {
    pub fn push_frame_ms(&mut self, ms: f32) {
        if self.samples_ms.len() >= 120 {
            self.samples_ms.pop_front();
        }
        self.samples_ms.push_back(ms.clamp(0.1, 250.0));
    }

    pub fn avg_fps(&self) -> f32 {
        if self.samples_ms.is_empty() {
            return 60.0;
        }
        let avg = self.samples_ms.iter().sum::<f32>() / self.samples_ms.len() as f32;
        (1000.0 / avg.max(0.5)).min(240.0)
    }

    pub fn p95_ms(&self) -> f32 {
        if self.samples_ms.is_empty() {
            return 0.0;
        }
        let mut sorted: Vec<f32> = self.samples_ms.iter().copied().collect();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let idx = ((sorted.len() as f32 * 0.95).floor() as usize).min(sorted.len() - 1);
        sorted[idx]
    }
}

/// Self-Healing JSON Config Loader with automatic `.corrupt` quarantine + `.bak` fallback (Fase 112).
pub fn load_or_heal_json<T>(path: &Path) -> (T, Option<String>)
where
    T: Default + for<'de> Deserialize<'de> + Serialize,
{
    if let Ok(raw) = std::fs::read_to_string(path) {
        if let Ok(parsed) = serde_json::from_str::<T>(&raw) {
            return (parsed, None);
        }
        let bak = path.with_extension("json.bak");
        if let Ok(bak_raw) = std::fs::read_to_string(&bak) {
            if let Ok(parsed) = serde_json::from_str::<T>(&bak_raw) {
                let _ = std::fs::copy(&bak, path);
                return (
                    parsed,
                    Some(format!("Healed corrupt {} from backup", path.display())),
                );
            }
        }
        let quarantine = path.with_extension("json.corrupt");
        let _ = std::fs::rename(path, &quarantine);
        let fresh = T::default();
        if let Ok(s) = serde_json::to_string_pretty(&fresh) {
            let _ = std::fs::write(path, s);
        }
        return (
            fresh,
            Some(format!(
                "Quarantined corrupt config to {} and restored safe defaults",
                quarantine.display()
            )),
        );
    }
    (T::default(), None)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BreakerState {
    Closed,
    Open,
    HalfOpen,
}

/// Exponential Backoff Process Circuit Breaker for external CLI/LSP/MCP workers (Fase 112).
#[derive(Debug, Clone)]
pub struct ProcessCircuitBreaker {
    pub state: BreakerState,
    pub consecutive_failures: u32,
    pub max_failures: u32,
    pub base_backoff_ms: u64,
    pub max_backoff_ms: u64,
}

impl Default for ProcessCircuitBreaker {
    fn default() -> Self {
        Self {
            state: BreakerState::Closed,
            consecutive_failures: 0,
            max_failures: 3,
            base_backoff_ms: 500,
            max_backoff_ms: 30_000,
        }
    }
}

impl ProcessCircuitBreaker {
    pub fn record_failure(&mut self) -> u64 {
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        if self.consecutive_failures >= self.max_failures {
            self.state = BreakerState::Open;
        }
        let exp = 1u64.checked_shl(self.consecutive_failures.min(10)).unwrap_or(1024);
        (self.base_backoff_ms.saturating_mul(exp)).min(self.max_backoff_ms)
    }

    pub fn record_success(&mut self) {
        self.consecutive_failures = 0;
        self.state = BreakerState::Closed;
    }

    pub fn allow_attempt(&mut self) -> bool {
        match self.state {
            BreakerState::Closed | BreakerState::HalfOpen => true,
            BreakerState::Open => {
                self.state = BreakerState::HalfOpen;
                false
            }
        }
    }
}

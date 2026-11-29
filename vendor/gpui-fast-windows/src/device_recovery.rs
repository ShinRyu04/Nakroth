use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceState {
    Healthy,
    DeviceRemoved,
    DeviceReset,
    Recovering,
}

#[derive(Debug, Clone)]
pub struct DeviceRecoveryManager {
    pub state: DeviceState,
    pub dpi_scale: f32,
    pub recovery_count: u64,
    pub last_wake: Instant,
}

impl Default for DeviceRecoveryManager {
    fn default() -> Self {
        Self {
            state: DeviceState::Healthy,
            dpi_scale: 1.0,
            recovery_count: 0,
            last_wake: Instant::now(),
        }
    }
}

impl DeviceRecoveryManager {
    pub fn on_dxgi_error(&mut self, hresult: i32) -> bool {
        // DXGI_ERROR_DEVICE_REMOVED = 0x887A0005, DXGI_ERROR_DEVICE_RESET = 0x887A0007
        const DXGI_DEVICE_REMOVED: i32 = 0x887A0005u32 as i32;
        const DXGI_DEVICE_RESET: i32 = 0x887A0007u32 as i32;
        match hresult {
            DXGI_DEVICE_REMOVED => {
                self.state = DeviceState::DeviceRemoved;
                true
            }
            DXGI_DEVICE_RESET => {
                self.state = DeviceState::DeviceReset;
                true
            }
            _ => false,
        }
    }

    pub fn begin_recovery(&mut self) {
        self.state = DeviceState::Recovering;
    }

    pub fn complete_recovery(&mut self) {
        self.state = DeviceState::Healthy;
        self.recovery_count += 1;
        self.last_wake = Instant::now();
    }

    pub fn on_dpi_change(&mut self, new_scale: f32) -> bool {
        if (self.dpi_scale - new_scale).abs() > 0.001 {
            self.dpi_scale = new_scale.clamp(0.5, 4.0);
            true
        } else {
            false
        }
    }
}

/// Adaptive 120Hz / 24Hz / 0Hz (idle sleep) frame scheduler.
#[derive(Debug, Clone)]
pub struct FrameScheduler {
    pub target_active_fps: u32,
    pub target_bg_fps: u32,
    pub window_focused: bool,
    pub window_minimized: bool,
    pub has_animated_background: bool,
    pub has_pending_input: bool,
    last_frame: Instant,
}

impl Default for FrameScheduler {
    fn default() -> Self {
        Self {
            target_active_fps: 120,
            target_bg_fps: 24,
            window_focused: true,
            window_minimized: false,
            has_animated_background: false,
            has_pending_input: false,
            last_frame: Instant::now(),
        }
    }
}

impl FrameScheduler {
    /// Returns `None` when the frame loop should sleep completely (0% CPU idle).
    pub fn next_frame_interval(&self) -> Option<Duration> {
        if self.window_minimized {
            return None;
        }
        if self.has_pending_input {
            return Some(Duration::from_secs_f64(1.0 / self.target_active_fps.max(30) as f64));
        }
        if self.window_focused && self.has_animated_background {
            return Some(Duration::from_secs_f64(1.0 / self.target_bg_fps.max(1) as f64));
        }
        None
    }

    pub fn mark_presented(&mut self) {
        self.last_frame = Instant::now();
        self.has_pending_input = false;
    }

    pub fn elapsed_since_last_frame(&self) -> Duration {
        self.last_frame.elapsed()
    }
}

use std::time::{Duration, Instant};

pub const BG_ANIMATION_FPS: u32 = 24;
pub const BG_FRAME_INTERVAL: Duration = Duration::from_micros(41_667);

#[derive(Debug, Clone)]
pub struct FluxAnimClock {
    pub elapsed_secs: f32,
    pub speed_multiplier: f32,
    pub paused: bool,
    last_tick: Instant,
}

impl Default for FluxAnimClock {
    fn default() -> Self {
        Self {
            elapsed_secs: 0.0,
            speed_multiplier: 1.0,
            paused: false,
            last_tick: Instant::now(),
        }
    }
}

impl FluxAnimClock {
    pub fn set_agent_active(&mut self, active: bool) {
        self.speed_multiplier = if active { 2.1 } else { 1.0 };
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        self.last_tick = Instant::now();
    }

    pub fn tick(&mut self, dt_secs: f32) -> f32 {
        if self.paused {
            return self.elapsed_secs;
        }
        self.elapsed_secs += dt_secs.clamp(0.0, 0.1) * self.speed_multiplier;
        self.last_tick = Instant::now();
        self.elapsed_secs
    }

    pub fn tick_now(&mut self) -> f32 {
        let dt = self.last_tick.elapsed().as_secs_f32();
        self.tick(dt)
    }

    pub fn next_interval(&self, is_static: bool, focused: bool, minimized: bool) -> Option<Duration> {
        if is_static || self.paused || !focused || minimized {
            None
        } else {
            Some(BG_FRAME_INTERVAL)
        }
    }
}

pub fn ease_in_out_cubic(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    if x < 0.5 {
        4.0 * x * x * x
    } else {
        1.0 - (-2.0 * x + 2.0).powi(3) / 2.0
    }
}

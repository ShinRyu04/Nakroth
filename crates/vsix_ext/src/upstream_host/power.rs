// Adapted for Nakroth from rokartur/rscode ca46d3a, native/crates/app/src/power.rs.
// Apache-2.0. See third-party/rscode for copyright and license notices.
use serde_json::{json,Value};
use std::collections::HashMap;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::{Assertion, create_assertion, release_assertion, screen_locked, system_idle_time, on_battery_power, thermal_state};
#[cfg(not(windows))]
use unsupported::*;
#[cfg(not(windows))]
mod unsupported {
    pub type Assertion = ();
    pub fn create_assertion(_: &str) -> Option<Assertion> { None }
    pub fn release_assertion(_: Assertion) {}
    pub fn screen_locked() -> bool { false }
    pub fn system_idle_time() -> u64 { 0 }
    pub fn on_battery_power() -> bool { false }
    pub fn thermal_state() -> &'static str { "unknown" }
}
/// powerMonitor.getSystemIdleState (Chromium `CalculateIdleState`): locked first, then idle past the threshold.
pub fn system_idle_state(threshold: u64) -> &'static str {
    if screen_locked() {
        return "locked";
    }
    if system_idle_time() >= threshold { "idle" } else { "active" }
}

/// powerSaveBlocker: an OS assertion per blocker, by Electron's ids, which count from 0.
#[derive(Default)]
pub struct PowerSaveBlockers {
    next_id: i64,
    assertions: HashMap<i64, Assertion>,
}

impl PowerSaveBlockers {
    pub fn start(&mut self, blocker_type: &str) -> i64 {
        let id = self.next_id;
        self.next_id += 1;
        if let Some(assertion) = create_assertion(blocker_type) {
            self.assertions.insert(id, assertion);
        }
        id
    }

    pub fn stop(&mut self, id: i64) -> bool {
        let Some(assertion) = self.assertions.remove(&id) else { return false };
        release_assertion(assertion);
        true
    }

    pub fn is_started(&self, id: i64) -> bool {
        self.assertions.contains_key(&id)
    }
}

impl Drop for PowerSaveBlockers {
    fn drop(&mut self) {
        for (_, assertion) in self.assertions.drain() { release_assertion(assertion); }
    }
}
#[cfg(windows)]
pub type PowerEvent = (&'static str, Vec<Value>);
#[cfg(windows)]
pub use windows::watch;
/// mainThreadPower.ts: the answer to one `MainThreadPower` request.
pub fn request(blockers: &mut PowerSaveBlockers, method: &str, args: &[Value]) -> Result<Value, String> {
    let arg = |index: usize| args.get(index).cloned().unwrap_or(Value::Null);
    match method {
        "$getSystemIdleState" => Ok(json!(system_idle_state(arg(0).as_u64().unwrap_or(0)))),
        "$getSystemIdleTime" => Ok(json!(system_idle_time())),
        "$getCurrentThermalState" => Ok(json!(thermal_state())),
        "$isOnBatteryPower" => Ok(json!(on_battery_power())),
        "$startPowerSaveBlocker" => Ok(json!(blockers.start(arg(0).as_str().unwrap_or_default()))),
        "$stopPowerSaveBlocker" => Ok(json!(blockers.stop(arg(0).as_i64().unwrap_or(-1)))),
        "$isPowerSaveBlockerStarted" => Ok(json!(blockers.is_started(arg(0).as_i64().unwrap_or(-1)))),
        _ => Err(format!("MainThreadPower has no method {method}")),
    }
}


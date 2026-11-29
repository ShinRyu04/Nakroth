use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Debug, Clone, Copy, Default)]
#[allow(dead_code)]
pub struct ProcessMetrics {
    pub working_set_bytes: u64,
    pub virtual_bytes: u64,
    pub cpu_usage_percent: f32,
}

#[cfg(target_os = "windows")]
mod win32 {
    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetCurrentProcess() -> *mut core::ffi::c_void;
        pub fn SetProcessWorkingSetSizeEx(
            hProcess: *mut core::ffi::c_void,
            dwMinimumWorkingSetSize: usize,
            dwMaximumWorkingSetSize: usize,
            Flags: u32,
        ) -> i32;
    }
}

/// Safely trims unused physical pages from the process working set.
/// Triggered 1.5s after boot, on window minimize, and after heavy allocations.
pub fn trim_working_set() -> bool {
    #[cfg(target_os = "windows")]
    unsafe {
        let proc = win32::GetCurrentProcess();
        let ok = win32::SetProcessWorkingSetSizeEx(proc, usize::MAX, usize::MAX, 0);
        ok != 0
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

pub fn sample_process_metrics() -> ProcessMetrics {
    let pid = Pid::from_u32(std::process::id());
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::new().with_memory().with_cpu(),
    );
    if let Some(p) = sys.process(pid) {
        ProcessMetrics {
            working_set_bytes: p.memory(),
            virtual_bytes: p.virtual_memory(),
            cpu_usage_percent: p.cpu_usage(),
        }
    } else {
        ProcessMetrics::default()
    }
}

pub fn format_ram_mb(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    format!("RAM: {mb:.1} MB")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_metrics_and_trims_working_set() {
        let before = sample_process_metrics();
        assert!(before.working_set_bytes > 0);
        let _trimmed = trim_working_set();
        let formatted = format_ram_mb(before.working_set_bytes);
        assert!(formatted.starts_with("RAM: "));
    }
}

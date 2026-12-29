//! Local performance counters. The query lives on the sampler thread and never runs on GPUI.
use super::Process;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;

type Handle = *mut c_void;
#[repr(C)]
struct Item {
    name: *const u16,
    status: u32,
    _padding: u32,
    value: f64,
}

#[link(name = "pdh")]
extern "system" {
    fn PdhOpenQueryW(source: *const u16, data: usize, query: *mut Handle) -> u32;
    fn PdhAddEnglishCounterW(query: Handle, path: *const u16, data: usize, counter: *mut Handle) -> u32;
    fn PdhCollectQueryData(query: Handle) -> u32;
    fn PdhGetFormattedCounterArrayW(
        counter: Handle,
        format: u32,
        bytes: *mut u32,
        count: *mut u32,
        items: *mut Item,
    ) -> u32;
    fn PdhCloseQuery(query: Handle) -> u32;
}

#[derive(Default)]
pub(super) struct Counters {
    query: Handle,
    ids: Handle,
    private_ws: Handle,
    commit: Handle,
    engines: Handle,
    dedicated: Handle,
    shared: Handle,
}

impl Counters {
    pub fn new() -> Self {
        let mut c = Self::default();
        // SAFETY: PDH writes owned handles here. Null data source selects the local machine.
        if unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut c.query) } != 0 {
            return Self::default();
        }
        let open = |path: &str| {
            let wide: Vec<_> = path.encode_utf16().chain(Some(0)).collect();
            let mut handle = std::ptr::null_mut();
            // SAFETY: the query remains open, and the UTF-16 name lives through this call.
            if unsafe { PdhAddEnglishCounterW(c.query, wide.as_ptr(), 0, &mut handle) } == 0 {
                handle
            } else {
                std::ptr::null_mut()
            }
        };
        c.ids = open(r"\Process(*)\ID Process");
        c.private_ws = open(r"\Process(*)\Working Set - Private");
        c.commit = open(r"\Process(*)\Private Bytes");
        c.engines = open(r"\GPU Engine(*)\Utilization Percentage");
        c.dedicated = open(r"\GPU Process Memory(*)\Dedicated Usage");
        c.shared = open(r"\GPU Process Memory(*)\Shared Usage");
        c
    }

    fn values(handle: Handle) -> HashMap<String, f64> {
        let mut values = HashMap::new();
        if handle.is_null() {
            return values;
        }
        let (mut bytes, mut count) = (0u32, 0u32);
        const DOUBLE: u32 = 0x200;
        // SAFETY: PDH accepts null for the initial size query. The second buffer is 8-byte aligned.
        unsafe {
            PdhGetFormattedCounterArrayW(handle, DOUBLE, &mut bytes, &mut count, std::ptr::null_mut());
            if bytes == 0 || bytes > 16 * 1024 * 1024 {
                return values;
            }
            let mut buffer = vec![0u64; (bytes as usize).div_ceil(8)];
            let ptr = buffer.as_mut_ptr().cast::<Item>();
            if PdhGetFormattedCounterArrayW(handle, DOUBLE, &mut bytes, &mut count, ptr) != 0
                || count as usize > buffer.len() * 8 / std::mem::size_of::<Item>()
            {
                return values;
            }
            let end = buffer.as_ptr().add(buffer.len()) as usize;
            for item in std::slice::from_raw_parts(ptr, count as usize) {
                let address = item.name as usize;
                if item.status > 1
                    || !item.value.is_finite()
                    || item.value < 0.
                    || address < ptr as usize
                    || address >= end
                    || address % 2 != 0
                {
                    continue;
                }
                let units = std::slice::from_raw_parts(item.name, ((end - address) / 2).min(1024));
                if let Some(len) = units.iter().position(|&u| u == 0) {
                    values.insert(String::from_utf16_lossy(&units[..len]), item.value);
                }
            }
        }
        values
    }

    pub fn sample(&mut self, rows: &mut [Process]) -> (Option<f64>, Option<u64>, Option<u64>) {
        // SAFETY: all counters belong to this live, non-shared query.
        if self.query.is_null() || unsafe { PdhCollectQueryData(self.query) } != 0 {
            return (None, None, None);
        }
        let ids = Self::values(self.ids);
        let private = Self::values(self.private_ws);
        let commit = Self::values(self.commit);
        let pids: HashSet<_> = rows.iter().map(|r| r.pid).collect();
        for (key, pid) in ids {
            if let Some(row) = rows.iter_mut().find(|r| r.pid == pid as u32) {
                row.private_ws = private.get(&key).map(|n| *n as u64);
                row.commit = commit.get(&key).map(|n| *n as u64);
            }
        }
        let mut usage = HashMap::<String, f64>::new();
        for (key, value) in Self::values(self.engines) {
            if let Some(engine) = gpu_instance(&key, &pids) {
                *usage.entry(engine.to_owned()).or_default() += value;
            }
        }
        let bytes = |counter| {
            let mut sum = None;
            for (key, value) in Self::values(counter) {
                if gpu_instance(&key, &pids).is_some() {
                    *sum.get_or_insert(0u64) += value as u64;
                }
            }
            sum
        };
        (
            usage.into_values().reduce(f64::max).map(|v| v.min(100.)),
            bytes(self.dedicated),
            bytes(self.shared),
        )
    }
}

fn gpu_instance<'a>(key: &'a str, pids: &HashSet<u32>) -> Option<&'a str> {
    let (pid, engine) = key.strip_prefix("pid_")?.split_once('_')?;
    pids.contains(&pid.parse::<u32>().ok()?).then_some(engine)
}

impl Drop for Counters {
    fn drop(&mut self) {
        // SAFETY: this is the sole owner. Closing the query also releases its counters.
        if !self.query.is_null() {
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}

#[test]
fn gpu_instances_belong_to_one_process_tree() {
    let ids = HashSet::from([42]);
    assert_eq!(gpu_instance("pid_42_luid_1_eng_0", &ids), Some("luid_1_eng_0"));
    assert_eq!(gpu_instance("pid_421_luid_1_eng_0", &ids), None);
    assert_eq!(gpu_instance("_Total", &ids), None);
}

//! Child-process helpers shared by the extension host.
//!
//! One place builds console programs so Windows never flashes a console window,
//! and [`KillOnCloseJob`] ties a spawned process tree to Nakroth's lifetime via a
//! job object so `node` and anything it spawned (language servers, python) cannot
//! survive as orphans when Nakroth exits or is killed from Task Manager.

use std::process::{Child, Command};

/// Builds a `Command` for a console program without opening a console window on
/// Windows. Child and grandchild processes inherit the hidden console.
pub fn command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// A Windows job object configured with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
/// Closing the last handle to the job — including when Nakroth itself exits or
/// crashes — terminates every process assigned to it.
#[cfg(windows)]
pub struct KillOnCloseJob {
    // Kept solely so the job handle outlives the child; dropping it triggers the kill.
    #[allow(dead_code)]
    handle: std::os::windows::io::OwnedHandle,
}

#[cfg(windows)]
impl KillOnCloseJob {
    pub fn attach(child: &Child) -> Option<Self> {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        unsafe {
            let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if raw.is_null() {
                return None;
            }
            let handle = OwnedHandle::from_raw_handle(raw as _);
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let configured = SetInformationJobObject(
                handle.as_raw_handle() as _,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const std::ffi::c_void,
                std::mem::size_of_val(&info) as u32,
            );
            if configured == 0 {
                return None;
            }
            let assigned = AssignProcessToJobObject(
                handle.as_raw_handle() as _,
                child.as_raw_handle() as _,
            );
            if assigned == 0 {
                return None;
            }
            Some(Self { handle })
        }
    }
}

#[cfg(not(windows))]
pub struct KillOnCloseJob;

#[cfg(not(windows))]
impl KillOnCloseJob {
    pub fn attach(_child: &Child) -> Option<Self> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_spawns_a_child_and_can_be_attached_to_a_job() {
        let mut cmd = command(if cfg!(windows) { "cmd" } else { "sh" });
        if cfg!(windows) {
            cmd.args(["/C", "exit 0"]);
        } else {
            cmd.args(["-c", "exit 0"]);
        }
        let mut child = cmd.spawn().expect("spawn helper child");
        let job = KillOnCloseJob::attach(&child);
        if cfg!(windows) {
            assert!(job.is_some(), "job attach must succeed on Windows");
        }
        let status = child.wait().expect("wait helper child");
        assert!(status.success());
        drop(job);
    }
}

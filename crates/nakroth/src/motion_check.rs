#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionCapability {
    pub is_remote_desktop: bool,
    pub is_battery_saver: bool,
    pub allow_animated_background: bool,
}

#[cfg(target_os = "windows")]
mod win32 {
    #[repr(C)]
    #[derive(Default)]
    pub struct SystemPowerStatus {
        pub ac_line_status: u8,
        pub battery_flag: u8,
        pub battery_life_percent: u8,
        pub system_status_flag: u8, // 1 = Battery Saver ON
        pub battery_life_time: u32,
        pub battery_full_life_time: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn GetSystemMetrics(nIndex: i32) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetSystemPowerStatus(lpSystemPowerStatus: *mut SystemPowerStatus) -> i32;
    }
}

pub fn detect_motion_capability(user_force_enable: bool) -> MotionCapability {
    #[cfg(target_os = "windows")]
    let (is_rdp, is_battery_saver) = unsafe {
        const SM_REMOTESESSION: i32 = 0x1000;
        let rdp = win32::GetSystemMetrics(SM_REMOTESESSION) != 0;
        let mut status = win32::SystemPowerStatus::default();
        let saver = if win32::GetSystemPowerStatus(&mut status) != 0 {
            status.system_status_flag == 1
        } else {
            false
        };
        (rdp, saver)
    };
    #[cfg(not(target_os = "windows"))]
    let (is_rdp, is_battery_saver) = (false, false);

    MotionCapability {
        is_remote_desktop: is_rdp,
        is_battery_saver,
        allow_animated_background: user_force_enable || (!is_rdp && !is_battery_saver),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn force_enable_overrides_power_check() {
        let cap = detect_motion_capability(true);
        assert!(cap.allow_animated_background);
    }
}

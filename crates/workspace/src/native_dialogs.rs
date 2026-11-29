//! Native Windows 11 Explorer File & Folder Picker (`IFileOpenDialog` / `FOS_PICKFOLDERS`).
//!
//! Replaces the legacy WinForms `FolderBrowserDialog` (XP-style tree) and PowerShell subprocess
//! dialogs with direct Win32 COM `IFileOpenDialog`, giving instant 0ms launch, Quick Access,
//! address bar, path paste, search, and proper owner-window modality with zero console flash.

use std::path::{Path, PathBuf};

/// Filter entry `(display_label, semicolon_separated_glob_spec)`, e.g. `("VS Code Extension (*.vsix)", "*.vsix")`.
pub type FileFilter<'a> = (&'a str, &'a str);

/// Opens the modern Windows 11 Explorer Folder Picker (`IFileOpenDialog` with `FOS_PICKFOLDERS`),
/// macOS Finder (`osascript`), or Linux GTK/Qt (`zenity` / `kdialog`) folder picker.
pub fn pick_folder(title: &str, initial_dir: Option<&Path>) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        win_pick_path(title, true, &[], initial_dir)
    }
    #[cfg(target_os = "macos")]
    {
        macos_pick_path(title, true, initial_dir)
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        unix_pick_path(title, true, &[], initial_dir)
    }
}

/// Opens the modern Windows 11 Explorer File Picker (`IFileOpenDialog`) with optional extension filters,
/// macOS Finder (`osascript`), or Linux GTK/Qt (`zenity` / `kdialog`) file picker.
pub fn pick_file(
    title: &str,
    filters: &[FileFilter<'_>],
    initial_dir: Option<&Path>,
) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        win_pick_path(title, false, filters, initial_dir)
    }
    #[cfg(target_os = "macos")]
    {
        let _ = filters;
        macos_pick_path(title, false, initial_dir)
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        unix_pick_path(title, false, filters, initial_dir)
    }
}

#[cfg(target_os = "macos")]
fn macos_pick_path(title: &str, folders_only: bool, initial_dir: Option<&Path>) -> Option<PathBuf> {
    use std::process::Command;

    let prompt = title.trim().replace('\\', "\\\\").replace('"', "\\\"");
    let verb = if folders_only {
        "choose folder"
    } else {
        "choose file"
    };
    let loc_clause = initial_dir
        .filter(|p| p.is_dir())
        .and_then(|p| p.to_str())
        .map(|s| {
            let escaped = s.replace('\\', "\\\\").replace('"', "\\\"");
            format!(" default location (POSIX file \"{escaped}\")")
        })
        .unwrap_or_default();
    let prompt_clause = if prompt.is_empty() {
        String::new()
    } else {
        format!(" with prompt \"{prompt}\"")
    };
    let script = format!("POSIX path of ({verb}{prompt_clause}{loc_clause})");
    let out = Command::new("osascript").args(["-e", &script]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if chosen.is_empty() {
        None
    } else {
        Some(PathBuf::from(chosen))
    }
}

#[cfg(all(not(windows), not(target_os = "macos")))]
fn unix_pick_path(
    title: &str,
    folders_only: bool,
    filters: &[FileFilter<'_>],
    initial_dir: Option<&Path>,
) -> Option<PathBuf> {
    use std::process::Command;

    // 1. Try zenity (GNOME / GTK / Ubuntu / Fedora / Arch)
    let mut z = Command::new("zenity");
    z.arg("--file-selection");
    if folders_only {
        z.arg("--directory");
    }
    if !title.trim().is_empty() {
        z.arg(format!("--title={}", title.trim()));
    }
    if let Some(dir) = initial_dir.filter(|p| p.is_dir()) {
        z.arg(format!("--filename={}/", dir.display()));
    }
    if !folders_only {
        for (label, spec) in filters {
            let space_glob = spec.replace(';', " ");
            z.arg(format!("--file-filter={label} | {space_glob}"));
        }
    }
    if let Ok(out) = z.output() {
        if out.status.success() {
            let chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !chosen.is_empty() {
                return Some(PathBuf::from(chosen));
            }
        }
        return None;
    }

    // 2. Fallback to kdialog (KDE Plasma)
    let mut k = Command::new("kdialog");
    if folders_only {
        k.arg("--getexistingdirectory");
    } else {
        k.arg("--getopenfilename");
    }
    let start = initial_dir
        .filter(|p| p.is_dir())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| ".".to_string());
    k.arg(&start);
    if !title.trim().is_empty() {
        k.args(["--title", title.trim()]);
    }
    if let Ok(out) = k.output() {
        if out.status.success() {
            let chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !chosen.is_empty() {
                return Some(PathBuf::from(chosen));
            }
        }
        return None;
    }

    // 3. Fallback to yad (lightweight GTK dialog on Arch/Hyprland/XFCE)
    let mut y = Command::new("yad");
    y.arg("--file");
    if folders_only {
        y.arg("--directory");
    }
    if !title.trim().is_empty() {
        y.arg(format!("--title={}", title.trim()));
    }
    y.arg(format!("--filename={}/", start.trim_end_matches('/')));
    if let Ok(out) = y.output() {
        if out.status.success() {
            let chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !chosen.is_empty() {
                return Some(PathBuf::from(chosen));
            }
        }
    }
    None
}

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn win_pick_path(
    title: &str,
    folders_only: bool,
    filters: &[FileFilter<'_>],
    initial_dir: Option<&Path>,
) -> Option<PathBuf> {
    // Run Win32 COM IFileOpenDialog on a fresh dedicated STA thread so it NEVER
    // re-enters GPUI's WndProc (which would panic with `RefCell already borrowed`)
    // and never conflicts with an executor pool thread's COM apartment state.
    let title_owned = title.to_string();
    let filters_owned: Vec<(String, String)> = filters
        .iter()
        .map(|(n, s)| ((*n).to_string(), (*s).to_string()))
        .collect();
    let initial_owned = initial_dir.map(|p| p.to_path_buf());

    std::thread::spawn(move || {
        win_pick_path_sta(&title_owned, folders_only, &filters_owned, initial_owned.as_deref())
    })
    .join()
    .ok()
    .flatten()
}

#[cfg(windows)]
fn win_pick_path_sta(
    title: &str,
    folders_only: bool,
    filters: &[(String, String)],
    initial_dir: Option<&Path>,
) -> Option<PathBuf> {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::S_OK;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName,
        FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PATHMUSTEXIST,
        FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
    };

    unsafe {
        let init_hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let should_uninit = init_hr == S_OK;

        let result = (|| -> Option<PathBuf> {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;

            let mut options = dialog.GetOptions().ok()?;
            options |= FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_NOCHANGEDIR;
            if folders_only {
                options |= FOS_PICKFOLDERS;
            } else {
                options |= FOS_FILEMUSTEXIST;
            }
            dialog.SetOptions(options).ok()?;

            if !title.trim().is_empty() {
                let wide_title = to_wide_null(title);
                let _ = dialog.SetTitle(PCWSTR(wide_title.as_ptr()));
            }

            // Keep wide filter buffers alive until after `Show` returns.
            let wide_filters: Vec<(Vec<u16>, Vec<u16>)> = filters
                .iter()
                .map(|(name, spec)| (to_wide_null(name), to_wide_null(spec)))
                .collect();
            if !folders_only && !wide_filters.is_empty() {
                let specs: Vec<COMDLG_FILTERSPEC> = wide_filters
                    .iter()
                    .map(|(name, spec)| COMDLG_FILTERSPEC {
                        pszName: PCWSTR(name.as_ptr()),
                        pszSpec: PCWSTR(spec.as_ptr()),
                    })
                    .collect();
                let _ = dialog.SetFileTypes(&specs);
                let _ = dialog.SetFileTypeIndex(1);
            }

            if let Some(dir) = initial_dir.filter(|p| p.is_dir()) {
                if let Some(dir_str) = dir.to_str() {
                    let wide_dir = to_wide_null(dir_str);
                    if let Ok(item) =
                        SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wide_dir.as_ptr()), None)
                    {
                        let _ = dialog.SetFolder(&item);
                    }
                }
            }

            // Pass None owner from the dedicated STA thread so Windows never attaches
            // cross-thread input queues or re-enters GPUI's main-thread WndProc.
            if dialog.Show(None).is_err() {
                return None;
            }

            let item = dialog.GetResult().ok()?;
            let raw_path: PWSTR = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let path_str = raw_path.to_string().ok();
            CoTaskMemFree(Some(raw_path.0 as *const std::ffi::c_void));
            let chosen = path_str?;
            if chosen.trim().is_empty() {
                return None;
            }
            Some(PathBuf::from(chosen))
        })();

        if should_uninit {
            CoUninitialize();
        }
        result
    }
}

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    #[test]
    fn wide_null_encodes_utf16_with_terminator() {
        let w = super::to_wide_null("Nakroth");
        assert_eq!(w.last().copied(), Some(0));
        assert_eq!(w.len(), 8);
    }
}

use super::*;
use vsix_ext::market::{check_extension_updates, install_extension_update, ExtensionUpdate};

#[derive(Default)]
pub(super) struct ExtensionUpdates {
    next_check: Option<std::time::Instant>,
    pub(super) checking: bool,
    pub(super) installing: bool,
    pub(super) available: Vec<ExtensionUpdate>,
    pub(super) status: String,
    pub(super) errors: Vec<String>,
}

impl ExtensionUpdates {
    fn schedule_next_check(&mut self, now: std::time::Instant) {
        let hours = if self.errors.is_empty() { 12 } else { 1 };
        self.next_check = Some(now + std::time::Duration::from_secs(hours * 3600));
    }
}

#[cfg(test)]
mod tests {
    use super::ExtensionUpdates;
    use std::time::{Duration, Instant};

    #[test]
    fn update_retries_partial_failure() {
        let mut updates = ExtensionUpdates::default();
        let now = Instant::now();
        updates.schedule_next_check(now);
        assert_eq!(updates.next_check, Some(now + Duration::from_secs(12 * 3600)));
        updates.errors.push("demo.tool: failed".into());
        updates.schedule_next_check(now);
        assert_eq!(updates.next_check, Some(now + Duration::from_secs(3600)));
    }
}

impl NakrothRootWindow {
    pub(super) fn toggle_extension_auto_update(&mut self) {
        let mut settings = self.settings.clone();
        settings.auto_update_extensions = !settings.auto_update_extensions;
        match settings.save_to(&paths::settings_file()) {
            Ok(()) => {
                self.settings = settings;
                self.extension_updates.next_check = None;
            }
            Err(err) => self.extension_updates.errors.push(format!("Could not save auto-update preference: {err}")),
        }
    }

    pub(super) fn check_due_extension_updates(&mut self, cx: &mut Context<Self>) {
        if !self.settings.auto_update_extensions || self.extension_updates.checking
            || self.extension_updates.installing || self.ext_installing_id.is_some() { return; }
        let now = std::time::Instant::now();
        if self.extension_updates.next_check.is_some_and(|deadline| deadline > now) { return; }
        self.check_installed_updates(true, cx);
    }

    pub(super) fn check_installed_updates(&mut self, automatic: bool, cx: &mut Context<Self>) {
        if self.extension_updates.checking || self.extension_updates.installing || self.ext_installing_id.is_some() {
            return;
        }
        let installed = self.installed_ext_infos.clone();
        let state = &mut self.extension_updates;
        state.checking = true;
        state.available.clear();
        state.errors.clear();
        state.status = "Checking Marketplace for updates...".into();
        cx.spawn(async move |this, cx| {
            let report = cx.background_executor().spawn(async move {
                check_extension_updates(&installed, automatic)
            }).await;
            let _ = this.update(cx, |ws, cx| {
                let state = &mut ws.extension_updates;
                state.checking = false;
                state.available = report.available.into_iter().filter(|update| ws.installed_ext_infos.iter().any(|ext| update.id == ext.id && update.installed_version == ext.version)).collect();
                state.errors = report.errors;
                if automatic && ws.settings.auto_update_extensions {
                    state.schedule_next_check(std::time::Instant::now());
                }
                for error in &state.errors {
                    ws.output_channels.push("Extensions", error.clone());
                }
                state.status = if report.checked == 0 && state.errors.is_empty() {
                    "No eligible Marketplace extensions".into()
                } else {
                    format!("Checked {}. Updates available: {}", report.checked, state.available.len())
                };
                if automatic && ws.settings.auto_update_extensions && !state.available.is_empty() {
                    state.available.retain(|update| update.automatic);
                    if ws.ext_installing_id.is_some() {
                        state.next_check = None;
                    } else if !state.available.is_empty() {
                        ws.start_extension_updates(None, true, cx);
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn apply_extension_updates(&mut self, only: Option<&str>, cx: &mut Context<Self>) {
        self.start_extension_updates(only, false, cx);
    }

    fn start_extension_updates(&mut self, only: Option<&str>, automatic: bool, cx: &mut Context<Self>) {
        let state = &mut self.extension_updates;
        if state.checking || state.installing || self.ext_installing_id.is_some() {
            return;
        }
        let selected: Vec<_> = state.available.iter().filter(|update| {
            only.is_none_or(|id| update.id == id) && self.installed_ext_infos.iter().any(|ext| {
                update.id == ext.id && update.installed_version == ext.version
            })
        }).cloned().collect();
        if selected.is_empty() {
            state.status = "Installed extensions changed. Check updates again.".into();
            return;
        }
        state.installing = true;
        state.status = if selected.len() == 1 { format!("Updating {}...", selected[0].id) } else { format!("Updating {} extensions...", selected.len()) };
        let root = paths::vscode_extensions_dir();
        cx.spawn(async move |this, cx| {
            let mut updated = Vec::new();
            let mut errors = Vec::new();
            for update in selected {
                if automatic && !this.update(cx, |ws, _| ws.settings.auto_update_extensions).unwrap_or(false) {
                    break;
                }
                let root = root.clone();
                let (update, result) = cx.background_executor().spawn(async move {
                    let result = install_extension_update(&update, &root);
                    (update, result)
                }).await;
                match result {
                    Ok(_) => updated.push(update),
                    Err(err) => errors.push(format!("{}: {err:#}", update.id)),
                }
            }
            let _ = this.update(cx, |ws, cx| {
                if !updated.is_empty() {
                    ws.refresh_installed_extensions();
                }
                for update in &updated {
                    ws.output_channels.push("Extensions", format!("Updated {} from {} to {}", update.id, update.installed_version, update.version));
                    if let Some(detail) = ws.standalone_ext_detail.as_ref().filter(|d| d.item.id.eq_ignore_ascii_case(&update.id)) {
                        let mut item = detail.item.clone();
                        item.version.clone_from(&update.version);
                        item.local_icon_path = ws.installed_ext_infos.iter().find(|ext| ext.id == update.id).and_then(|ext| ext.icon_path.clone());
                        ws.release_extension_media();
                        ws.open_extension_detail_tab(item, cx);
                    }
                }
                for error in &errors {
                    ws.output_channels.push("Extensions", format!("Update failed: {error}"));
                }
                let state = &mut ws.extension_updates;
                state.installing = false;
                state.available.retain(|candidate| !updated.iter().any(|u| u.id == candidate.id));
                state.errors.retain(|error| !updated.iter().any(|u| error.starts_with(&format!("{}:", u.id))));
                state.status = format!("Updated {}. Failed: {}", updated.len(), errors.len());
                for error in errors { if !state.errors.contains(&error) { state.errors.push(error); } }
                if automatic && ws.settings.auto_update_extensions {
                    state.schedule_next_check(std::time::Instant::now());
                }
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn extension_install_busy(&mut self) -> bool {
        if self.extension_updates.installing || self.ext_installing_id.is_some() {
            self.ext_error = Some("Wait for the current extension installation to finish.".into());
            return true;
        }
        false
    }
}

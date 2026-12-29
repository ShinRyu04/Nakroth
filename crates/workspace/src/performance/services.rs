use super::{views::*, *};
use crate::OpenDocumentKind;
use serde_json::json;

fn expired(start: &mut Option<Instant>, now: Instant, eligible: bool, minutes: u64) -> bool {
    if !eligible || minutes == 0 {
        *start = None;
        return false;
    }
    now.saturating_duration_since(*start.get_or_insert(now)) >= Duration::from_secs(minutes * 60)
}

fn report(r: &Reading, history: &VecDeque<Sample>) -> serde_json::Value {
    // Intentionally allowlist metrics. Process names, extension IDs, file paths and logs can contain private data.
    let processes:Vec<_>=r.processes.iter().map(|p|json!({"pid":p.pid,"parent_pid":p.parent,"uptime_sec":p.uptime,
        "resident_bytes":p.memory,"private_ws_bytes":p.private_ws,"private_commit_bytes":p.commit,"cpu_percent":p.cpu})).collect();
    let series:Vec<_>=history.iter().map(|s|json!({"age_sec":r.at.saturating_duration_since(s.at).as_secs(),
        "working_set":s.values[0],"cpu_percent":s.values[1],"gpu_percent":s.values[2],"redraw_fps":s.values[3],"vram_bytes":s.values[4],"main_private_commit":s.committed})).collect();
    json!({"version":env!("CARGO_PKG_VERSION"),"physical_bytes":r.physical,"available_bytes":r.available,
        "shared_gpu_bytes":r.shared_gpu,"processes":processes,"samples":series})
}

impl NakrothRootWindow {
    pub(super) fn export_metrics(&mut self) {
        let Some(r) = self.performance.current.as_ref() else {
            self.settings_status_toast = "Wait for the first sample.".into();
            return;
        };
        let path = paths::logs_dir().join(format!(
            "performance-{}-{}.json",
            chrono::Local::now().format("%Y%m%d-%H%M%S"),
            std::process::id()
        ));
        let result = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|file| {
                use std::io::Write;
                let mut writer = std::io::BufWriter::new(file);
                serde_json::to_writer(&mut writer, &report(r, &self.performance.history))?;
                writer.flush()
            });
        self.settings_status_toast = match result {
            Ok(()) => format!("Exported counters to {}", path.display()),
            Err(e) => format!("Export failed: {e}"),
        };
    }

    pub(super) fn optimization_controls(&self, cx: &mut Context<Self>) -> Div {
        let t = &self.theme;
        let m = &self.performance;
        let mut limits = h_flex().gap(px(6.)).items_center();
        for (n, name) in [(0, "Off"), (5, "5 min"), (15, "15 min"), (30, "30 min")] {
            limits = limits.child(button(t, name, m.idle_minutes.unwrap_or(0) == n).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |ws, _, _, cx| {
                    ws.performance.idle_minutes = Some(n);
                    ws.performance.idle_since = None;
                    ws.performance.host_idle_since = None;
                    cx.notify();
                }),
            ));
        }
        v_flex().gap(px(14.)).w_full().flex_shrink_0()
            .child(section(t,"Sampling").child(row(t,"History limit","1 hour · 3,601 readings"))
                .child(h_flex().gap(px(10.)).items_center().child(button(t,"Memory saver",m.economy).on_mouse_down(MouseButton::Left,cx.listener(|ws,_,_,cx|{
                    ws.performance.economy=!ws.performance.economy;
                    if ws.performance.economy{ws.trim_preview_caches();}cx.notify();
                }))).child(label(t,if m.economy{"On · 3s samples, smaller cache, skip agent prewarm"}else{"Off · sample every second"}))))
            .child(section(t,"Release unused services").child(limits)
                .child(label(t,"Applies to this window. Idle checks require no open code documents, active debug sessions, extension views or pending requests. Startup extensions stay loaded."))
                .child(label(t,"Terminals and running agents are never stopped by this control.")))
            .child(section(t,"In-memory caches")
                .child(row(t,"Marketplace search pages",self.ext_search_cache.len().to_string()))
                .child(h_flex().child(button(t,"Release cached previews",false).on_mouse_down(MouseButton::Left,cx.listener(|ws,_,_,cx|{
                    ws.trim_preview_caches();ws.settings_status_toast="Released inactive previews and lookup caches.".into();cx.notify();
                }))))
                .child(label(t,"Keeps documents, conversations and files on disk intact.")))
    }

    fn trim_preview_caches(&mut self) {
        self.ext_search_cache = Vec::new();
        self.release_minimap(0);
        self.release_minimap(1);
        if self.standalone_page != StandalonePage::Extensions {
            self.release_extension_media();
        }
        crate::center_views::release_document_preview_cache();
        crate::persistent_agent::clear_cli_path_cache();
    }

    pub(super) fn retire_idle_services(&mut self) {
        let now = Instant::now();
        if self
            .performance
            .last_idle_check
            .is_some_and(|last| now.duration_since(last) < Duration::from_secs(1))
        {
            return;
        }
        self.performance.last_idle_check = Some(now);
        let agents_active = self.has_any_running_agent();
        let extension_active = self.has_active_extension_view() || self.has_extension_task();
        let m = &mut self.performance;
        if m.economy && self.ext_search_cache.len() > 4 {
            self.ext_search_cache.drain(..self.ext_search_cache.len() - 4);
        }
        let minutes = m.idle_minutes.unwrap_or(0);
        if minutes == 0 {
            return;
        }
        let idle = !agents_active
            && !self.debug_running
            && !self
                .open_tabs
                .iter()
                .any(|t| matches!(t.kind, OpenDocumentKind::Code(_)))
            && self.webview_servers.is_empty()
            && self.ext_quick_pick.is_none()
            && self.ext_input_box.is_none()
            && self.provider_requests.is_empty()
            && self.completion_request.is_none();
        if expired(
            &mut m.idle_since,
            now,
            self.lsp_clients.values().any(|c| c.document_count() == 0 && !c.has_pending_request()),
            minutes,
        ) {
            let timeout = Duration::from_secs(minutes * 60);
            let unused: Vec<_> = self.lsp_clients.iter()
                .filter_map(|(&key, client)| client.idle_for(timeout).then_some(key)).collect();
            for key in unused {
                if let Some(client) = self.lsp_clients.remove(key) {
                    std::thread::spawn(move || drop(client));
                }
            }
        }
        if m.host_idle_since.is_some() && m.host_touched > m.host_idle_since {
            m.host_idle_since = m.host_touched;
        }
        if expired(
            &mut m.host_idle_since,
            now,
            idle && !extension_active && self.node_ext_host.is_some()
                && !self.vsix_runtime.startup_host
                && self.ext_status_items.is_empty(),
            minutes,
        ) {
            self.node_ext_host = None;
            self.ext_activated_ids.clear();
            self.ext_completion_triggers.clear();
            self.ext_webview_providers.clear();
            m.extension_ready.clear();
            m.host_idle_since = None;
            m.host_touched = None;
            self.reset_side_views();
        }
    }
}

#[test]
fn idle_timer_resets_on_activity_and_respects_off() {
    let mut start = None;
    let now = Instant::now();
    let later = now + Duration::from_secs(300);
    assert!(!expired(&mut start, now, true, 5));
    assert!(expired(&mut start, later, true, 5));
    assert!(!expired(&mut start, later, false, 5));
    assert!(!expired(&mut start, later, true, 5));
    assert!(!expired(&mut start, later + Duration::from_secs(400), true, 0));
    assert!(start.is_none());
}

#[test]
fn metrics_report_excludes_names_and_diagnostic_text() {
    let secret = "sensitive-name".to_owned();
    let r = Reading {
        at: Instant::now(),
        groups: [(42, 1); 4],
        processes: vec![Process {
            name: secret.clone(),
            status: secret.clone(),
            ..Default::default()
        }],
        physical: 42,
        used: 1,
        available: 41,
        gpu: None,
        vram: None,
        shared_gpu: None,
        renderer: Some(secret.clone()),
        last_crash: Some(secret.clone()),
        fps: None,
    };
    let output = report(&r, &VecDeque::from([r.sample()]));
    assert!(!output.to_string().contains(&secret));
    assert!(output["samples"][0]["gpu_percent"].is_null());
}

use super::{views::*, *};
use crate::OpenDocumentKind;

fn process_value(r: &Reading, pid: u32) -> String {
    r.processes
        .iter()
        .find(|p| p.pid == pid)
        .map(|p| {
            format!(
                "PID {}   ·   {}   ·   {} CPU   ·   {}",
                pid,
                memory(p.memory),
                value(1, p.cpu),
                duration(p.uptime)
            )
        })
        .unwrap_or_else(|| {
            if pid == 0 {
                "No process counters".into()
            } else {
                format!("PID {pid}   ·   awaiting sample")
            }
        })
}

fn frame_stats(samples: &VecDeque<f32>) -> Option<(f32, f32, f32)> {
    let mut ordered: Vec<_> = samples
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v > 0.)
        .collect();
    if ordered.is_empty() {
        return None;
    }
    ordered.sort_unstable_by(f32::total_cmp);
    let pct = |p: usize| ordered[(ordered.len() * p).div_ceil(100) - 1];
    Some((
        ordered.iter().sum::<f32>() / ordered.len() as f32,
        pct(95),
        pct(99),
    ))
}

fn process_rows<'a>(m: &Monitor, r: &'a Reading) -> Vec<&'a Process> {
    let needle = m.filter.to_lowercase();
    let mut items: Vec<_> = r
        .processes
        .iter()
        .filter(|p| needle.is_empty() || p.name.contains(&needle) || p.pid.to_string().contains(&needle))
        .collect();
    if m.sort != 0 {
        items.sort_by(|a, b| match m.sort {
            1 => a.name.cmp(&b.name),
            2 => a.pid.cmp(&b.pid),
            3 => a.memory.cmp(&b.memory),
            4 => a.private_ws.cmp(&b.private_ws),
            5 => a.cpu.partial_cmp(&b.cpu).unwrap_or(std::cmp::Ordering::Equal),
            _ => a.uptime.cmp(&b.uptime),
        });
        if m.descending {
            items.reverse()
        }
    }
    items
}

fn memory_trend(history: &VecDeque<Sample>) -> String {
    let Some(latest) = history.back() else {
        return "No samples".into();
    };
    let mut minutes = [Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    for s in history.iter().rev() {
        let age = latest.at.saturating_duration_since(s.at).as_secs() as usize;
        if age >= 300 {
            break;
        }
        if let Some(value) = s.committed {
            minutes[age / 60].push(value)
        }
    }
    if minutes.iter().any(|bucket| bucket.len() < 12) {
        return "Collecting five minutes of samples".into();
    }
    let medians = minutes.map(|mut bucket| {
        bucket.sort_unstable();
        bucket[bucket.len() / 2]
    });
    if medians.windows(2).all(|w| w[0] > w[1]) && medians[0] - medians[4] > 16 * MIB {
        format!(
            "Steady growth (+{}). Compare again after idle.",
            memory(medians[0] - medians[4])
        )
    } else {
        "No sustained growth above 16 MiB in this window".into()
    }
}

#[test]
fn trend_needs_sustained_private_growth() {
    let start = Instant::now();
    let mut history = VecDeque::new();
    for i in 0..300 {
        history.push_back(Sample {
            at: start + Duration::from_secs(i),
            values: [None; 5],
            committed: Some(i * MIB),
        });
    }
    assert!(memory_trend(&history).starts_with("Steady"));
    for s in &mut history {
        s.committed = Some(30 * MIB)
    }
    assert!(memory_trend(&history).starts_with("No sustained"));
    history.truncate(30);
    assert!(memory_trend(&history).starts_with("Collecting"));
}

impl NakrothRootWindow {
    fn monitor_processes(&self, r: &Reading, cx: &mut Context<Self>) -> Div {
        let m = &self.performance;
        let t = &self.theme;
        let mut table = v_flex().w_full().flex_shrink_0().gap(px(5.));
        let search = if m.filter.is_empty() && !m.searching {
            "Filter by name or PID   Ctrl+F".to_owned()
        } else {
            format!("{}{}", m.filter, if m.searching { "│" } else { "" })
        };
        table = table.child(
            h_flex()
                .items_center()
                .gap(px(8.))
                .pb(px(8.))
                .child(button(t, "Tree", m.sort == 0).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|ws, _, _, cx| {
                        ws.performance.sort = 0;
                        cx.notify()
                    }),
                ))
                .child(
                    button(t, search, m.searching)
                        .max_w(px(300.))
                        .overflow_hidden()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|ws, _, _, cx| {
                                ws.performance.searching = true;
                                cx.notify();
                            }),
                        ),
                )
                .child(button(t, "Clear", false).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|ws, _, _, cx| {
                        ws.performance.filter.clear();
                        ws.performance.searching = false;
                        cx.notify();
                    }),
                )),
        );
        let narrow = self.last_viewport_w < 1060.;
        let cell = |d: Div, i: usize| {
            if i == 1 {
                d.flex_1().min_w_0()
            } else {
                d.w(px(match i {
                    2 => 64.,
                    3 | 4 => 91.,
                    5 => 65.,
                    _ => 75.,
                }))
                .flex_shrink_0()
                .text_right()
            }
        };
        let mut header = h_flex()
            .w_full()
            .px(px(10.))
            .h(px(32.))
            .gap(px(6.))
            .bg(t.bg_elevated)
            .items_center();
        for (i, k) in ["Name", "PID", "Resident", "Private", "CPU", "Uptime"]
            .iter()
            .enumerate()
        {
            let id = i + 1;
            if narrow && id == 6 {
                continue;
            }
            let suffix = if m.sort != id {
                ""
            } else if m.descending {
                " ↓"
            } else {
                " ↑"
            };
            header = header.child(
                cell(label(t, format!("{k}{suffix}")), id)
                    .cursor_pointer()
                    .hover(|v| v.text_color(t.text_primary))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |ws, _, _, cx| {
                            let m = &mut ws.performance;
                            m.descending = if m.sort == id { !m.descending } else { id >= 3 };
                            m.sort = id;
                            cx.notify();
                        }),
                    ),
            );
        }
        table = table.child(header);
        let list = process_rows(m, r);
        if list.is_empty() {
            return table.child(label(t, "No matching processes"));
        }
        for p in list {
            let prefix = if m.sort == 0 && p.level > 0 {
                format!("{}└  ", "    ".repeat(p.level.saturating_sub(1).min(6)))
            } else {
                String::new()
            };
            let name = if m.sort != 0 && p.level > 0 {
                format!("{}  ·  parent {}", p.name, p.parent.unwrap_or_default())
            } else {
                format!("{prefix}{}   ·   {}", p.name, p.status)
            };
            let mut line = h_flex()
                .w_full()
                .px(px(10.))
                .h(px(31.))
                .gap(px(6.))
                .items_center()
                .border_b_1()
                .border_color(t.border_hairline)
                .hover(|v| v.bg(t.bg_elevated))
                .child(cell(label(t, name).text_color(t.text_primary).truncate(), 1))
                .child(cell(label(t, p.pid.to_string()), 2))
                .child(cell(label(t, memory(p.memory)).text_color(t.text_primary), 3))
                .child(cell(label(t, bytes(p.private_ws)), 4))
                .child(cell(label(t, value(1, p.cpu)), 5));
            if !narrow {
                line = line.child(cell(label(t, duration(p.uptime)), 6))
            }
            table = table.child(line);
        }
        table.child(label(
            t,
            "Private shows resident pages owned by each process. Click a column to sort.",
        ))
    }

    pub(super) fn monitor_details(&self, r: &Reading, cx: &mut Context<Self>) -> Div {
        let m = &self.performance;
        let t = &self.theme;
        let main = &r.processes[0];
        let mut box_ = v_flex().w_full().flex_shrink_0().gap(px(14.));
        let note = |s: &str| label(t, s).text_size(px(11.5));
        let mut system = section(t, "System memory")
            .child(row(t, "Physical RAM", memory(r.physical)))
            .child(row(
                t,
                "In use",
                format!(
                    "{}   ·   {:.1}%",
                    memory(r.used),
                    100. * r.used as f64 / r.physical.max(1) as f64
                ),
            ))
            .child(row(t, "Available", memory(r.available)));
        system = system.child(
            div().w_full().h(px(5.)).rounded(px(3.)).bg(t.bg_elevated).child(
                div()
                    .h_full()
                    .bg(t.accent_emerald)
                    .rounded(px(3.))
                    .w(gpui::relative((r.used as f32 / r.physical.max(1) as f32).min(1.))),
            ),
        );
        match m.section {
            0 => {
                let mut by = section(t, "Memory by process group");
                let mut bar = h_flex().w_full().h(px(7.)).rounded(px(3.)).overflow_hidden();
                for (i, &(size, count)) in r.groups.iter().enumerate() {
                    let hue = [
                        t.accent_secondary,
                        t.accent_emerald,
                        t.syntax.property,
                        t.text_secondary,
                    ][i];
                    let ratio = size as f32 / r.total().max(1) as f32;
                    bar = bar.child(div().h_full().bg(hue).w(gpui::relative(ratio)));
                    by = by.child(
                        h_flex()
                            .items_center()
                            .gap(px(7.))
                            .child(div().size(px(7.)).bg(hue).rounded(px(2.)))
                            .child(row(
                                t,
                                format!("{} ({count})", GROUPS[i]),
                                format!("{}   ·   {:.1}%", memory(size), ratio * 100.),
                            )),
                    );
                }
                by = by.child(bar);
                let summary = if self.last_viewport_w < 1050. {
                    v_flex()
                } else {
                    h_flex()
                };
                let summary = summary.w_full().items_start().gap(px(14.));
                let summary = if self.last_viewport_w < 1050. {
                    summary.child(by).child(system)
                } else {
                    summary.child(by.flex_1()).child(system.flex_1())
                };
                box_=box_.child(summary)
                    .child(note("Working sets may count shared pages twice. A dash means the counter is unavailable. Sampling stops when this view loses focus."));
            }
            1 => {
                let mut info = section(t, "Nakroth process")
                    .child(row(t, "Working set", memory(main.memory)))
                    .child(row(t, "Private working set", bytes(main.private_ws)))
                    .child(row(
                        t,
                        "Shareable resident pages",
                        bytes(main.private_ws.map(|p| main.memory.saturating_sub(p))),
                    ))
                    .child(row(t, "Private bytes committed", bytes(main.commit)));
                if let (Some(first), Some(current)) = (m.history.front(), m.history.back()) {
                    if let (Some(a), Some(b)) = (first.committed, current.committed) {
                        info = info.child(row(
                            t,
                            format!(
                                "Private commit change over {} s",
                                current.at.saturating_duration_since(first.at).as_secs()
                            ),
                            format!("{:+.2} MiB", (b as f64 - a as f64) / MIB as f64),
                        ));
                    }
                }
                box_=box_.child(info.child(note("Committed memory includes nonresident pages. Growth alone does not establish a leak."))).child(system);
            }
            2 => return self.monitor_processes(r, cx),
            3 => {
                let mut list = section(t, "JavaScript extension host");
                if let Some(pid) = self.node_ext_host.as_ref().and_then(|h| h.process_id()) {
                    list = list.child(row(t, "Host", process_value(r, pid)));
                } else {
                    list = list.child(note("No active host sample"))
                }
                list=list.child(note("Extensions share a host. Activation times include module loading and initialization when reported by the runtime."));
                for ext in &self.vsix_runtime.installed_metas {
                    let key = ext.id.to_ascii_lowercase();
                    let status = if ext.js_disabled {
                        "Disabled".into()
                    } else if ext.main_js.is_none() {
                        "Native".into()
                    } else if m.activation_errors.contains(&key) {
                        "Activation failed".into()
                    } else if let Some(elapsed) = m.extension_ready.get(&key) {
                        format!("Active   ·   {} ms", elapsed.as_millis())
                    } else if self
                        .ext_activated_ids
                        .iter()
                        .any(|v| v.eq_ignore_ascii_case(&ext.id))
                    {
                        "Active".into()
                    } else {
                        "Inactive".into()
                    };
                    list = list.child(row(t, format!("{}  {}", ext.display_name, ext.version), status));
                }
                box_ = box_.child(list).child(row(
                    t,
                    "WebView2 processes",
                    format!("{}   ·   {}", r.groups[1].1, memory(r.groups[1].0)),
                ));
            }
            4 => {
                let mut list = section(t, "Agent workers");
                let workers = self.agent_metrics();
                if workers.is_empty() {
                    list = list.child(note("No active or warm agent workers"));
                }
                for (name, pid, idle, busy) in workers {
                    let state = if busy {
                        "Working".into()
                    } else {
                        format!("Idle {}s", idle / 1000)
                    };
                    list = list.child(row(t, format!("{name}   ·   {state}"), process_value(r, pid)));
                }
                box_ = box_.child(list).child(row(
                    t,
                    "Chat worker idle stop",
                    match self.settings.chat_idle_stop_mins {
                        0 => "Off".to_string(),
                        n => format!("{n} min"),
                    },
                ));
                let mut timings = section(t,"Recent CLI turns").child(note("Prep, launch and first reply are elapsed times from sending. Finalizing measures the wait after the completion signal."));
                if m.timings.is_empty() {timings=timings.child(note("No completed CLI turns in this window."));}
                for timing in m.timings.iter().rev() {timings=timings.child(label(t,timing.clone()));}
                box_=box_.child(timings);
            }
            5 => {
                let mut data = section(t, "Open documents");
                let mut total = 0usize;
                for tab in &self.open_tabs {
                    if let OpenDocumentKind::Code(ed) = &tab.kind {
                        let len = ed.buffer.len_bytes();
                        total += len;
                        data = data.child(row(
                            t,
                            tab.title.clone(),
                            format!(
                                "{} lines   ·   {} bytes   ·   {}",
                                ed.buffer.len_lines(),
                                len,
                                if len >= crate::v112_features::LARGE_FILE_GUARD_BYTES {
                                    "Large file guard"
                                } else {
                                    "Syntax enabled"
                                }
                            ),
                        ));
                    }
                }
                let atlas = agent_panel::idle::MascotRenderAtlas::global().decoded_bytes();
                let images = |frames: &[std::sync::Arc<gpui::RenderImage>]| {
                    frames
                        .iter()
                        .map(|img| {
                            (0..img.frame_count())
                                .map(|i| img.as_bytes(i).map_or(0, <[u8]>::len))
                                .sum::<usize>()
                        })
                        .sum::<usize>()
                };
                let ext = self.standalone_ext_detail.as_ref().map_or(0, |d| {
                    d.animated_frames.iter().map(|(_, frames)| images(frames)).sum()
                });
                box_=box_.child(section(t,"Measured buffer and pixel data").child(row(t,format!("{} open tabs · UTF-8 text",self.open_tabs.len()),memory(total as u64)))
                    .child(row(t,"Minimap textures",memory(self.minimap_cache_bytes() as u64))).child(row(t,"Mascot frames",memory(atlas as u64)))
                    .child(row(t,"Background frames",memory(images(&self.custom_bg_frames) as u64))).child(row(t,"Extension preview frames",memory(ext as u64)))
                    .child(note("Payload sizes exclude allocator overhead, undo history and driver allocations."))).child(data);
            }
            6 => {
                let mut frames = section(t, "Rendering and GPU")
                    .child(row(
                        t,
                        "Adapter from log",
                        r.renderer.clone().unwrap_or_else(|| "Unavailable".into()),
                    ))
                    .child(row(t, "Dedicated GPU memory", bytes(r.vram)))
                    .child(row(t, "Shared GPU memory", bytes(r.shared_gpu)));
                if let Some((avg, p95, p99)) = frame_stats(&m.frozen_frames) {
                    frames = frames
                        .child(row(t, "Mean redraw interval", format!("{avg:.2} ms")))
                        .child(row(t, "p95 / p99", format!("{p95:.1} / {p99:.1} ms")));
                }
                box_ = box_.child(frames.child(note(
                    "Idle windows redraw less often. Redraw intervals do not measure dropped frames.",
                )));
            }
            7 => {
                let mut list = section(t, "Language servers");
                for lsp in self.lsp_clients.values() {
                    let value = format!("{} open · {}", lsp.document_count(), process_value(r, lsp.process_id()));
                    list = list.child(row(t, lsp.binary_name(), value));
                }
                if self.lsp_clients.is_empty() {
                    list = list.child(note("No language server is running"))
                }
                for server in &self.discovered_lsp_servers {
                    let status = if self
                        .settings
                        .disabled_lsp_servers
                        .iter()
                        .any(|s| s == &server.binary_name)
                    {
                        "Disabled"
                    } else if server.resolved_path.is_some() {
                        "Available"
                    } else {
                        "Not found"
                    };
                    list = list.child(row(t, server.label.clone(), status));
                }
                box_ = box_.child(list);
            }
            8 => {
                let mut list = section(t, "Terminal sessions");
                let mut count = 0;
                let sessions = self
                    .interactive_pty
                    .iter()
                    .chain(self.split_interactive_pty.iter())
                    .chain(self.terminal_tabs.iter().filter_map(|t| t.pty.as_ref()))
                    .chain(self.fleet_task_ptys.values());
                for p in sessions {
                    count += 1;
                    let (cols, rows) = p.size();
                    let (history, limit) = p.history_usage();
                    let pid = p.process_id().unwrap_or(0);
                    let name = r
                        .processes
                        .iter()
                        .find(|v| v.pid == pid)
                        .map_or("Terminal", |v| v.name.as_str());
                    list = list
                        .child(row(
                            t,
                            format!("{count}. {name}   {cols}×{rows}"),
                            process_value(r, pid),
                        ))
                        .child(row(t, "Scrollback", format!("{history} / {limit} rows")));
                }
                if count == 0 {
                    list = list.child(note("No terminal sessions are open"))
                }
                box_ = box_.child(list);
            }
            9 => {
                let mut diagnostics = section(t, "Diagnostics")
                    .child(row(
                        t,
                        "Latest panic report",
                        r.last_crash.clone().unwrap_or_else(|| "None recorded".into()),
                    ))
                    .child(row(
                        t,
                        "Workspace problems",
                        format!(
                            "{} errors   ·   {} warnings",
                            self.status.error_count, self.status.warning_count
                        ),
                    ))
                    .child(row(
                        t,
                        "Recent host exits",
                        self.extension_crashes.len().to_string(),
                    ));
                let trend = memory_trend(&m.history);
                diagnostics = diagnostics.child(row(t, "Private memory trend", trend));
                for event in m.failures.iter().rev() {
                    diagnostics = diagnostics.child(label(t, event.clone()));
                }
                box_=box_.child(diagnostics).child(note("Export contains numeric counters only. Prompts, paths, API keys and command lines are excluded."));
            }
            _ => return self.optimization_controls(cx),
        }
        box_
    }
}

#[test]
fn percentiles_measure_redraw_intervals() {
    assert_eq!(
        frame_stats(&(1..=100).map(|i| i as f32).collect()),
        Some((50.5, 95., 99.))
    );
    assert!(frame_stats(&VecDeque::new()).is_none());
}

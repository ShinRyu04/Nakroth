//! Koma-grade Usage & Analytics Dashboard (matching Koma Analytics reference):
//! - Left Sidebar (`USAGE`): `all | session` toggle, `LAST 7 DAYS` total cost + tokens + 7-day bar chart + `TOP MODELS`
//! - Main `Analytics` Center Tab: filter bar (`All sessions | Current session`, `Today | 7d | 30d | Year`, `Cost | Tokens`),
//!   6 KPI cards (`COST`, `CALLS`, `INPUT TOKENS`, `CACHED TOKENS`, `OUTPUT TOKENS`, `CACHE RATE`),
//!   native GPUI `PathBuilder` area line chart (`COST OVER TIME` / `TOKENS OVER TIME`),
//!   `MAIN VS SUB-AGENT` split progress cards, and `MODELS` breakdown table.

use crate::NakrothRootWindow;
use chrono::{Datelike, TimeZone, Utc};
use gpui::{canvas, div, point, prelude::*, px, svg, Context, Div, MouseButton, PathBuilder, Rgba};
use std::collections::HashMap;
use storage::UsageEventRow;
use ui::{h_flex, v_flex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalyticsRange {
    Today,
    Days7,
    Days30,
    Year,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalyticsMetric {
    Cost,
    Tokens,
}

fn fmt_tokens(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

fn fmt_cost(c: f64) -> String {
    if c >= 10.0 {
        format!("${c:.2}")
    } else if c >= 1.0 {
        format!("${c:.3}")
    } else {
        format!("${c:.4}")
    }
}

fn filtered_events<'a>(
    ws: &'a NakrothRootWindow,
    current_session_only: bool,
    range: AnalyticsRange,
) -> Vec<&'a UsageEventRow> {
    let now = Utc::now().timestamp();
    let cutoff = match range {
        AnalyticsRange::Today => now - 86_400,
        AnalyticsRange::Days7 => now - 7 * 86_400,
        AnalyticsRange::Days30 => now - 30 * 86_400,
        AnalyticsRange::Year => now - 365 * 86_400,
    };
    let cur_sid = ws.current_thread().id.as_str();
    ws.usage_events
        .iter()
        .filter(|e| e.epoch_secs >= cutoff && (!current_session_only || e.session_id == cur_sid))
        .collect()
}

/// Left Sidebar `USAGE` panel (matches Koma left sidebar in Analytics view).
pub fn render_usage_sidebar(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let only_session = ws.analytics_current_session_only;

    let events = filtered_events(ws, only_session, AnalyticsRange::Days7);
    let total_cost: f64 = events.iter().map(|e| e.cost_usd).sum();
    let total_in: u64 = events.iter().map(|e| e.input_tokens).sum();
    let total_cached: u64 = events.iter().map(|e| e.cached_tokens).sum();
    let total_out: u64 = events.iter().map(|e| e.output_tokens).sum();

    // 7 daily buckets (Mon..Sun ending today)
    let now = Utc::now();
    let mut day_costs = [0.0f64; 7];
    let mut day_labels = ["M", "T", "W", "T", "F", "S", "S"];
    for i in 0..7 {
        let dt = now - chrono::Duration::days((6 - i) as i64);
        day_labels[i] = match dt.weekday() {
            chrono::Weekday::Mon => "M",
            chrono::Weekday::Tue => "T",
            chrono::Weekday::Wed => "W",
            chrono::Weekday::Thu => "T",
            chrono::Weekday::Fri => "F",
            chrono::Weekday::Sat => "S",
            chrono::Weekday::Sun => "S",
        };
    }
    let now_ts = now.timestamp();
    for ev in &events {
        let days_ago = ((now_ts - ev.epoch_secs).max(0) / 86_400) as usize;
        if days_ago < 7 {
            day_costs[6 - days_ago] += ev.cost_usd.max(0.0001);
        }
    }
    let max_day = day_costs
        .iter()
        .copied()
        .fold(0.0001f64, f64::max);

    let mut bars = h_flex()
        .w_full()
        .h(px(64.0))
        .gap(px(5.0))
        .items_end()
        .pt(px(6.0));
    for i in 0..7 {
        let ratio = (day_costs[i] / max_day).clamp(0.0, 1.0) as f32;
        let h_px = if day_costs[i] > 0.0 {
            (ratio * 44.0).max(5.0)
        } else {
            3.0
        };
        let is_today = i == 6;
        bars = bars.child(
            v_flex()
                .flex_1()
                .items_center()
                .justify_end()
                .gap(px(4.0))
                .child(
                    div()
                        .w_full()
                        .h(px(h_px))
                        .rounded_t(px(3.0))
                        .bg(if is_today {
                            palette.primary
                        } else if day_costs[i] > 0.0 {
                            t.text_muted
                        } else {
                            t.bg_elevated
                        }),
                )
                .child(
                    div()
                        .text_size(px(9.5))
                        .text_color(if is_today {
                            t.text_primary
                        } else {
                            t.text_muted
                        })
                        .child(day_labels[i]),
                ),
        );
    }

    let mut by_model: HashMap<String, f64> = HashMap::new();
    for ev in &events {
        *by_model.entry(ev.model.clone()).or_insert(0.0) += ev.cost_usd;
    }
    let mut top_models: Vec<(String, f64)> = by_model.into_iter().collect();
    top_models.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    let mut top_list = v_flex().w_full().gap(px(6.0));
    if top_models.is_empty() {
        top_list = top_list.child(
            div()
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(i18n::tr("No model calls recorded yet. Send a chat message to track live usage.")),
        );
    } else {
        for (model, cost) in top_models.into_iter().take(6) {
            top_list = top_list.child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(11.5))
                            .text_color(t.text_secondary)
                            .child(model),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_primary)
                            .flex_shrink_0()
                            .child(fmt_cost(cost)),
                    ),
            );
        }
    }

    v_flex()
        .w_full()
        .p(px(12.0))
        .gap(px(14.0))
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(
                    h_flex()
                        .p(px(2.0))
                        .gap(px(2.0))
                        .rounded(px(5.0))
                        .bg(t.bg_void)
                        .border_1()
                        .border_color(t.border_hairline)
                        .child(
                            div()
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(if !only_session {
                                    t.bg_elevated
                                } else {
                                    Rgba { a: 0.0, ..t.bg_void }
                                })
                                .cursor_pointer()
                                .text_size(px(10.5))
                                .text_color(if !only_session {
                                    t.text_primary
                                } else {
                                    t.text_muted
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.analytics_current_session_only = false;
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("all")),
                        )
                        .child(
                            div()
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(if only_session {
                                    t.bg_elevated
                                } else {
                                    Rgba { a: 0.0, ..t.bg_void }
                                })
                                .cursor_pointer()
                                .text_size(px(10.5))
                                .text_color(if only_session {
                                    t.text_primary
                                } else {
                                    t.text_muted
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev, _win, cx| {
                                        this.analytics_current_session_only = true;
                                        cx.notify();
                                    }),
                                )
                                .child(i18n::tr("session")),
                        ),
                )
                .child(
                    div()
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_elevated))
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.reload_usage_events();
                                cx.notify();
                            }),
                        )
                        .child("↻"),
                ),
        )
        .child(
            v_flex()
                .w_full()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(t.text_muted)
                        .child(i18n::tr("LAST 7 DAYS")),
                )
                .child(
                    div()
                        .text_size(px(22.0))
                        .text_color(t.text_primary)
                        .child(fmt_cost(total_cost)),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .child(format!(
                            "↑ {} · cached {} · ↓ {}",
                            fmt_tokens(total_in),
                            fmt_tokens(total_cached),
                            fmt_tokens(total_out)
                        )),
                )
                .child(bars),
        )
        .child(div().h(px(1.0)).w_full().bg(t.border_hairline))
        .child(
            v_flex()
                .w_full()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(t.text_muted)
                        .child(i18n::tr("TOP MODELS")),
                )
                .child(top_list),
        )
        .child(
            div()
                .mt(px(4.0))
                .h(px(30.0))
                .w_full()
                .rounded(px(6.0))
                .bg(t.bg_elevated)
                .border_1()
                .border_color(t.border_subtle)
                .cursor_pointer()
                .hover(|s| s.border_color(palette.primary))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(11.5))
                .text_color(t.text_primary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev, _win, cx| {
                        this.open_analytics_tab();
                        cx.notify();
                    }),
                )
                .child(i18n::tr("Open Full Analytics Dashboard")),
        )
}

/// Full Center `Analytics` Dashboard Tab (1:1 Koma Analytics layout).
pub fn render_analytics_dashboard(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let only_session = ws.analytics_current_session_only;
    let range = ws.analytics_range;
    let metric = ws.analytics_metric;

    let events = filtered_events(ws, only_session, range);
    let total_cost: f64 = events.iter().map(|e| e.cost_usd).sum();
    let total_calls = events.len();
    let total_in: u64 = events.iter().map(|e| e.input_tokens).sum();
    let total_cached: u64 = events.iter().map(|e| e.cached_tokens).sum();
    let total_out: u64 = events.iter().map(|e| e.output_tokens).sum();
    let cache_rate = if total_in > 0 {
        (total_cached as f64 / total_in as f64 * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    // Main vs Sub-agent split
    let mut main_cost = 0.0f64;
    let mut main_calls = 0usize;
    let mut sub_cost = 0.0f64;
    let mut sub_calls = 0usize;
    for ev in &events {
        if ev.is_subagent {
            sub_cost += ev.cost_usd;
            sub_calls += 1;
        } else {
            main_cost += ev.cost_usd;
            main_calls += 1;
        }
    }
    let main_pct = if total_cost > 0.0 {
        (main_cost / total_cost * 100.0).round() as u32
    } else if total_calls > 0 {
        (main_calls * 100 / total_calls) as u32
    } else {
        100
    };
    let sub_pct = 100u32.saturating_sub(main_pct);

    // Time-series buckets (14 buckets across chosen range)
    let bucket_count = 14usize;
    let now_ts = Utc::now().timestamp();
    let span_secs = match range {
        AnalyticsRange::Today => 86_400i64,
        AnalyticsRange::Days7 => 7 * 86_400,
        AnalyticsRange::Days30 => 30 * 86_400,
        AnalyticsRange::Year => 365 * 86_400,
    };
    let start_ts = now_ts - span_secs;
    let mut series = vec![0.0f64; bucket_count];
    for ev in &events {
        let rel = (ev.epoch_secs - start_ts).clamp(0, span_secs.saturating_sub(1));
        let idx = ((rel as f64 / span_secs as f64) * bucket_count as f64) as usize;
        let idx = idx.min(bucket_count - 1);
        series[idx] += match metric {
            AnalyticsMetric::Cost => ev.cost_usd,
            AnalyticsMetric::Tokens => (ev.input_tokens + ev.output_tokens) as f64,
        };
    }
    let max_series = series.iter().copied().fold(0.0001f64, f64::max);
    let chart_points: Vec<f32> = series.iter().map(|v| (*v / max_series) as f32).collect();
    let line_col = palette.primary;
    let fill_col = Rgba {
        a: 0.16,
        ..palette.primary
    };
    let grid_col = t.border_hairline;

    let area_chart = canvas(
        move |_b, _w, _c| (),
        move |bounds, (), window, _cx| {
            let ox: f32 = bounds.origin.x.into();
            let oy: f32 = bounds.origin.y.into();
            let bw: f32 = bounds.size.width.into();
            let bh: f32 = bounds.size.height.into();
            if bw < 20.0 || bh < 20.0 || chart_points.is_empty() {
                return;
            }
            let pad_x = 12.0;
            let pad_y = 14.0;
            let usable_w = (bw - pad_x * 2.0).max(10.0);
            let usable_h = (bh - pad_y * 2.0).max(10.0);

            // Subtle horizontal guide lines
            for step in 0..=3 {
                let y = oy + pad_y + usable_h * (step as f32 / 3.0);
                let mut g = PathBuilder::stroke(px(1.0));
                g.move_to(point(px(ox + pad_x), px(y)));
                g.line_to(point(px(ox + bw - pad_x), px(y)));
                if let Ok(p) = g.build() {
                    window.paint_path(p, grid_col);
                }
            }

            let n = chart_points.len();
            let pts: Vec<(f32, f32)> = chart_points
                .iter()
                .enumerate()
                .map(|(i, &norm)| {
                    let x = ox + pad_x + usable_w * (i as f32 / (n.saturating_sub(1).max(1)) as f32);
                    let y = oy + pad_y + usable_h * (1.0 - norm.clamp(0.0, 1.0));
                    (x, y)
                })
                .collect();

            // Filled area under curve
            if pts.len() >= 2 {
                let mut area = PathBuilder::fill();
                area.move_to(point(px(pts[0].0), px(oy + pad_y + usable_h)));
                for &(x, y) in &pts {
                    area.line_to(point(px(x), px(y)));
                }
                area.line_to(point(px(pts[pts.len() - 1].0), px(oy + pad_y + usable_h)));
                area.close();
                if let Ok(p) = area.build() {
                    window.paint_path(p, fill_col);
                }

                // Stroke line
                let mut stroke = PathBuilder::stroke(px(2.0));
                stroke.move_to(point(px(pts[0].0), px(pts[0].1)));
                for &(x, y) in pts.iter().skip(1) {
                    stroke.line_to(point(px(x), px(y)));
                }
                if let Ok(p) = stroke.build() {
                    window.paint_path(p, line_col);
                }
            }

            // Data dots
            for &(x, y) in &pts {
                let mut dot = PathBuilder::fill();
                let r = 2.6f32;
                dot.move_to(point(px(x - r), px(y - r)));
                dot.line_to(point(px(x + r), px(y - r)));
                dot.line_to(point(px(x + r), px(y + r)));
                dot.line_to(point(px(x - r), px(y + r)));
                dot.close();
                if let Ok(p) = dot.build() {
                    window.paint_path(p, line_col);
                }
            }
        },
    )
    .w_full()
    .h(px(160.0));

    let date_lbl = |frac: f64| -> String {
        let ts = start_ts + ((span_secs as f64) * frac) as i64;
        Utc.timestamp_opt(ts, 0)
            .single()
            .map(|dt| {
                if range == AnalyticsRange::Today {
                    dt.format("%H:%M").to_string()
                } else {
                    dt.format("%b %d").to_string()
                }
            })
            .unwrap_or_default()
    };

    // Per-model breakdown table
    #[derive(Default)]
    struct ModelAgg {
        cost: f64,
        calls: usize,
        input: u64,
        cached: u64,
        output: u64,
    }
    let mut agg_map: HashMap<String, ModelAgg> = HashMap::new();
    for ev in &events {
        let e = agg_map.entry(ev.model.clone()).or_default();
        e.cost += ev.cost_usd;
        e.calls += 1;
        e.input += ev.input_tokens;
        e.cached += ev.cached_tokens;
        e.output += ev.output_tokens;
    }
    let mut model_rows: Vec<(String, ModelAgg)> = agg_map.into_iter().collect();
    model_rows.sort_by(|a, b| {
        b.1.cost
            .partial_cmp(&a.1.cost)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.1.calls.cmp(&a.1.calls))
    });

    let pill_btn = |active: bool, label: &'static str| {
        div()
            .h(px(26.0))
            .px(px(10.0))
            .rounded(px(5.0))
            .bg(if active { palette.subtle_bg } else { Rgba { a: 0.0, ..t.bg_panel } })
            .border_1()
            .border_color(if active { palette.primary } else { Rgba { a: 0.0, ..t.bg_panel } })
            .cursor_pointer()
            .flex()
            .items_center()
            .text_size(px(11.5))
            .text_color(if active { palette.primary } else { t.text_secondary })
            .child(label)
    };

    let kpi_card = |label: &'static str, value: String| {
        v_flex()
            .flex_1()
            .min_w(px(110.0))
            .p(px(14.0))
            .gap(px(6.0))
            .rounded(px(8.0))
            .bg(t.bg_panel)
            .border_1()
            .border_color(t.border_hairline)
            .child(div().text_size(px(10.0)).text_color(t.text_muted).child(label))
            .child(div().text_size(px(20.0)).text_color(t.text_primary).child(value))
    };

    let mut table_body = v_flex().w_full().gap(px(4.0));
    if model_rows.is_empty() {
        table_body = table_body.child(
            div()
                .py(px(12.0))
                .text_size(px(12.0))
                .text_color(t.text_muted)
                .child(i18n::tr("No usage recorded in this period yet. Run any AI Chat, BYOK, or Fleet agent turn to see live metrics.")),
        );
    } else {
        for (model, st) in model_rows {
            table_body = table_body.child(
                h_flex()
                    .w_full()
                    .h(px(32.0))
                    .px(px(10.0))
                    .rounded(px(5.0))
                    .bg(t.bg_elevated)
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(12.0))
                            .text_color(t.text_primary)
                            .child(model),
                    )
                    .child(div().w(px(90.0)).text_size(px(12.0)).text_color(t.text_primary).child(fmt_cost(st.cost)))
                    .child(div().w(px(70.0)).text_size(px(12.0)).text_color(t.text_secondary).child(st.calls.to_string()))
                    .child(div().w(px(86.0)).text_size(px(12.0)).text_color(t.text_secondary).child(fmt_tokens(st.input)))
                    .child(div().w(px(86.0)).text_size(px(12.0)).text_color(t.accent_emerald).child(fmt_tokens(st.cached)))
                    .child(div().w(px(86.0)).text_size(px(12.0)).text_color(t.text_secondary).child(fmt_tokens(st.output))),
            );
        }
    }

    div()
        .flex_1()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .bg(t.bg_editor)
        .child(
            div()
                .id("analytics-dashboard-scroll")
                .size_full()
                .min_h_0()
                .overflow_y_scroll()
                .child(
            v_flex()
                .w_full()
                .min_w_0()
                .p(px(24.0))
                .pb(px(56.0))
                .gap(px(16.0))
                .child(
                    // Header + Filters
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .flex_wrap()
                        .gap(px(10.0))
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(
                                    svg()
                                        .path("fluxicon/bar-chart-2.svg")
                                        .size(px(16.0))
                                        .text_color(palette.primary),
                                )
                                .child(
                                    div()
                                        .text_size(px(16.0))
                                        .text_color(t.text_primary)
                                        .child(i18n::tr("Analytics")),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .flex_wrap()
                                .items_center()
                                .child(
                                    h_flex()
                                        .p(px(2.0))
                                        .rounded(px(6.0))
                                        .bg(t.bg_panel)
                                        .border_1()
                                        .border_color(t.border_hairline)
                                        .child(pill_btn(!only_session, "All sessions").on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.analytics_current_session_only = false;
                                                cx.notify();
                                            }),
                                        ))
                                        .child(pill_btn(only_session, "Current session").on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.analytics_current_session_only = true;
                                                cx.notify();
                                            }),
                                        )),
                                )
                                .child(
                                    h_flex()
                                        .p(px(2.0))
                                        .rounded(px(6.0))
                                        .bg(t.bg_panel)
                                        .border_1()
                                        .border_color(t.border_hairline)
                                        .child(pill_btn(range == AnalyticsRange::Today, "Today").on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.analytics_range = AnalyticsRange::Today;
                                                cx.notify();
                                            }),
                                        ))
                                        .child(pill_btn(range == AnalyticsRange::Days7, "7d").on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.analytics_range = AnalyticsRange::Days7;
                                                cx.notify();
                                            }),
                                        ))
                                        .child(pill_btn(range == AnalyticsRange::Days30, "30d").on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.analytics_range = AnalyticsRange::Days30;
                                                cx.notify();
                                            }),
                                        ))
                                        .child(pill_btn(range == AnalyticsRange::Year, "Year").on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.analytics_range = AnalyticsRange::Year;
                                                cx.notify();
                                            }),
                                        )),
                                )
                                .child(
                                    h_flex()
                                        .p(px(2.0))
                                        .rounded(px(6.0))
                                        .bg(t.bg_panel)
                                        .border_1()
                                        .border_color(t.border_hairline)
                                        .child(pill_btn(metric == AnalyticsMetric::Cost, "Cost").on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.analytics_metric = AnalyticsMetric::Cost;
                                                cx.notify();
                                            }),
                                        ))
                                        .child(pill_btn(metric == AnalyticsMetric::Tokens, "Tokens").on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.analytics_metric = AnalyticsMetric::Tokens;
                                                cx.notify();
                                            }),
                                        )),
                                )
                                .child(
                                    div()
                                        .size(px(28.0))
                                        .rounded(px(6.0))
                                        .bg(t.bg_panel)
                                        .border_1()
                                        .border_color(t.border_hairline)
                                        .cursor_pointer()
                                        .hover(|s| s.border_color(palette.primary))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(12.0))
                                        .text_color(t.text_secondary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                this.reload_usage_events();
                                                cx.notify();
                                            }),
                                        )
                                        .child("↻"),
                                ),
                        ),
                )
                .child(
                    // 6 KPI Cards Row
                    h_flex()
                        .w_full()
                        .gap(px(10.0))
                        .flex_wrap()
                        .child(kpi_card("COST", fmt_cost(total_cost)))
                        .child(kpi_card("CALLS", total_calls.to_string()))
                        .child(kpi_card("INPUT TOKENS", fmt_tokens(total_in)))
                        .child(kpi_card("CACHED TOKENS", fmt_tokens(total_cached)))
                        .child(kpi_card("OUTPUT TOKENS", fmt_tokens(total_out)))
                        .child(kpi_card("CACHE RATE", format!("{cache_rate:.1}%"))),
                )
                .child(
                    // Area Line Chart Card
                    v_flex()
                        .w_full()
                        .p(px(16.0))
                        .rounded(px(8.0))
                        .bg(t.bg_panel)
                        .border_1()
                        .border_color(t.border_hairline)
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(if metric == AnalyticsMetric::Cost {
                                    "COST OVER TIME"
                                } else {
                                    "TOKENS OVER TIME"
                                }),
                        )
                        .child(area_chart)
                        .child(
                            h_flex()
                                .w_full()
                                .justify_between()
                                .px(px(8.0))
                                .child(div().text_size(px(10.5)).text_color(t.text_muted).child(date_lbl(0.0)))
                                .child(div().text_size(px(10.5)).text_color(t.text_muted).child(date_lbl(0.33)))
                                .child(div().text_size(px(10.5)).text_color(t.text_muted).child(date_lbl(0.66)))
                                .child(div().text_size(px(10.5)).text_color(t.text_muted).child(date_lbl(1.0))),
                        ),
                )
                .child(
                    // MAIN VS SUB-AGENT Split Card
                    v_flex()
                        .w_full()
                        .p(px(16.0))
                        .rounded(px(8.0))
                        .bg(t.bg_panel)
                        .border_1()
                        .border_color(t.border_hairline)
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_muted)
                                .child(i18n::tr("MAIN VS SUB-AGENT")),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .gap(px(12.0))
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .p(px(14.0))
                                        .gap(px(6.0))
                                        .rounded(px(7.0))
                                        .bg(t.bg_editor)
                                        .border_1()
                                        .border_color(t.border_hairline)
                                        .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(i18n::tr("Main")))
                                        .child(div().text_size(px(18.0)).text_color(t.text_primary).child(fmt_cost(main_cost)))
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(t.text_muted)
                                                .child(format!("{main_calls} calls · {main_pct}% of cost")),
                                        )
                                        .child(
                                            div()
                                                .w_full()
                                                .h(px(4.0))
                                                .rounded(px(2.0))
                                                .bg(t.bg_elevated)
                                                .child(
                                                    div()
                                                        .h_full()
                                                        .w(gpui::relative(main_pct as f32 / 100.0))
                                                        .rounded(px(2.0))
                                                        .bg(palette.primary),
                                                ),
                                        ),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .p(px(14.0))
                                        .gap(px(6.0))
                                        .rounded(px(7.0))
                                        .bg(t.bg_editor)
                                        .border_1()
                                        .border_color(t.border_hairline)
                                        .child(div().text_size(px(11.5)).text_color(t.text_secondary).child(i18n::tr("Sub-agents")))
                                        .child(div().text_size(px(18.0)).text_color(t.text_primary).child(fmt_cost(sub_cost)))
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(t.text_muted)
                                                .child(format!("{sub_calls} calls · {sub_pct}% of cost")),
                                        )
                                        .child(
                                            div()
                                                .w_full()
                                                .h(px(4.0))
                                                .rounded(px(2.0))
                                                .bg(t.bg_elevated)
                                                .child(
                                                    div()
                                                        .h_full()
                                                        .w(gpui::relative(sub_pct as f32 / 100.0))
                                                        .rounded(px(2.0))
                                                        .bg(t.accent_secondary),
                                                ),
                                        ),
                                ),
                        ),
                )
                .child(
                    // MODELS Breakdown Table
                    v_flex()
                        .w_full()
                        .p(px(16.0))
                        .rounded(px(8.0))
                        .bg(t.bg_panel)
                        .border_1()
                        .border_color(t.border_hairline)
                        .gap(px(8.0))
                        .child(div().text_size(px(10.5)).text_color(t.text_muted).child(i18n::tr("MODELS")))
                        .child(
                            h_flex()
                                .w_full()
                                .px(px(10.0))
                                .py(px(4.0))
                                .child(div().flex_1().text_size(px(10.0)).text_color(t.text_muted).child(i18n::tr("MODEL")))
                                .child(div().w(px(90.0)).text_size(px(10.0)).text_color(t.text_muted).child(i18n::tr("COST")))
                                .child(div().w(px(70.0)).text_size(px(10.0)).text_color(t.text_muted).child(i18n::tr("CALLS")))
                                .child(div().w(px(86.0)).text_size(px(10.0)).text_color(t.text_muted).child(i18n::tr("IN")))
                                .child(div().w(px(86.0)).text_size(px(10.0)).text_color(t.text_muted).child(i18n::tr("CACHED")))
                                .child(div().w(px(86.0)).text_size(px(10.0)).text_color(t.text_muted).child(i18n::tr("OUT"))),
                        )
                        .child(table_body),
                ),
        ),
    )
}

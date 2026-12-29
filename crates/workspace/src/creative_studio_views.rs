//! Nakroth v1.1.4 Creative Studio Views (100% Pure Rust GPUI, Zero-Blue Chrome):
//! - Vector / UI Pro Studio (8-point resize handles, Bezier/shapes, layers, SVG export)
//! - Raster Multi-Layer Image Studio (Brush/Eraser/Fill/Eyedropper, blend modes, filters, PNG export)
//! - 3D Viewport & UV Texture Paint Studio (Orbit camera, Shaded/Wireframe/Textured, G/R/S, OBJ/glTF/Blender)
//! - Procedural Material Node Graph Studio (Live 2D Tile + Live 3D PBR Sphere + WGSL/GLSL compiler)

use crate::NakrothRootWindow;
use gpui::{
    bounds, canvas, div, fill, point, prelude::*, px, rgba, size, Bounds, Context, Div,
    MouseButton, Pixels, Rgba,
};
use studio_canvas::material_nodes::MaterialNodeKind;
use studio_canvas::raster_engine::{BlendMode, RasterTool};
use studio_canvas::scene3d_engine::{Primitive3DKind, RenderShading3D, TransformMode3D};
use studio_canvas::vector_engine::VectorShapeKind;
use ui::{h_flex, v_flex};

fn rgb_to_rgba(rgb: [u8; 3], a: f32) -> Rgba {
    Rgba {
        r: rgb[0] as f32 / 255.0,
        g: rgb[1] as f32 / 255.0,
        b: rgb[2] as f32 / 255.0,
        a,
    }
}

fn hex_to_rgba(hex: &str, alpha: f32) -> Rgba {
    let h = hex.trim_start_matches('#');
    if h.len() >= 6 {
        let r = u8::from_str_radix(&h[0..2], 16).unwrap_or(225);
        let g = u8::from_str_radix(&h[2..4], 16).unwrap_or(29);
        let b = u8::from_str_radix(&h[4..6], 16).unwrap_or(72);
        return rgb_to_rgba([r, g, b], alpha);
    }
    rgba(0xe11d48ff)
}

fn paint_line_quads(
    window: &mut gpui::Window,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    thickness: f32,
    col: Rgba,
) {
    let dx = bx - ax;
    let dy = by - ay;
    let len = (dx * dx + dy * dy).sqrt();
    let steps = (len / 2.2).ceil().clamp(1.0, 140.0) as usize;
    for i in 0..=steps {
        let u = i as f32 / steps as f32;
        let x = ax + dx * u;
        let y = ay + dy * u;
        window.paint_quad(fill(
            bounds(point(px(x), px(y)), size(px(thickness), px(thickness))),
            col,
        ));
    }
}

/// Renders a crisp RGBA pixel buffer onto a GPUI canvas scaled cleanly to fit `area`.
fn render_rgba_buffer_canvas(buf: Vec<u8>, w: u32, h: u32) -> gpui::Canvas<()> {
    canvas(
        move |_b, _w, _cx| (),
        move |area: Bounds<Pixels>, _, window, _cx| {
            let x0: f32 = area.origin.x.into();
            let y0: f32 = area.origin.y.into();
            let aw: f32 = area.size.width.into();
            let ah: f32 = area.size.height.into();
            let cw = aw / w.max(1) as f32;
            let ch = ah / h.max(1) as f32;
            for py in 0..h {
                for px_i in 0..w {
                    let idx = ((py * w + px_i) * 4) as usize;
                    if idx + 4 > buf.len() || buf[idx + 3] == 0 {
                        continue;
                    }
                    let col = rgb_to_rgba(
                        [buf[idx], buf[idx + 1], buf[idx + 2]],
                        buf[idx + 3] as f32 / 255.0,
                    );
                    window.paint_quad(fill(
                        bounds(
                            point(px(x0 + px_i as f32 * cw), px(y0 + py as f32 * ch)),
                            size(px(cw.ceil() + 0.5), px(ch.ceil() + 0.5)),
                        ),
                        col,
                    ));
                }
            }
        },
    )
}

// ============================================================================
// 1. VECTOR ILLUSTRATION & 8-POINT RESIZE STUDIO (VectorCraft + FigCraft)
// ============================================================================

pub fn render_vector_art_studio(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let doc = &ws.studio_vector_doc;
    let selected_id = doc.selected_ids.first().cloned();

    let shape_btn = |kind: VectorShapeKind, lbl: &'static str, cx: &mut Context<NakrothRootWindow>| {
        div()
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(5.0))
            .bg(t.bg_elevated)
            .border_1()
            .border_color(t.border_subtle)
            .cursor_pointer()
            .hover(|s| s.border_color(palette.primary))
            .text_size(px(11.0))
            .text_color(t.text_primary)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    this.studio_vector_doc.add_shape(kind);
                    cx.notify();
                }),
            )
            .child(lbl)
    };

    let toolbar = h_flex()
        .h(px(36.0))
        .w_full()
        .px(px(12.0))
        .justify_between()
        .items_center()
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .gap(px(5.0))
                .items_center()
                .child(shape_btn(VectorShapeKind::Frame, "+ Frame", cx))
                .child(shape_btn(VectorShapeKind::Rect, "+ Rect", cx))
                .child(shape_btn(VectorShapeKind::Ellipse, "+ Ellipse", cx))
                .child(shape_btn(VectorShapeKind::Polygon, "+ Hex", cx))
                .child(shape_btn(VectorShapeKind::Star, "+ Star", cx))
                .child(shape_btn(VectorShapeKind::BezierPath, "+ Bezier", cx))
                .child(shape_btn(VectorShapeKind::Text, "+ Text", cx)),
        )
        .child(
            h_flex()
                .gap(px(6.0))
                .items_center()
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_subtle)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.studio_vector_doc.undo();
                                cx.notify();
                            }),
                        )
                        .child("Undo"),
                )
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_subtle)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                let out = std::path::PathBuf::from(&this.project_path)
                                    .join(".nakroth")
                                    .join("studio-vector.svg");
                                match this.studio_vector_doc.export_svg_file(&out) {
                                    Ok(()) => {
                                        this.settings_status_toast =
                                            format!("Exported SVG -> {}", out.display());
                                    }
                                    Err(e) => this.settings_status_toast = format!("SVG export error: {e}"),
                                }
                                cx.notify();
                            }),
                        )
                        .child("Export .svg"),
                )
                .child(
                    div()
                        .px(px(9.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(palette.primary)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_on_accent)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                let prompt = this.studio_vector_doc.to_ai_prompt();
                                this.docks.right_visible = true;
                                this.current_thread_mut().draft_input = prompt;
                                this.input_target = crate::InputTarget::AiComposer;
                                cx.notify();
                            }),
                        )
                        .child("Send @studio:vector → AI"),
                ),
        );

    // Interactive Vector Artboard with 8-point resize handles on selected shape
    let mut artboard = div()
        .relative()
        .w(px(doc.canvas_w * doc.zoom))
        .h(px(doc.canvas_h * doc.zoom))
        .bg(rgba(0x0c0c10ff))
        .border_1()
        .border_color(t.border_subtle)
        .rounded(px(8.0))
        .overflow_hidden();

    for layer in &doc.layers {
        if !layer.visible {
            continue;
        }
        let lid = layer.id.clone();
        let is_sel = doc.selected_ids.iter().any(|s| s == &layer.id);
        let fill_col = hex_to_rgba(&layer.fill_hex, layer.opacity);
        let stroke_col = hex_to_rgba(&layer.stroke_hex, 1.0);
        let z = doc.zoom;
        let radius = match layer.kind {
            VectorShapeKind::Ellipse => (layer.w.min(layer.h) * 0.5) * z,
            _ => layer.corner_radius * z,
        };

        let mut shape_el = div()
            .absolute()
            .left(px(layer.x * z))
            .top(px(layer.y * z))
            .w(px(layer.w * z))
            .h(px(layer.h * z))
            .rounded(px(radius))
            .border_1()
            .border_color(if is_sel { palette.primary } else { stroke_col })
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &gpui::MouseDownEvent, _win, cx| {
                    cx.stop_propagation();
                    if ev.modifiers.shift {
                        if !this.studio_vector_doc.selected_ids.iter().any(|s| s == &lid) {
                            this.studio_vector_doc.selected_ids.push(lid.clone());
                        }
                    } else {
                        this.studio_vector_doc.selected_ids = vec![lid.clone()];
                    }
                    cx.notify();
                }),
            );

        if layer.kind == VectorShapeKind::Text {
            shape_el = shape_el
                .text_size(px(14.0 * z))
                .text_color(fill_col)
                .child(layer.text.clone());
        } else if matches!(layer.kind, VectorShapeKind::BezierPath | VectorShapeKind::Line) {
            let pts = layer.points.clone();
            let sw = layer.stroke_width.max(2.0);
            let bez = canvas(
                move |_b, _w, _cx| (),
                move |area: Bounds<Pixels>, _, window, _cx| {
                    let x0: f32 = area.origin.x.into();
                    let y0: f32 = area.origin.y.into();
                    let w: f32 = area.size.width.into();
                    let h: f32 = area.size.height.into();
                    for win_pts in pts.windows(2) {
                        paint_line_quads(
                            window,
                            x0 + win_pts[0].0 * w,
                            y0 + win_pts[0].1 * h,
                            x0 + win_pts[1].0 * w,
                            y0 + win_pts[1].1 * h,
                            sw,
                            stroke_col,
                        );
                    }
                },
            )
            .size_full();
            shape_el = shape_el.child(bez);
        } else {
            shape_el = shape_el.bg(fill_col).child(
                div()
                    .text_size(px(10.0))
                    .text_color(rgba(0xffffffcc))
                    .child(match layer.kind {
                        VectorShapeKind::Star => "★",
                        VectorShapeKind::Polygon => "⬡",
                        _ => "",
                    }),
            );
        }

        // 8-point interactive resize handles on selected shape!
        if is_sel && !layer.locked {
            let handle_coords: [(u8, f32, f32, f32, f32); 8] = [
                (0, -4.0, -4.0, -14.0, -14.0),
                (1, layer.w * z * 0.5 - 4.0, -4.0, 0.0, -14.0),
                (2, layer.w * z - 4.0, -4.0, 14.0, -14.0),
                (3, layer.w * z - 4.0, layer.h * z * 0.5 - 4.0, 14.0, 0.0),
                (4, layer.w * z - 4.0, layer.h * z - 4.0, 14.0, 14.0),
                (5, layer.w * z * 0.5 - 4.0, layer.h * z - 4.0, 0.0, 14.0),
                (6, -4.0, layer.h * z - 4.0, -14.0, 14.0),
                (7, -4.0, layer.h * z * 0.5 - 4.0, -14.0, 0.0),
            ];
            for (h_idx, hx, hy, step_dx, step_dy) in handle_coords {
                let target_id = layer.id.clone();
                shape_el = shape_el.child(
                    div()
                        .absolute()
                        .left(px(hx))
                        .top(px(hy))
                        .w(px(8.0))
                        .h(px(8.0))
                        .rounded(px(2.0))
                        .bg(rgba(0xffffffff))
                        .border_1()
                        .border_color(palette.primary)
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.studio_vector_doc.push_undo();
                                this.studio_vector_doc
                                    .resize_by_handle(&target_id, h_idx, step_dx, step_dy);
                                cx.notify();
                            }),
                        ),
                );
            }
        }
        artboard = artboard.child(shape_el);
    }

    // Right Layer Tree + Transform Inspector
    let mut layer_list = v_flex().w_full().gap(px(4.0));
    for (idx, l) in doc.layers.iter().enumerate() {
        let sel = doc.selected_ids.iter().any(|s| s == &l.id);
        let lid = l.id.clone();
        layer_list = layer_list.child(
            h_flex()
                .w_full()
                .h(px(28.0))
                .px(px(8.0))
                .rounded(px(5.0))
                .justify_between()
                .items_center()
                .bg(if sel { palette.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if sel { palette.primary } else { t.border_hairline })
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.studio_vector_doc.selected_ids = vec![lid.clone()];
                        cx.notify();
                    }),
                )
                .child(div().text_size(px(11.0)).text_color(t.text_primary).child(l.name.clone()))
                .child(
                    h_flex()
                        .gap(px(4.0))
                        .child(
                            div()
                                .px(px(4.0))
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.studio_vector_doc.move_layer(idx, -1);
                                        cx.notify();
                                    }),
                                )
                                .child("↑"),
                        )
                        .child(
                            div()
                                .px(px(4.0))
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        this.studio_vector_doc.move_layer(idx, 1);
                                        cx.notify();
                                    }),
                                )
                                .child("↓"),
                        )
                        .child(
                            div()
                                .px(px(4.0))
                                .text_size(px(10.0))
                                .text_color(if l.visible { t.accent_emerald } else { t.text_muted })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        if let Some(item) = this.studio_vector_doc.layers.get_mut(idx) {
                                            item.visible = !item.visible;
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child(if l.visible { "👁" } else { "○" }),
                        ),
                ),
        );
    }

    let sel_info = selected_id
        .as_deref()
        .and_then(|id| doc.layers.iter().find(|l| l.id == id))
        .map(|l| format!("{} · {:.0}×{:.0} @ ({:.0},{:.0}) · rot {:.0}°", l.name, l.w, l.h, l.x, l.y, l.rotation_deg))
        .unwrap_or_else(|| "Select a vector layer (Shift+Click multi-select)".into());

    let right_panel = v_flex()
        .w(px(268.0))
        .h_full()
        .bg(t.bg_panel)
        .border_l_1()
        .border_color(t.border_hairline)
        .p(px(12.0))
        .gap(px(10.0))
        .child(div().text_size(px(10.5)).text_color(t.text_muted).child("VECTOR LAYERS & 8-PT RESIZE"))
        .child(div().text_size(px(10.5)).text_color(t.text_secondary).child(sel_info))
        .child(
            h_flex()
                .gap(px(6.0))
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.studio_vector_doc.translate_selected(-12.0, 0.0);
                                cx.notify();
                            }),
                        )
                        .child("◀"),
                )
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.studio_vector_doc.translate_selected(12.0, 0.0);
                                cx.notify();
                            }),
                        )
                        .child("▶"),
                )
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.studio_vector_doc.translate_selected(0.0, -12.0);
                                cx.notify();
                            }),
                        )
                        .child("▲"),
                )
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.studio_vector_doc.translate_selected(0.0, 12.0);
                                cx.notify();
                            }),
                        )
                        .child("▼"),
                )
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(palette.subtle_bg)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(palette.primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.studio_vector_doc.delete_selected();
                                cx.notify();
                            }),
                        )
                        .child("Del"),
                ),
        )
        .child(layer_list);

    v_flex()
        .flex_1()
        .size_full()
        .min_h_0()
        .child(toolbar)
        .child(
            h_flex()
                .flex_1()
                .size_full()
                .min_h_0()
                .child(
                    div()
                        .flex_1()
                        .h_full()
                        .bg(t.bg_void)
                        .flex()
                        .items_center()
                        .justify_center()
                        .overflow_hidden()
                        .child(artboard),
                )
                .child(right_panel),
        )
}

// ============================================================================
// 2. MULTI-LAYER RASTER IMAGE STUDIO (PhotoCraft Clean-Room)
// ============================================================================

pub fn render_raster_studio(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let doc = &ws.studio_raster_doc;

    let tool_btn = |tool: RasterTool, lbl: &'static str, cx: &mut Context<NakrothRootWindow>| {
        let active = doc.active_tool == tool;
        div()
            .px(px(9.0))
            .py(px(4.0))
            .rounded(px(5.0))
            .bg(if active { palette.subtle_bg } else { t.bg_elevated })
            .border_1()
            .border_color(if active { palette.primary } else { t.border_subtle })
            .cursor_pointer()
            .text_size(px(11.0))
            .text_color(if active { palette.primary } else { t.text_primary })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    this.studio_raster_doc.active_tool = tool;
                    cx.notify();
                }),
            )
            .child(lbl)
    };

    let swatches: [([u8; 4], &str); 8] = [
        ([225, 29, 72, 255], "Crimson"),
        ([245, 158, 11, 255], "Amber"),
        ([16, 185, 129, 255], "Emerald"),
        ([168, 85, 247, 255], "Orchid"),
        ([249, 115, 22, 255], "Coral"),
        ([250, 250, 250, 255], "White"),
        ([148, 163, 184, 255], "Steel"),
        ([18, 18, 24, 255], "Obsidian"),
    ];
    let mut swatch_row = h_flex().gap(px(4.0)).items_center();
    for (rgba_col, _) in swatches {
        let active = doc.primary_color == rgba_col;
        swatch_row = swatch_row.child(
            div()
                .w(px(18.0))
                .h(px(18.0))
                .rounded(px(4.0))
                .bg(rgb_to_rgba([rgba_col[0], rgba_col[1], rgba_col[2]], 1.0))
                .border_1()
                .border_color(if active { rgba(0xffffffff) } else { t.border_hairline })
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.studio_raster_doc.primary_color = rgba_col;
                        cx.notify();
                    }),
                ),
        );
    }

    let toolbar = h_flex()
        .h(px(38.0))
        .w_full()
        .px(px(12.0))
        .justify_between()
        .items_center()
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .gap(px(5.0))
                .items_center()
                .child(tool_btn(RasterTool::Brush, "Brush", cx))
                .child(tool_btn(RasterTool::Eraser, "Eraser", cx))
                .child(tool_btn(RasterTool::Fill, "Fill", cx))
                .child(tool_btn(RasterTool::Eyedropper, "Eyedropper", cx))
                .child(div().pl(px(6.0)).text_size(px(10.5)).text_color(t.text_muted).child(format!("Size {}px", doc.brush_size)))
                .child(
                    div()
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .cursor_pointer()
                        .text_size(px(11.0))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.studio_raster_doc.brush_size =
                                    this.studio_raster_doc.brush_size.saturating_sub(1).max(1);
                                cx.notify();
                            }),
                        )
                        .child("-"),
                )
                .child(
                    div()
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .cursor_pointer()
                        .text_size(px(11.0))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.studio_raster_doc.brush_size =
                                    (this.studio_raster_doc.brush_size + 1).min(16);
                                cx.notify();
                            }),
                        )
                        .child("+"),
                )
                .child(div().pl(px(6.0)).child(swatch_row)),
        )
        .child(
            h_flex()
                .gap(px(5.0))
                .items_center()
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.studio_raster_doc.apply_invert();
                                cx.notify();
                            }),
                        )
                        .child("Invert"),
                )
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.studio_raster_doc.apply_box_blur();
                                cx.notify();
                            }),
                        )
                        .child("Blur"),
                )
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.studio_raster_doc.undo();
                                cx.notify();
                            }),
                        )
                        .child("Undo"),
                )
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_subtle)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                let out = std::path::PathBuf::from(&this.project_path)
                                    .join(".nakroth")
                                    .join("studio-raster.png");
                                match this.studio_raster_doc.export_png(&out) {
                                    Ok(()) => this.settings_status_toast = format!("Exported PNG -> {}", out.display()),
                                    Err(e) => this.settings_status_toast = format!("PNG export error: {e}"),
                                }
                                cx.notify();
                            }),
                        )
                        .child("Export .png"),
                )
                .child(
                    div()
                        .px(px(9.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(palette.primary)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_on_accent)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.docks.right_visible = true;
                                this.current_thread_mut().draft_input =
                                    this.studio_raster_doc.to_ai_prompt();
                                this.input_target = crate::InputTarget::AiComposer;
                                cx.notify();
                            }),
                        )
                        .child("Send @studio:raster → AI"),
                ),
        );

    let comp = doc.composite_rgba();
    let canvas_px = 448.0f32;
    let w_u32 = doc.width;
    let h_u32 = doc.height;
    let paint_surface = div()
        .relative()
        .w(px(canvas_px))
        .h(px(canvas_px))
        .border_1()
        .border_color(palette.primary)
        .cursor_crosshair()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &gpui::MouseDownEvent, _win, cx| {
                this.studio_raster_doc.snapshot_active_layer_for_undo();
                this.studio_raster_painting = true;
                let mx: f32 = ev.position.x.into();
                let my: f32 = ev.position.y.into();
                // Map relative to centered canvas roughly using last known viewport center
                let left = ((this.last_viewport_w - 280.0 - canvas_px) * 0.5).max(80.0);
                let top = ((this.last_viewport_h - 140.0 - canvas_px) * 0.5).max(96.0);
                let px_x = (((mx - left) / canvas_px) * w_u32 as f32).round() as i32;
                let px_y = (((my - top) / canvas_px) * h_u32 as f32).round() as i32;
                this.studio_raster_doc.paint_dab(px_x, px_y);
                cx.notify();
            }),
        )
        .on_mouse_move(cx.listener(move |this, ev: &gpui::MouseMoveEvent, _win, cx| {
            if !this.studio_raster_painting || ev.pressed_button != Some(MouseButton::Left) {
                this.studio_raster_painting = false;
                return;
            }
            let mx: f32 = ev.position.x.into();
            let my: f32 = ev.position.y.into();
            let left = ((this.last_viewport_w - 280.0 - canvas_px) * 0.5).max(80.0);
            let top = ((this.last_viewport_h - 140.0 - canvas_px) * 0.5).max(96.0);
            let px_x = (((mx - left) / canvas_px) * w_u32 as f32).round() as i32;
            let px_y = (((my - top) / canvas_px) * h_u32 as f32).round() as i32;
            this.studio_raster_doc.paint_dab(px_x, px_y);
            cx.notify();
        }))
        .child(render_rgba_buffer_canvas(comp, w_u32, h_u32).size_full());

    let mut layer_rows = v_flex().w_full().gap(px(5.0));
    for (idx, layer) in doc.layers.iter().enumerate().rev() {
        let active = idx == doc.active_layer_idx;
        layer_rows = layer_rows.child(
            v_flex()
                .w_full()
                .p(px(8.0))
                .gap(px(4.0))
                .rounded(px(6.0))
                .bg(if active { palette.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if active { palette.primary } else { t.border_hairline })
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.studio_raster_doc.active_layer_idx = idx;
                        cx.notify();
                    }),
                )
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(div().text_size(px(11.5)).text_color(t.text_primary).child(layer.name.clone()))
                        .child(
                            div()
                                .px(px(5.0))
                                .text_size(px(10.5))
                                .text_color(if layer.visible { t.accent_emerald } else { t.text_muted })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        if let Some(l) = this.studio_raster_doc.layers.get_mut(idx) {
                                            l.visible = !l.visible;
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child(if layer.visible { "Visible" } else { "Hidden" }),
                        ),
                )
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .px(px(6.0))
                                .py(px(1.0))
                                .rounded(px(4.0))
                                .bg(t.bg_panel)
                                .text_size(px(10.0))
                                .text_color(t.text_secondary)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _win, cx| {
                                        cx.stop_propagation();
                                        if let Some(l) = this.studio_raster_doc.layers.get_mut(idx) {
                                            l.blend_mode = match l.blend_mode {
                                                BlendMode::Normal => BlendMode::Multiply,
                                                BlendMode::Multiply => BlendMode::Screen,
                                                BlendMode::Screen => BlendMode::Overlay,
                                                BlendMode::Overlay => BlendMode::Add,
                                                BlendMode::Add => BlendMode::Normal,
                                            };
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child(format!("{:?}", layer.blend_mode)),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .child(format!("{}%", (layer.opacity * 100.0).round() as u32)),
                        ),
                ),
        );
    }

    let right_layers = v_flex()
        .w(px(268.0))
        .h_full()
        .bg(t.bg_panel)
        .border_l_1()
        .border_color(t.border_hairline)
        .p(px(12.0))
        .gap(px(10.0))
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .child(div().text_size(px(10.5)).text_color(t.text_muted).child("RASTER LAYERS"))
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                let n = this.studio_raster_doc.layers.len() + 1;
                                this.studio_raster_doc.add_layer(&format!("Layer {n}"));
                                cx.notify();
                            }),
                        )
                        .child("+ Layer"),
                ),
        )
        .child(layer_rows);

    v_flex()
        .flex_1()
        .size_full()
        .min_h_0()
        .child(toolbar)
        .child(
            h_flex()
                .flex_1()
                .size_full()
                .min_h_0()
                .child(
                    div()
                        .flex_1()
                        .h_full()
                        .bg(t.bg_void)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(paint_surface),
                )
                .child(right_layers),
        )
}

// ============================================================================
// 3. 3D VIEWPORT & UV TEXTURE PAINT STUDIO (SolidCraft + TextureCraft)
// ============================================================================

pub fn render_viewport_3d_studio(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let sc = &ws.studio_scene3d;

    let prim_btn = |kind: Primitive3DKind, lbl: &'static str, cx: &mut Context<NakrothRootWindow>| {
        div()
            .px(px(8.0))
            .py(px(3.0))
            .rounded(px(5.0))
            .bg(t.bg_elevated)
            .border_1()
            .border_color(t.border_subtle)
            .cursor_pointer()
            .hover(|s| s.border_color(palette.primary))
            .text_size(px(11.0))
            .text_color(t.text_primary)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    this.studio_scene3d.add_primitive(kind);
                    cx.notify();
                }),
            )
            .child(lbl)
    };

    let shade_btn = |mode: RenderShading3D, lbl: &'static str, cx: &mut Context<NakrothRootWindow>| {
        let active = sc.shading == mode;
        div()
            .px(px(8.0))
            .py(px(3.0))
            .rounded(px(4.0))
            .bg(if active { palette.subtle_bg } else { t.bg_elevated })
            .border_1()
            .border_color(if active { palette.primary } else { t.border_subtle })
            .cursor_pointer()
            .text_size(px(10.5))
            .text_color(if active { palette.primary } else { t.text_secondary })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    this.studio_scene3d.shading = mode;
                    cx.notify();
                }),
            )
            .child(lbl)
    };

    let toolbar = h_flex()
        .h(px(38.0))
        .w_full()
        .px(px(12.0))
        .justify_between()
        .items_center()
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .gap(px(5.0))
                .items_center()
                .child(prim_btn(Primitive3DKind::Cube, "+ Cube", cx))
                .child(prim_btn(Primitive3DKind::Sphere, "+ Sphere", cx))
                .child(prim_btn(Primitive3DKind::Cylinder, "+ Cyl", cx))
                .child(prim_btn(Primitive3DKind::Torus, "+ Torus", cx))
                .child(prim_btn(Primitive3DKind::Plane, "+ Plane", cx))
                .child(div().w(px(1.0)).h(px(16.0)).mx(px(4.0)).bg(t.border_hairline))
                .child(shade_btn(RenderShading3D::Shaded, "Shaded", cx))
                .child(shade_btn(RenderShading3D::Wireframe, "Wire", cx))
                .child(shade_btn(RenderShading3D::Textured, "Textured", cx)),
        )
        .child(
            h_flex()
                .gap(px(5.0))
                .items_center()
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_subtle)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                let out = std::path::PathBuf::from(&this.project_path)
                                    .join(".nakroth")
                                    .join("studio-scene.obj");
                                match this.studio_scene3d.export_obj_file(&out) {
                                    Ok(()) => this.settings_status_toast = format!("Exported OBJ -> {}", out.display()),
                                    Err(e) => this.settings_status_toast = format!("OBJ error: {e}"),
                                }
                                cx.notify();
                            }),
                        )
                        .child("Export .obj"),
                )
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_subtle)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                let out = std::path::PathBuf::from(&this.project_path)
                                    .join(".nakroth")
                                    .join("studio-scene.gltf");
                                if let Some(p) = out.parent() {
                                    let _ = std::fs::create_dir_all(p);
                                }
                                let _ = std::fs::write(&out, this.studio_scene3d.export_gltf_json());
                                this.settings_status_toast = format!("Exported glTF -> {}", out.display());
                                cx.notify();
                            }),
                        )
                        .child("Export .gltf"),
                )
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.accent_secondary)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.accent_secondary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                let dir = std::path::PathBuf::from(&this.project_path).join(".nakroth");
                                let obj = dir.join("studio-scene.obj");
                                let py = dir.join("open_in_blender.py");
                                let _ = this.studio_scene3d.export_obj_file(&obj);
                                let _ = std::fs::write(&py, this.studio_scene3d.generate_blender_bridge_script(&obj));
                                let _ = std::process::Command::new("blender")
                                    .args(["--python", &py.to_string_lossy()])
                                    .spawn();
                                this.settings_status_toast = format!("Blender bridge ready: {}", py.display());
                                cx.notify();
                            }),
                        )
                        .child("Blender Bridge"),
                )
                .child(
                    div()
                        .px(px(9.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(palette.primary)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_on_accent)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.docks.right_visible = true;
                                this.current_thread_mut().draft_input =
                                    this.studio_scene3d.to_ai_prompt();
                                this.input_target = crate::InputTarget::AiComposer;
                                cx.notify();
                            }),
                        )
                        .child("Send @studio:3d → AI"),
                ),
        );

    let sc_clone = sc.clone();
    let viewport_canvas = canvas(
        move |_b, _w, _cx| (),
        move |area: Bounds<Pixels>, _, window, _cx| {
            let x0: f32 = area.origin.x.into();
            let y0: f32 = area.origin.y.into();
            let w: f32 = area.size.width.into();
            let h: f32 = area.size.height.into();
            let frame = sc_clone.project_scene(w, h);
            // Floor grid
            for gl in &frame.grid_lines {
                paint_line_quads(
                    window,
                    x0 + gl.a.0,
                    y0 + gl.a.1,
                    x0 + gl.b.0,
                    y0 + gl.b.1,
                    1.2,
                    rgb_to_rgba(gl.color, 0.75),
                );
            }
            // Depth-sorted shaded triangles (rasterized cleanly via horizontal scanline strips)
            for tri in &frame.tris {
                let mut pts = tri.pts;
                pts.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
                let col = rgb_to_rgba(tri.color, 0.96);
                let min_y = pts[0].1.floor().max(0.0);
                let max_y = pts[2].1.ceil().min(h);
                let step = 3.0f32;
                let mut sy = min_y;
                while sy <= max_y {
                    let mut xs = Vec::with_capacity(3);
                    for (a, b) in [(pts[0], pts[1]), (pts[1], pts[2]), (pts[0], pts[2])] {
                        let dy = b.1 - a.1;
                        if dy.abs() > 0.001 && ((a.1 <= sy && sy <= b.1) || (b.1 <= sy && sy <= a.1)) {
                            let u = (sy - a.1) / dy;
                            xs.push(a.0 + (b.0 - a.0) * u);
                        }
                    }
                    if xs.len() >= 2 {
                        let lx = xs.iter().cloned().fold(f32::INFINITY, f32::min).max(0.0);
                        let rx = xs.iter().cloned().fold(f32::NEG_INFINITY, f32::max).min(w);
                        if rx > lx {
                            window.paint_quad(fill(
                                bounds(point(px(x0 + lx), px(y0 + sy)), size(px(rx - lx), px(step + 0.5))),
                                col,
                            ));
                        }
                    }
                    sy += step;
                }
            }
            // Wireframe / Selection outlines
            for wl in &frame.wireframe_edges {
                paint_line_quads(
                    window,
                    x0 + wl.a.0,
                    y0 + wl.a.1,
                    x0 + wl.b.0,
                    y0 + wl.b.1,
                    1.5,
                    rgb_to_rgba(wl.color, 0.9),
                );
            }
        },
    )
    .size_full();

    let viewport_area = div()
        .relative()
        .flex_1()
        .h_full()
        .bg(rgba(0x0b0b10ff))
        .cursor_grab()
        .overflow_hidden()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &gpui::MouseDownEvent, _win, _cx| {
                let x: f32 = ev.position.x.into();
                let y: f32 = ev.position.y.into();
                this.studio_3d_orbit_last = Some((x, y));
            }),
        )
        .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _win, cx| {
            if ev.pressed_button != Some(MouseButton::Left) {
                this.studio_3d_orbit_last = None;
                return;
            }
            let x: f32 = ev.position.x.into();
            let y: f32 = ev.position.y.into();
            if let Some((lx, ly)) = this.studio_3d_orbit_last {
                this.studio_scene3d.orbit(x - lx, y - ly);
                cx.notify();
            }
            this.studio_3d_orbit_last = Some((x, y));
        }))
        .on_scroll_wheel(cx.listener(|this, ev: &gpui::ScrollWheelEvent, _win, cx| {
            let dy: f32 = ev.delta.pixel_delta(px(20.0)).y.into();
            this.studio_scene3d.zoom(if dy > 0.0 { -0.45 } else { 0.45 });
            cx.notify();
        }))
        .child(viewport_canvas)
        .child(
            div()
                .absolute()
                .left(px(12.0))
                .bottom(px(10.0))
                .px(px(9.0))
                .py(px(4.0))
                .rounded(px(5.0))
                .bg(rgba(0x121218cc))
                .text_size(px(10.5))
                .text_color(t.text_muted)
                .child("Drag to Orbit · Scroll to Zoom · Select object & paint UV texture on right →"),
        );

    let mut outliner = v_flex().w_full().gap(px(4.0));
    for (idx, obj) in sc.objects.iter().enumerate() {
        let sel = idx == sc.selected_idx;
        outliner = outliner.child(
            h_flex()
                .w_full()
                .h(px(28.0))
                .px(px(8.0))
                .rounded(px(5.0))
                .justify_between()
                .items_center()
                .bg(if sel { palette.subtle_bg } else { t.bg_elevated })
                .border_1()
                .border_color(if sel { palette.primary } else { t.border_hairline })
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.studio_scene3d.selected_idx = idx;
                        cx.notify();
                    }),
                )
                .child(div().text_size(px(11.0)).text_color(t.text_primary).child(obj.name.clone()))
                .child(div().text_size(px(10.0)).text_color(t.text_muted).child(format!("{:?}", obj.kind))),
        );
    }

    let mode_btn = |tm: TransformMode3D, lbl: &'static str, cx: &mut Context<NakrothRootWindow>| {
        let active = sc.transform_mode == tm;
        div()
            .flex_1()
            .py(px(4.0))
            .rounded(px(4.0))
            .bg(if active { palette.primary } else { t.bg_elevated })
            .cursor_pointer()
            .flex()
            .justify_center()
            .text_size(px(10.5))
            .text_color(if active { t.text_on_accent } else { t.text_secondary })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    this.studio_scene3d.transform_mode = tm;
                    cx.notify();
                }),
            )
            .child(lbl)
    };

    let nudge_row = |axis: usize, lbl: &'static str, cx: &mut Context<NakrothRootWindow>| {
        h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .child(div().text_size(px(11.0)).text_color(t.text_secondary).child(lbl))
            .child(
                h_flex()
                    .gap(px(4.0))
                    .child(
                        div()
                            .px(px(9.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(t.bg_elevated)
                            .cursor_pointer()
                            .text_size(px(11.0))
                            .text_color(t.text_primary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.studio_scene3d.nudge_selected(axis, -1.0);
                                    cx.notify();
                                }),
                            )
                            .child("-"),
                    )
                    .child(
                        div()
                            .px(px(9.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(t.bg_elevated)
                            .cursor_pointer()
                            .text_size(px(11.0))
                            .text_color(t.text_primary)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.studio_scene3d.nudge_selected(axis, 1.0);
                                    cx.notify();
                                }),
                            )
                            .child("+"),
                    ),
            )
    };

    let uv_buf = sc
        .objects
        .get(sc.selected_idx)
        .map(|o| o.uv_texture.clone())
        .unwrap_or_else(|| vec![40u8; 32 * 32 * 4]);
    let uv_pad = div()
        .w(px(140.0))
        .h(px(140.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(palette.primary)
        .cursor_crosshair()
        .overflow_hidden()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _ev, _win, cx| {
                // Paint UV stroke at pseudo-cursor offset + auto-switch to Textured so user sees paint immediately
                let tick = (this.studio_scene3d.camera_yaw.abs() * 10.0) % 1.0;
                this.studio_scene3d.paint_selected_uv(0.25 + tick * 0.5, 0.3 + tick * 0.4);
                this.studio_scene3d.shading = RenderShading3D::Textured;
                cx.notify();
            }),
        )
        .child(render_rgba_buffer_canvas(uv_buf, 32, 32).size_full());

    let right_inspector = v_flex()
        .w(px(276.0))
        .h_full()
        .bg(t.bg_panel)
        .border_l_1()
        .border_color(t.border_hairline)
        .p(px(12.0))
        .gap(px(10.0))
        .child(div().text_size(px(10.5)).text_color(t.text_muted).child("3D SCENE OUTLINER"))
        .child(outliner)
        .child(div().pt(px(4.0)).text_size(px(10.5)).text_color(t.text_muted).child("TRANSFORM (G / R / S)"))
        .child(
            h_flex()
                .w_full()
                .gap(px(4.0))
                .child(mode_btn(TransformMode3D::Grab, "Grab", cx))
                .child(mode_btn(TransformMode3D::Rotate, "Rotate", cx))
                .child(mode_btn(TransformMode3D::Scale, "Scale", cx)),
        )
        .child(nudge_row(0, "Axis X", cx))
        .child(nudge_row(1, "Axis Y", cx))
        .child(nudge_row(2, "Axis Z", cx))
        .child(div().pt(px(4.0)).text_size(px(10.5)).text_color(t.text_muted).child("UV TEXTURE PAINT (Click pad)"))
        .child(uv_pad);

    v_flex()
        .flex_1()
        .size_full()
        .min_h_0()
        .child(toolbar)
        .child(
            h_flex()
                .flex_1()
                .size_full()
                .min_h_0()
                .child(viewport_area)
                .child(right_inspector),
        )
}

// ============================================================================
// 4. PROCEDURAL MATERIAL NODE GRAPH STUDIO (MaterialCraft Clean-Room)
// ============================================================================

pub fn render_material_nodes_studio(
    ws: &NakrothRootWindow,
    cx: &mut Context<NakrothRootWindow>,
) -> Div {
    let t = &ws.theme;
    let palette = ws.project_palette();
    let mg = &ws.studio_material_graph;

    let add_btn = |kind: MaterialNodeKind, lbl: &'static str, cx: &mut Context<NakrothRootWindow>| {
        div()
            .px(px(8.0))
            .py(px(3.0))
            .rounded(px(5.0))
            .bg(t.bg_elevated)
            .border_1()
            .border_color(t.border_subtle)
            .cursor_pointer()
            .hover(|s| s.border_color(palette.primary))
            .text_size(px(11.0))
            .text_color(t.text_primary)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev, _win, cx| {
                    this.studio_material_graph.add_node(kind);
                    cx.notify();
                }),
            )
            .child(lbl)
    };

    let toolbar = h_flex()
        .h(px(38.0))
        .w_full()
        .px(px(12.0))
        .justify_between()
        .items_center()
        .bg(t.bg_panel)
        .border_b_1()
        .border_color(t.border_hairline)
        .child(
            h_flex()
                .gap(px(5.0))
                .items_center()
                .child(add_btn(MaterialNodeKind::Noise, "+ Noise", cx))
                .child(add_btn(MaterialNodeKind::Voronoi, "+ Voronoi", cx))
                .child(add_btn(MaterialNodeKind::Checker, "+ Checker", cx))
                .child(add_btn(MaterialNodeKind::Gradient, "+ Gradient", cx))
                .child(add_btn(MaterialNodeKind::ColorRamp, "+ Ramp", cx))
                .child(add_btn(MaterialNodeKind::Invert, "+ Invert", cx)),
        )
        .child(
            h_flex()
                .gap(px(5.0))
                .items_center()
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_subtle)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                let out = std::path::PathBuf::from(&this.project_path)
                                    .join(".nakroth")
                                    .join("material.wgsl");
                                if let Some(p) = out.parent() {
                                    let _ = std::fs::create_dir_all(p);
                                }
                                let _ = std::fs::write(&out, this.studio_material_graph.compile_wgsl());
                                this.settings_status_toast = format!("Exported WGSL -> {}", out.display());
                                cx.notify();
                            }),
                        )
                        .child("Export .wgsl"),
                )
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(t.bg_elevated)
                        .border_1()
                        .border_color(t.border_subtle)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_primary)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                let out = std::path::PathBuf::from(&this.project_path)
                                    .join(".nakroth")
                                    .join("material.glsl");
                                if let Some(p) = out.parent() {
                                    let _ = std::fs::create_dir_all(p);
                                }
                                let _ = std::fs::write(&out, this.studio_material_graph.compile_glsl());
                                this.settings_status_toast = format!("Exported GLSL -> {}", out.display());
                                cx.notify();
                            }),
                        )
                        .child("Export .glsl"),
                )
                .child(
                    div()
                        .px(px(9.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .bg(palette.primary)
                        .cursor_pointer()
                        .text_size(px(10.5))
                        .text_color(t.text_on_accent)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _ev, _win, cx| {
                                this.docks.right_visible = true;
                                this.current_thread_mut().draft_input =
                                    this.studio_material_graph.to_ai_prompt();
                                this.input_target = crate::InputTarget::AiComposer;
                                cx.notify();
                            }),
                        )
                        .child("Send @studio:material → AI"),
                ),
        );

    let edges_data: Vec<((f32, f32), (f32, f32))> = mg
        .edges
        .iter()
        .filter_map(|e| {
            let a = mg.nodes.iter().find(|n| n.id == e.from_id)?;
            let b = mg.nodes.iter().find(|n| n.id == e.to_id)?;
            Some(((a.x + 170.0, a.y + 42.0), (b.x, b.y + 42.0)))
        })
        .collect();
    let edge_col = palette.primary;
    let edge_layer = canvas(
        move |_b, _w, _cx| (),
        move |area: Bounds<Pixels>, _, window, _cx| {
            let x0: f32 = area.origin.x.into();
            let y0: f32 = area.origin.y.into();
            for ((ax, ay), (bx, by)) in &edges_data {
                paint_line_quads(window, x0 + ax, y0 + ay, x0 + bx, y0 + by, 2.2, edge_col);
            }
        },
    )
    .size_full();

    let mut graph_canvas = div()
        .relative()
        .flex_1()
        .h_full()
        .bg(t.bg_void)
        .overflow_hidden()
        .child(div().absolute().inset_0().child(edge_layer));

    for (idx, node) in mg.nodes.iter().enumerate() {
        let sel = mg.selected_id.as_deref() == Some(node.id.as_str());
        let nid = node.id.clone();
        graph_canvas = graph_canvas.child(
            v_flex()
                .absolute()
                .left(px(node.x))
                .top(px(node.y))
                .w(px(172.0))
                .p(px(9.0))
                .gap(px(5.0))
                .rounded(px(7.0))
                .bg(t.bg_panel)
                .border_1()
                .border_color(if sel { palette.primary } else { t.border_subtle })
                .border_t_2()
                .border_color(if node.kind == MaterialNodeKind::PbrOutput {
                    t.accent_secondary
                } else {
                    palette.primary
                })
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev, _win, cx| {
                        this.studio_material_graph.selected_id = Some(nid.clone());
                        cx.notify();
                    }),
                )
                .child(div().text_size(px(11.5)).text_color(t.text_primary).child(node.title.clone()))
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .child(if node.kind == MaterialNodeKind::PbrOutput {
                                    format!("Met {:.2} · Rgh {:.2}", node.metallic, node.roughness)
                                } else {
                                    format!("Scale {:.1}", node.scale)
                                }),
                        )
                        .child(
                            h_flex()
                                .gap(px(3.0))
                                .child(
                                    div()
                                        .px(px(5.0))
                                        .rounded(px(3.0))
                                        .bg(t.bg_elevated)
                                        .text_size(px(10.0))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                if let Some(n) = this.studio_material_graph.nodes.get_mut(idx) {
                                                    if n.kind == MaterialNodeKind::PbrOutput {
                                                        n.roughness = (n.roughness - 0.1).max(0.05);
                                                    } else {
                                                        n.scale = (n.scale - 1.0).max(1.0);
                                                    }
                                                }
                                                cx.notify();
                                            }),
                                        )
                                        .child("-"),
                                )
                                .child(
                                    div()
                                        .px(px(5.0))
                                        .rounded(px(3.0))
                                        .bg(t.bg_elevated)
                                        .text_size(px(10.0))
                                        .text_color(t.text_primary)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _ev, _win, cx| {
                                                cx.stop_propagation();
                                                if let Some(n) = this.studio_material_graph.nodes.get_mut(idx) {
                                                    if n.kind == MaterialNodeKind::PbrOutput {
                                                        n.roughness = (n.roughness + 0.1).min(1.0);
                                                    } else {
                                                        n.scale = (n.scale + 1.0).min(24.0);
                                                    }
                                                }
                                                cx.notify();
                                            }),
                                        )
                                        .child("+"),
                                ),
                        ),
                ),
        );
    }

    let tile_rgba = mg.evaluate_preview_rgba(40);
    let sphere_rgba = mg.evaluate_sphere_preview_rgba(48);
    let wgsl_snippet: String = mg.compile_wgsl().chars().take(360).collect();

    let right_preview = v_flex()
        .w(px(292.0))
        .h_full()
        .bg(t.bg_panel)
        .border_l_1()
        .border_color(t.border_hairline)
        .p(px(12.0))
        .gap(px(10.0))
        .child(div().text_size(px(10.5)).text_color(t.text_muted).child("LIVE 2D TILE & 3D PBR SPHERE"))
        .child(
            h_flex()
                .gap(px(10.0))
                .child(
                    div()
                        .w(px(124.0))
                        .h(px(124.0))
                        .rounded(px(7.0))
                        .border_1()
                        .border_color(t.border_subtle)
                        .overflow_hidden()
                        .child(render_rgba_buffer_canvas(tile_rgba, 40, 40).size_full()),
                )
                .child(
                    div()
                        .w(px(124.0))
                        .h(px(124.0))
                        .rounded(px(7.0))
                        .border_1()
                        .border_color(palette.primary)
                        .overflow_hidden()
                        .child(render_rgba_buffer_canvas(sphere_rgba, 48, 48).size_full()),
                ),
        )
        .child(div().text_size(px(10.5)).text_color(t.text_muted).child("COMPILED WGSL SHADER"))
        .child(
            div()
                .w_full()
                .p(px(8.0))
                .rounded(px(6.0))
                .bg(t.bg_editor)
                .border_1()
                .border_color(t.border_hairline)
                .font_family(crate::resolved_mono_font("JetBrains Mono"))
                .text_size(px(9.5))
                .text_color(t.text_secondary)
                .child(wgsl_snippet),
        );

    v_flex()
        .flex_1()
        .size_full()
        .min_h_0()
        .child(toolbar)
        .child(
            h_flex()
                .flex_1()
                .size_full()
                .min_h_0()
                .child(graph_canvas)
                .child(right_preview),
        )
}

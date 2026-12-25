//! Clean-Room Pure-Rust Vector & UI Illustration Engine (Nakroth Creative Studio v1.1.4).
//! Supports frames, vector shapes, Bezier paths, fills/gradients/strokes, 8-point resize & rotate,
//! pan/zoom, marquee multi-select, layer reordering, undo/redo, SVG/PNG export & `@studio:vector` AI bridge.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VectorShapeKind {
    Frame,
    Rect,
    Ellipse,
    Polygon,
    Star,
    BezierPath,
    Line,
    Text,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VectorLayer {
    pub id: String,
    pub name: String,
    pub kind: VectorShapeKind,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    #[serde(default)]
    pub rotation_deg: f32,
    #[serde(default)]
    pub corner_radius: f32,
    pub fill_hex: String,
    #[serde(default)]
    pub fill_hex_2: Option<String>,
    pub stroke_hex: String,
    pub stroke_width: f32,
    pub opacity: f32,
    pub visible: bool,
    pub locked: bool,
    #[serde(default)]
    pub text: String,
    /// Normalized 0..1 polyline/Bezier control points inside `(x, y, w, h)`.
    #[serde(default)]
    pub points: Vec<(f32, f32)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VectorDocument {
    pub name: String,
    pub canvas_w: f32,
    pub canvas_h: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
    pub layers: Vec<VectorLayer>,
    pub selected_ids: Vec<String>,
    #[serde(skip)]
    pub undo_stack: Vec<Vec<VectorLayer>>,
    #[serde(skip)]
    pub redo_stack: Vec<Vec<VectorLayer>>,
}

impl Default for VectorDocument {
    fn default() -> Self {
        Self {
            name: "Abyssal Vector Artboard".to_string(),
            canvas_w: 800.0,
            canvas_h: 520.0,
            pan_x: 24.0,
            pan_y: 24.0,
            zoom: 1.0,
            layers: vec![
                VectorLayer {
                    id: "vec-1".into(),
                    name: "Hero Frame".into(),
                    kind: VectorShapeKind::Frame,
                    x: 40.0,
                    y: 36.0,
                    w: 360.0,
                    h: 220.0,
                    rotation_deg: 0.0,
                    corner_radius: 14.0,
                    fill_hex: "#16161c".into(),
                    fill_hex_2: Some("#241219".into()),
                    stroke_hex: "#e11d48".into(),
                    stroke_width: 2.0,
                    opacity: 1.0,
                    visible: true,
                    locked: false,
                    text: String::new(),
                    points: Vec::new(),
                },
                VectorLayer {
                    id: "vec-2".into(),
                    name: "Crimson Emblem".into(),
                    kind: VectorShapeKind::Star,
                    x: 92.0,
                    y: 78.0,
                    w: 112.0,
                    h: 112.0,
                    rotation_deg: 0.0,
                    corner_radius: 0.0,
                    fill_hex: "#e11d48".into(),
                    fill_hex_2: Some("#f59e0b".into()),
                    stroke_hex: "#fef2f2".into(),
                    stroke_width: 1.5,
                    opacity: 0.95,
                    visible: true,
                    locked: false,
                    text: String::new(),
                    points: Vec::new(),
                },
                VectorLayer {
                    id: "vec-3".into(),
                    name: "Blade Path".into(),
                    kind: VectorShapeKind::BezierPath,
                    x: 224.0,
                    y: 74.0,
                    w: 146.0,
                    h: 120.0,
                    rotation_deg: 0.0,
                    corner_radius: 0.0,
                    fill_hex: "#f59e0b".into(),
                    fill_hex_2: None,
                    stroke_hex: "#fbbf24".into(),
                    stroke_width: 2.5,
                    opacity: 0.92,
                    visible: true,
                    locked: false,
                    text: String::new(),
                    points: vec![(0.05, 0.85), (0.35, 0.15), (0.68, 0.65), (0.95, 0.12)],
                },
                VectorLayer {
                    id: "vec-4".into(),
                    name: "Title Label".into(),
                    kind: VectorShapeKind::Text,
                    x: 64.0,
                    y: 206.0,
                    w: 220.0,
                    h: 32.0,
                    rotation_deg: 0.0,
                    corner_radius: 0.0,
                    fill_hex: "#f4f4f5".into(),
                    fill_hex_2: None,
                    stroke_hex: "#000000".into(),
                    stroke_width: 0.0,
                    opacity: 1.0,
                    visible: true,
                    locked: false,
                    text: "NAKROTH VECTOR STUDIO".into(),
                    points: Vec::new(),
                },
            ],
            selected_ids: vec!["vec-2".into()],
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }
}

impl VectorDocument {
    pub fn push_undo(&mut self) {
        self.undo_stack.push(self.layers.clone());
        if self.undo_stack.len() > 40 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.layers.clone());
            self.layers = prev;
            return true;
        }
        false
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.layers.clone());
            self.layers = next;
            return true;
        }
        false
    }

    pub fn add_shape(&mut self, kind: VectorShapeKind) -> String {
        self.push_undo();
        let n = self.layers.len() + 1;
        let id = format!("vec-{n}");
        let offset = ((n % 7) as f32) * 22.0;
        let (name, w, h, fill, stroke, pts, text) = match kind {
            VectorShapeKind::Frame => (format!("Frame {n}"), 280.0, 180.0, "#18181f", "#e11d48", vec![], ""),
            VectorShapeKind::Rect => (format!("Rect {n}"), 130.0, 92.0, "#e11d48", "#fda4af", vec![], ""),
            VectorShapeKind::Ellipse => (format!("Ellipse {n}"), 110.0, 110.0, "#d97706", "#fde68a", vec![], ""),
            VectorShapeKind::Polygon => (format!("Hexagon {n}"), 116.0, 116.0, "#a855f7", "#e9d5ff", vec![], ""),
            VectorShapeKind::Star => (format!("Star {n}"), 116.0, 116.0, "#f59e0b", "#fef3c7", vec![], ""),
            VectorShapeKind::BezierPath => (
                format!("Bezier {n}"),
                160.0,
                100.0,
                "#10b981",
                "#6ee7b7",
                vec![(0.05, 0.8), (0.35, 0.1), (0.7, 0.9), (0.95, 0.2)],
                "",
            ),
            VectorShapeKind::Line => (format!("Line {n}"), 160.0, 24.0, "#e11d48", "#e11d48", vec![(0.0, 0.5), (1.0, 0.5)], ""),
            VectorShapeKind::Text => (format!("Text {n}"), 190.0, 34.0, "#f4f4f5", "#000000", vec![], "Vector Label"),
        };
        self.layers.push(VectorLayer {
            id: id.clone(),
            name,
            kind,
            x: 80.0 + offset,
            y: 64.0 + offset,
            w,
            h,
            rotation_deg: 0.0,
            corner_radius: if kind == VectorShapeKind::Rect { 8.0 } else { 0.0 },
            fill_hex: fill.into(),
            fill_hex_2: None,
            stroke_hex: stroke.into(),
            stroke_width: 1.8,
            opacity: 1.0,
            visible: true,
            locked: false,
            text: text.into(),
            points: pts,
        });
        self.selected_ids = vec![id.clone()];
        id
    }

    /// 8-point resize handle: 0=NW, 1=N, 2=NE, 3=E, 4=SE, 5=S, 6=SW, 7=W.
    pub fn resize_by_handle(&mut self, id: &str, handle: u8, dx: f32, dy: f32) {
        if let Some(layer) = self.layers.iter_mut().find(|l| l.id == id && !l.locked) {
            let min_sz = 16.0;
            match handle {
                0 => {
                    let nw = (layer.w - dx).max(min_sz);
                    let nh = (layer.h - dy).max(min_sz);
                    layer.x += layer.w - nw;
                    layer.y += layer.h - nh;
                    layer.w = nw;
                    layer.h = nh;
                }
                1 => {
                    let nh = (layer.h - dy).max(min_sz);
                    layer.y += layer.h - nh;
                    layer.h = nh;
                }
                2 => {
                    let nh = (layer.h - dy).max(min_sz);
                    layer.y += layer.h - nh;
                    layer.w = (layer.w + dx).max(min_sz);
                    layer.h = nh;
                }
                3 => {
                    layer.w = (layer.w + dx).max(min_sz);
                }
                4 => {
                    layer.w = (layer.w + dx).max(min_sz);
                    layer.h = (layer.h + dy).max(min_sz);
                }
                5 => {
                    layer.h = (layer.h + dy).max(min_sz);
                }
                6 => {
                    let nw = (layer.w - dx).max(min_sz);
                    layer.x += layer.w - nw;
                    layer.w = nw;
                    layer.h = (layer.h + dy).max(min_sz);
                }
                7 => {
                    let nw = (layer.w - dx).max(min_sz);
                    layer.x += layer.w - nw;
                    layer.w = nw;
                }
                _ => {}
            }
        }
    }

    pub fn translate_selected(&mut self, dx: f32, dy: f32) {
        for layer in &mut self.layers {
            if !layer.locked && self.selected_ids.iter().any(|s| s == &layer.id) {
                layer.x += dx;
                layer.y += dy;
            }
        }
    }

    pub fn select_in_marquee(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        let lo_x = x0.min(x1);
        let hi_x = x0.max(x1);
        let lo_y = y0.min(y1);
        let hi_y = y0.max(y1);
        self.selected_ids = self
            .layers
            .iter()
            .filter(|l| {
                l.visible
                    && !l.locked
                    && l.x + l.w >= lo_x
                    && l.x <= hi_x
                    && l.y + l.h >= lo_y
                    && l.y <= hi_y
            })
            .map(|l| l.id.clone())
            .collect();
    }

    pub fn move_layer(&mut self, idx: usize, delta: isize) {
        let len = self.layers.len();
        if idx >= len {
            return;
        }
        let target = (idx as isize + delta).clamp(0, (len - 1) as isize) as usize;
        if target != idx {
            self.push_undo();
            self.layers.swap(idx, target);
        }
    }

    pub fn delete_selected(&mut self) {
        if self.selected_ids.is_empty() {
            return;
        }
        self.push_undo();
        self.layers
            .retain(|l| !self.selected_ids.iter().any(|s| s == &l.id) || l.locked);
        self.selected_ids.clear();
    }

    pub fn export_svg(&self) -> String {
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">\n  <rect width=\"100%\" height=\"100%\" fill=\"#0c0c10\"/>\n",
            self.canvas_w as u32, self.canvas_h as u32, self.canvas_w as u32, self.canvas_h as u32
        );
        let mut defs = String::new();
        for (i, l) in self.layers.iter().enumerate() {
            if !l.visible {
                continue;
            }
            let fill_attr = if let Some(c2) = &l.fill_hex_2 {
                let gid = format!("grad_{i}");
                defs.push_str(&format!(
                    "    <linearGradient id=\"{gid}\" x1=\"0%\" y1=\"0%\" x2=\"100%\" y2=\"100%\"><stop offset=\"0%\" stop-color=\"{}\"/><stop offset=\"100%\" stop-color=\"{c2}\"/></linearGradient>\n",
                    l.fill_hex
                ));
                format!("url(#{gid})")
            } else {
                l.fill_hex.clone()
            };
            let cx = l.x + l.w * 0.5;
            let cy = l.y + l.h * 0.5;
            let rot = if l.rotation_deg.abs() > 0.01 {
                format!(" transform=\"rotate({:.1} {:.1} {:.1})\"", l.rotation_deg, cx, cy)
            } else {
                String::new()
            };
            match l.kind {
                VectorShapeKind::Frame | VectorShapeKind::Rect => {
                    svg.push_str(&format!(
                        "  <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{fill_attr}\" stroke=\"{}\" stroke-width=\"{:.1}\" opacity=\"{:.2}\"{rot}/>\n",
                        l.x, l.y, l.w, l.h, l.corner_radius, l.stroke_hex, l.stroke_width, l.opacity
                    ));
                }
                VectorShapeKind::Ellipse => {
                    svg.push_str(&format!(
                        "  <ellipse cx=\"{:.1}\" cy=\"{:.1}\" rx=\"{:.1}\" ry=\"{:.1}\" fill=\"{fill_attr}\" stroke=\"{}\" stroke-width=\"{:.1}\" opacity=\"{:.2}\"{rot}/>\n",
                        cx, cy, l.w * 0.5, l.h * 0.5, l.stroke_hex, l.stroke_width, l.opacity
                    ));
                }
                VectorShapeKind::Polygon => {
                    let pts = regular_polygon_points(cx, cy, l.w.min(l.h) * 0.48, 6);
                    svg.push_str(&format!(
                        "  <polygon points=\"{pts}\" fill=\"{fill_attr}\" stroke=\"{}\" stroke-width=\"{:.1}\" opacity=\"{:.2}\"{rot}/>\n",
                        l.stroke_hex, l.stroke_width, l.opacity
                    ));
                }
                VectorShapeKind::Star => {
                    let pts = star_polygon_points(cx, cy, l.w.min(l.h) * 0.48, l.w.min(l.h) * 0.21, 5);
                    svg.push_str(&format!(
                        "  <polygon points=\"{pts}\" fill=\"{fill_attr}\" stroke=\"{}\" stroke-width=\"{:.1}\" opacity=\"{:.2}\"{rot}/>\n",
                        l.stroke_hex, l.stroke_width, l.opacity
                    ));
                }
                VectorShapeKind::BezierPath | VectorShapeKind::Line => {
                    if l.points.len() >= 2 {
                        let mut d = format!(
                            "M {:.1} {:.1}",
                            l.x + l.points[0].0 * l.w,
                            l.y + l.points[0].1 * l.h
                        );
                        for pt in &l.points[1..] {
                            d.push_str(&format!(" L {:.1} {:.1}", l.x + pt.0 * l.w, l.y + pt.1 * l.h));
                        }
                        svg.push_str(&format!(
                            "  <path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\" opacity=\"{:.2}\"{rot}/>\n",
                            l.stroke_hex, l.stroke_width.max(2.0), l.opacity
                        ));
                    }
                }
                VectorShapeKind::Text => {
                    let esc = l.text.replace('&', "&amp;").replace('<', "&lt;");
                    svg.push_str(&format!(
                        "  <text x=\"{:.1}\" y=\"{:.1}\" fill=\"{}\" font-family=\"Inter,sans-serif\" font-size=\"18\" opacity=\"{:.2}\"{rot}>{esc}</text>\n",
                        l.x, l.y + l.h * 0.7, l.fill_hex, l.opacity
                    ));
                }
            }
        }
        if !defs.is_empty() {
            svg = svg.replacen(">\n", &format!(">\n  <defs>\n{defs}  </defs>\n"), 1);
        }
        svg.push_str("</svg>\n");
        svg
    }

    pub fn export_svg_file(&self, path: &Path) -> Result<()> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::write(path, self.export_svg())?;
        Ok(())
    }

    pub fn to_ai_prompt(&self) -> String {
        let summary: Vec<String> = self
            .layers
            .iter()
            .map(|l| {
                format!(
                    "- {} ({:?}) at ({:.0},{:.0}) {:.0}x{:.0} fill={}",
                    l.name, l.kind, l.x, l.y, l.w, l.h, l.fill_hex
                )
            })
            .collect();
        format!(
            "@studio:vector `{}` ({:.0}x{:.0}, {} layers):\n{}",
            self.name,
            self.canvas_w,
            self.canvas_h,
            self.layers.len(),
            summary.join("\n")
        )
    }
}

fn regular_polygon_points(cx: f32, cy: f32, r: f32, sides: usize) -> String {
    (0..sides)
        .map(|i| {
            let a = (i as f32 / sides as f32) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            format!("{:.1},{:.1}", cx + r * a.cos(), cy + r * a.sin())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn star_polygon_points(cx: f32, cy: f32, r_out: f32, r_in: f32, spikes: usize) -> String {
    (0..spikes * 2)
        .map(|i| {
            let r = if i % 2 == 0 { r_out } else { r_in };
            let a = (i as f32 / (spikes * 2) as f32) * std::f32::consts::TAU
                - std::f32::consts::FRAC_PI_2;
            format!("{:.1},{:.1}", cx + r * a.cos(), cy + r * a.sin())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

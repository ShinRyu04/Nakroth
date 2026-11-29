use crate::{FleetFormationLayout, FleetState};
use std::f32::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NodePosition {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone)]
pub struct FormationPositionedNode {
    pub id: String,
    pub label: String,
    pub is_hub_root: bool,
    pub pos: NodePosition,
}

#[derive(Debug, Clone)]
pub struct FormationEdge {
    pub from_id: String,
    pub to_id: String,
    pub start: (f32, f32),
    pub end: (f32, f32),
    pub is_active_flow: bool,
}

#[derive(Debug, Clone)]
pub struct FormationCanvasSnapshot {
    pub layout: FleetFormationLayout,
    pub nodes: Vec<FormationPositionedNode>,
    pub edges: Vec<FormationEdge>,
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
}

/// Computes exact 2D GPU canvas positions for all 4 Necoder Fleet Formation layouts
/// (`Hub`, `Fan`, `Tree`, `Card` / Herd Grid) inside a `(canvas_w, canvas_h)` viewport.
pub fn compute_formation_layout(
    fleet: &FleetState,
    canvas_w: f32,
    canvas_h: f32,
) -> FormationCanvasSnapshot {
    let cx = canvas_w * 0.5;
    let cy = canvas_h * 0.5;
    let mut nodes = Vec::new();
    let mut edges = Vec::new();

    let root_w = 160.0;
    let root_h = 56.0;
    let worker_w = 176.0;
    let worker_h = 64.0;

    let root_pos = match fleet.layout {
        FleetFormationLayout::Hub => NodePosition {
            x: cx - root_w * 0.5,
            y: cy - root_h * 0.5,
            width: root_w,
            height: root_h,
        },
        FleetFormationLayout::Fan => NodePosition {
            x: 40.0,
            y: cy - root_h * 0.5,
            width: root_w,
            height: root_h,
        },
        FleetFormationLayout::Tree => NodePosition {
            x: cx - root_w * 0.5,
            y: 36.0,
            width: root_w,
            height: root_h,
        },
        FleetFormationLayout::Card => NodePosition {
            x: 24.0,
            y: 24.0,
            width: root_w,
            height: root_h,
        },
    };

    nodes.push(FormationPositionedNode {
        id: "hub-root".to_string(),
        label: format!("⇋ {} ({} agents)", fleet.project_name, fleet.tasks.len()),
        is_hub_root: true,
        pos: root_pos,
    });

    let n = fleet.tasks.len();
    for (i, task) in fleet.tasks.iter().enumerate() {
        let pos = match fleet.layout {
            FleetFormationLayout::Hub => {
                let radius = (canvas_w.min(canvas_h) * 0.34).max(160.0);
                let angle = (i as f32 / n.max(1) as f32) * 2.0 * PI - PI * 0.5;
                NodePosition {
                    x: cx + radius * angle.cos() - worker_w * 0.5,
                    y: cy + radius * angle.sin() - worker_h * 0.5,
                    width: worker_w,
                    height: worker_h,
                }
            }
            FleetFormationLayout::Fan => {
                let spread = PI * 0.72;
                let frac = if n <= 1 {
                    0.5
                } else {
                    i as f32 / (n - 1) as f32
                };
                let angle = -spread * 0.5 + frac * spread;
                let radius = (canvas_w * 0.42).max(220.0);
                NodePosition {
                    x: 40.0 + root_w + radius * angle.cos() - worker_w * 0.5,
                    y: cy + radius * angle.sin() - worker_h * 0.5,
                    width: worker_w,
                    height: worker_h,
                }
            }
            FleetFormationLayout::Tree => {
                let depth = if task.parent_id.is_some() { 2.0 } else { 1.0 };
                let col_spacing = worker_w + 28.0;
                let total_w = (n as f32) * col_spacing;
                let start_x = (cx - total_w * 0.5).max(20.0);
                NodePosition {
                    x: start_x + (i as f32) * col_spacing,
                    y: 36.0 + depth * 116.0,
                    width: worker_w,
                    height: worker_h,
                }
            }
            FleetFormationLayout::Card => {
                let cols = ((canvas_w - 48.0) / (worker_w + 16.0)).floor().max(1.0) as usize;
                let row = i / cols;
                let col = i % cols;
                NodePosition {
                    x: 24.0 + (col as f32) * (worker_w + 16.0),
                    y: 100.0 + (row as f32) * (worker_h + 16.0),
                    width: worker_w,
                    height: worker_h,
                }
            }
        };

        let parent_id = task.parent_id.clone().unwrap_or_else(|| "hub-root".to_string());
        let parent_pos = nodes
            .iter()
            .find(|nd| nd.id == parent_id)
            .map(|nd| nd.pos)
            .unwrap_or(root_pos);

        edges.push(FormationEdge {
            from_id: parent_id,
            to_id: task.id.clone(),
            start: (parent_pos.x + parent_pos.width * 0.5, parent_pos.y + parent_pos.height * 0.5),
            end: (pos.x + pos.width * 0.5, pos.y + pos.height * 0.5),
            is_active_flow: task.status == crate::WorkerStatus::Working,
        });

        nodes.push(FormationPositionedNode {
            id: task.id.clone(),
            label: format!("{} ({})", task.title, task.branch_name),
            is_hub_root: false,
            pos,
        });
    }

    FormationCanvasSnapshot {
        layout: fleet.layout,
        nodes,
        edges,
        pan_x: 0.0,
        pan_y: 0.0,
        zoom: 1.0,
    }
}

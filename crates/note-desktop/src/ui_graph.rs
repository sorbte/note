//! Full-vault / current-note-neighborhood link graph view (egui self-drawn).
//!
//! The native graph is a monochrome 3D star map: notes float in free chain
//! clusters anchored around the view centre (never a central note), edges
//! fade towards their active or higher-degree end and the layout, filters and
//! the selected node's details live in foreground overlays. View state is
//! kept in egui's temporary data store so `NoteApp` does not need extra fields.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_4, TAU};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Key, Layout, Mesh, Order,
    Pos2, Rect, Response, RichText, Role, Sense, Shape, Stroke, TextEdit, Ui, Vec2, WidgetInfo,
};
use note_core::links::LinkKind;

use crate::app::NoteApp;
use crate::browse::NoteListItem;
use crate::graph::{GraphFilter, GraphLayout, GraphViewData, GraphViewNode};
use crate::metadata_form::kind_label;
use crate::runtime_glue::try_update_settings;
use crate::ui_icons::Icon;
use crate::ui_theme::{self, FAINT, HAIRLINE, MODAL, MUTED, TEXT, TEXT_SOFT};

// ───────────────────────────── 星图常量 ─────────────────────────────

/// 3.15°/s in radians per second.
const ROTATION_RATE: f32 = 0.054_978;
const INITIAL_YAW: f32 = -0.3;
const INITIAL_PITCH: f32 = 0.17;
/// ≈ 72°, the vertical drag limit.
const MAX_PITCH: f32 = 1.256_637_2;
const ZOOM_MIN: f32 = 0.5;
const ZOOM_MAX: f32 = 3.0;
const ZOOM_STEP: f32 = 1.25;
/// Design reference spread at 960×700 and 105% fit.
const GRAPH_SPREAD: f32 = 290.0;
/// Perspective strength (`1 / (1 + depth * PERSPECTIVE)`).
const PERSPECTIVE: f32 = 0.16;
const FIT_SAMPLES: usize = 48;

// Safe region (relative to the canvas) the star may use at 100% zoom. It keeps
// nodes clear of the title block, the bottom hint and the zoom group.
const SAFE_LEFT: f32 = 46.0;
const SAFE_RIGHT: f32 = 76.0;
const SAFE_TOP: f32 = 78.0;
const SAFE_BOTTOM: f32 = 60.0;

// Free chain layout: every note has its own deterministic position around a
// tag-group anchor. Anchors sit on a ring around the view origin (never at the
// origin for more than one group) and nodes in the same group fan out over
// different heights, so no article is privileged as "the centre".
const ANCHOR_SLOTS: usize = 5;
const ANCHOR_RADIUS: f32 = 0.86;
const ANCHOR_Y_SQUASH: f32 = 0.84;
const ANCHOR_Z: [f32; ANCHOR_SLOTS] = [0.42, -0.29, 0.20, -0.35, 0.06];
const GROUP_NODE_SPREAD: f32 = 0.36;
const GOLDEN_ANGLE: f32 = 2.399_963_2;
const STAR_SEED_JITTER: f32 = 0.10;
const SALT_STAR_X: u64 = 131;
const SALT_STAR_Y: u64 = 137;
const SALT_STAR_Z: u64 = 139;
const FORCE_ITERATIONS: usize = 260;
const FORCE_ANCHOR_PULL: f32 = 0.085;
const FORCE_REPULSION: f32 = 0.0045;
const FORCE_REPULSION_SOFT: f32 = 0.03;
const FORCE_EDGE_LENGTH: f32 = 0.50;
const FORCE_EDGE_PULL: f32 = 0.03;
const FORCE_MAX_STEP: f32 = 0.035;
/// The settled constellation is scaled so its furthest node is this far from
/// the centroid; the existing fit pass then fits it into the safe region.
const FREE_CLOUD_RADIUS: f32 = 1.12;

// Grid layout: cells around an empty centre cell (no hub is placed at origin).
const GRID_SPACING: f32 = 0.62;
const SALT_GRID_X: u64 = 101;
const SALT_GRID_Y: u64 = 103;
const SALT_GRID_Z: u64 = 107;

const HINT_TEXT: &str = "拖动旋转 · 滚轮缩放 · 点击节点查看";
const HINT_FONT_PX: f32 = 11.0;
const LABEL_FONT_PX: f32 = 11.0;
const LABEL_MAX_WIDTH: f32 = 180.0;
const LABEL_TOP_OFFSET: f32 = 16.0;
/// Besides the active note, labels are shown for the current note and for
/// notes hot enough to read as constellation landmarks (matching the
/// reference's sparse label rule).
const HOT_LABEL_DEGREE: usize = 4;
const MENU_WIDTH: f32 = 252.0;
const MENU_INNER_WIDTH: f32 = 232.0;
const DETAIL_WIDTH: f32 = 304.0;
const DETAIL_INSET: f32 = 24.0;

const DUST_COUNT: usize = 72;

// ───────────────────────────── 临时状态 ─────────────────────────────

/// View state kept in egui's temporary data store (not a `NoteApp` field).
#[derive(Clone)]
struct GraphUiState {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    selected: Option<String>,
    menu_open: bool,
    /// Time of the previous rendered frame, used for frame-rate independent rotation.
    last_frame: Option<Instant>,
    /// Animation clock for the slow edge glints; only advances while drifting.
    anim_time: f32,
    /// True when the tag filter text was edited but not yet persisted.
    tag_edited: bool,
    /// Overlay bounds from the previous frame, used to keep wheel zoom out of them.
    prev_card_rect: Option<Rect>,
    prev_controls_rect: Option<Rect>,
    /// Signature of the inputs the cached free-layout was solved for.
    layout_key: Option<String>,
    /// Settled 3D coordinates; solving the force layout every frame would be
    /// wasteful, so it is only recomputed when nodes, edges, tags or layout change.
    layout_coords: Vec<[f32; 3]>,
}

impl Default for GraphUiState {
    fn default() -> Self {
        Self {
            yaw: INITIAL_YAW,
            pitch: INITIAL_PITCH,
            zoom: 1.0,
            selected: None,
            menu_open: false,
            last_frame: None,
            anim_time: 0.0,
            tag_edited: false,
            prev_card_rect: None,
            prev_controls_rect: None,
            layout_key: None,
            layout_coords: Vec::new(),
        }
    }
}

fn graph_state_id() -> Id {
    Id::unique("note-desktop.graph-view.state")
}

fn node_widget_id(path: &str) -> Id {
    Id::unique(("note-desktop.graph-view.node", path))
}

fn detail_button(label: &str, target: String) -> NeighborButton {
    NeighborButton {
        target,
        label: label.to_owned(),
    }
}

// ───────────────────────────── 详情数据 ─────────────────────────────

struct NeighborButton {
    target: String,
    label: String,
}

struct DetailInfo {
    path: String,
    title: String,
    eyebrow: String,
    tags: Vec<String>,
    degree: usize,
    buttons: Vec<NeighborButton>,
}

fn display_title(node: &GraphViewNode) -> String {
    let title = node.title.trim();
    if title.is_empty() {
        "未命名笔记".to_owned()
    } else {
        title.to_owned()
    }
}

/// Direct neighbours in deterministic edge order, deduplicated.
fn neighbors_of(data: &GraphViewData, path: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for edge in &data.edges {
        let other = if edge.from == path {
            edge.to.as_str()
        } else if edge.to == path {
            edge.from.as_str()
        } else {
            continue;
        };
        if other == path || out.iter().any(|(seen, _)| seen == other) {
            continue;
        }
        if let Some(node) = data.nodes.iter().find(|node| node.path == other) {
            out.push((node.path.clone(), display_title(node)));
        }
    }
    out
}

fn build_detail_info(
    data: &GraphViewData,
    selected: Option<&str>,
    all_items: &[NoteListItem],
    tags_by_path: &HashMap<String, Vec<String>>,
) -> Option<DetailInfo> {
    let selected = selected?;
    let node = data.nodes.iter().find(|node| node.path == selected)?;
    let isolated = node.isolated || node.degree == 0;
    let role = if node.is_focus {
        "当前笔记"
    } else if isolated {
        "孤立节点"
    } else {
        "相连节点"
    };
    let kind = all_items
        .iter()
        .find(|item| item.path == node.path)
        .and_then(|item| item.kind)
        .map(kind_label)
        .unwrap_or("笔记");
    let mut tags: Vec<String> = tags_by_path
        .get(&node.path)
        .map(|tags| {
            tags.iter()
                .filter(|tag| !tag.trim().is_empty())
                .take(3)
                .map(|tag| tag.trim().to_owned())
                .collect()
        })
        .unwrap_or_default();
    if tags.is_empty() {
        tags.push("未分组".to_owned());
    }

    let buttons: Vec<NeighborButton> = neighbors_of(data, &node.path)
        .into_iter()
        .map(|(path, title)| detail_button(&title, path))
        .collect();

    Some(DetailInfo {
        path: node.path.clone(),
        title: display_title(node),
        eyebrow: format!("{kind} · {role}"),
        tags,
        degree: node.degree,
        buttons,
    })
}

// ───────────────────────────── 坐标与投影 ─────────────────────────────

fn hash_unit(text: &str, salt: u64) -> f32 {
    // FNV-1a followed by a SplitMix64 finaliser: deterministic across runs and
    // platforms, and stable when the note list order changes.
    let mut hash = 0xcbf2_9ce4_8422_2325u64 ^ salt;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash ^= hash >> 30;
    hash = hash.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    hash ^= hash >> 27;
    hash = hash.wrapping_mul(0x94d0_49bb_1331_11eb);
    hash ^= hash >> 31;
    let top = (hash >> 40) as u32;
    top as f32 / 16_777_216.0
}

fn base_fit(rect: Rect) -> f32 {
    (rect.width() / 960.0)
        .min(rect.height() / 700.0)
        .clamp(0.05, 1.05)
}

fn perspective(depth: f32) -> f32 {
    1.0 / (1.0 + depth * PERSPECTIVE)
}

/// Rotate around the vertical axis (yaw) and then the horizontal axis (pitch),
/// apply the perspective divide and return `(x, y, depth)` in orbit units.
fn project_point(point: [f32; 3], yaw: f32, pitch: f32) -> (f32, f32, f32) {
    let [x, y, z] = point;
    let (sin_yaw, cos_yaw) = yaw.sin_cos();
    let (sin_pitch, cos_pitch) = pitch.sin_cos();
    let x1 = x * cos_yaw + z * sin_yaw;
    let z1 = -x * sin_yaw + z * cos_yaw;
    let y2 = y * cos_pitch - z1 * sin_pitch;
    let z2 = y * sin_pitch + z1 * cos_pitch;
    let factor = perspective(z2);
    (x1 * factor, y2 * factor, z2)
}

/// The first tag of a note is its layout group; notes without tags share the
/// neutral "未分组" group. Tags are case-folded so "Rust" and "rust" cluster
/// together, while their original spelling is still shown in the detail card.
fn note_group(path: &str, tags_by_path: &HashMap<String, Vec<String>>) -> String {
    tags_by_path
        .get(path)
        .and_then(|tags| {
            tags.iter().find_map(|tag| {
                let tag = tag.trim().trim_start_matches('#').trim();
                (!tag.is_empty()).then(|| tag.to_lowercase())
            })
        })
        .unwrap_or_else(|| "未分组".to_owned())
}

/// Cache signature for the free layout. Node, edge and tag changes (including
/// a filter that removes nodes) invalidate it; selection and hover do not.
fn graph_layout_signature(
    data: &GraphViewData,
    tags_by_path: &HashMap<String, Vec<String>>,
) -> String {
    use std::fmt::Write as _;

    let mut key = String::with_capacity(64 + data.nodes.len() * 40 + data.edges.len() * 36);
    let _ = write!(&mut key, "{:?}|", data.layout);
    for node in &data.nodes {
        let _ = write!(
            &mut key,
            "n:{}:{}:{};",
            node.path,
            node.degree,
            note_group(&node.path, tags_by_path)
        );
    }
    for edge in &data.edges {
        let _ = write!(
            &mut key,
            "e:{}>{}:{}:{};",
            edge.from,
            edge.to,
            edge.kind.as_str(),
            edge.count
        );
    }
    key
}

fn group_anchor(slot: usize, slots: usize) -> [f32; 3] {
    let angle = FRAC_PI_4 + TAU * slot as f32 / slots as f32;
    let (sin, cos) = angle.sin_cos();
    [
        cos * ANCHOR_RADIUS,
        sin * ANCHOR_RADIUS * ANCHOR_Y_SQUASH,
        ANCHOR_Z[slot % ANCHOR_SLOTS],
    ]
}

/// Free chain constellation. Each tag group sits around an anchor on a tilted
/// 3D ring; notes inside one group are spread over different heights instead
/// of sharing a single point. A small deterministic force solve (repulsion +
/// edges + anchor pull) then settles linked notes into loose chains. No note
/// is selected as a hub: nodes, order-independent by path, are merely pulled
/// towards their own group orbits. The settled cloud is centred on its
/// centroid and normalized to `FREE_CLOUD_RADIUS`.
fn free_chain_coords(
    data: &GraphViewData,
    tags_by_path: &HashMap<String, Vec<String>>,
) -> Vec<[f32; 3]> {
    let count = data.nodes.len();
    if count == 0 {
        return Vec::new();
    }
    if count == 1 {
        return vec![[0.0, 0.0, 0.0]];
    }

    let group_for: Vec<String> = data
        .nodes
        .iter()
        .map(|node| note_group(&node.path, tags_by_path))
        .collect();
    let mut groups: Vec<String> = group_for.clone();
    groups.sort();
    groups.dedup();
    let group_count = groups.len();
    let slots = group_count.min(ANCHOR_SLOTS);

    let mut target = vec![[0.0f32; 3]; count];
    for (group_index, group) in groups.iter().enumerate() {
        let anchor = if group_count == 1 {
            [0.0, 0.0, 0.0]
        } else {
            group_anchor(group_index % slots, slots)
        };
        let mut members: Vec<usize> = (0..count)
            .filter(|&index| group_for[index] == *group)
            .collect();
        members.sort_by(|&a, &b| data.nodes[a].path.cmp(&data.nodes[b].path));
        let member_count = members.len();
        for (rank, &index) in members.iter().enumerate() {
            let offset = if member_count == 1 {
                [0.0, 0.0, 0.0]
            } else {
                let fraction = (rank as f32 + 0.5) / member_count as f32;
                let y_offset = (1.0 - 2.0 * fraction) * GROUP_NODE_SPREAD * 0.95;
                let ring = (GROUP_NODE_SPREAD * GROUP_NODE_SPREAD - y_offset * y_offset)
                    .max(0.0)
                    .sqrt();
                let angle = rank as f32 * GOLDEN_ANGLE + group_index as f32 * 1.37;
                let (sin, cos) = angle.sin_cos();
                [cos * ring, y_offset, sin * ring]
            };
            target[index] = [
                anchor[0] + offset[0],
                anchor[1] + offset[1],
                anchor[2] + offset[2],
            ];
        }
    }

    // Force sums and iteration order follow sorted paths, making the settled
    // coordinates independent of the storage order of `data.nodes`.
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by(|&a, &b| data.nodes[a].path.cmp(&data.nodes[b].path));
    let mut positions = vec![[0.0f32; 3]; count];
    for &index in &order {
        let path = data.nodes[index].path.as_str();
        positions[index] = [
            target[index][0] + (hash_unit(path, SALT_STAR_X) - 0.5) * STAR_SEED_JITTER,
            target[index][1] + (hash_unit(path, SALT_STAR_Y) - 0.5) * STAR_SEED_JITTER,
            target[index][2] + (hash_unit(path, SALT_STAR_Z) - 0.5) * STAR_SEED_JITTER,
        ];
    }
    let mut index_by_path: HashMap<&str, usize> = HashMap::with_capacity(count);
    for &index in &order {
        index_by_path.insert(data.nodes[index].path.as_str(), index);
    }
    let edges: Vec<(usize, usize)> = data
        .edges
        .iter()
        .filter_map(|edge| {
            let from = *index_by_path.get(edge.from.as_str())?;
            let to = *index_by_path.get(edge.to.as_str())?;
            (from != to).then_some((from, to))
        })
        .collect();

    for step in 0..FORCE_ITERATIONS {
        let alpha = 1.0 - 0.92 * step as f32 / FORCE_ITERATIONS as f32;
        let mut forces = vec![[0.0f32; 3]; count];
        for &index in &order {
            for axis in 0..3 {
                forces[index][axis] +=
                    (target[index][axis] - positions[index][axis]) * FORCE_ANCHOR_PULL * alpha;
            }
        }
        for (position, &a) in order.iter().enumerate() {
            for &b in &order[position + 1..] {
                let mut delta = [0.0f32; 3];
                let mut distance_sq = 0.0f32;
                for axis in 0..3 {
                    let d = positions[a][axis] - positions[b][axis];
                    delta[axis] = d;
                    distance_sq += d * d;
                }
                let distance = distance_sq.sqrt().max(1e-4);
                let magnitude = FORCE_REPULSION * alpha / (distance_sq + FORCE_REPULSION_SOFT);
                for axis in 0..3 {
                    let force = delta[axis] / distance * magnitude;
                    forces[a][axis] += force;
                    forces[b][axis] -= force;
                }
            }
        }
        for &(a, b) in &edges {
            let mut delta = [0.0f32; 3];
            let mut distance_sq = 0.0f32;
            for axis in 0..3 {
                let d = positions[b][axis] - positions[a][axis];
                delta[axis] = d;
                distance_sq += d * d;
            }
            let distance = distance_sq.sqrt().max(1e-4);
            let magnitude = FORCE_EDGE_PULL * (distance - FORCE_EDGE_LENGTH) / distance * alpha;
            for axis in 0..3 {
                let force = delta[axis] * magnitude;
                forces[a][axis] += force;
                forces[b][axis] -= force;
            }
        }
        for &index in &order {
            for axis in 0..3 {
                positions[index][axis] +=
                    forces[index][axis].clamp(-FORCE_MAX_STEP, FORCE_MAX_STEP);
            }
        }
    }

    let inv_count = 1.0 / count as f32;
    let mut centroid = [0.0f32; 3];
    for &index in &order {
        for axis in 0..3 {
            centroid[axis] += positions[index][axis] * inv_count;
        }
    }
    let mut max_radius = 0.0f32;
    for &index in &order {
        let mut radius_sq = 0.0f32;
        for axis in 0..3 {
            positions[index][axis] -= centroid[axis];
            radius_sq += positions[index][axis] * positions[index][axis];
        }
        max_radius = max_radius.max(radius_sq.sqrt());
    }
    if max_radius > 1e-4 {
        let scale = FREE_CLOUD_RADIUS / max_radius;
        for point in &mut positions {
            for value in point {
                *value *= scale;
            }
        }
    }
    positions
}

fn grid_coords(data: &GraphViewData) -> Vec<[f32; 3]> {
    let count = data.nodes.len();
    if count == 0 {
        return Vec::new();
    }
    if count == 1 {
        return vec![[0.0, 0.0, 0.0]];
    }
    // Cells around an empty origin, ordered by ring and then distance: for
    // seven notes this yields the four cardinal cells plus three corners.
    let mut cells: Vec<(i32, i32)> = Vec::new();
    let mut ring = 1i32;
    while cells.len() < count && ring < 64 {
        let mut layer: Vec<(i32, i32)> = Vec::new();
        for dx in -ring..=ring {
            for dy in -ring..=ring {
                if dx.abs().max(dy.abs()) == ring {
                    layer.push((dx, dy));
                }
            }
        }
        layer.sort_by_key(|(dx, dy)| (dx * dx + dy * dy, dx.abs() + dy.abs(), *dy, *dx));
        cells.extend(layer);
        ring += 1;
    }
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by(|&a, &b| data.nodes[a].path.cmp(&data.nodes[b].path));
    let mut coords = vec![[0.0f32; 3]; count];
    for (slot, &index) in order.iter().enumerate() {
        let Some(&(cx, cy)) = cells.get(slot) else {
            break;
        };
        let node = &data.nodes[index];
        let jitter_x = (hash_unit(&node.path, SALT_GRID_X) - 0.5) * 0.06;
        let jitter_y = (hash_unit(&node.path, SALT_GRID_Y) - 0.5) * 0.06;
        let depth = (hash_unit(&node.path, SALT_GRID_Z) - 0.5) * 0.28;
        coords[index] = [
            cx as f32 * GRID_SPACING + jitter_x,
            cy as f32 * GRID_SPACING + jitter_y,
            depth,
        ];
    }
    coords
}

fn star_coords(data: &GraphViewData, tags_by_path: &HashMap<String, Vec<String>>) -> Vec<[f32; 3]> {
    match data.layout {
        GraphLayout::Circle => free_chain_coords(data, tags_by_path),
        GraphLayout::Grid => grid_coords(data),
    }
}

/// Scale factor (never above 1) so that a full rotation of the deck at the
/// default pitch stays inside the safe region of the canvas at 100% zoom.
fn star_fit_factor(coords: &[[f32; 3]], rect: Rect) -> f32 {
    if coords.len() <= 1 || rect.width() < 8.0 || rect.height() < 8.0 {
        return 1.0;
    }
    let center = rect.center();
    let base_scale = GRAPH_SPREAD * base_fit(rect);
    let samples = if coords.len() > 256 { 12 } else { FIT_SAMPLES };
    let mut max_x = 0.0f32;
    let mut max_up = 0.0f32;
    let mut max_down = 0.0f32;
    for step in 0..samples {
        let yaw = INITIAL_YAW + TAU * step as f32 / samples as f32;
        for point in coords {
            let (px, py, _) = project_point(*point, yaw, INITIAL_PITCH);
            max_x = max_x.max(px.abs());
            max_up = max_up.max(-py);
            max_down = max_down.max(py);
        }
    }
    let avail_left = center.x - rect.left() - SAFE_LEFT;
    let avail_right = rect.right() - SAFE_RIGHT - center.x;
    let avail_top = center.y - rect.top() - SAFE_TOP;
    let avail_bottom = rect.bottom() - SAFE_BOTTOM - center.y;
    let mut factor = 1.0f32;
    let denom_x = max_x * base_scale;
    if denom_x > 0.000_1 && avail_left > 0.0 && avail_right > 0.0 {
        factor = factor.min(avail_left.min(avail_right) / denom_x);
    }
    let denom_up = max_up * base_scale;
    if denom_up > 0.000_1 && avail_top > 0.0 {
        factor = factor.min(avail_top / denom_up);
    }
    let denom_down = max_down * base_scale;
    if denom_down > 0.000_1 && avail_bottom > 0.0 {
        factor = factor.min(avail_bottom / denom_down);
    }
    // A hair of headroom hides sampling error between the fit samples.
    factor.clamp(0.12, 1.0) * 0.995
}

fn zoom_group_rect(rect: Rect) -> Rect {
    let size = Vec2::new(36.0, 67.0);
    Rect::from_min_size(
        Pos2::new(rect.right() - 20.0 - size.x, rect.bottom() - 20.0 - size.y),
        size,
    )
}

fn empty_state_copy(
    data: &GraphViewData,
    filter: &GraphFilter,
    has_current: bool,
) -> (&'static str, &'static str) {
    if data.total_nodes == 0 {
        (
            "图谱还是空的",
            "新建一篇笔记，或在左侧打开已有笔记，链接关系会出现在这里。",
        )
    } else if !filter.tag.trim().is_empty() {
        (
            "没有符合标签的笔记",
            "在右上角的更多菜单里调整或清空标签过滤。",
        )
    } else if filter.neighborhood && !has_current {
        (
            "当前笔记邻域不可用",
            "打开一篇笔记后，可以只看它与直接相邻的笔记。",
        )
    } else if filter.neighborhood {
        (
            "当前笔记还没有可显示的邻域",
            "在右上角的更多菜单里切换到全库，或显示孤立笔记。",
        )
    } else if !filter.show_isolated && data.hidden_isolated > 0 {
        (
            "当前筛选下没有可显示的节点",
            "在右上角的更多菜单里打开「显示孤立笔记」。",
        )
    } else {
        ("没有可显示的笔记", "在右上角的更多菜单里调整筛选条件。")
    }
}

// ───────────────────────────── 绘制助手 ─────────────────────────────

fn white_alpha(alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(245, 245, 245, (alpha.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn gray_rgba(rgb: (u8, u8, u8), alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        rgb.0,
        rgb.1,
        rgb.2,
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

/// Fill a radial gradient as a triangle fan mesh (`stops` go from centre 0.0
/// to the outer radius 1.0, with at least two stops).
fn paint_radial_mesh(
    painter: &egui::Painter,
    center: Pos2,
    rx: f32,
    ry: f32,
    stops: &[(f32, Color32)],
    segments: usize,
) {
    if stops.len() < 2 || segments < 3 || rx <= 0.0 || ry <= 0.0 {
        return;
    }
    let segments_u32 = segments as u32;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, stops[0].1);
    for &(radius, color) in stops.iter().skip(1) {
        for segment in 0..segments {
            let angle = TAU * segment as f32 / segments as f32;
            let (sin, cos) = angle.sin_cos();
            mesh.colored_vertex(
                Pos2::new(center.x + cos * rx * radius, center.y + sin * ry * radius),
                color,
            );
        }
    }
    for segment in 0..segments_u32 {
        let a = 1 + segment;
        let b = 1 + (segment + 1) % segments_u32;
        mesh.add_triangle(0, a, b);
    }
    for ring_index in 2..stops.len() {
        let inner = 1 + ((ring_index - 2) as u32) * segments_u32;
        let outer = 1 + ((ring_index - 1) as u32) * segments_u32;
        for segment in 0..segments_u32 {
            let a = inner + segment;
            let b = inner + (segment + 1) % segments_u32;
            let c = outer + segment;
            let d = outer + (segment + 1) % segments_u32;
            mesh.add_triangle(a, c, b);
            mesh.add_triangle(b, c, d);
        }
    }
    painter.add(Shape::mesh(mesh));
}

fn paint_vertical_gradient(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

fn paint_gradient_line(
    painter: &egui::Painter,
    a: Pos2,
    b: Pos2,
    width: f32,
    start: Color32,
    end: Color32,
) {
    let delta = b - a;
    let length = delta.length();
    if length < 0.01 {
        return;
    }
    let normal = Vec2::new(-delta.y / length, delta.x / length) * (width * 0.5);
    let mut mesh = Mesh::default();
    mesh.colored_vertex(a + normal, start);
    mesh.colored_vertex(a - normal, start);
    mesh.colored_vertex(b - normal, end);
    mesh.colored_vertex(b + normal, end);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

fn paint_dashed_fade(
    painter: &egui::Painter,
    a: Pos2,
    b: Pos2,
    width: f32,
    alpha_start: f32,
    alpha_end: f32,
) {
    let delta = b - a;
    let length = delta.length();
    if length < 1.0 {
        return;
    }
    let unit = delta / length;
    let dash = 5.0f32;
    let gap = 4.0f32;
    let mut cursor = 0.0f32;
    while cursor < length {
        let dash_end = (cursor + dash).min(length);
        let t0 = cursor / length;
        let t1 = dash_end / length;
        let alpha = alpha_start + (alpha_end - alpha_start) * ((t0 + t1) * 0.5);
        painter.line_segment(
            [a + unit * cursor, a + unit * dash_end],
            Stroke::new(width.max(0.8), white_alpha(alpha)),
        );
        cursor += dash + gap;
    }
}

fn paint_graph_background(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, 0.0, Color32::from_rgb(12, 12, 12));
    let glow_center = Pos2::new(rect.center().x, rect.top() + rect.height() * 0.48);
    // Deep charcoal glow: #181818 → #111111 → #0c0c0c.
    paint_radial_mesh(
        painter,
        glow_center,
        rect.width() * 0.72,
        rect.height() * 0.70,
        &[
            (0.0, Color32::from_rgb(24, 24, 24)),
            (0.58, Color32::from_rgb(17, 17, 17)),
            (1.0, Color32::from_rgb(12, 12, 12)),
        ],
        64,
    );
    // Very subtle white sheen at the top-centre of the paper.
    let sheen_center = Pos2::new(rect.center().x, rect.top() + rect.height() * 0.47);
    paint_radial_mesh(
        painter,
        sheen_center,
        rect.width() * 0.465,
        rect.height() * 0.435,
        &[
            (0.0, Color32::from_rgba_unmultiplied(255, 255, 255, 15)),
            (0.45, Color32::from_rgba_unmultiplied(255, 255, 255, 4)),
            (1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 0)),
        ],
        64,
    );
    // Vignette toward the edges.
    paint_radial_mesh(
        painter,
        glow_center,
        rect.width() * 0.78,
        rect.height() * 0.78,
        &[
            (0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 0)),
            (0.5, Color32::from_rgba_unmultiplied(0, 0, 0, 0)),
            (1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 96)),
        ],
        64,
    );
    // Scrims keep the heading, stats, hint and controls readable over the stars.
    let top_height = (rect.height() * 0.24).min(124.0);
    paint_vertical_gradient(
        painter,
        Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.top() + top_height)),
        Color32::from_rgba_unmultiplied(8, 8, 8, 150),
        Color32::from_rgba_unmultiplied(8, 8, 8, 0),
    );
    let bottom_height = (rect.height() * 0.22).min(104.0);
    paint_vertical_gradient(
        painter,
        Rect::from_min_max(
            Pos2::new(rect.left(), rect.bottom() - bottom_height),
            rect.max,
        ),
        Color32::from_rgba_unmultiplied(8, 8, 8, 0),
        Color32::from_rgba_unmultiplied(8, 8, 8, 138),
    );
}

fn next_dust_unit(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_add(0x6d2b_79f5);
    let mut value = *seed;
    value = (value ^ (value >> 15)).wrapping_mul(value | 1);
    value ^= value.wrapping_add((value ^ (value >> 7)).wrapping_mul(value | 61));
    let bits = (value ^ (value >> 14)) as f32;
    bits / 4_294_967_295.0
}

/// 72 tiny drifting dust motes rendered in the same orbit as the notes.
fn paint_dust(painter: &egui::Painter, rect: Rect, yaw: f32, pitch: f32, scale: f32) {
    let mut seed = 0x9e37_79b9u32;
    let center = rect.center();
    for _ in 0..DUST_COUNT {
        let x = (next_dust_unit(&mut seed) * 2.0 - 1.0) * 2.35;
        let y = (next_dust_unit(&mut seed) * 2.0 - 1.0) * 1.7;
        let z = (next_dust_unit(&mut seed) * 2.0 - 1.0) * 1.6;
        let size = 0.5 + next_dust_unit(&mut seed);
        let alpha = 0.10 + next_dust_unit(&mut seed) * 0.22;
        let (px, py, depth) = project_point([x, y, z], yaw, pitch);
        let persp = perspective(depth);
        let pos = Pos2::new(center.x + px * scale, center.y + py * scale);
        if pos.x < rect.left() - 8.0
            || pos.x > rect.right() + 8.0
            || pos.y < rect.top() - 8.0
            || pos.y > rect.bottom() + 8.0
        {
            continue;
        }
        let depth_weight = (persp * 0.82).clamp(0.38, 1.0);
        let radius = size * (0.72 + persp * 0.28);
        painter.circle_filled(
            pos,
            radius.max(0.35),
            Color32::from_rgba_unmultiplied(
                236,
                236,
                236,
                ((alpha * depth_weight).clamp(0.0, 1.0) * 255.0).round() as u8,
            ),
        );
    }
}

fn ellipsize_in(painter: &egui::Painter, text: &str, font: &FontId, max_width: f32) -> String {
    let full = text.to_owned();
    if painter
        .layout_no_wrap(full.clone(), font.clone(), Color32::WHITE)
        .size()
        .x
        <= max_width
    {
        return full;
    }
    let chars: Vec<char> = text.chars().collect();
    let mut low = 0usize;
    let mut high = chars.len();
    while low < high {
        let mid = (low + high).div_ceil(2);
        let mut candidate: String = chars[..mid].iter().collect();
        candidate.push('…');
        if painter
            .layout_no_wrap(candidate, font.clone(), Color32::WHITE)
            .size()
            .x
            <= max_width
        {
            low = mid;
        } else {
            high = mid.saturating_sub(1);
        }
    }
    if low == 0 {
        "…".to_owned()
    } else {
        let mut candidate: String = chars[..low].iter().collect();
        candidate.push('…');
        candidate
    }
}

fn paint_node_label(painter: &egui::Painter, pos: Pos2, title: &str, color: Color32) {
    let font = FontId::new(LABEL_FONT_PX, ui_theme::family_regular());
    let label = ellipsize_in(painter, title, &font, LABEL_MAX_WIDTH);
    let top = Pos2::new(pos.x, pos.y + LABEL_TOP_OFFSET);
    painter.text(
        top + Vec2::new(0.0, 1.4),
        Align2::CENTER_TOP,
        &label,
        font.clone(),
        Color32::from_rgba_unmultiplied(0, 0, 0, 200),
    );
    painter.text(top, Align2::CENTER_TOP, &label, font, color);
}

fn paint_bottom_hint(painter: &egui::Painter, rect: Rect) {
    let font = FontId::new(HINT_FONT_PX, ui_theme::family_regular());
    let pos = Pos2::new(rect.center().x, rect.bottom() - 22.0);
    painter.text(
        pos + Vec2::new(0.0, 1.2),
        Align2::CENTER_BOTTOM,
        HINT_TEXT,
        font.clone(),
        Color32::from_rgba_unmultiplied(0, 0, 0, 210),
    );
    painter.text(pos, Align2::CENTER_BOTTOM, HINT_TEXT, font, FAINT);
}

// ───────────────────────────── UI 小部件 ─────────────────────────────

fn section_caption(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(10.5).color(FAINT));
}

fn menu_divider(ui: &mut Ui) {
    ui.add_space(4.0);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, HAIRLINE);
    ui.add_space(4.0);
}

fn menu_option_row(ui: &mut Ui, label: &str, selected: bool, enabled: bool) -> Response {
    let width = ui.available_width();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 28.0), sense);
    let hovered = enabled && ui_theme::hand_cursor(ui, &response);
    let pressed = enabled && response.is_pointer_button_down_on();
    let fill = if selected {
        Color32::from_rgba_unmultiplied(255, 255, 255, if pressed { 38 } else { 24 })
    } else if hovered || pressed {
        Color32::from_rgba_unmultiplied(255, 255, 255, if pressed { 26 } else { 13 })
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
    }
    let color = if !enabled {
        Color32::from_rgb(96, 96, 96)
    } else if selected || hovered {
        TEXT
    } else {
        TEXT_SOFT
    };
    ui.painter().text(
        Pos2::new(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::new(12.0, ui_theme::family_regular()),
        color,
    );
    if selected {
        let check_rect = Rect::from_center_size(
            Pos2::new(rect.right() - 17.0, rect.center().y),
            Vec2::splat(14.0),
        );
        Icon::Check.paint(ui.painter(), check_rect, color, 1.6);
    }
    if pressed {
        ui_theme::press_feedback(ui, rect, 7, &response);
    }
    let response = if enabled {
        response
    } else {
        response.on_hover_text("当前不可用")
    };
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, label));
    response
}

fn menu_toggle_row(ui: &mut Ui, label: &str, value: &mut bool) -> Response {
    let width = ui.available_width();
    let inner = ui.allocate_ui_with_layout(
        Vec2::new(width, 28.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.label(RichText::new(label).size(12.0).color(TEXT_SOFT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui_theme::switch(ui, value, true)
            })
            .inner
        },
    );
    inner.inner
}

fn zoom_button(ui: &mut Ui, glyph: &str, enabled: bool, tooltip: &str) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(26.0, 26.0), sense);
    let hovered = enabled && ui_theme::hand_cursor(ui, &response);
    let pressed = enabled && response.is_pointer_button_down_on();
    if hovered || pressed {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(7),
            Color32::from_rgba_unmultiplied(255, 255, 255, if pressed { 38 } else { 23 }),
        );
    }
    let color = if !enabled {
        Color32::from_rgb(78, 78, 78)
    } else if hovered || pressed {
        TEXT
    } else {
        MUTED
    };
    // The design's graph zoom controls are 16px text glyphs (− / ＋), not
    // icon-sprite symbols; keep them that way.
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        FontId::new(16.0, ui_theme::family_regular()),
        color,
    );
    if pressed {
        ui_theme::press_feedback(ui, rect, 7, &response);
    }
    response.on_hover_text(tooltip)
}

fn tag_chip(ui: &mut Ui, text: &str) {
    egui::Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 16))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).color(TEXT_SOFT));
        });
}

fn neighbor_button(ui: &mut Ui, label: &str, icon: Icon, max_width: f32) -> Response {
    let font = FontId::new(11.0, ui_theme::family_regular());
    let text = ellipsize_in(ui.painter(), label, &font, (max_width - 30.0).max(40.0));
    let text_width = ui
        .painter()
        .layout_no_wrap(text.clone(), font.clone(), Color32::WHITE)
        .size()
        .x;
    let width = (text_width + 30.0).min(max_width).max(58.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::click());
    let hovered = ui_theme::hand_cursor(ui, &response);
    let pressed = response.is_pointer_button_down_on();
    let fill = if pressed {
        Color32::from_rgba_unmultiplied(255, 255, 255, 44)
    } else if hovered {
        Color32::from_rgba_unmultiplied(255, 255, 255, 28)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 15)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(7), fill);
    let icon_color = if hovered || pressed { TEXT_SOFT } else { FAINT };
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 13.0, rect.center().y),
        Vec2::splat(11.0),
    );
    icon.paint(painter, icon_rect, icon_color, 1.5);
    let text_color = if hovered || pressed { TEXT } else { TEXT_SOFT };
    painter.text(
        Pos2::new(rect.left() + 21.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        font,
        text_color,
    );
    if pressed {
        ui_theme::press_feedback(ui, rect, 7, &response);
    }
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    response
}

// ───────────────────────────── NoteApp 渲染 ─────────────────────────────

impl NoteApp {
    fn persist_graph_prefs(&mut self) {
        let mut settings = self.runtime.settings().clone();
        let layout = self.graph_filter.layout.as_str().to_string();
        let tag = self.graph_filter.tag.trim().to_string();
        if settings.ui.graph_layout == layout
            && settings.ui.graph_show_isolated == self.graph_filter.show_isolated
            && settings.ui.graph_show_broken == self.graph_filter.show_broken
            && settings.ui.graph_tag_filter == tag
        {
            return;
        }
        settings.ui.graph_layout = layout;
        settings.ui.graph_show_isolated = self.graph_filter.show_isolated;
        settings.ui.graph_show_broken = self.graph_filter.show_broken;
        settings.ui.graph_tag_filter = tag;
        match try_update_settings(&mut self.runtime, settings) {
            Ok(_) => self.graph_error = None,
            Err(err) => self.graph_error = Some(err),
        }
    }

    pub(crate) fn render_graph_view(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let rect = ui.available_rect_before_wrap();
        if rect.width() < 8.0 || rect.height() < 8.0 {
            return;
        }

        // Clone everything read from `self` up front; actions mutate `self` only
        // after every UI closure has finished.
        let data = self.graph_data.clone();
        let filter_before = self.graph_filter.clone();
        let has_current = self.session.is_some();
        let graph_error = self.graph_error.clone();
        let mut st = ctx.data_mut(|store| {
            store
                .get_temp_mut_or_insert_with(graph_state_id(), GraphUiState::default)
                .clone()
        });
        if let Some(selected) = st.selected.as_deref()
            && !data.nodes.iter().any(|node| node.path == selected)
        {
            st.selected = None;
        }

        // The canvas owns the whole available rect. Node hit targets are
        // registered separately on top of it (32×32 click regions).
        let pointer_pos = ctx.input(|input| input.pointer.hover_pos());
        let canvas_response = ui.allocate_rect(rect, Sense::click_and_drag());
        let over_foreground = pointer_pos.is_some_and(|pos| {
            ctx.layer_id_at(pos)
                .is_some_and(|layer| layer.order != Order::Background)
        });
        let canvas_cursor = if canvas_response.dragged() {
            CursorIcon::Grabbing
        } else if over_foreground {
            CursorIcon::Default
        } else {
            CursorIcon::Grab
        };
        let _ = canvas_response.clone().on_hover_cursor(canvas_cursor);

        // ── Input: zoom and drag ──────────────────────────────────────
        let scroll_y = ctx.input(|input| input.smooth_scroll_delta.y);
        if !data.nodes.is_empty() && scroll_y.abs() > 0.01 {
            let blocked = st.menu_open
                || pointer_pos.is_none_or(|pos| {
                    !rect.contains(pos)
                        || st.prev_controls_rect.is_some_and(|r| r.contains(pos))
                        || zoom_group_rect(rect).contains(pos)
                        || (st.selected.is_some()
                            && st.prev_card_rect.is_some_and(|r| r.contains(pos)))
                });
            if !blocked {
                let factor = (-scroll_y * 0.001).exp();
                st.zoom = (st.zoom * factor).clamp(ZOOM_MIN, ZOOM_MAX);
            }
        }
        if canvas_response.dragged() {
            let delta = canvas_response.drag_delta();
            if delta != Vec2::ZERO {
                st.yaw += delta.x * 0.0055;
                st.pitch = (st.pitch + delta.y * 0.0055).clamp(-MAX_PITCH, MAX_PITCH);
            }
        }

        // ── Layout and projection for this frame ──────────────────────
        let layout_key = graph_layout_signature(&data, &self.tags_by_path);
        if st.layout_key.as_deref() != Some(layout_key.as_str()) {
            st.layout_coords = star_coords(&data, &self.tags_by_path);
            st.layout_key = Some(layout_key);
        }
        let coords = st.layout_coords.clone();
        let fit_base = base_fit(rect);
        let fit_factor = star_fit_factor(&coords, rect);
        let scale = GRAPH_SPREAD * fit_base * fit_factor * st.zoom;
        let center = rect.center();
        let mut projected: Vec<(Pos2, f32, f32)> = Vec::with_capacity(coords.len());
        for point in &coords {
            let (px, py, depth) = project_point(*point, st.yaw, st.pitch);
            // Deliberately no edge clamp: when zoomed in or tilted, off-screen
            // nodes should leave the viewport like a free camera, not stick
            // to the canvas border.
            let pos = Pos2::new(center.x + px * scale, center.y + py * scale);
            projected.push((pos, perspective(depth), depth));
        }

        // Register nodes from far to near so nearer nodes win overlapping hits.
        let mut depth_order: Vec<usize> = (0..data.nodes.len()).collect();
        depth_order.sort_by(|&a, &b| {
            let da = projected.get(a).map_or(0.0, |entry| entry.2);
            let db = projected.get(b).map_or(0.0, |entry| entry.2);
            db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut node_responses: Vec<Option<Response>> = vec![None; data.nodes.len()];
        for &idx in &depth_order {
            let (pos, _, _) = projected[idx];
            let node = &data.nodes[idx];
            let hit_rect = Rect::from_center_size(pos, Vec2::splat(32.0));
            let response = ui
                .interact(hit_rect, node_widget_id(&node.path), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            node_responses[idx] = Some(response);
        }
        let mut hovered_node: Option<usize> = None;
        let mut focused_node: Option<usize> = None;
        let mut clicked_node: Option<usize> = None;
        for &idx in &depth_order {
            if let Some(response) = &node_responses[idx] {
                if response.hovered() {
                    hovered_node = Some(idx);
                }
                if response.has_focus() {
                    focused_node = Some(idx);
                }
                if response.clicked() {
                    clicked_node = Some(idx);
                }
            }
        }

        // ── Selection, keyboard and blank-canvas gestures ─────────────
        let previous_selected = st.selected.clone();
        let pressed_escape = ctx.input(|input| input.key_pressed(Key::Escape));
        let menu_open_at_start = st.menu_open;
        let mut focus_return: Option<String> = None;
        let mut surrender_node_focus = false;

        if let Some(idx) = clicked_node {
            st.selected = Some(data.nodes[idx].path.clone());
        } else if canvas_response.double_clicked() || canvas_response.triple_clicked() {
            // Double-click on empty canvas: reset pose and zoom.
            st.yaw = INITIAL_YAW;
            st.pitch = INITIAL_PITCH;
            st.zoom = 1.0;
            st.selected = None;
            surrender_node_focus = true;
        } else if canvas_response.clicked() {
            if st.selected.take().is_some() {
                surrender_node_focus = true;
            }
            if focused_node.is_some() {
                surrender_node_focus = true;
            }
        }
        if pressed_escape && !menu_open_at_start && st.selected.is_some() {
            focus_return = st.selected.take();
        }
        if surrender_node_focus {
            let focused_id = focused_node
                .and_then(|idx| node_responses[idx].as_ref().map(|response| response.id))
                .or_else(|| previous_selected.as_deref().map(node_widget_id));
            if let Some(id) = focused_id {
                ctx.memory_mut(|memory| memory.surrender_focus(id));
            }
        }

        // ── Drift timing ──────────────────────────────────────────────
        let dragging = canvas_response.dragged();
        let paused = hovered_node.is_some()
            || focused_node.is_some()
            || dragging
            || st.selected.is_some()
            || st.menu_open;
        let now = Instant::now();
        let dt = st
            .last_frame
            .map(|last| now.saturating_duration_since(last).as_secs_f32())
            .unwrap_or(0.0)
            .clamp(0.0, 0.06);
        st.last_frame = Some(now);
        let animating = !paused && !data.nodes.is_empty();

        // ── Paint the star map ───────────────────────────────────────
        let painter = ui.painter().with_clip_rect(rect);
        paint_graph_background(&painter, rect);
        paint_dust(&painter, rect, st.yaw, st.pitch, scale);

        let index_by_path: HashMap<&str, usize> = data
            .nodes
            .iter()
            .enumerate()
            .map(|(index, node)| (node.path.as_str(), index))
            .collect();
        let selected_path = st.selected.as_deref();
        let selected_idx = selected_path.and_then(|path| index_by_path.get(path).copied());
        // Hover takes precedence over keyboard focus, which takes precedence
        // over the persistent selection (matching the design prototype).
        let active_idx = hovered_node.or(focused_node).or(selected_idx);

        let mut related = vec![false; data.nodes.len()];
        if let Some(active) = active_idx {
            related[active] = true;
            let active_path = data.nodes[active].path.as_str();
            for edge in &data.edges {
                let other = if edge.from == active_path {
                    edge.to.as_str()
                } else if edge.to == active_path {
                    edge.from.as_str()
                } else {
                    continue;
                };
                if let Some(&other_idx) = index_by_path.get(other) {
                    related[other_idx] = true;
                }
            }
        } else {
            related.fill(true);
        }

        // Edges first: faded gradient lines, with a slow glint per edge.
        for (edge_index, edge) in data.edges.iter().enumerate() {
            let (Some(&from_idx), Some(&to_idx)) = (
                index_by_path.get(edge.from.as_str()),
                index_by_path.get(edge.to.as_str()),
            ) else {
                continue;
            };
            if from_idx == to_idx {
                continue;
            }
            let incident = active_idx.is_some_and(|active| active == from_idx || active == to_idx);
            let dimmed = active_idx.is_some() && !incident;
            // Fade outwards: from the active node, or from the higher-degree end.
            let reverse = if active_idx == Some(from_idx) {
                false
            } else if active_idx == Some(to_idx) {
                true
            } else {
                data.nodes[to_idx].degree > data.nodes[from_idx].degree
            };
            let (start_idx, end_idx) = if reverse {
                (to_idx, from_idx)
            } else {
                (from_idx, to_idx)
            };
            let (base_start, base_end) = if active_idx.is_none() {
                (0.25, 0.08)
            } else if incident {
                (0.56, 0.22)
            } else {
                (0.035, 0.02)
            };
            let average_persp =
                ((projected[from_idx].1 + projected[to_idx].1) * 0.5).clamp(0.72, 1.12);
            let (kind_alpha, kind_width, dashed) = match edge.kind {
                LinkKind::Wikilink => (1.0f32, 1.0f32, false),
                LinkKind::Standard => (0.80, 0.9, false),
                LinkKind::BlockRef => (0.95, 1.0, true),
                LinkKind::Embed => (1.0, 1.35, false),
            };
            let multiplicity = 1.0 + 0.06 * edge.count.saturating_sub(1).min(3) as f32;
            let alpha_start = base_start * average_persp * kind_alpha * multiplicity;
            let alpha_end = base_end * average_persp * kind_alpha * multiplicity;
            let width = (if incident && active_idx.is_some() {
                1.25
            } else {
                1.0
            }) * kind_width
                * multiplicity.sqrt().min(1.25);
            let a = projected[start_idx].0;
            let b = projected[end_idx].0;
            if dashed {
                paint_dashed_fade(&painter, a, b, width, alpha_start, alpha_end);
            } else {
                if incident && active_idx.is_some() {
                    painter.line_segment(
                        [a, b],
                        Stroke::new(width + 1.8, white_alpha(alpha_start * 0.14)),
                    );
                }
                paint_gradient_line(
                    &painter,
                    a,
                    b,
                    width,
                    white_alpha(alpha_start),
                    white_alpha(alpha_end),
                );
            }
            if !dimmed {
                let progress = (st.anim_time * 0.045 + edge_index as f32 * 0.27).rem_euclid(1.0);
                let glint_pos = a + (b - a) * progress;
                let active_edge = incident && active_idx.is_some();
                let glint_radius = if active_edge { 1.85 } else { 1.15 };
                let glint_alpha =
                    (if active_edge { 0.88 } else { 0.5 }) * average_persp * kind_alpha;
                painter.circle_filled(glint_pos, glint_radius, white_alpha(glint_alpha));
            }
        }

        // Nodes, far to near.
        let max_degree = data
            .nodes
            .iter()
            .map(|node| node.degree)
            .max()
            .unwrap_or(1)
            .max(1) as f32;
        let fit_weight = fit_base.clamp(0.84, 1.08);
        let zoom_weight = st.zoom.powf(0.7);
        for &idx in &depth_order {
            let node = &data.nodes[idx];
            let (pos, persp, _depth) = projected[idx];
            let isolated = node.isolated || node.degree == 0;
            let is_related = related[idx];
            let active = active_idx == Some(idx);
            let is_selected = selected_path == Some(node.path.as_str());
            let heat = (node.degree as f32 / max_degree).clamp(0.0, 1.0);
            // Size follows link count (the reference's "heat") instead of a
            // single hub flag, so several busy notes can glow at once.
            let base_radius = if isolated {
                2.1
            } else {
                (3.1 + 0.8 * node.degree as f32).min(8.4)
            };
            let radius = base_radius * fit_weight * zoom_weight * persp;
            let dim = if is_related { 1.0 } else { 0.24 };

            // Soft halo.
            let (glow_factor, glow_base) = if isolated {
                (3.6, 0.10)
            } else {
                (4.2 + 1.8 * heat, 0.15 + 0.15 * heat)
            };
            let glow_strength = glow_base * if is_related { 1.0 } else { 0.28 } * dim;
            let glow_radius = radius * glow_factor;
            if glow_strength > 0.002 && glow_radius > 1.5 {
                paint_radial_mesh(
                    &painter,
                    pos,
                    glow_radius,
                    glow_radius,
                    &[
                        (0.0, gray_rgba((255, 255, 255), glow_strength)),
                        (0.36, gray_rgba((255, 255, 255), glow_strength * 0.30)),
                        (1.0, gray_rgba((255, 255, 255), 0.0)),
                    ],
                    20,
                );
            }

            let rgb = if isolated {
                (158, 158, 158)
            } else if active || is_selected {
                (246, 246, 246)
            } else {
                (221, 221, 221)
            };
            painter.circle_filled(pos, radius.max(1.2), gray_rgba(rgb, dim));

            if isolated {
                let ring_radius = radius + 2.8 * fit_weight * zoom_weight * persp;
                painter.circle_stroke(pos, ring_radius, Stroke::new(0.8, white_alpha(0.24 * dim)));
            }
            if active {
                let ring_alpha = if is_selected { 0.66 } else { 0.46 };
                painter.circle_stroke(
                    pos,
                    radius + if is_selected { 7.2 } else { 6.4 },
                    Stroke::new(1.0, white_alpha(ring_alpha)),
                );
            }
        }

        // Labels: the current note and hot notes stay named as landmarks;
        // hovered / focused / selected nodes reveal or emphasise their names.
        // Neighbours only brighten their dots and edges.
        for pass_active in [false, true] {
            for &idx in &depth_order {
                let node = &data.nodes[idx];
                let is_selected = selected_path == Some(node.path.as_str());
                let emphasized = active_idx == Some(idx) || is_selected;
                if emphasized != pass_active {
                    continue;
                }
                let show = emphasized || node.is_focus || node.degree >= HOT_LABEL_DEGREE;
                if !show {
                    continue;
                }
                let bright = emphasized || hovered_node == Some(idx) || focused_node == Some(idx);
                let color = if bright {
                    TEXT
                } else if related[idx] {
                    TEXT_SOFT
                } else {
                    MUTED
                };
                paint_node_label(&painter, projected[idx].0, &display_title(node), color);
            }
        }

        if !data.nodes.is_empty() && st.selected.is_none() {
            paint_bottom_hint(&painter, rect);
        }

        // ── Overlay areas (Middle order: above the canvas, below root dialogs) ─
        let mut open_note: Option<String> = None;
        let mut open_new_note = false;
        let mut refresh_needed = false;
        let mut persist_needed = false;

        // Heading: title + live counts (+ quiet error if saving prefs failed).
        egui::Area::new(Id::unique("note-desktop.graph-view.heading"))
            .order(Order::Middle)
            .fixed_pos(Pos2::new(rect.left() + 22.0, rect.top() + 20.0))
            .interactable(false)
            .movable(false)
            .fade_in(false)
            .default_size(Vec2::new(360.0, 70.0))
            .show(&ctx, |ui| {
                ui.set_max_width(360.0);
                ui.spacing_mut().item_spacing = Vec2::new(0.0, 1.0);
                ui.label(
                    RichText::new("链接图谱")
                        .size(17.0)
                        .family(ui_theme::family_medium())
                        .color(TEXT),
                );
                ui.label(
                    RichText::new(format!(
                        "{} 篇笔记 · {} 条链接",
                        data.nodes.len(),
                        data.edges.len()
                    ))
                    .size(11.0)
                    .color(FAINT),
                );
                if let Some(err) = &graph_error {
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("图谱设置保存失败：{err}"))
                                .size(11.0)
                                .color(TEXT_SOFT),
                        )
                        .wrap(),
                    );
                }
            });

        // Top-right controls: quiet "more" (filters & layout) + new-note button.
        let controls = egui::Area::new(Id::unique("note-desktop.graph-view.controls"))
            .order(Order::Middle)
            .pivot(Align2::RIGHT_TOP)
            .fixed_pos(Pos2::new(rect.right() - 22.0, rect.top() + 20.0))
            .interactable(true)
            .movable(false)
            .fade_in(false)
            .default_size(Vec2::new(160.0, 32.0))
            .show(&ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
                    let more =
                        ui_theme::icon_button(ui, Icon::More, st.menu_open, "图谱选项", FAINT);
                    let new_note = ui_theme::text_button(ui, "新建笔记", false, true);
                    (more, new_note)
                })
                .inner
            });
        let (more_response, new_note_response) = controls.inner;
        let more_rect = more_response.rect;
        let controls_rect = controls.response.rect;
        if more_response.clicked() {
            st.menu_open = !st.menu_open;
        }
        if new_note_response.clicked() {
            open_new_note = true;
        }

        // Bottom-right zoom group.
        let mut empty_new_clicked = false;
        let mut card_rect_out: Option<Rect> = None;
        if data.nodes.is_empty() {
            let (title, copy) = empty_state_copy(&data, &filter_before, has_current);
            egui::Area::new(Id::unique("note-desktop.graph-view.empty"))
                .order(Order::Middle)
                .pivot(Align2::CENTER_CENTER)
                .fixed_pos(rect.center())
                .constrain(false)
                .movable(false)
                .interactable(true)
                .fade_in(false)
                .default_size(Vec2::new(380.0, 150.0))
                .show(&ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(title)
                                .size(15.0)
                                .family(ui_theme::family_medium())
                                .color(TEXT_SOFT),
                        );
                        ui.add_space(2.0);
                        ui.label(RichText::new(copy).size(11.5).color(MUTED));
                        ui.add_space(12.0);
                        if ui_theme::text_button(ui, "新建笔记", true, true).clicked() {
                            empty_new_clicked = true;
                        }
                    });
                });
        } else {
            let mut zoom_after = st.zoom;
            let _zoom_area = egui::Area::new(Id::unique("note-desktop.graph-view.zoom"))
                .order(Order::Middle)
                .fixed_pos(zoom_group_rect(rect).min)
                .constrain(false)
                .movable(false)
                .interactable(true)
                .fade_in(false)
                .default_size(zoom_group_rect(rect).size())
                .show(&ctx, |ui| {
                    egui::Frame::NONE
                        .fill(Color32::from_rgba_unmultiplied(20, 20, 20, 176))
                        .corner_radius(CornerRadius::same(10))
                        .shadow(egui::epaint::Shadow {
                            offset: [0, 6],
                            blur: 18,
                            spread: 0,
                            color: Color32::from_rgba_unmultiplied(0, 0, 0, 80),
                        })
                        .inner_margin(egui::Margin::same(3))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(0.0, 1.0);
                            ui.vertical(|ui| {
                                let can_zoom_out = zoom_after > ZOOM_MIN + 0.001;
                                if zoom_button(ui, "−", can_zoom_out, "缩小").clicked() {
                                    zoom_after = (zoom_after / ZOOM_STEP).clamp(ZOOM_MIN, ZOOM_MAX);
                                }
                                let can_zoom_in = zoom_after < ZOOM_MAX - 0.001;
                                if zoom_button(ui, "＋", can_zoom_in, "放大").clicked() {
                                    zoom_after = (zoom_after * ZOOM_STEP).clamp(ZOOM_MIN, ZOOM_MAX);
                                }
                            });
                        });
                });
            st.zoom = zoom_after;
        }

        // ── On-demand node detail card (bottom-left) ──────────────────
        let mut card_close = false;
        let mut card_select: Option<String> = None;
        let mut card_open: Option<String> = None;
        if let Some(info) = build_detail_info(
            &data,
            st.selected.as_deref(),
            &self.all_items,
            &self.tags_by_path,
        ) {
            let card_width = DETAIL_WIDTH.min((rect.width() - DETAIL_INSET * 2.0).max(200.0));
            let inner_width = card_width - 30.0;
            let detail_area = egui::Area::new(Id::unique("note-desktop.graph-view.detail"))
                .order(Order::Middle)
                .pivot(Align2::LEFT_BOTTOM)
                .fixed_pos(Pos2::new(
                    rect.left() + DETAIL_INSET,
                    rect.bottom() - DETAIL_INSET,
                ))
                .constrain(false)
                .movable(false)
                .interactable(true)
                .default_size(Vec2::new(card_width, 208.0))
                .show(&ctx, |ui| {
                    egui::Frame::NONE
                        .fill(Color32::from_rgba_unmultiplied(22, 22, 22, 214))
                        .corner_radius(CornerRadius::same(14))
                        .shadow(egui::epaint::Shadow {
                            offset: [0, 18],
                            blur: 44,
                            spread: 0,
                            color: Color32::from_rgba_unmultiplied(0, 0, 0, 150),
                        })
                        .inner_margin(egui::Margin::symmetric(15, 13))
                        .show(ui, |ui| {
                            ui.set_width(inner_width);
                            ui.spacing_mut().item_spacing = Vec2::ZERO;

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
                                ui.label(RichText::new(&info.eyebrow).size(11.0).color(FAINT));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let close = ui_theme::icon_button_sized(
                                        ui,
                                        Icon::X,
                                        24.0,
                                        13.0,
                                        "关闭节点详情",
                                    );
                                    if close.clicked() {
                                        card_close = true;
                                    }
                                });
                            });
                            ui.add_space(3.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&info.title)
                                        .size(18.0)
                                        .family(ui_theme::family_medium())
                                        .color(TEXT),
                                )
                                .wrap(),
                            );
                            ui.add_space(5.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                                for tag in &info.tags {
                                    tag_chip(ui, tag);
                                }
                                let link_label = if info.degree == 0 {
                                    "暂无链接".to_owned()
                                } else {
                                    format!("{} 条链接", info.degree)
                                };
                                ui.label(RichText::new(link_label).size(11.0).color(FAINT));
                            });
                            ui.add_space(10.0);
                            let (sep_rect, _) =
                                ui.allocate_exact_size(Vec2::new(inner_width, 1.0), Sense::hover());
                            ui.painter().rect_filled(sep_rect, 0.0, HAIRLINE);
                            ui.add_space(9.0);

                            if info.buttons.is_empty() {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new("还没有与其它笔记建立链接。")
                                            .size(11.5)
                                            .color(FAINT),
                                    )
                                    .wrap(),
                                );
                            } else {
                                let buttons = &info.buttons;
                                let mut render_buttons = |ui: &mut Ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                                        for button in buttons {
                                            let response = neighbor_button(
                                                ui,
                                                &button.label,
                                                Icon::Link,
                                                inner_width,
                                            );
                                            if response.clicked() {
                                                card_select = Some(button.target.clone());
                                            }
                                        }
                                    });
                                };
                                if buttons.len() > 6 {
                                    ui_theme::vscroll("graph-detail-neighbors")
                                        .max_height(94.0)
                                        .show(ui, |ui| render_buttons(ui));
                                } else {
                                    render_buttons(ui);
                                }
                            }

                            ui.add_space(6.0);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui_theme::quiet_button(ui, "打开笔记").clicked() {
                                    card_open = Some(info.path.clone());
                                }
                            });
                        });
                });
            card_rect_out = Some(detail_area.response.rect);
        }

        // ── Quiet ⋯ menu: scope, layout, visibility and tag filter ─────
        let mut menu_neighborhood = filter_before.neighborhood;
        let mut menu_layout = filter_before.layout;
        let mut menu_show_isolated = filter_before.show_isolated;
        let mut menu_show_broken = filter_before.show_broken;
        let mut menu_tag = filter_before.tag.clone();
        let mut tag_changed_now = false;
        let mut tag_commit = false;
        if st.menu_open {
            let menu_pos = Pos2::new(
                (more_rect.right() - MENU_WIDTH).max(rect.left() + 8.0),
                more_rect.bottom() + 8.0,
            );
            let menu_area = egui::Area::new(Id::unique("note-desktop.graph-view.menu"))
                .order(Order::Middle)
                .fixed_pos(menu_pos)
                .constrain(false)
                .movable(false)
                .interactable(true)
                .default_size(Vec2::new(MENU_WIDTH, 384.0))
                .show(&ctx, |ui| {
                    egui::Frame::NONE
                        .fill(MODAL)
                        .corner_radius(CornerRadius::same(12))
                        .shadow(egui::epaint::Shadow {
                            offset: [0, 12],
                            blur: 36,
                            spread: 0,
                            color: Color32::from_rgba_unmultiplied(0, 0, 0, 150),
                        })
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(MENU_INNER_WIDTH);
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 2.0);

                            ui.add_space(2.0);
                            section_caption(ui, "范围");
                            if menu_option_row(ui, "全库", !menu_neighborhood, true).clicked() {
                                menu_neighborhood = false;
                            }
                            if menu_option_row(ui, "当前笔记邻域", menu_neighborhood, has_current)
                                .clicked()
                                && has_current
                            {
                                menu_neighborhood = true;
                            }
                            if !has_current {
                                ui.label(
                                    RichText::new("打开一篇笔记后可用当前邻域")
                                        .size(10.5)
                                        .color(FAINT),
                                );
                            }
                            menu_divider(ui);

                            section_caption(ui, "布局");
                            if menu_option_row(
                                ui,
                                GraphLayout::Circle.label(),
                                menu_layout == GraphLayout::Circle,
                                true,
                            )
                            .clicked()
                            {
                                menu_layout = GraphLayout::Circle;
                            }
                            if menu_option_row(
                                ui,
                                GraphLayout::Grid.label(),
                                menu_layout == GraphLayout::Grid,
                                true,
                            )
                            .clicked()
                            {
                                menu_layout = GraphLayout::Grid;
                            }
                            menu_divider(ui);

                            section_caption(ui, "显示");
                            let _ = menu_toggle_row(ui, "显示孤立笔记", &mut menu_show_isolated);
                            let _ =
                                menu_toggle_row(ui, "显示断链/未解析引用", &mut menu_show_broken);
                            menu_divider(ui);

                            section_caption(ui, "标签过滤");
                            let tag_response = ui.add(
                                TextEdit::singleline(&mut menu_tag)
                                    .desired_width(f32::INFINITY)
                                    .font(FontId::new(12.0, ui_theme::family_regular()))
                                    .text_color(TEXT)
                                    .hint_text("例如 rust，留空为全部")
                                    .margin(egui::Margin::symmetric(8, 6))
                                    .frame(
                                        egui::Frame::NONE
                                            .fill(Color32::from_rgba_unmultiplied(
                                                255, 255, 255, 16,
                                            ))
                                            .corner_radius(CornerRadius::same(8))
                                            .inner_margin(egui::Margin::ZERO),
                                    ),
                            );
                            if tag_response.changed() {
                                tag_changed_now = true;
                            }
                            if tag_response.lost_focus()
                                || (tag_response.has_focus()
                                    && ui.ctx().input(|input| input.key_pressed(Key::Enter)))
                            {
                                tag_commit = true;
                            }
                        });
                });
            let menu_rect = menu_area.response.rect;
            let press_origin = ctx.input(|input| input.pointer.press_origin());
            let pressed_any = ctx.input(|input| input.pointer.any_pressed());
            let mut close_menu = pressed_escape;
            if !close_menu
                && pressed_any
                && let Some(origin) = press_origin
                && !menu_rect.contains(origin)
                && !more_rect.contains(origin)
            {
                close_menu = true;
            }
            if close_menu {
                st.menu_open = false;
            }
        }

        // Apply filter edits after the overlays have been drawn.
        let mut structural_changed = false;
        if menu_neighborhood != self.graph_filter.neighborhood {
            self.graph_filter.neighborhood = menu_neighborhood && has_current;
            structural_changed = true;
        }
        if menu_layout != self.graph_filter.layout {
            self.graph_filter.layout = menu_layout;
            structural_changed = true;
        }
        if menu_show_isolated != self.graph_filter.show_isolated {
            self.graph_filter.show_isolated = menu_show_isolated;
            structural_changed = true;
        }
        if menu_show_broken != self.graph_filter.show_broken {
            self.graph_filter.show_broken = menu_show_broken;
            structural_changed = true;
        }
        let tag_differs = menu_tag != self.graph_filter.tag;
        if tag_differs {
            self.graph_filter.tag = menu_tag;
        }
        if structural_changed {
            refresh_needed = true;
            persist_needed = true;
        }
        if tag_changed_now || tag_differs {
            refresh_needed = true;
            st.tag_edited = true;
        }
        if tag_commit && (tag_changed_now || tag_differs || st.tag_edited) {
            persist_needed = true;
            st.tag_edited = false;
        }
        if !st.menu_open && st.tag_edited {
            persist_needed = true;
            st.tag_edited = false;
        }

        // Apply detail-card actions to the view state.
        if card_close {
            focus_return = previous_selected.clone();
            st.selected = None;
        }
        if let Some(target) = card_select.clone() {
            focus_return = Some(target.clone());
            st.selected = Some(target);
        }
        if let Some(path) = card_open.clone() {
            open_note = Some(path);
            st.selected = None;
        }
        if empty_new_clicked {
            open_new_note = true;
        }

        // Accessibility labels reflect the latest selection.
        for (idx, response) in node_responses.iter().enumerate() {
            let Some(response) = response else {
                continue;
            };
            let node = &data.nodes[idx];
            let isolated = node.isolated || node.degree == 0;
            let role = if node.is_focus {
                if isolated {
                    "当前笔记 · 孤立"
                } else {
                    "当前笔记"
                }
            } else if isolated {
                "孤立节点"
            } else {
                "相连节点"
            };
            let links = if node.degree == 0 {
                "暂无链接".to_owned()
            } else {
                format!("{} 条链接", node.degree)
            };
            let label = format!("{}，{}，{}", display_title(node), role, links);
            let selected_here = st.selected.as_deref() == Some(node.path.as_str());
            response
                .widget_info(|| WidgetInfo::selected(Role::Button, true, selected_here, &label));
        }

        // Return keyboard focus to a node when the card / selection is dismissed.
        if let Some(path) = focus_return.as_deref()
            && data.nodes.iter().any(|node| node.path == path)
        {
            ctx.memory_mut(|memory| memory.request_focus(node_widget_id(path)));
        }

        // Drift the deck only while nobody is interacting. Painting above uses
        // this frame's pose; the next frame shows the advanced angle.
        if animating {
            st.yaw += dt * ROTATION_RATE;
            if st.yaw.abs() > TAU {
                st.yaw = st.yaw.rem_euclid(TAU);
            }
            st.anim_time += dt;
            ctx.request_repaint_after(Duration::from_millis(16));
        }

        // Persist view state in egui's temporary store, then run collected actions.
        st.prev_card_rect = card_rect_out;
        st.prev_controls_rect = Some(controls_rect);
        ctx.data_mut(|store| {
            store
                .get_temp_mut_or_insert_with(graph_state_id(), GraphUiState::default)
                .clone_from(&st);
        });

        if refresh_needed {
            self.refresh_graph();
        }
        if persist_needed {
            self.persist_graph_prefs();
        }
        if let Some(path) = open_note {
            self.open_note_by_path(&path, None);
        }
        if open_new_note {
            self.open_new_note_dialog();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::GraphViewEdge;

    fn view_node(path: &str, title: &str, degree: usize) -> GraphViewNode {
        GraphViewNode {
            path: path.to_owned(),
            id: None,
            title: title.to_owned(),
            x: 0.5,
            y: 0.5,
            isolated: degree == 0,
            has_broken: false,
            degree,
            is_focus: false,
        }
    }

    fn view_edge(from: &str, to: &str) -> GraphViewEdge {
        GraphViewEdge {
            from: from.to_owned(),
            to: to.to_owned(),
            kind: LinkKind::Wikilink,
            count: 1,
        }
    }

    fn sample_star() -> GraphViewData {
        let hub = "knowledge-web.md";
        let neighbors = [
            ("trusted.md", "可信，才值得被检索"),
            ("ai-first.md", "让 AI 先搜索，再回答"),
            ("weekly.md", "每周回顾"),
            ("decisions.md", "设计决策记录"),
        ];
        let mut nodes = vec![view_node(hub, "把知识写进一张网", neighbors.len())];
        let mut edges = Vec::new();
        for (path, title) in neighbors {
            nodes.push(view_node(path, title, 1));
            edges.push(view_edge(hub, path));
        }
        nodes.push(view_node("desktop.md", "桌面端改版", 0));
        nodes.push(view_node("release.md", "发布检查清单", 0));
        GraphViewData {
            nodes,
            edges,
            broken: Vec::new(),
            total_nodes: 7,
            hidden_isolated: 0,
            layout: GraphLayout::Circle,
        }
    }

    fn group_tags() -> HashMap<String, Vec<String>> {
        let mut tags = HashMap::new();
        tags.insert("knowledge-web.md".to_owned(), vec!["设计原则".to_owned()]);
        tags.insert("trusted.md".to_owned(), vec!["设计原则".to_owned()]);
        tags.insert("ai-first.md".to_owned(), vec!["工作方式".to_owned()]);
        tags.insert("decisions.md".to_owned(), vec!["工作方式".to_owned()]);
        tags.insert("weekly.md".to_owned(), vec!["归档".to_owned()]);
        tags.insert("desktop.md".to_owned(), vec!["项目".to_owned()]);
        // release.md is intentionally untagged and lands in "未分组".
        tags
    }

    #[test]
    fn detail_neighbors_cover_connected_focus_and_isolated_nodes() {
        let mut data = sample_star();
        data.nodes[1].is_focus = true; // trusted.md is the current note

        let connected = build_detail_info(&data, Some("knowledge-web.md"), &[], &HashMap::new())
            .expect("connected detail");
        assert!(connected.eyebrow.ends_with("相连节点"));
        assert_eq!(connected.buttons.len(), 4);
        assert!(
            connected
                .buttons
                .iter()
                .any(|button| button.label == "每周回顾" && button.target == "weekly.md")
        );
        assert_eq!(connected.tags, vec!["未分组".to_owned()]);

        let focus = build_detail_info(&data, Some("trusted.md"), &[], &HashMap::new())
            .expect("focus detail");
        assert!(focus.eyebrow.ends_with("当前笔记"));
        assert_eq!(focus.buttons.len(), 1);
        assert_eq!(focus.buttons[0].label, "把知识写进一张网");
        assert_eq!(focus.buttons[0].target, "knowledge-web.md");
        assert!(
            focus
                .buttons
                .iter()
                .all(|button| !button.label.contains("中心")),
            "neighbors are plain note links, never a 'back to hub' control"
        );

        let isolated = build_detail_info(&data, Some("desktop.md"), &[], &HashMap::new())
            .expect("isolated detail");
        assert!(isolated.eyebrow.ends_with("孤立节点"));
        assert_eq!(isolated.degree, 0);
        assert!(isolated.buttons.is_empty());

        let mut tags = HashMap::new();
        tags.insert(
            "trusted.md".to_owned(),
            vec![
                "设计".to_owned(),
                " ".to_owned(),
                "知识".to_owned(),
                "检索".to_owned(),
                "多余".to_owned(),
            ],
        );
        let tagged =
            build_detail_info(&data, Some("trusted.md"), &[], &tags).expect("tagged detail");
        assert_eq!(tagged.tags, vec!["设计", "知识", "检索"]);
    }

    #[test]
    fn layouts_are_deterministic_hubless_and_inside_the_safe_region() {
        let data = sample_star();
        let tags = group_tags();
        let rects = [
            Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(1000.0, 700.0)),
            Rect::from_min_size(Pos2::new(240.0, 55.0), Vec2::new(1030.0, 745.0)),
            Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(900.0, 650.0)),
            Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(700.0, 520.0)),
        ];
        for layout in [GraphLayout::Circle, GraphLayout::Grid] {
            let mut shaped = data.clone();
            shaped.layout = layout;
            let coords = star_coords(&shaped, &tags);
            assert_eq!(coords.len(), shaped.nodes.len());
            assert_eq!(coords, star_coords(&shaped, &tags), "deterministic");
            assert!(
                coords.iter().all(|point| *point != [0.0, 0.0, 0.0]),
                "{layout:?} must not place a node at the origin as a hub"
            );
            if layout == GraphLayout::Circle {
                for axis in 0..3 {
                    let mean =
                        coords.iter().map(|point| point[axis]).sum::<f32>() / coords.len() as f32;
                    assert!(
                        mean.abs() < 1e-3,
                        "free cloud is centred on its centroid, axis {axis}: {mean}"
                    );
                }
                let max_radius = coords
                    .iter()
                    .map(|point| {
                        (point[0] * point[0] + point[1] * point[1] + point[2] * point[2]).sqrt()
                    })
                    .fold(0.0f32, f32::max);
                assert!((max_radius - FREE_CLOUD_RADIUS).abs() < 1e-3);
                let z_min = coords.iter().map(|p| p[2]).fold(f32::INFINITY, f32::min);
                let z_max = coords
                    .iter()
                    .map(|p| p[2])
                    .fold(f32::NEG_INFINITY, f32::max);
                let y_min = coords.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
                let y_max = coords
                    .iter()
                    .map(|p| p[1])
                    .fold(f32::NEG_INFINITY, f32::max);
                assert!(
                    z_max - z_min > 0.25,
                    "free layout uses real depth: {z_min}..{z_max}"
                );
                assert!(
                    y_max - y_min > 0.4,
                    "free layout uses multiple heights: {y_min}..{y_max}"
                );
            }

            for rect in rects {
                let factor = star_fit_factor(&coords, rect);
                assert!((0.12..=1.0).contains(&factor), "factor {factor}");
                let scale = GRAPH_SPREAD * base_fit(rect) * factor;
                let center = rect.center();
                for step in 0..360 {
                    let yaw = INITIAL_YAW + TAU * step as f32 / 360.0;
                    for point in &coords {
                        let (px, py, _) = project_point(*point, yaw, INITIAL_PITCH);
                        let x = center.x + px * scale;
                        let y = center.y + py * scale;
                        assert!(
                            x >= rect.left() + SAFE_LEFT - 1.5
                                && x <= rect.right() - SAFE_RIGHT + 1.5,
                            "{layout:?} x {x} outside {} for {rect:?}",
                            rect.left() + SAFE_LEFT
                        );
                        assert!(
                            y >= rect.top() + SAFE_TOP - 1.5
                                && y <= rect.bottom() - SAFE_BOTTOM + 1.5,
                            "{layout:?} y {y} outside {}..{} for {rect:?}",
                            rect.top() + SAFE_TOP,
                            rect.bottom() - SAFE_BOTTOM
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn layouts_ignore_node_storage_order_and_leave_origin_empty() {
        let data = sample_star();
        let tags = group_tags();
        for layout in [GraphLayout::Circle, GraphLayout::Grid] {
            let mut shaped = data.clone();
            shaped.layout = layout;
            let coords = star_coords(&shaped, &tags);
            let mut reversed = shaped.clone();
            reversed.nodes.reverse();
            let reversed_coords = star_coords(&reversed, &tags);
            for node in &shaped.nodes {
                let a = shaped
                    .nodes
                    .iter()
                    .position(|candidate| candidate.path == node.path)
                    .unwrap();
                let b = reversed
                    .nodes
                    .iter()
                    .position(|candidate| candidate.path == node.path)
                    .unwrap();
                for axis in 0..3 {
                    assert!(
                        (coords[a][axis] - reversed_coords[b][axis]).abs() < 1e-4,
                        "{layout:?} path {} axis {axis} moved with storage order",
                        node.path
                    );
                }
            }
            assert!(
                reversed_coords
                    .iter()
                    .all(|point| *point != [0.0, 0.0, 0.0]),
                "{layout:?} has no special middle/central note"
            );
            // The highest-degree note gets no privileged origin even when it
            // sits in the middle of the node list.
            let hub = shaped
                .nodes
                .iter()
                .position(|node| node.path == "knowledge-web.md")
                .unwrap();
            assert_ne!(coords[hub], [0.0, 0.0, 0.0]);
            let mut reordered = shaped.clone();
            reordered.nodes.swap(0, 2);
            let reordered_coords = star_coords(&reordered, &tags);
            let moved_hub = reordered
                .nodes
                .iter()
                .position(|node| node.path == "knowledge-web.md")
                .unwrap();
            assert!(moved_hub > 0 && moved_hub < reordered.nodes.len() - 1);
            assert_ne!(reordered_coords[moved_hub], [0.0, 0.0, 0.0]);
        }
    }

    #[test]
    fn free_chain_clusters_tags_links_and_handles_tiny_graphs() {
        let data = sample_star();
        let tags = group_tags();
        let coords = star_coords(&data, &tags);
        let group_of = |path: &str| note_group(path, &tags);
        let mut within = Vec::new();
        let mut cross = Vec::new();
        for i in 0..coords.len() {
            for j in (i + 1)..coords.len() {
                let distance = ((coords[i][0] - coords[j][0]).powi(2)
                    + (coords[i][1] - coords[j][1]).powi(2)
                    + (coords[i][2] - coords[j][2]).powi(2))
                .sqrt();
                if group_of(&data.nodes[i].path) == group_of(&data.nodes[j].path) {
                    within.push(distance);
                } else {
                    cross.push(distance);
                }
            }
        }
        assert!(!within.is_empty() && !cross.is_empty());
        let mean_within = within.iter().sum::<f32>() / within.len() as f32;
        let mean_cross = cross.iter().sum::<f32>() / cross.len() as f32;
        assert!(
            mean_within < mean_cross * 0.75,
            "same-tag notes should cluster: within {mean_within}, cross {mean_cross}"
        );

        // Links are real forces: removing the edges changes the settled cloud.
        let mut no_edges = data.clone();
        no_edges.edges.clear();
        let relaxed = star_coords(&no_edges, &tags);
        assert_ne!(coords, relaxed, "edges must influence the force layout");

        // Tiny graphs remain valid and never gain a fabricated hub point.
        assert!(star_coords(&GraphViewData::default(), &tags).is_empty());
        let mut single = sample_star();
        single.nodes.truncate(1);
        single.edges.clear();
        assert_eq!(star_coords(&single, &tags), vec![[0.0, 0.0, 0.0]]);

        let mut pair = sample_star();
        pair.nodes = vec![view_node("a.md", "A", 0), view_node("b.md", "B", 0)];
        pair.edges.clear();
        let mut pair_tags = HashMap::new();
        pair_tags.insert("a.md".to_owned(), vec!["同一组".to_owned()]);
        pair_tags.insert("b.md".to_owned(), vec!["同一组".to_owned()]);
        let pair_coords = star_coords(&pair, &pair_tags);
        assert_eq!(pair_coords.len(), 2);
        assert_ne!(pair_coords[0], pair_coords[1]);
        assert!(pair_coords.iter().all(|point| *point != [0.0, 0.0, 0.0]));
    }

    #[test]
    fn free_chain_orbit_has_no_pinned_centre_or_collapsed_nodes() {
        let data = sample_star();
        let tags = group_tags();
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(1000.0, 700.0));
        let coords = star_coords(&data, &tags);
        let scale = GRAPH_SPREAD * base_fit(rect) * star_fit_factor(&coords, rect);
        let center = rect.center();

        let mut min_distance = f32::INFINITY;
        let mut min_pair = (0usize, 0usize, 0.0f32);
        for step in 0..360 {
            let yaw = INITIAL_YAW + TAU * step as f32 / 360.0;
            let positions: Vec<Pos2> = coords
                .iter()
                .map(|point| {
                    let (px, py, _) = project_point(*point, yaw, INITIAL_PITCH);
                    Pos2::new(center.x + px * scale, center.y + py * scale)
                })
                .collect();
            for i in 0..positions.len() {
                for j in (i + 1)..positions.len() {
                    let distance = positions[i].distance(positions[j]);
                    if distance < min_distance {
                        min_distance = distance;
                        min_pair = (i, j, yaw);
                    }
                }
            }
        }
        assert!(
            min_distance >= 4.0,
            "nodes must stay distinct while orbiting (min {min_distance}px pair {min_pair:?}); \
             brief near-alignments are expected in a rotating 3D cloud"
        );
        // A note may cross the virtual pivot transiently as the cloud turns,
        // but the default view has no article pinned to the centre.
        let nearest_at_start = coords
            .iter()
            .map(|point| {
                let (px, py, _) = project_point(*point, INITIAL_YAW, INITIAL_PITCH);
                Pos2::new(center.x + px * scale, center.y + py * scale).distance(center)
            })
            .fold(f32::INFINITY, f32::min);
        assert!(
            nearest_at_start > 20.0,
            "the default view centre is an empty pivot, not a note (nearest {nearest_at_start}px)"
        );
    }

    #[test]
    fn layout_signature_tracks_structure_tags_and_layout_but_not_focus() {
        let data = sample_star();
        let tags = group_tags();
        let base = graph_layout_signature(&data, &tags);

        let mut focus_changed = data.clone();
        focus_changed.nodes[1].is_focus = true;
        assert_eq!(
            base,
            graph_layout_signature(&focus_changed, &tags),
            "changing the current note's focus flag must not re-run the solver"
        );

        let mut degree_changed = data.clone();
        degree_changed.nodes[1].degree += 1;
        assert_ne!(base, graph_layout_signature(&degree_changed, &tags));

        let mut tag_changed = tags.clone();
        tag_changed.insert("weekly.md".to_owned(), vec!["项目".to_owned()]);
        assert_ne!(base, graph_layout_signature(&data, &tag_changed));

        let mut layout_changed = data.clone();
        layout_changed.layout = GraphLayout::Grid;
        assert_ne!(base, graph_layout_signature(&layout_changed, &tags));

        let mut edge_changed = data.clone();
        edge_changed
            .edges
            .push(view_edge("desktop.md", "release.md"));
        assert_ne!(base, graph_layout_signature(&edge_changed, &tags));
    }

    #[test]
    fn free_chain_handles_a_denser_library_inside_the_safe_region() {
        let group_names = ["设计原则", "工作方式", "项目", "归档", "知识管理"];
        let mut nodes = Vec::new();
        let mut tags = HashMap::new();
        for (group, name) in group_names.iter().enumerate() {
            for slot in 0..7 {
                let path = format!("g{group}-n{slot}.md");
                nodes.push(view_node(&path, name, if slot == 0 { 6 } else { 2 }));
                tags.insert(path, vec![(*name).to_owned()]);
            }
        }
        let mut edges = Vec::new();
        for group in 0..5 {
            for slot in 0..7 {
                edges.push(view_edge(
                    &format!("g{group}-n{slot}.md"),
                    &format!("g{group}-n{}.md", (slot + 1) % 7),
                ));
            }
        }
        for group in 0..4 {
            edges.push(view_edge(
                &format!("g{group}-n0.md"),
                &format!("g{}-n0.md", group + 1),
            ));
        }
        edges.push(view_edge("g0-n0.md", "g4-n0.md"));
        let data = GraphViewData {
            nodes,
            edges,
            broken: Vec::new(),
            total_nodes: 35,
            hidden_isolated: 0,
            layout: GraphLayout::Circle,
        };
        let coords = star_coords(&data, &tags);
        assert_eq!(coords.len(), 35);
        assert!(coords.iter().all(|point| *point != [0.0, 0.0, 0.0]));
        assert!(coords.iter().flatten().all(|value| value.is_finite()));

        let rect = Rect::from_min_size(Pos2::new(240.0, 34.0), Vec2::new(1200.0, 866.0));
        let factor = star_fit_factor(&coords, rect);
        let scale = GRAPH_SPREAD * base_fit(rect) * factor;
        let center = rect.center();
        for step in 0..72 {
            let yaw = INITIAL_YAW + TAU * step as f32 / 72.0;
            for point in &coords {
                let (px, py, _) = project_point(*point, yaw, INITIAL_PITCH);
                let x = center.x + px * scale;
                let y = center.y + py * scale;
                assert!(x >= rect.left() + SAFE_LEFT - 2.0 && x <= rect.right() - SAFE_RIGHT + 2.0);
                assert!(y >= rect.top() + SAFE_TOP - 2.0 && y <= rect.bottom() - SAFE_BOTTOM + 2.0);
            }
        }
        assert!((0.12..=1.0).contains(&factor));
    }
}

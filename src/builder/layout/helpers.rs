//! 布局通用辅助：分层算法、坐标分配、容器/bbox/端口计算。
//!
//! 被 `engine::run` 和其它家族专属布局（subgraph / sequence / hierarchy）共用。

use std::collections::HashMap;

use lievisual::geometry::Point;

use crate::builder::ir::{
    self,
    common::{ContainerKind, Direction, NodeId, Size},
    geograph::{GGContainer, GGEdge, GGNode},
};
use crate::builder::layout::directed::sugiyama_layers;
use crate::builder::theme;

/// 层间（主轴）间距，对齐官方 mermaid 的 `rankSpacing: 50`
/// （golden 实测：`flowchart__chain` 节点中心 y = 35 / 139 / 243，间隔 104 = 节点高 54 + 50）。
pub(crate) const LAYER_GAP: f64 = 50.0;
/// 同层节点间距：对齐官方 `nodeSpacing: 72`。
pub(crate) const NODE_GAP: f64 = 72.0;
/// 层间标签预留：相邻两层有带标签边时额外拉开此距离，给标签留空间。
pub(crate) const EDGE_LABEL_GAP: f64 = 28.0;

/// BFS 网格分层（Grid 家族用）。
pub(crate) fn grid_layers(ug: &ir::Unigraph) -> Vec<Vec<NodeId>> {
    let ids: Vec<NodeId> = ug.nodes.iter().map(|n| n.id.clone()).collect();
    let n = ids.len();
    if n == 0 {
        return Vec::new();
    }

    let mut in_deg: HashMap<NodeId, usize> = ids.iter().map(|id| (id.clone(), 0)).collect();
    for e in &ug.edges {
        if e.source != e.target {
            *in_deg.entry(e.target.clone()).or_insert(0) += 1;
        }
    }
    let mut adj: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
    for id in &ids {
        adj.entry(id.clone()).or_default();
    }
    for e in &ug.edges {
        if e.source != e.target {
            adj.entry(e.source.clone())
                .or_default()
                .push(e.target.clone());
        }
    }

    let mut frontier: Vec<NodeId> = ids
        .iter()
        .filter(|id| in_deg.get(*id).copied().unwrap_or(0) == 0)
        .cloned()
        .collect();
    if frontier.is_empty() {
        return vec![ids.clone()];
    }

    let mut layer_of: HashMap<NodeId, usize> = HashMap::new();
    let mut depth = 0usize;
    while !frontier.is_empty() {
        let mut next: Vec<NodeId> = Vec::new();
        for id in frontier {
            if layer_of.contains_key(&id) {
                continue;
            }
            layer_of.insert(id.clone(), depth);
            if let Some(outs) = adj.get(&id) {
                for t in outs {
                    if !layer_of.contains_key(t) {
                        next.push(t.clone());
                    }
                }
            }
        }
        if next.is_empty() && layer_of.len() < n {
            for id in &ids {
                if !layer_of.contains_key(id) {
                    next.push(id.clone());
                    break;
                }
            }
        }
        depth += 1;
        frontier = next;
    }

    let max_layer = layer_of.values().cloned().max().unwrap_or(0);
    let mut layers: Vec<Vec<NodeId>> = vec![Vec::new(); max_layer + 1];
    for id in &ids {
        let l = *layer_of.get(id).unwrap_or(&0);
        layers[l].push(id.clone());
    }
    layers
}

/// Directed / Grid 家族的坐标分配：分层 → 主轴推进 → 同层轴展开。
pub(crate) fn layered_centers(
    ug: &ir::Unigraph,
    sizes: &HashMap<NodeId, Size>,
) -> HashMap<NodeId, Point> {
    let layers = match ug.family {
        ir::unigraph::GraphFamily::Grid => grid_layers(ug),
        _ => sugiyama_layers(ug),
    };
    let n_layers = layers.len();

    let horizontal_main = matches!(ug.direction, Direction::LR | Direction::RL);

    let mut layer_main_len = vec![0.0f64; n_layers];
    let mut layer_cross_thick = vec![0.0f64; n_layers];
    for (li, layer) in layers.iter().enumerate() {
        let mut main_len = 0.0f64;
        let mut max_cross = 0.0f64;
        for id in layer {
            let size = sizes
                .get(id)
                .cloned()
                .unwrap_or(Size::new(theme::NODE_MIN_W, theme::NODE_MIN_H));
            let (cross, main) = if horizontal_main {
                (size.width, size.height)
            } else {
                (size.height, size.width)
            };
            main_len += main + NODE_GAP;
            max_cross = max_cross.max(cross);
        }
        main_len = main_len.max(NODE_GAP) - NODE_GAP;
        layer_main_len[li] = main_len;
        layer_cross_thick[li] = max_cross;
    }

    let layer_of: HashMap<&NodeId, usize> = layers
        .iter()
        .enumerate()
        .flat_map(|(li, layer)| layer.iter().map(move |id| (id, li)))
        .collect();
    let container_of: HashMap<&NodeId, &ir::unigraph::UGSubgraph> = {
        let mut map: HashMap<&NodeId, &ir::unigraph::UGSubgraph> = HashMap::new();
        for sg in &ug.subgraphs {
            for m in &sg.member_ids {
                let better = map
                    .get(m)
                    .map(|old: &&ir::unigraph::UGSubgraph| {
                        sg.member_ids.len() < old.member_ids.len()
                    })
                    .unwrap_or(true);
                if better {
                    map.insert(m, sg);
                }
            }
        }
        map
    };
    fn container_pad_y(kind: ContainerKind) -> f64 {
        match kind {
            ContainerKind::StateComposite => 35.0,
            _ => 25.0,
        }
    }
    fn container_inner_extra(kind: ContainerKind) -> f64 {
        match kind {
            ContainerKind::StateComposite => 25.0,
            _ => 0.0,
        }
    }
    let boundary_extra =
        |a: Option<&ir::unigraph::UGSubgraph>, b: Option<&ir::unigraph::UGSubgraph>| -> f64 {
            match (a, b) {
                (None, None) => 0.0,
                (Some(x), None) | (None, Some(x)) => container_pad_y(x.kind),
                (Some(x), Some(y)) if x.id == y.id => container_inner_extra(x.kind),
                (Some(x), Some(y)) => container_pad_y(x.kind) + container_pad_y(y.kind),
            }
        };
    let mut gap_extra = vec![0.0f64; n_layers.saturating_sub(1)];
    for e in &ug.edges {
        let (Some(&si), Some(&ti)) = (layer_of.get(&e.source), layer_of.get(&e.target)) else {
            continue;
        };
        if si.abs_diff(ti) != 1 {
            continue;
        }
        let lo = si.min(ti);
        let has_label = e.label_text.as_deref().is_some_and(|s| !s.is_empty());
        if has_label {
            gap_extra[lo] = gap_extra[lo].max(EDGE_LABEL_GAP);
        }
        let ca = container_of.get(&e.source).copied();
        let cb = container_of.get(&e.target).copied();
        gap_extra[lo] = gap_extra[lo].max(boundary_extra(ca, cb));
    }

    let total_gap: f64 =
        gap_extra.iter().sum::<f64>() + LAYER_GAP * (n_layers as f64 - 1.0).max(0.0);
    let total_main: f64 = layer_main_len.iter().sum::<f64>() + total_gap;
    let mut main_cursor = -total_main / 2.0;

    let mut layer_main_coord = vec![0.0f64; n_layers];
    for li in 0..n_layers {
        let cross_thick = layer_cross_thick[li];
        layer_main_coord[li] = main_cursor + cross_thick / 2.0;
        let extra = if li + 1 < n_layers {
            gap_extra[li]
        } else {
            0.0
        };
        main_cursor += cross_thick + LAYER_GAP + extra;
    }

    let mut centers: HashMap<NodeId, Point> = HashMap::new();
    for (li, layer) in layers.iter().enumerate() {
        let main_len = layer_main_len[li];
        let mut cross_cursor = -main_len / 2.0;
        for id in layer {
            let size = sizes
                .get(id)
                .cloned()
                .unwrap_or(Size::new(theme::NODE_MIN_W, theme::NODE_MIN_H));
            let main = if horizontal_main {
                size.height
            } else {
                size.width
            };
            let half_main = main / 2.0;
            let main_coord = layer_main_coord[li];
            let cross_coord = cross_cursor + half_main;
            let (x, y) = if horizontal_main {
                (main_coord, cross_coord)
            } else {
                (cross_coord, main_coord)
            };
            centers.insert(id.clone(), Point::new(x, y));
            cross_cursor += main + NODE_GAP;
        }
    }
    centers
}

/// Linear 家族（timeline）的坐标分配：所有节点沿主轴单行排布并居中。
/// LR（默认）：水平一行 y=0；TD：垂直一列 x=0。列距固定 200（与官方 timeline 对齐）。
pub(crate) fn linear_centers(
    ug: &ir::Unigraph,
    _sizes: &HashMap<NodeId, Size>,
) -> HashMap<NodeId, Point> {
    let horizontal = matches!(ug.direction, Direction::LR | Direction::RL);
    let n = ug.nodes.len().max(1);
    let pitch = theme::timeline::COL_PITCH;
    let total = pitch * (n as f64 - 1.0);
    let mut cursor = -total / 2.0;
    let mut centers: HashMap<NodeId, Point> = HashMap::new();
    for node in &ug.nodes {
        let coord = cursor;
        let (x, y) = if horizontal {
            (coord, 0.0)
        } else {
            (0.0, coord)
        };
        centers.insert(node.id.clone(), Point::new(x, y));
        cursor += pitch;
    }
    centers
}

/// 将与子图容器框重叠的外部节点沿主轴法向平移出容器（层坐标不变）。
pub(crate) fn separate_nodes_from_containers(
    direction: Direction,
    members: &std::collections::HashSet<String>,
    nodes: &mut [GGNode],
    containers: &[GGContainer],
) {
    const GAP: f64 = 12.0;
    let vertical = matches!(direction, Direction::TB | Direction::TD | Direction::BT);
    for c in containers {
        let b = c.bounds;
        for n in nodes.iter_mut() {
            if members.contains(&n.id) {
                continue;
            }
            let (hw, hh) = (n.size.width / 2.0, n.size.height / 2.0);
            let n_rect = lievisual::geometry::Rect::new(
                n.center.x - hw,
                n.center.y - hh,
                n.center.x + hw,
                n.center.y + hh,
            );
            let overlaps = n_rect.max_x() > b.min_x()
                && n_rect.min_x() < b.max_x()
                && n_rect.max_y() > b.min_y()
                && n_rect.min_y() < b.max_y();
            if !overlaps {
                continue;
            }
            if vertical {
                if n.center.x >= (b.min_x() + b.max_x()) / 2.0 {
                    n.center.x = b.max_x() + GAP + hw;
                } else {
                    n.center.x = b.min_x() - GAP - hw;
                }
            } else if n.center.y >= (b.min_y() + b.max_y()) / 2.0 {
                n.center.y = b.max_y() + GAP + hh;
            } else {
                n.center.y = b.min_y() - GAP - hh;
            }
            n.ports = resolve_ports(n.center, n.size);
        }
    }
}

/// 据子图成员节点坐标计算容器包围盒（含留白与标题区）。
pub(crate) fn compute_containers(ug: &ir::Unigraph, nodes: &[GGNode]) -> Vec<GGContainer> {
    let lookup: HashMap<&str, &GGNode> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    ug.subgraphs
        .iter()
        .filter_map(|sg| {
            let members: Vec<&GGNode> = sg
                .member_ids
                .iter()
                .filter_map(|id| lookup.get(id.as_str()).copied())
                .collect();
            if members.is_empty() {
                return None;
            }
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for m in &members {
                min_x = min_x.min(m.center.x - m.size.width / 2.0);
                min_y = min_y.min(m.center.y - m.size.height / 2.0);
                max_x = max_x.max(m.center.x + m.size.width / 2.0);
                max_y = max_y.max(m.center.y + m.size.height / 2.0);
            }
            let (pad_x, pad_y) = match sg.kind {
                ContainerKind::StateComposite => (35.0, 35.0),
                _ => (35.0, 25.0),
            };
            Some(GGContainer {
                id: sg.id.clone(),
                kind: sg.kind,
                title: sg.title.clone(),
                bounds: lievisual::geometry::Rect::new(
                    min_x - pad_x,
                    min_y - pad_y,
                    max_x + pad_x,
                    max_y + pad_y,
                ),
                member_ids: sg.member_ids.clone(),
            })
        })
        .collect()
}

/// 据节点 center + size 解析四向端口坐标。
pub(crate) fn resolve_ports(center: Point, size: Size) -> ir::common::ResolvedPorts {
    ir::common::ResolvedPorts {
        top: Point::new(center.x, center.y - size.height / 2.0),
        bottom: Point::new(center.x, center.y + size.height / 2.0),
        left: Point::new(center.x - size.width / 2.0, center.y),
        right: Point::new(center.x + size.width / 2.0, center.y),
    }
}

/// 计算布局节点 + 边点的包围盒尺寸（含 20px 留白）。原点恒被包含。
pub(crate) fn compute_bbox(nodes: &[GGNode], edges: &[GGEdge]) -> Size {
    let mut min_x = 0.0f64;
    let mut min_y = 0.0f64;
    let mut max_x = 0.0f64;
    let mut max_y = 0.0f64;
    for n in nodes {
        min_x = min_x.min(n.center.x - n.size.width / 2.0);
        min_y = min_y.min(n.center.y - n.size.height / 2.0);
        max_x = max_x.max(n.center.x + n.size.width / 2.0);
        max_y = max_y.max(n.center.y + n.size.height / 2.0);
    }
    for e in edges {
        for p in e.route.anchors() {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
    }
    let pad = 20.0f64;
    Size::new(max_x - min_x + pad * 2.0, max_y - min_y + pad * 2.0)
}

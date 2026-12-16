//! 子图显式 `direction` 的局部重排。
//!
//! 全局分层不知道容器边界，子图成员会被摊到各层；这里在全局坐标之上，
//! 按"直接节点 + 直接子容器块"构造单元图，用请求方向重新分层并整体平移
//! 回原子图包围盒左上角，避免嵌套方向丢失或整图漂移。

use std::collections::{HashMap, HashSet};

use lievisual::geometry::Point;

use crate::builder::ir::{
    self,
    common::{Direction, NodeId, Size},
    shape::ShapeKind,
    unigraph::{UGEdge, UGNode},
};
use crate::builder::layout::helpers::layered_centers;

/// 局部重排的布局单元：一个直接节点，或一个子图块（内部布局保持不变，整体平移）。
struct SubgraphUnit {
    key: NodeId,
    size: Size,
    center: Point,
    /// 该单元包含的节点（块为其全部后代节点）。
    nodes: Vec<NodeId>,
    is_block: bool,
}

/// `a` 的成员集合是否包含于 `b`（允许相等）。
fn member_subset(a: &ir::unigraph::UGSubgraph, b: &ir::unigraph::UGSubgraph) -> bool {
    let set: HashSet<&str> = b.member_ids.iter().map(String::as_str).collect();
    a.member_ids.iter().all(|n| set.contains(n.as_str()))
}

/// 直接子容器：成员集合最大的那些真子集（排除被其他子容器包含的孙容器）。
fn direct_child_containers(ug: &ir::Unigraph, idx: usize) -> Vec<usize> {
    let mut cands: Vec<usize> = (0..ug.subgraphs.len())
        .filter(|&j| {
            j != idx
                && !ug.subgraphs[j].member_ids.is_empty()
                && member_subset(&ug.subgraphs[j], &ug.subgraphs[idx])
        })
        .collect();
    cands.sort_by_key(|&j| std::cmp::Reverse(ug.subgraphs[j].member_ids.len()));
    let mut kept: Vec<usize> = Vec::new();
    for j in cands {
        if !kept
            .iter()
            .any(|&k| member_subset(&ug.subgraphs[j], &ug.subgraphs[k]))
        {
            kept.push(j);
        }
    }
    kept
}

/// 单元集合的包围盒 `(min, max)`。
fn units_bbox(units: &[SubgraphUnit]) -> Option<(Point, Point)> {
    let mut min = Point::new(f64::INFINITY, f64::INFINITY);
    let mut max = Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
    for u in units {
        min.x = min.x.min(u.center.x - u.size.width / 2.0);
        min.y = min.y.min(u.center.y - u.size.height / 2.0);
        max.x = max.x.max(u.center.x + u.size.width / 2.0);
        max.y = max.y.max(u.center.y + u.size.height / 2.0);
    }
    (min.x.is_finite() && max.x.is_finite()).then_some((min, max))
}

/// 合成节点（仅用于对单元图复用 `layered_centers`，尺寸由 `unit_sizes` 提供）。
fn synthetic_ug_node(id: &str) -> UGNode {
    UGNode {
        id: id.to_string(),
        kind: ir::common::NodeKind::Atom,
        role: ir::common::NodeRole::Atom,
        shape: ShapeKind::Rectangle,
        label: ir::common::LabelOrMeasured::Spec(ir::common::LabelSpec {
            text: String::new(),
            spans: Vec::new(),
        }),
        ports: ir::common::PortSet::default(),
        size_hint: ir::common::SizeHint::ByText,
        constraint: ir::common::NodeConstraint::Free,
        detail: ir::common::NodeDetail::None,
    }
}

/// 合成边（仅参与分层，不参与绘制）。
fn synthetic_ug_edge(id: &str, source: &str, target: &str) -> UGEdge {
    UGEdge {
        id: id.to_string(),
        source: source.to_string(),
        target: target.to_string(),
        source_port: ir::common::PortHint::Auto,
        target_port: ir::common::PortHint::Auto,
        kind: ir::unigraph::EdgeKind::Flow,
        label_text: None,
        label: None,
        priority: ir::common::EdgePriority::Primary,
        routing_hint: ir::common::RoutingHint::Spline,
        arrow: ir::common::ArrowSpec::default(),
        line_kind: ir::common::LineKind::Solid,
        repulsion: 1.0,
        cardinality: (None, None),
        cardinality_text: (None, None),
    }
}

/// 对显式声明 `direction` 的子图做局部重排。
///
/// 内层容器先处理（按成员数升序），外层再把内层当作一个块移动，嵌套方向都保留。
/// 重排后的单元整体平移回原子图的包围盒左上角，避免整图漂移。
pub(crate) fn apply_subgraph_directions(
    ug: &ir::Unigraph,
    sizes: &HashMap<NodeId, Size>,
    centers: &mut HashMap<NodeId, Point>,
) {
    if ug.subgraphs.iter().all(|sg| sg.direction.is_none()) {
        return;
    }
    let mut order: Vec<usize> = (0..ug.subgraphs.len()).collect();
    order.sort_by_key(|&i| ug.subgraphs[i].member_ids.len());
    for idx in order {
        if let Some(dir) = ug.subgraphs[idx].direction {
            relayout_subgraph(ug, idx, dir, sizes, centers);
        }
    }
}

fn relayout_subgraph(
    ug: &ir::Unigraph,
    idx: usize,
    direction: Direction,
    sizes: &HashMap<NodeId, Size>,
    centers: &mut HashMap<NodeId, Point>,
) {
    let sg = &ug.subgraphs[idx];
    let children = direct_child_containers(ug, idx);

    let mut units: Vec<SubgraphUnit> = Vec::new();
    let mut node_unit: HashMap<NodeId, usize> = HashMap::new();
    for &child in &children {
        let c = &ug.subgraphs[child];
        let mut min = Point::new(f64::INFINITY, f64::INFINITY);
        let mut max = Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut nodes = Vec::new();
        for id in &c.member_ids {
            let (Some(size), Some(center)) = (sizes.get(id), centers.get(id)) else {
                continue;
            };
            min.x = min.x.min(center.x - size.width / 2.0);
            min.y = min.y.min(center.y - size.height / 2.0);
            max.x = max.x.max(center.x + size.width / 2.0);
            max.y = max.y.max(center.y + size.height / 2.0);
            nodes.push(id.clone());
        }
        if nodes.is_empty() {
            continue;
        }
        let ui = units.len();
        units.push(SubgraphUnit {
            key: format!("\u{1}sub{}", child),
            size: Size::new(max.x - min.x, max.y - min.y),
            center: Point::new((min.x + max.x) / 2.0, (min.y + max.y) / 2.0),
            nodes: nodes.clone(),
            is_block: true,
        });
        for id in nodes {
            node_unit.insert(id, ui);
        }
    }
    for id in &sg.member_ids {
        if node_unit.contains_key(id) {
            continue;
        }
        let (Some(size), Some(center)) = (sizes.get(id), centers.get(id)) else {
            continue;
        };
        let ui = units.len();
        units.push(SubgraphUnit {
            key: id.clone(),
            size: *size,
            center: *center,
            nodes: vec![id.clone()],
            is_block: false,
        });
        node_unit.insert(id.clone(), ui);
    }
    if units.len() < 2 {
        return;
    }

    let mut mini = ir::Unigraph {
        family: ir::unigraph::GraphFamily::Directed,
        direction,
        ..Default::default()
    };
    mini.nodes = units.iter().map(|u| synthetic_ug_node(&u.key)).collect();
    for e in &ug.edges {
        let (Some(&su), Some(&tu)) = (node_unit.get(&e.source), node_unit.get(&e.target)) else {
            continue;
        };
        if su == tu {
            continue;
        }
        let id = format!("ue{}", mini.edges.len());
        mini.edges
            .push(synthetic_ug_edge(&id, &units[su].key, &units[tu].key));
    }
    if mini.edges.is_empty() {
        for w in units.windows(2) {
            let id = format!("ue{}", mini.edges.len());
            mini.edges
                .push(synthetic_ug_edge(&id, &w[0].key, &w[1].key));
        }
    }
    let unit_sizes: HashMap<NodeId, Size> = units.iter().map(|u| (u.key.clone(), u.size)).collect();
    let new_centers = layered_centers(&mini, &unit_sizes);
    if new_centers.len() != units.len() {
        return;
    }

    let (Some((old_min, _)), Some((new_min, _))) = (units_bbox(&units), {
        let moved: Vec<SubgraphUnit> = units
            .iter()
            .map(|u| SubgraphUnit {
                key: u.key.clone(),
                size: u.size,
                center: new_centers[&u.key],
                nodes: Vec::new(),
                is_block: false,
            })
            .collect();
        units_bbox(&moved)
    }) else {
        return;
    };
    let offset = Point::new(old_min.x - new_min.x, old_min.y - new_min.y);

    for u in &units {
        let base = new_centers[&u.key];
        let target = Point::new(base.x + offset.x, base.y + offset.y);
        if u.is_block {
            let delta = Point::new(target.x - u.center.x, target.y - u.center.y);
            for id in &u.nodes {
                if let Some(c) = centers.get_mut(id) {
                    c.x += delta.x;
                    c.y += delta.y;
                }
            }
        } else if let Some(id) = u.nodes.first() {
            centers.insert(id.clone(), target);
        }
    }
}

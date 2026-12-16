//! LayoutEngine —— 布局求解入口（P1.1 Sugiyama 分层 + 交叉减少）。
//!
//! 编排：`extract` 产出的 UG → 按 `family` 分派到专属布局
//! → 直线/正交边路由 → 计算画布尺寸。
//!
//! 拆分子模块（声明在 `layout/mod.rs`，此处通过 `super::` 引用）：
//! - `helpers`  —— 通用分层算法、坐标分配、容器/bbox/端口解析
//! - `subgraph` —— 子图显式 `direction` 的局部重排（嵌套方向全部保留）
//! - `sequence` —— Sequence 家族专属布局（泳道 + 消息时序）
//! - `hierarchy` —— Hierarchy 家族专属布局（gitgraph 分支列）
//!
//! 产出 [`Geograph`]（几何已定、边已路由），UG 可在此后 drop。
//! materialize / paint 不持有 UG 引用。

use std::collections::HashMap;

use lievisual::geometry::Point;

use crate::builder::ir::{
    self,
    common::{LabelOrMeasured, NodeId, Size},
    geograph::{GGEdge, GGNode, Geograph},
    shape::ShapeKind,
};
use crate::builder::layout::route::route_edges;
use crate::builder::theme;

/// 把 UG 布局成 GG（几何已定、边已路由）。
pub fn run(ug: &ir::Unigraph) -> Geograph {
    // 索引节点尺寸（measure 已写入 MeasuredLabel）
    let mut sizes: HashMap<NodeId, Size> = HashMap::new();
    let mut shapes: HashMap<NodeId, ShapeKind> = HashMap::new();
    let mut labels: HashMap<NodeId, ir::common::MeasuredLabel> = HashMap::new();
    for n in &ug.nodes {
        let size = match &n.label {
            LabelOrMeasured::Measured(m) => m.size,
            _ => Size::new(theme::NODE_MIN_W, theme::NODE_MIN_H),
        };
        sizes.insert(n.id.clone(), size);
        shapes.insert(n.id.clone(), n.shape);
        if let LabelOrMeasured::Measured(m) = &n.label {
            labels.insert(n.id.clone(), m.clone());
        }
    }

    // —— 坐标分配 / GG 构建：Sequence / Hierarchy 家族走专属布局；其余走线性或分层 ——
    let mut gg_nodes;
    let gg_edges;
    let containers;
    let activations;
    let sequence_dividers;
    let mut needs_routing = true;
    if ug.family == ir::unigraph::GraphFamily::Sequence {
        (
            gg_nodes,
            gg_edges,
            containers,
            activations,
            sequence_dividers,
        ) = super::sequence::sequence_geometry(ug, &sizes, &labels);
        needs_routing = false;
    } else if ug.family == ir::unigraph::GraphFamily::Hierarchy {
        activations = Vec::new();
        sequence_dividers = Vec::new();
        (gg_nodes, gg_edges, containers) = super::hierarchy::hierarchy_geometry(ug);
        needs_routing = false;
    } else {
        activations = Vec::new();
        sequence_dividers = Vec::new();
        let mut centers = if ug.family == ir::unigraph::GraphFamily::Linear {
            super::helpers::linear_centers(ug, &sizes)
        } else if ug.family == ir::unigraph::GraphFamily::Radial {
            // Radial（pie 等）：所有节点叠于原点，扇区角度由 materialize 据数据计算。
            ug.nodes
                .iter()
                .map(|n| (n.id.clone(), Point::new(0.0, 0.0)))
                .collect()
        } else {
            super::helpers::layered_centers(ug, &sizes)
        };
        // 子图显式 direction：在全局坐标之上按容器内部方向局部重排。
        super::subgraph::apply_subgraph_directions(ug, &sizes, &mut centers);

        // —— 构建 GGNode（含端口）——
        let mut nodes = Vec::new();
        for n in &ug.nodes {
            let center = centers.get(&n.id).cloned().unwrap_or(Point::new(0.0, 0.0));
            let size = sizes
                .get(&n.id)
                .cloned()
                .unwrap_or(Size::new(theme::NODE_MIN_W, theme::NODE_MIN_H));
            let shape = shapes.get(&n.id).cloned().unwrap_or(ShapeKind::Rectangle);
            nodes.push(GGNode {
                id: n.id.clone(),
                role: n.role,
                center,
                size,
                shape,
                ports: super::helpers::resolve_ports(center, size),
                label: labels.get(&n.id).cloned(),
                detail: n.detail.clone(),
            });
        }
        gg_nodes = nodes;

        // —— 边（空路由，待统一重路由）——
        let mut edges = Vec::new();
        let node_lookup: HashMap<&NodeId, &GGNode> = gg_nodes.iter().map(|n| (&n.id, n)).collect();
        for e in &ug.edges {
            let (Some(s), Some(t)) = (node_lookup.get(&e.source), node_lookup.get(&e.target))
            else {
                continue;
            };
            let _ = (s, t);
            edges.push(GGEdge {
                id: e.id.clone(),
                source: e.source.clone(),
                target: e.target.clone(),
                route: ir::geograph::RoutePath::new(),
                label_text: e.label_text.clone(),
                label: e.label.clone(),
                label_anchor: None,
                kind: e.kind,
                arrow: e.arrow,
                routing_hint: e.routing_hint,
                line_kind: e.line_kind,
                cardinality: e.cardinality,
                cardinality_text: e.cardinality_text.clone(),
            });
        }
        gg_edges = edges;

        // —— 子图容器 ——
        containers = super::helpers::compute_containers(ug, &gg_nodes);
        let container_members: std::collections::HashSet<String> = ug
            .subgraphs
            .iter()
            .flat_map(|sg| sg.member_ids.iter().cloned())
            .collect();
        super::helpers::separate_nodes_from_containers(
            ug.direction,
            &container_members,
            &mut gg_nodes,
            &containers,
        );
    }

    let mut gg = Geograph {
        family: ug.family,
        direction: ug.direction,
        size: Size::new(0.0, 0.0),
        nodes: gg_nodes,
        edges: gg_edges,
        containers: Vec::new(),
        title: ug.meta.title.clone(),
        show_data: ug.meta.show_data,
        activations,
        sequence_dividers,
    };
    if needs_routing {
        // 正交/样条边路由（节点 + 容器回避）。
        route_edges(&mut gg, ug.direction, &containers);
    }

    // 通用边（路由后的 ER/flowchart）取路径中点为标签锚点。
    // Sequence 家族在 sequence_geometry 里已给出专用锚点（消息线上方 6px），
    // 且 needs_routing=false 时 route 为空，通用后处理绝不能覆盖它。
    if needs_routing {
        for e in &mut gg.edges {
            if e.label_anchor.is_none() && e.label_text.as_deref().is_some_and(|s| !s.is_empty()) {
                e.label_anchor = Some(e.route.midpoint());
            }
        }
    }
    gg.containers = containers;

    let bbox = super::helpers::compute_bbox(&gg.nodes, &gg.edges);
    gg.size = bbox;
    gg
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::{extract, measure};

    fn run_linear(src: &str) -> Geograph {
        let diagram = crate::MermaidParser::parse_mermaid(src).expect("parse");
        let timeline = match &diagram {
            crate::ast::Diagram::Timeline(t) => t,
            _ => panic!("not timeline"),
        };
        let ug = extract::timeline::extract_timeline(timeline).expect("extract");
        let ug = measure::measure_all(ug);
        run(&ug)
    }

    #[test]
    fn linear_lr_lays_out_sections_in_row() {
        let gg = run_linear("timeline\nsection A\n2000 : X\nsection B\n3000 : Y\n");
        assert_eq!(gg.nodes.len(), 2);
        let (a, b) = (&gg.nodes[0], &gg.nodes[1]);
        assert!(
            (a.center.y - b.center.y).abs() < 1e-6,
            "LR 各列应在同一水平线"
        );
        assert!(b.center.x > a.center.x, "LR 列应沿 x 递增");
    }

    #[test]
    fn linear_td_lays_out_sections_in_column() {
        let gg = run_linear("timeline TD\nsection A\n2000 : X\nsection B\n3000 : Y\n");
        assert_eq!(gg.nodes.len(), 2);
        let (a, b) = (&gg.nodes[0], &gg.nodes[1]);
        assert!(
            (a.center.x - b.center.x).abs() < 1e-6,
            "TD 各列应在同一垂直线"
        );
        assert!(b.center.y > a.center.y, "TD 列应沿 y 递增");
    }

    fn run_flowchart(src: &str) -> Geograph {
        let diagram = crate::MermaidParser::parse_mermaid(src).expect("parse");
        let ug = extract::run(&diagram).expect("extract");
        let ug = measure::measure_all(ug);
        run(&ug)
    }

    fn node<'a>(gg: &'a Geograph, id: &str) -> &'a GGNode {
        gg.nodes.iter().find(|n| n.id == id).expect("node")
    }

    /// 子图 `direction LR` 覆盖全局 TB：成员应横向排列（同一 y、x 递增）。
    #[test]
    fn subgraph_direction_overrides_global_direction() {
        let gg = run_flowchart(
            "flowchart TB\nsubgraph S\ndirection LR\nA[AA] --> B[BB] --> C[CC]\nend\nD[DD] --> A\n",
        );
        let (a, b, c) = (node(&gg, "A"), node(&gg, "B"), node(&gg, "C"));
        assert!(
            (a.center.y - b.center.y).abs() < 1.0 && (b.center.y - c.center.y).abs() < 1.0,
            "LR 子图内节点应同 y：A={:?} B={:?} C={:?}",
            a.center,
            b.center,
            c.center
        );
        assert!(
            a.center.x < b.center.x && b.center.x < c.center.x,
            "LR 子图内节点应沿 x 递增"
        );
    }

    /// 嵌套子图各自方向：内层 TD 在外层 LR 重排后仍保持竖向。
    #[test]
    fn nested_subgraph_directions_are_preserved() {
        let gg = run_flowchart(
            "flowchart TB\nsubgraph outer\ndirection LR\nsubgraph inner\ndirection TD\nX[XX] --> Y[YY]\nend\nA[AA] --> B[BB]\nB --> X\nend\nC --> A\n",
        );
        let (x, y) = (node(&gg, "X"), node(&gg, "Y"));
        assert!(
            (x.center.x - y.center.x).abs() < 1.0,
            "内层 TD 应保持竖向：X={:?} Y={:?}",
            x.center,
            y.center
        );
        assert!(y.center.y > x.center.y);
    }

    /// RL / BT 方向：层序反转，成员应沿请求方向反向排列。
    #[test]
    fn subgraph_direction_rl_and_bt() {
        let gg = run_flowchart(
            "flowchart TB\nsubgraph S\ndirection RL\nA[AA] --> B[BB]\nend\nC --> A\n",
        );
        let (a, b) = (node(&gg, "A"), node(&gg, "B"));
        assert!((a.center.y - b.center.y).abs() < 1.0, "RL 子图应同 y");
        assert!(b.center.x < a.center.x, "RL 应从右到左排列");

        let gg = run_flowchart(
            "flowchart TB\nsubgraph S\ndirection BT\nA[AA] --> B[BB]\nend\nC --> A\n",
        );
        let (a, b) = (node(&gg, "A"), node(&gg, "B"));
        assert!((a.center.x - b.center.x).abs() < 1.0, "BT 子图应同 x");
        assert!(b.center.y < a.center.y, "BT 应从下到上排列");
    }

    /// 全局 LR + 子图 TD：子图内应竖向排列。
    #[test]
    fn subgraph_direction_td_overrides_global_lr() {
        let gg = run_flowchart(
            "flowchart LR\nsubgraph S\ndirection TD\nA[AA] --> B[BB]\nend\nC[CC] --> A\n",
        );
        let (a, b) = (node(&gg, "A"), node(&gg, "B"));
        assert!((a.center.x - b.center.x).abs() < 1.0, "TD 子图内节点应同 x");
        assert!(b.center.y > a.center.y, "TD 子图内节点应沿 y 递增");
    }
}

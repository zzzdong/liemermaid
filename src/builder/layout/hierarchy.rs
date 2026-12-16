//! Hierarchy（gitgraph 分支列）家族专属布局。
//!
//! 提交按声明序沿 x 推进，分支按容器序映射到 y 行。提交点半径固定；
//! 边路由留空（materialize 从节点中心画分支线 / 合并曲线）。

use std::collections::HashMap;

use lievisual::geometry::Point;

use crate::builder::ir::{
    self,
    common::Size,
    geograph::{GGContainer, GGEdge, GGNode},
};
use crate::builder::layout::helpers::resolve_ports;
use crate::builder::theme;

// 常量对齐 `theme::gitgraph`（提交点半径 / 分支行距 / 提交列距 / 边距）。
const GIT_COMMIT_RADIUS: f64 = theme::gitgraph::COMMIT_RADIUS;
const GIT_BRANCH_SPACING: f64 = theme::gitgraph::BRANCH_SPACING;
const GIT_COMMIT_SPACING: f64 = theme::gitgraph::COMMIT_SPACING;
const GIT_LEFT_MARGIN: f64 = theme::gitgraph::LEFT_MARGIN;
const GIT_TOP_MARGIN: f64 = theme::gitgraph::TOP_MARGIN;

pub(crate) fn hierarchy_geometry(
    ug: &ir::Unigraph,
) -> (Vec<GGNode>, Vec<GGEdge>, Vec<GGContainer>) {
    // 分支行映射：subgraphs 顺序 = 分支首见序（main 在第 0 行）。
    let row_of: HashMap<&str, usize> = ug
        .subgraphs
        .iter()
        .enumerate()
        .map(|(i, sg)| (sg.title.as_deref().unwrap_or(""), i))
        .collect();

    let mut gg_nodes = Vec::new();
    for (i, n) in ug.nodes.iter().enumerate() {
        let ir::common::NodeDetail::GitCommit { branch, .. } = &n.detail else {
            continue;
        };
        let row = row_of.get(branch.as_str()).copied().unwrap_or(0);
        let center = Point::new(
            GIT_LEFT_MARGIN + i as f64 * GIT_COMMIT_SPACING,
            GIT_TOP_MARGIN + row as f64 * GIT_BRANCH_SPACING,
        );
        let d = GIT_COMMIT_RADIUS * 2.0;
        let size = Size::new(d, d);
        gg_nodes.push(GGNode {
            id: n.id.clone(),
            role: n.role,
            center,
            size,
            shape: n.shape,
            ports: resolve_ports(center, size),
            label: None,
            detail: n.detail.clone(),
        });
    }

    let mut gg_edges = Vec::new();
    for e in &ug.edges {
        gg_edges.push(GGEdge {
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

    // Hierarchy 家族的契约：layout 只产出提交点坐标与分支成员关系；
    // 分支线/合并曲线的几何由 materialize/gitgraph 按节点中心计算。
    // 这里给 1×1 占位 bounds 而非真实矩形，是为了不制造两套会漂移的几何公式。
    let gg_containers: Vec<GGContainer> = ug
        .subgraphs
        .iter()
        .map(|sg| GGContainer {
            id: sg.id.clone(),
            kind: sg.kind,
            title: sg.title.clone(),
            bounds: lievisual::geometry::Rect::new(0.0, 0.0, 1.0, 1.0),
            member_ids: sg.member_ids.clone(),
        })
        .collect();

    (gg_nodes, gg_edges, gg_containers)
}

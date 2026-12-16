//! Sequence（泳道 + 消息时序）家族专属布局。
//!
//! 参与者列（生命线 x 坐标） + 语句行（消息/备注 y 坐标） + 消息水平路由
//! + 分组块容器几何 + 激活条 + 分支分隔线。

use std::collections::HashMap;

use lievisual::geometry::Point;

use crate::builder::ir::{
    self,
    common::{NodeId, NodeRole, Size},
    geograph::{GGContainer, GGEdge, GGNode},
    shape::ShapeKind,
};
use crate::builder::layout::helpers::resolve_ports;

// ==================== 布局常量 ====================
// 对齐官方 mermaid golden（`sequence__activation`）：
// 参与者盒 150×65（`minActorWidth` / `actorMargin=50` 使列中心相距 200），
// 首条消息距盒底 46，消息行距 46（golden 行 y = 111 / 157 / 201 / 247）。
pub(crate) const SEQ_BOX_H: f64 = 65.0;
pub(crate) const SEQ_BOX_MIN_W: f64 = 150.0;
pub(crate) const SEQ_PAD_X: f64 = 16.0;
pub(crate) const SEQ_COL_GAP: f64 = 50.0; // actorMargin
pub(crate) const SEQ_MSG_SPACING: f64 = 46.0;
pub(crate) const SEQ_NOTE_H: f64 = 36.0;
pub(crate) const SEQ_NOTE_GAP: f64 = 14.0;
pub(crate) const SEQ_ROW_GAP: f64 = 46.0; // 首行距参与者盒底
pub(crate) const SEQ_BLOCK_LABEL_H: f64 = 24.0;
pub(crate) const SEQ_BLOCK_PAD: f64 = 10.0;
pub(crate) const SEQ_BLOCK_INDENT: f64 = 24.0;
/// 分支分隔行高度（分隔虚线 + 下方居中的分支标题）。
pub(crate) const SEQ_DIVIDER_H: f64 = 40.0;

/// 备注框横向几何（x 起点, 宽），据放置位置与目标列计算。
fn seq_note_box_x(
    note: &ir::UGNode,
    col_centers: &[f64],
    col_widths: &[f64],
    col_of: &HashMap<&str, usize>,
    sizes: &HashMap<NodeId, Size>,
) -> (f64, f64) {
    use ir::common::SequenceNotePlacement as NP;
    let ir::common::NodeDetail::SequenceNote {
        targets, placement, ..
    } = &note.detail
    else {
        return (0.0, 160.0);
    };
    let text_w = sizes.get(&note.id).map(|s| s.width).unwrap_or(120.0);
    // 先解析出全部已知列。`Note left of Ghost` 这类目标参与者未声明时，下面的
    // fold(INFINITY/NEG_INFINITY) 会把 inf 传播到备注框坐标乃至画布尺寸，
    // Over 分支还会算出 NaN。统一回退到第一列，保证输出始终是有限几何。
    let cols: Vec<usize> = targets
        .iter()
        .filter_map(|t| col_of.get(t.as_str()).copied())
        .collect();
    let w = (text_w + 10.0).clamp(100.0, 200.0);
    if cols.is_empty() {
        let anchor = col_centers.first().copied().unwrap_or(0.0);
        return match placement {
            NP::Over => (anchor - w / 2.0, w),
            NP::LeftOf => (anchor - w - 10.0, w),
            NP::RightOf => (anchor + 10.0, w),
        };
    }
    match placement {
        NP::Over => {
            let min_x = cols
                .iter()
                .map(|&ci| col_centers[ci] - col_widths[ci] / 2.0)
                .fold(f64::INFINITY, f64::min);
            let max_x = cols
                .iter()
                .map(|&ci| col_centers[ci] + col_widths[ci] / 2.0)
                .fold(f64::NEG_INFINITY, f64::max);
            let span = max_x - min_x;
            let w = (span + 30.0).max(160.0);
            (min_x - (w - span) / 2.0, w)
        }
        NP::LeftOf => {
            let min_x = cols
                .iter()
                .map(|&ci| col_centers[ci] - col_widths[ci] / 2.0)
                .fold(f64::INFINITY, f64::min);
            (min_x - w - 10.0, w)
        }
        NP::RightOf => {
            let max_x = cols
                .iter()
                .map(|&ci| col_centers[ci] + col_widths[ci] / 2.0)
                .fold(f64::NEG_INFINITY, f64::max);
            (max_x + 10.0, w)
        }
    }
}

/// Sequence 家族布局产出：节点 / 边 / 分组容器 / 激活条 / 分支分隔线。
pub(crate) type SequenceGeometry = (
    Vec<GGNode>,
    Vec<GGEdge>,
    Vec<GGContainer>,
    Vec<ir::geograph::GGActivation>,
    Vec<ir::geograph::GGSequenceDivider>,
);

pub(crate) fn sequence_geometry(
    ug: &ir::Unigraph,
    sizes: &HashMap<NodeId, Size>,
    labels: &HashMap<NodeId, ir::common::MeasuredLabel>,
) -> SequenceGeometry {
    use ir::unigraph::SequenceRow;

    // —— 参与者列 ——
    let participants: Vec<&ir::UGNode> = ug
        .nodes
        .iter()
        .filter(|n| n.role == NodeRole::Lifeline)
        .collect();
    let mut col_widths: Vec<f64> = Vec::with_capacity(participants.len());
    for p in &participants {
        let tw = labels
            .get(&p.id)
            .map(|l| l.size.width)
            .unwrap_or(SEQ_BOX_MIN_W);
        col_widths.push(SEQ_BOX_MIN_W.max(tw + SEQ_PAD_X * 2.0));
    }
    let mut col_centers: Vec<f64> = Vec::with_capacity(participants.len());
    let mut cur_x = 0.0;
    for w in &col_widths {
        col_centers.push(cur_x + w / 2.0);
        cur_x += w + SEQ_COL_GAP;
    }
    let col_of: HashMap<&str, usize> = participants
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id.as_str(), i))
        .collect();
    let box_top = 0.0;
    let box_bottom = box_top + SEQ_BOX_H;

    // —— 语句行：按 sequence_rows 推进 y ——
    let rows = ug.sequence_rows.clone().unwrap_or_default();
    let mut row_y: HashMap<&str, f64> = HashMap::new();
    let mut cur_y = box_bottom + SEQ_ROW_GAP;
    let mut block_geo: Vec<(String, String, usize, f64, f64)> = Vec::new();
    let mut dividers: Vec<(String, String, f64)> = Vec::new();
    let act_spans_out: Vec<(String, f64, f64)>;
    {
        struct Frame {
            id: String,
            label: String,
            depth: usize,
            top: f64,
            last_content: Option<f64>,
        }
        let mut stack: Vec<Frame> = Vec::new();
        let mut open_act: HashMap<&str, Vec<f64>> = HashMap::new();
        let mut act_spans: Vec<(String, f64, f64)> = Vec::new();
        let mut prev_y = box_bottom;
        for row in &rows {
            match row {
                SequenceRow::Message(eid) => {
                    row_y.insert(eid.as_str(), cur_y);
                    prev_y = cur_y;
                    for f in &mut stack {
                        f.last_content = Some(cur_y);
                    }
                    cur_y += SEQ_MSG_SPACING;
                }
                SequenceRow::Note(nid) => {
                    row_y.insert(nid.as_str(), cur_y);
                    prev_y = cur_y;
                    for f in &mut stack {
                        f.last_content = Some(cur_y);
                    }
                    cur_y += SEQ_NOTE_H + SEQ_NOTE_GAP;
                }
                SequenceRow::Activation { actor, on } => {
                    if *on {
                        open_act.entry(actor.as_str()).or_default().push(prev_y);
                    } else if let Some(starts) = open_act.get_mut(actor.as_str())
                        && let Some(y0) = starts.pop()
                    {
                        act_spans.push((actor.clone(), y0, prev_y));
                    }
                }
                SequenceRow::BlockStart(id, label) => {
                    let top = prev_y + SEQ_BLOCK_PAD;
                    stack.push(Frame {
                        id: id.clone(),
                        label: label.clone(),
                        depth: stack.len(),
                        top,
                        last_content: None,
                    });
                    prev_y = top;
                    cur_y = top + SEQ_BLOCK_LABEL_H + SEQ_MSG_SPACING;
                }
                SequenceRow::BlockDivider(bid, label) => {
                    dividers.push((bid.clone(), label.clone(), cur_y));
                    prev_y = cur_y;
                    cur_y += SEQ_DIVIDER_H;
                    // 分隔线是块内内容：不更新 last_content 会让父块底边停在分隔线之上，
                    // 绘制出的虚线落在边框外。
                    for f in &mut stack {
                        f.last_content = Some(cur_y);
                    }
                }
                SequenceRow::BlockEnd(_) => {
                    if let Some(f) = stack.pop() {
                        let bottom = f.last_content.unwrap_or(f.top) + SEQ_BLOCK_PAD;
                        block_geo.push((f.id, f.label, f.depth, f.top, bottom));
                        cur_y = bottom + SEQ_MSG_SPACING;
                        // 嵌套块结束后，父帧的内容底至少延伸到子块底边。
                        for parent in &mut stack {
                            parent.last_content = Some(bottom);
                        }
                    }
                    prev_y = cur_y;
                }
            }
        }
        // HashMap 迭代顺序随随机种子变化；未闭合的激活条必须按参与者名排序输出，
        // 否则同输入会生成元素顺序不同的 GG/SVG，破坏 golden 的字节稳定性。
        let mut unclosed: Vec<_> = open_act.into_iter().collect();
        unclosed.sort_by(|a, b| a.0.cmp(b.0));
        for (actor, starts) in unclosed {
            for y0 in starts {
                act_spans.push((actor.to_string(), y0, cur_y));
            }
        }
        act_spans_out = act_spans;
    }

    // —— GGNode：参与者盒（顶部） + 备注盒 ——
    let mut gg_nodes: Vec<GGNode> = Vec::new();
    for (i, p) in participants.iter().enumerate() {
        let center = Point::new(col_centers[i], box_top + SEQ_BOX_H / 2.0);
        let size = Size::new(col_widths[i], SEQ_BOX_H);
        gg_nodes.push(GGNode {
            id: p.id.clone(),
            role: p.role,
            center,
            size,
            shape: p.shape,
            ports: resolve_ports(center, size),
            label: labels.get(&p.id).cloned(),
            detail: p.detail.clone(),
        });
    }
    for n in &ug.nodes {
        if !matches!(n.detail, ir::common::NodeDetail::SequenceNote { .. }) {
            continue;
        }
        let (nx, nw) = seq_note_box_x(n, &col_centers, &col_widths, &col_of, sizes);
        let ny = row_y
            .get(n.id.as_str())
            .copied()
            .unwrap_or(box_bottom + SEQ_ROW_GAP);
        let center = Point::new(nx + nw / 2.0, ny + SEQ_NOTE_H / 2.0);
        let size = Size::new(nw, SEQ_NOTE_H);
        gg_nodes.push(GGNode {
            id: n.id.clone(),
            role: n.role,
            center,
            size,
            shape: ShapeKind::Rounded,
            ports: resolve_ports(center, size),
            label: None,
            detail: n.detail.clone(),
        });
    }

    // —— GGEdge：消息水平路由（自环右侧小环） ——
    let mut gg_edges: Vec<GGEdge> = Vec::new();
    for e in &ug.edges {
        let y = row_y
            .get(e.id.as_str())
            .copied()
            .unwrap_or(box_bottom + SEQ_ROW_GAP);
        let (Some(&sci), Some(&tci)) =
            (col_of.get(e.source.as_str()), col_of.get(e.target.as_str()))
        else {
            continue;
        };
        let (x0, x1) = (col_centers[sci], col_centers[tci]);
        let route = if x0 == x1 {
            let r = 24.0;
            ir::geograph::line_route(&[
                Point::new(x0, y),
                Point::new(x0 + r, y),
                Point::new(x0 + r, y - r * 0.7),
                Point::new(x0 + r * 0.5, y - r * 0.7),
                Point::new(x0 + r * 0.5, y),
            ])
        } else {
            ir::geograph::line_route(&[Point::new(x0, y), Point::new(x1, y)])
        };
        gg_edges.push(GGEdge {
            id: e.id.clone(),
            source: e.source.clone(),
            target: e.target.clone(),
            route,
            label_text: e.label_text.clone(),
            label: e.label.clone(),
            label_anchor: if e.label_text.as_deref().is_some_and(|s| !s.is_empty()) {
                Some(Point::new((x0 + x1) / 2.0, y - 6.0))
            } else {
                None
            },
            kind: e.kind,
            arrow: e.arrow,
            routing_hint: e.routing_hint,
            line_kind: e.line_kind,
            cardinality: e.cardinality,
            cardinality_text: e.cardinality_text.clone(),
        });
    }

    // —— 分组块容器：横跨全部列（按深度缩进），纵向取块成员行范围 ——
    let mut gg_containers: Vec<GGContainer> = Vec::new();
    let min_x_all = col_centers
        .first()
        .map(|c| c - col_widths[0] / 2.0)
        .unwrap_or(0.0);
    let max_x_all = col_centers
        .last()
        .map(|c| c + col_widths[col_widths.len() - 1] / 2.0)
        .unwrap_or(0.0);
    for (bid, label, depth, y_top, y_bot) in &block_geo {
        let indent = *depth as f64 * SEQ_BLOCK_INDENT;
        gg_containers.push(GGContainer {
            id: bid.clone(),
            kind: ir::common::ContainerKind::SequenceBlock,
            title: Some(label.clone()),
            bounds: lievisual::geometry::Rect::new(
                min_x_all - SEQ_BLOCK_PAD + indent,
                *y_top,
                max_x_all + SEQ_BLOCK_PAD + indent,
                *y_bot,
            ),
            member_ids: Vec::new(),
        });
    }

    // —— 激活条：列 x + 纵向跨度 ——
    let mut activations: Vec<ir::geograph::GGActivation> = Vec::new();
    for (actor, y0, y1) in act_spans_out {
        let Some(&ci) = col_of.get(actor.as_str()) else {
            continue;
        };
        activations.push(ir::geograph::GGActivation {
            actor,
            x: col_centers[ci],
            y0,
            y1,
        });
    }

    let sequence_dividers = dividers
        .into_iter()
        .map(|(block_id, label, y)| ir::geograph::GGSequenceDivider { block_id, label, y })
        .collect();
    (
        gg_nodes,
        gg_edges,
        gg_containers,
        activations,
        sequence_dividers,
    )
}

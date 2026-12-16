use lievisual::geometry::{Point, Rect, Size};
use lievisual::scene::{Fill, LineCap, LineJoin, Stroke};
use lievisual::text::{RichSpan, TextAlign, TextBaseline, layout_text};

use crate::builder::ir::{
    self, SceneItem,
    geograph::{GGNode, Geograph},
    shape::{EdgeEnds, ShapeGeometry},
};
use crate::builder::theme;

use super::{HAnchor, VAnchor, edge_ends, edge_style, place_text};

/// 绘制 sequence 图表（Sequence 家族）：参与者盒 + 生命线 + 消息箭头 + 备注 + 分组块。
pub(super) fn emit_sequence(items: &mut Vec<SceneItem>, gg: &Geograph) {
    let lifelines: Vec<&GGNode> = gg
        .nodes
        .iter()
        .filter(|n| n.role == ir::common::NodeRole::Lifeline)
        .collect();
    if lifelines.is_empty() {
        return;
    }

    // 生命线底端：最后一行消息 / 备注之下。
    let msg_bottom = gg
        .edges
        .iter()
        .flat_map(|e| e.route.anchors())
        .map(|p| p.y)
        .fold(0.0f64, f64::max);
    let note_bottom = gg
        .nodes
        .iter()
        .filter(|n| matches!(n.detail, ir::common::NodeDetail::SequenceNote { .. }))
        .map(|n| n.center.y + n.size.height / 2.0)
        .fold(0.0f64, f64::max);
    // 参与者盒底：没有任何消息 / 备注时，生命线与底部盒仍须落在顶部盒之下
    // （否则 `sequenceDiagram` + 仅 participant 会把生命线倒画、两盒重叠）。
    let actor_bottom = lifelines
        .iter()
        .map(|n| n.center.y + n.size.height / 2.0)
        .fold(0.0f64, f64::max);
    // 官方 golden：最后一条消息线 y=199、底部 actor 盒 y=219，间距 20。
    // 生命线止于底部盒上沿，底部盒在 content_bottom 处。
    let content_bottom = msg_bottom.max(note_bottom).max(actor_bottom) + 20.0;

    // 生命线：与参与者描边同色的细虚线。
    let lifeline_stroke = Stroke {
        color: theme::sequence::LIFELINE,
        width: theme::sequence::LIFELINE_WIDTH,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        dash_array: theme::sequence::LIFELINE_DASH.to_vec(),
        dash_offset: 0.0,
        miter_limit: 4.0,
    };

    // —— 参与者盒 + 生命线 ——
    for n in &lifelines {
        let half_w = n.size.width / 2.0;
        let half_h = n.size.height / 2.0;
        let rect = Rect::new(
            n.center.x - half_w,
            n.center.y - half_h,
            n.center.x + half_w,
            n.center.y + half_h,
        );
        // 官方 golden：`<rect fill="#eaeaea" stroke="#666" rx="3" ry="3" class="actor"/>`。
        items.push(SceneItem::Shape {
            geometry: ShapeGeometry::RoundedRect {
                at: Point::new(rect.min_x(), rect.min_y()),
                size: n.size,
                radius: theme::sequence::ACTOR_RADIUS,
            },
            fill: Some(Fill::Solid(theme::sequence::ACTOR_FILL)),
            stroke: Some(Stroke {
                color: theme::sequence::ACTOR_STROKE,
                width: 1.0,
                line_cap: LineCap::Butt,
                line_join: LineJoin::Miter,
                dash_array: Vec::new(),
                dash_offset: 0.0,
                miter_limit: 4.0,
            }),
            name: None,
            z: theme::Z_BACKGROUND,
        });
        if let Some(label) = &n.label {
            let mut ts = theme::text_style(
                theme::sequence::ACTOR_TEXT,
                theme::FONT_SIZE,
                TextAlign::Center,
                TextBaseline::Middle,
            );
            let spans = vec![RichSpan::new(label.text.clone(), ts.clone())];
            let position = place_text(
                &label.layout,
                &mut ts,
                n.center,
                HAnchor::Center,
                VAnchor::InkMiddle,
            );
            items.push(SceneItem::Label {
                text: spans,
                position,
                style: ts,
                z: theme::Z_SERIES,
            });
        }
        // 生命线（单条虚线，从顶部盒底向下延伸到底部盒上沿）。
        items.push(SceneItem::Edge {
            path: ir::geograph::line_route(&[
                Point::new(n.center.x, n.center.y + half_h),
                Point::new(n.center.x, content_bottom),
            ]),
            stroke: lifeline_stroke.clone(),
            ends: (EdgeEnds::None, EdgeEnds::None),
            z: theme::Z_BACKGROUND,
        });
    }

    // —— 底部参与者盒（官方 `<rect class="actor actor-bottom">`，位于生命线终点）——
    for n in &lifelines {
        let half_w = n.size.width / 2.0;
        let bottom_y = content_bottom;
        items.push(SceneItem::Shape {
            geometry: ShapeGeometry::RoundedRect {
                at: Point::new(n.center.x - half_w, bottom_y),
                size: n.size,
                radius: theme::sequence::ACTOR_RADIUS,
            },
            fill: Some(Fill::Solid(theme::sequence::ACTOR_FILL)),
            stroke: Some(Stroke {
                color: theme::sequence::ACTOR_STROKE,
                width: 1.0,
                line_cap: LineCap::Butt,
                line_join: LineJoin::Miter,
                dash_array: Vec::new(),
                dash_offset: 0.0,
                miter_limit: 4.0,
            }),
            name: None,
            z: theme::Z_BACKGROUND,
        });
        if let Some(label) = &n.label {
            let mut ts = theme::text_style(
                theme::sequence::ACTOR_TEXT,
                theme::FONT_SIZE,
                TextAlign::Center,
                TextBaseline::Middle,
            );
            let spans = vec![RichSpan::new(label.text.clone(), ts.clone())];
            let position = place_text(
                &label.layout,
                &mut ts,
                Point::new(n.center.x, bottom_y + n.size.height / 2.0),
                HAnchor::Center,
                VAnchor::InkMiddle,
            );
            items.push(SceneItem::Label {
                text: spans,
                position,
                style: ts,
                z: theme::Z_SERIES,
            });
        }
    }

    // —— 激活条（`A->>+B` / `A-->>-B`）：官方 `<rect fill="#EDF2AE" stroke="#666" width="10"/>` ——
    for a in &gg.activations {
        let y0 = a.y0.min(a.y1);
        let y1 = a.y0.max(a.y1);
        if (y1 - y0).abs() < 1.0 {
            continue;
        }
        items.push(SceneItem::Shape {
            geometry: ShapeGeometry::Rect {
                at: Point::new(a.x - theme::sequence::ACTIVATION_WIDTH / 2.0, y0),
                size: Size::new(theme::sequence::ACTIVATION_WIDTH, y1 - y0),
            },
            fill: Some(Fill::Solid(theme::sequence::ACTIVATION_FILL)),
            stroke: Some(Stroke {
                color: theme::sequence::ACTIVATION_STROKE,
                width: 1.0,
                line_cap: LineCap::Butt,
                line_join: LineJoin::Miter,
                dash_array: Vec::new(),
                dash_offset: 0.0,
                miter_limit: 4.0,
            }),
            name: None,
            z: theme::Z_BACKGROUND,
        });
    }

    // —— 消息边：水平线 + 箭头 + 标签 ——
    for e in &gg.edges {
        let (color, _w) = edge_style(e.kind, e.line_kind);
        // 官方 golden：消息线 `stroke-width="2"`，虚线消息 `stroke-dasharray: 3, 3`。
        let width = theme::sequence::MESSAGE_WIDTH;
        let dash_array = match e.line_kind {
            ir::common::LineKind::Dotted => theme::sequence::MESSAGE_DASH.to_vec(),
            _ => Vec::new(),
        };
        let stroke = Stroke {
            color,
            width,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Miter,
            dash_array,
            dash_offset: 0.0,
            miter_limit: 4.0,
        };
        let ends = edge_ends(e.kind, e.arrow);
        items.push(SceneItem::Edge {
            path: e.route.clone(),
            stroke: stroke.clone(),
            ends,
            z: theme::Z_SUBGRAPH,
        });
        if let (Some(label), Some(anchor)) = (&e.label, &e.label_anchor)
            && !label.text.is_empty()
        {
            let mut ts = theme::text_style(
                theme::sequence::TEXT,
                theme::FONT_SIZE,
                TextAlign::Center,
                TextBaseline::Bottom,
            );
            let spans = vec![RichSpan::new(label.text.clone(), ts.clone())];
            let layout = &label.layout;
            let position = place_text(
                layout,
                &mut ts,
                *anchor,
                HAnchor::Center,
                VAnchor::InkBottom,
            );
            items.push(SceneItem::Label {
                text: spans,
                position,
                style: ts,
                z: theme::Z_SERIES,
            });
        }
    }

    // —— 备注盒 ——
    for n in &gg.nodes {
        let ir::common::NodeDetail::SequenceNote { text, .. } = &n.detail else {
            continue;
        };
        let half_w = n.size.width / 2.0;
        let half_h = n.size.height / 2.0;
        let rect = Rect::new(
            n.center.x - half_w,
            n.center.y - half_h,
            n.center.x + half_w,
            n.center.y + half_h,
        );
        items.push(SceneItem::Shape {
            // 官方备注框为直角矩形（`<rect ... class="note"/>` 无 rx）。
            geometry: ShapeGeometry::Rect {
                at: Point::new(rect.min_x(), rect.min_y()),
                size: n.size,
            },
            fill: Some(Fill::Solid(theme::sequence::NOTE_FILL)),
            stroke: Some(Stroke {
                color: theme::sequence::NOTE_STROKE,
                width: 1.0,
                line_cap: LineCap::Butt,
                line_join: LineJoin::Miter,
                dash_array: Vec::new(),
                dash_offset: 0.0,
                miter_limit: 4.0,
            }),
            name: None,
            z: theme::Z_BACKGROUND,
        });
        let mut ts = theme::text_style(
            theme::sequence::NOTE_TEXT,
            theme::FONT_SIZE,
            TextAlign::Center,
            TextBaseline::Middle,
        );
        let spans = vec![RichSpan::new(text.clone(), ts.clone())];
        let layout = layout_text(&spans, None);
        let position = place_text(
            &layout,
            &mut ts,
            n.center,
            HAnchor::Center,
            VAnchor::InkMiddle,
        );
        items.push(SceneItem::Label {
            text: spans,
            position,
            style: ts,
            z: theme::Z_SERIES,
        });
    }

    // —— 分组块边框 + 标签（loop / alt / opt / par） ——
    for c in &gg.containers {
        if c.kind != ir::common::ContainerKind::SequenceBlock {
            continue;
        }
        let r = c.bounds;
        // 官方 golden 计算样式：`.loopLine{stroke-width:2px;stroke-dasharray:2,2;stroke:#9370DB}`。
        let stroke = Stroke {
            color: theme::sequence::BLOCK_STROKE,
            width: 2.0,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Miter,
            dash_array: vec![2.0, 2.0],
            dash_offset: 0.0,
            miter_limit: 4.0,
        };
        items.push(SceneItem::Shape {
            geometry: ShapeGeometry::RoundedRect {
                at: Point::new(r.min_x(), r.min_y()),
                size: Size::new(r.width(), r.height()),
                radius: theme::NODE_RADIUS,
            },
            fill: None,
            stroke: Some(stroke),
            name: None,
            z: -1,
        });
        if let Some(label) = &c.title {
            // 官方把标签拆成两段文本：`loop` + `[Each item]`（并列排布，非合并为
            // `loop [Each item]`），且关键字置于左上角的 labelBox 小tab内
            // （golden：`<polygon points="64,75 114,75 114,88 105.6,95 64,95"
            // class="labelBox"/>`，fill #ECECFF / stroke #9370DB，右下角斜切）。
            let (head, tail) = split_block_label(label);
            let head_ts = theme::text_style(
                theme::sequence::BLOCK_TEXT,
                theme::FONT_SIZE,
                TextAlign::Left,
                TextBaseline::Alphabetic,
            );
            let head_layout = layout_text(&[RichSpan::new(head.clone(), head_ts.clone())], None);
            // tab 宽 = 关键字文本宽 + 左右各 10（官方 "loop" ≈30 宽 → tab 50）。
            let tab_w = (head_layout.width + 20.0).max(40.0);
            let tab_x = r.min_x();
            let tab_y = r.min_y();
            let tab_h = 20.0;
            let chamfer_x = 8.4;
            let chamfer_y = 7.0;
            items.push(SceneItem::Shape {
                geometry: ShapeGeometry::Polygon {
                    points: vec![
                        Point::new(tab_x, tab_y),
                        Point::new(tab_x + tab_w, tab_y),
                        Point::new(tab_x + tab_w, tab_y + tab_h - chamfer_y),
                        Point::new(tab_x + tab_w - chamfer_x, tab_y + tab_h),
                        Point::new(tab_x, tab_y + tab_h),
                    ],
                },
                fill: Some(Fill::Solid(theme::sequence::BLOCK_FILL)),
                stroke: Some(Stroke {
                    color: theme::sequence::BLOCK_STROKE,
                    width: 1.0,
                    line_cap: LineCap::Butt,
                    line_join: LineJoin::Miter,
                    dash_array: Vec::new(),
                    dash_offset: 0.0,
                    miter_limit: 4.0,
                }),
                name: None,
                z: -1,
            });
            // 关键字文本：tab 内水平居中，基线距 tab 顶 13（官方 text y=88 = tab 顶 75 + 13）。
            let baseline_y = tab_y + 13.0;
            items.push(SceneItem::Label {
                text: vec![RichSpan::new(head, head_ts.clone())],
                position: Point::new(tab_x + tab_w / 2.0, baseline_y),
                style: head_ts.clone(),
                z: theme::Z_BACKGROUND,
            });
            // 方括号描述段：紧随 tab 右侧（官方为独立 loopText 文本）。
            if let Some(tail) = tail {
                items.push(SceneItem::Label {
                    text: vec![RichSpan::new(tail, head_ts.clone())],
                    position: Point::new(tab_x + tab_w + 6.0, baseline_y),
                    style: head_ts,
                    z: theme::Z_BACKGROUND,
                });
            }
        }
    }

    // —— 分支分隔线（alt 的 else / par 的 and / critical 的 option）——
    // 与官方结构对齐：横贯块宽的虚线（loopLine + dasharray 3,3）+ 块内居中的
    // 分支标题（sectionTitle，文本已含方括号）。
    for d in &gg.sequence_dividers {
        let Some(c) = gg.containers.iter().find(|c| c.id == d.block_id) else {
            continue;
        };
        let r = c.bounds;
        let stroke = Stroke {
            color: theme::sequence::BLOCK_STROKE,
            width: 1.0,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Miter,
            dash_array: vec![3.0, 3.0],
            dash_offset: 0.0,
            miter_limit: 4.0,
        };
        let mut path = ir::geograph::RoutePath::new();
        path.push(ir::geograph::RouteSegment::Line {
            from: Point::new(r.min_x(), d.y),
            to: Point::new(r.max_x(), d.y),
        });
        items.push(SceneItem::Edge {
            path,
            stroke,
            ends: (EdgeEnds::None, EdgeEnds::None),
            z: theme::Z_BACKGROUND,
        });
        if !d.label.is_empty() {
            let mut ts = theme::text_style(
                theme::sequence::BLOCK_TEXT,
                theme::FONT_SIZE * 0.85,
                TextAlign::Center,
                TextBaseline::Middle,
            );
            let spans = vec![RichSpan::new(d.label.clone(), ts.clone())];
            let layout = layout_text(&spans, None);
            let position = place_text(
                &layout,
                &mut ts,
                Point::new((r.min_x() + r.max_x()) / 2.0, d.y + 14.0),
                HAnchor::Center,
                VAnchor::InkMiddle,
            );
            items.push(SceneItem::Label {
                text: spans,
                position,
                style: ts,
                z: theme::Z_BACKGROUND,
            });
        }
    }
}

/// 拆分分组块标签为「关键字」+「方括号描述」两段（官方两段独立文本）。
///
/// `"loop [Each item]"` → `("loop", Some("[Each item]]"))`；无方括号时返回 `("", None)`。
fn split_block_label(label: &str) -> (String, Option<String>) {
    match label.find(" [") {
        Some(i) => (label[..i].to_string(), Some(label[i + 1..].to_string())),
        None => (label.to_string(), None),
    }
}

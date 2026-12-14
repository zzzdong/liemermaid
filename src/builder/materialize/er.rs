use lievisual::geometry::{Point, Rect, Size};
use lievisual::scene::{Fill, LineCap, LineJoin, Stroke};
use lievisual::text::{RichSpan, TextAlign, TextBaseline, layout_text};

use crate::builder::ir::{
    self, SceneItem,
    geograph::GGNode,
    shape::{EdgeEnds, ShapeGeometry},
};
use crate::builder::structured::{ATTR_LINE_H, ENTITY_PAD, ER_ATTR_GAP, entity_header_h};
use crate::builder::theme;

use super::{HAnchor, VAnchor, line_metrics, place_text};

/// 绘制 ER 实体框（两栏：header + attrs）。
pub(super) fn emit_entity_box(items: &mut Vec<SceneItem>, n: &GGNode) {
    let half_w = n.size.width / 2.0;
    let half_h = n.size.height / 2.0;
    let rect = Rect::new(
        n.center.x - half_w,
        n.center.y - half_h,
        n.center.x + half_w,
        n.center.y + half_h,
    );
    let stroke = Stroke {
        color: theme::er::STROKE,
        width: 1.0,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        dash_array: Vec::new(),
        dash_offset: 0.0,
        miter_limit: 4.0,
    };

    let ir::common::NodeDetail::Entity { attrs } = &n.detail else {
        return;
    };
    let header_h = entity_header_h(n.label.as_ref().map(|l| l.layout.height).unwrap_or(20.0));

    items.push(SceneItem::Shape {
        geometry: ShapeGeometry::Rect {
            at: Point::new(rect.min_x(), rect.min_y()),
            size: n.size,
        },
        fill: Some(Fill::Solid(theme::er::FILL)),
        stroke: Some(stroke.clone()),
        name: None,
        z: theme::Z_BACKGROUND,
    });
    // header 仅作填充块（不带描边），左右/上边描边由外层实体框负责，
    // 底边横线由下方独立分隔线绘制，避免 header 框底边与分隔线重叠导致
    // "看不到 field 分隔线"。
    items.push(SceneItem::Shape {
        geometry: ShapeGeometry::Rect {
            at: Point::new(rect.min_x(), rect.min_y()),
            size: Size::new(n.size.width, header_h),
        },
        fill: Some(Fill::Solid(theme::er::HEADER_FILL)),
        stroke: None,
        name: None,
        z: theme::Z_SUBGRAPH,
    });

    // 实体名（header 居中）。
    if let Some(label) = &n.label {
        let mut ts = theme::text_style(
            theme::er::TEXT,
            theme::FONT_SIZE,
            TextAlign::Center,
            TextBaseline::Middle,
        );
        let spans = label.spans.clone();
        let position = place_text(
            &label.layout,
            &mut ts,
            Point::new(n.center.x, rect.min_y() + header_h / 2.0),
            HAnchor::Center,
            VAnchor::InkMiddle,
        );
        items.push(SceneItem::Label {
            text: spans,
            position,
            style: ts,
            z: theme::Z_LABEL,
        });
    }

    // 属性分 type / name / constraint 三列（16px，与官方 ER 属性字号一致）。
    // ER 属性行使用基线对齐（方案一）：style 的 baseline 设为 Alphabetic，
    // position.y 即文字基线 y，渲染端 dominant-baseline="alphabetic" 直接对应。
    let attr_ts = theme::text_style(
        theme::er::TEXT,
        theme::FONT_SIZE,
        TextAlign::Left,
        TextBaseline::Alphabetic,
    );
    let mut type_max = 0.0f64;
    let mut name_max = 0.0f64;
    let mut constraint_max = 0.0f64;
    for a in attrs {
        let tl = layout_text(&[RichSpan::new(a.type_.clone(), attr_ts.clone())], None);
        let nl = layout_text(&[RichSpan::new(a.name.clone(), attr_ts.clone())], None);
        type_max = type_max.max(tl.width);
        name_max = name_max.max(nl.width);
        if let Some(c) = &a.constraint {
            let cl = layout_text(&[RichSpan::new(c.clone(), attr_ts.clone())], None);
            constraint_max = constraint_max.max(cl.width);
        }
    }
    let type_x = rect.min_x() + ENTITY_PAD;
    let name_x = type_x + type_max + ER_ATTR_GAP;
    let constraint_x = if constraint_max > 0.0 {
        name_x + name_max + ER_ATTR_GAP
    } else {
        name_x
    };

    // 分栏线（官方 golden：header 与属性区之间的横线 + 各列之间的竖线，
    // 均为 `fill-rule="evenodd"` 的细分隔线）。
    let header_line_y = rect.min_y() + header_h;
    let divider_stroke = Stroke {
        color: theme::er::STROKE,
        width: 1.0,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        dash_array: Vec::new(),
        dash_offset: 0.0,
        miter_limit: 4.0,
    };

    // 各列之间的竖线（从 header 底延伸到底边），仅在有属性时绘制。z=3，
    // 使其位于所有行底横线之上，保持视觉上连续贯穿。
    if !attrs.is_empty() {
        let div1_x = name_x - ER_ATTR_GAP / 2.0;
        items.push(SceneItem::Edge {
            path: ir::geograph::line_route(&[
                Point::new(div1_x, header_line_y),
                Point::new(div1_x, rect.max_y()),
            ]),
            stroke: divider_stroke.clone(),
            ends: (EdgeEnds::None, EdgeEnds::None),
            z: theme::Z_LABEL,
        });
        if constraint_max > 0.0 {
            let div2_x = constraint_x - ER_ATTR_GAP / 2.0;
            items.push(SceneItem::Edge {
                path: ir::geograph::line_route(&[
                    Point::new(div2_x, header_line_y),
                    Point::new(div2_x, rect.max_y()),
                ]),
                stroke: divider_stroke.clone(),
                ends: (EdgeEnds::None, EdgeEnds::None),
                z: theme::Z_LABEL,
            });
        }
    }
    // header 底部横线（横跨整宽）。z=3，与竖线同层；先画横线再画竖线，
    // 交点处竖线覆盖横线，符合官方效果。
    items.push(SceneItem::Edge {
        path: ir::geograph::line_route(&[
            Point::new(rect.min_x(), header_line_y),
            Point::new(rect.max_x(), header_line_y),
        ]),
        stroke: divider_stroke.clone(),
        ends: (EdgeEnds::None, EdgeEnds::None),
        z: theme::Z_LABEL,
    });

    // attribute 行：斑马纹背景 + 每行底部横线 + 文字
    let mut line_y = rect.min_y() + header_h + 6.0;
    for (i, a) in attrs.iter().enumerate() {
        let row_top = line_y - 6.0;
        let row_bottom = row_top + ATTR_LINE_H;

        // 斑马纹行背景（整行宽度）：第 1/3/5 行白色，第 2/4/6 行淡紫。
        let row_fill = if i % 2 == 0 {
            theme::er::ATTR_ROW_LIGHT
        } else {
            theme::er::ATTR_ROW_DARK
        };
        items.push(SceneItem::Shape {
            geometry: ShapeGeometry::Rect {
                at: Point::new(rect.min_x(), row_top),
                size: Size::new(rect.width(), row_bottom - row_top),
            },
            fill: Some(Fill::Solid(row_fill)),
            stroke: None,
            name: None,
            z: theme::Z_SUBGRAPH,
        });

        // 每行底部横线（横跨整宽），z=2，位于行背景之上、竖线之下。
        items.push(SceneItem::Edge {
            path: ir::geograph::line_route(&[
                Point::new(rect.min_x(), row_bottom),
                Point::new(rect.max_x(), row_bottom),
            ]),
            stroke: divider_stroke.clone(),
            ends: (EdgeEnds::None, EdgeEnds::None),
            z: theme::Z_SERIES,
        });

        // 同行多单元格：用"公共视觉中线"对齐，比各自 ink 居中更统一。
        // ink_cy_i 表示"若把排版盒左上角放在 y=0，该列文本的 ink 视觉中心 y"。
        // 取两列 ink_cy 的平均值为 common_cy，再把每个单元格的 ink 中心都对齐到
        // 方案一：公共行框 + 基线对齐（符合传统排版）。
        // 取同行各列各自的 ascent/descent 最大值拼成公共行框 common_height，
        // 在单元格内垂直居中该虚拟行框，基线落在 virtual_top + max_ascent。
        // 这样整行所有文本严格基线对齐、且整体在行内居中。
        let type_spans = vec![RichSpan::new(a.type_.clone(), attr_ts.clone())];
        let name_spans = vec![RichSpan::new(a.name.clone(), attr_ts.clone())];
        let type_layout = layout_text(&type_spans, None);
        let name_layout = layout_text(&name_spans, None);
        let constraint_layout = a
            .constraint
            .as_ref()
            .map(|c| layout_text(&[RichSpan::new(c.clone(), attr_ts.clone())], None));
        let max_ascent = [
            &type_layout,
            &name_layout,
            constraint_layout.as_ref().unwrap_or(&type_layout),
        ]
        .iter()
        .map(|l| line_metrics(l).ascent() as f64)
        .fold(0.0, f64::max);
        let max_descent = [
            &type_layout,
            &name_layout,
            constraint_layout.as_ref().unwrap_or(&type_layout),
        ]
        .iter()
        .map(|l| line_metrics(l).descent() as f64)
        .fold(0.0, f64::max);
        let common_height = max_ascent + max_descent;
        // 虚拟行框顶部 = 单元格垂直居中 common_height；基线 = 顶部 + max_ascent。
        let baseline_y = row_top + (ATTR_LINE_H - common_height) / 2.0 + max_ascent;

        let type_ts = attr_ts.clone();
        let name_ts = attr_ts.clone();
        items.push(SceneItem::Label {
            text: type_spans,
            position: Point::new(type_x, baseline_y),
            style: type_ts,
            z: theme::Z_LABEL,
        });
        items.push(SceneItem::Label {
            text: name_spans,
            position: Point::new(name_x, baseline_y),
            style: name_ts,
            z: theme::Z_LABEL,
        });
        if let Some(c) = &a.constraint {
            let constraint_ts = attr_ts.clone();
            let constraint_spans = vec![RichSpan::new(c.clone(), constraint_ts.clone())];
            items.push(SceneItem::Label {
                text: constraint_spans,
                position: Point::new(constraint_x, baseline_y),
                style: constraint_ts,
                z: theme::Z_LABEL,
            });
        }

        line_y += ATTR_LINE_H;
    }
}

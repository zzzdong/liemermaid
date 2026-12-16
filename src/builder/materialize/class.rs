use lievisual::geometry::{Point, Rect, Size};
use lievisual::scene::{Fill, LineCap, LineJoin, Stroke};
use lievisual::text::{FontWeight, RichSpan, TextAlign, TextBaseline, layout_text};

use crate::builder::ir::{self, SceneItem, geograph::GGNode, shape::ShapeGeometry};
use crate::builder::structured::{
    ATTR_LINE_H, CLASS_PAD, SMALL_FONT, class_header_h, class_section_h,
};
use crate::builder::theme;

use super::{HAnchor, VAnchor, place_text};

/// class 主题描边（官方 1px）。
fn class_stroke() -> Stroke {
    Stroke {
        color: theme::class::STROKE,
        width: 1.0,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        dash_array: Vec::new(),
        dash_offset: 0.0,
        miter_limit: 4.0,
    }
}

/// 绘制 UML 类框（三栏：header + attrs + methods）。
pub(super) fn emit_class_box(items: &mut Vec<SceneItem>, n: &GGNode) {
    let half_w = n.size.width / 2.0;
    let half_h = n.size.height / 2.0;
    let rect = Rect::new(
        n.center.x - half_w,
        n.center.y - half_h,
        n.center.x + half_w,
        n.center.y + half_h,
    );
    let stroke = class_stroke();

    let ir::common::NodeDetail::Class {
        annotation,
        attrs,
        methods,
    } = &n.detail
    else {
        return;
    };
    let header_layout_h = n.label.as_ref().map(|l| l.layout.height).unwrap_or(20.0);
    // 注解行高与 header 高度由 [`crate::builder::structured`] 统一计算
    // （与 measure 阶段同源），此处不再自算，避免两处公式漂移。
    let ann_h = annotation.as_ref().map(|a| {
        let ts = theme::text_style(
            theme::class::TEXT,
            SMALL_FONT,
            TextAlign::Left,
            TextBaseline::Top,
        );
        layout_text(&[RichSpan::new(format!("«{}»", a), ts)], None).height
    });
    let header_h = class_header_h(header_layout_h, ann_h);
    let attr_h = class_section_h(attrs.len());

    // 整体背景（body 色） + header 背景（HEADER_FILL）。
    items.push(SceneItem::Shape {
        geometry: ShapeGeometry::Rect {
            at: Point::new(rect.min_x(), rect.min_y()),
            size: n.size,
        },
        fill: Some(Fill::Solid(theme::class::FILL)),
        stroke: Some(stroke.clone()),
        name: None,
        z: theme::Z_BACKGROUND,
    });
    items.push(SceneItem::Shape {
        geometry: ShapeGeometry::Rect {
            at: Point::new(rect.min_x(), rect.min_y()),
            size: Size::new(n.size.width, header_h),
        },
        fill: Some(Fill::Solid(theme::class::HEADER_FILL)),
        stroke: Some(stroke.clone()),
        name: None,
        z: theme::Z_SUBGRAPH,
    });

    // 注解（header 顶部）。
    if let Some(ann) = annotation {
        let mut ts = theme::text_style(
            theme::class::TEXT,
            SMALL_FONT,
            TextAlign::Center,
            TextBaseline::Middle,
        );
        let spans = vec![RichSpan::new(format!("«{}»", ann), ts.clone())];
        let layout = layout_text(&spans, None);
        let position = place_text(
            &layout,
            &mut ts,
            Point::new(n.center.x, rect.min_y() + 9.0),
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
    // 类名（header 居中，官方 10px + 加粗）。
    if let Some(label) = &n.label {
        let name_y = rect.min_y() + header_h / 2.0 + if annotation.is_some() { 6.0 } else { 0.0 };
        let mut ts = theme::text_style(
            theme::class::TEXT,
            SMALL_FONT,
            TextAlign::Center,
            TextBaseline::Middle,
        )
        .with_weight(FontWeight::Bold);
        // 类名加粗由 ts 决定；measure 的 spans 是默认字重，复用会抵消主题样式。
        let spans = vec![RichSpan::new(label.text.clone(), ts.clone())];
        let layout = layout_text(&spans, None);
        let position = place_text(
            &layout,
            &mut ts,
            Point::new(n.center.x, name_y),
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

    // 两条分隔线：名称栏底部 + 成员栏底部（官方恒画，即使成员/方法为空）。
    for dy in [rect.min_y() + header_h, rect.min_y() + header_h + attr_h] {
        items.push(SceneItem::Shape {
            geometry: ShapeGeometry::Rect {
                at: Point::new(rect.min_x(), dy),
                size: Size::new(n.size.width, 1.0),
            },
            fill: Some(Fill::Solid(theme::class::SEPARATOR)),
            stroke: None,
            name: None,
            z: theme::Z_SUBGRAPH,
        });
    }

    // attrs 行（左对齐；垂直居中于行高 ATTR_LINE_H，而非把行顶当排版盒顶）。
    let mut line_y = rect.min_y() + header_h + 4.0;
    for a in attrs {
        let mut ts = theme::text_style(
            theme::class::TEXT,
            SMALL_FONT,
            TextAlign::Left,
            TextBaseline::Top,
        );
        let spans = vec![RichSpan::new(a.clone(), ts.clone())];
        let layout = layout_text(&spans, None);
        let position = place_text(
            &layout,
            &mut ts,
            Point::new(rect.min_x() + CLASS_PAD, line_y + ATTR_LINE_H / 2.0),
            HAnchor::Left,
            VAnchor::InkMiddle,
        );
        items.push(SceneItem::Label {
            text: spans,
            position,
            style: ts,
            z: theme::Z_SERIES,
        });
        line_y += ATTR_LINE_H;
    }

    // methods 行（左对齐，从成员栏分隔线下方开始）。
    line_y = rect.min_y() + header_h + attr_h + 4.0;
    for m in methods {
        let mut ts = theme::text_style(
            theme::class::TEXT,
            SMALL_FONT,
            TextAlign::Left,
            TextBaseline::Top,
        );
        let spans = vec![RichSpan::new(m.clone(), ts.clone())];
        let layout = layout_text(&spans, None);
        let position = place_text(
            &layout,
            &mut ts,
            Point::new(rect.min_x() + CLASS_PAD, line_y + ATTR_LINE_H / 2.0),
            HAnchor::Left,
            VAnchor::InkMiddle,
        );
        items.push(SceneItem::Label {
            text: spans,
            position,
            style: ts,
            z: theme::Z_SERIES,
        });
        line_y += ATTR_LINE_H;
    }
}

use lievisual::geometry::{Color, Point, Size};
use lievisual::scene::{Fill, LineCap, LineJoin, Stroke};
use lievisual::text::{RichSpan, TextAlign, TextBaseline, layout_text};

use crate::builder::ir::{self, SceneItem, geograph::Geograph, shape::ShapeGeometry};
use crate::builder::theme;

use super::{HAnchor, VAnchor, place_text};

/// 绘制 pie 图表（Radial 家族）：扇区（从 12 点方向顺时针）+ 百分比标签 + 标题。
///
/// 所有扇区共享圆心（原点），半径固定；fit_to_canvas 负责整体居中缩放。
pub(super) fn emit_pie(items: &mut Vec<SceneItem>, gg: &Geograph) {
    let mut data: Vec<(String, f64)> = Vec::new();
    for n in &gg.nodes {
        if let ir::common::NodeDetail::PieSlice { label, value } = &n.detail {
            data.push((label.clone(), *value));
        }
    }
    if data.is_empty() {
        return;
    }
    let total: f64 = data.iter().map(|(_, v)| v).sum();
    if total <= 0.0 {
        return;
    }
    let center = Point::new(0.0, 0.0);
    let radius = theme::pie::RADIUS;

    // 标题（官方：`<text x="0" y="-200" class="pieTitleText">`，圆心正上方）。
    // 官方 `.pieTitleText` 用默认字母基线（`position.y` 即基线），故用 Alphabetic；
    // 若用 Top，渲染时基线会被下移一个 ascent，标题更靠近圆心而压到饼图。
    if let Some(title) = &gg.title
        && !title.is_empty()
    {
        let mut ts = theme::text_style(
            Color::BLACK,
            theme::pie::TITLE_FONT,
            TextAlign::Center,
            TextBaseline::Alphabetic,
        );
        let spans = vec![RichSpan::new(title.clone(), ts.clone())];
        let layout = layout_text(&spans, None);
        let position = place_text(
            &layout,
            &mut ts,
            Point::new(center.x, center.y - theme::pie::TITLE_DY),
            HAnchor::Center,
            VAnchor::Baseline,
        );
        items.push(SceneItem::Label {
            text: spans,
            position,
            style: ts,
            z: theme::Z_TITLE,
        });
    }

    // 外圈（官方 `<circle r="186" class="pieOuterCircle"/>`：黑描边、无填充）。
    items.push(SceneItem::Shape {
        geometry: ShapeGeometry::Ellipse {
            center,
            rx: theme::pie::OUTER_RADIUS,
            ry: theme::pie::OUTER_RADIUS,
        },
        fill: None,
        stroke: Some(Stroke {
            color: theme::pie::OUTER_STROKE,
            width: theme::pie::OUTER_STROKE_WIDTH,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Miter,
            dash_array: Vec::new(),
            dash_offset: 0.0,
            miter_limit: 4.0,
        }),
        name: None,
        z: theme::Z_SUBGRAPH,
    });

    // 扇区分隔线：官方 `.pieCircle{stroke:black;stroke-width:2px}`（黑描边勾出
    // 每个扇区的两条半径边与外弧，切分情况一目了然）。
    let slice_stroke = Stroke {
        color: theme::pie::SLICE_STROKE,
        width: theme::pie::SLICE_STROKE_WIDTH,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        dash_array: Vec::new(),
        dash_offset: 0.0,
        miter_limit: 4.0,
    };
    let slice_ts = theme::text_style(
        Color::BLACK,
        theme::pie::LABEL_FONT,
        TextAlign::Center,
        TextBaseline::Middle,
    );

    // 各扇区：从 12 点钟方向（-π/2）顺时针推进。
    let mut start = -std::f64::consts::FRAC_PI_2;
    for (idx, (_label, value)) in data.iter().enumerate() {
        let sweep = 2.0 * std::f64::consts::PI * value / total;
        let color = theme::pie::COLORS[idx % theme::pie::COLORS.len()];
        // ShapeGeometry::Pie 的第 4 字段即 sweep 角（paint 直传 Element::pie）。
        items.push(SceneItem::Shape {
            geometry: ShapeGeometry::Pie {
                center,
                radius,
                start_angle: start,
                sweep_angle: sweep,
            },
            fill: Some(Fill::Solid(color)),
            stroke: Some(slice_stroke.clone()),
            name: None,
            z: theme::Z_BACKGROUND,
        });

        // 扇区标签：官方只放**百分比**（`40%`），名称交给右侧图例。
        let mid = start + sweep / 2.0;
        let lr = radius * theme::pie::LABEL_RADIUS_RATIO;
        let lp = Point::new(center.x + lr * mid.cos(), center.y + lr * mid.sin());
        let pct = format!("{}%", (value / total * 100.0).round() as i64);
        let mut pct_ts = slice_ts.clone();
        let spans = vec![RichSpan::new(pct, pct_ts.clone())];
        let layout = layout_text(&spans, None);
        let position = place_text(
            &layout,
            &mut pct_ts,
            lp,
            HAnchor::Center,
            VAnchor::InkMiddle,
        );
        items.push(SceneItem::Label {
            text: spans,
            position,
            style: pct_ts,
            z: theme::Z_SERIES,
        });

        start += sweep;
    }

    // 图例（官方 `<g class="legend" transform="translate(216, y)">`：色块 + 名称，
    // 竖直居中排布；`showData` 时名称后附 `[数值]`）。
    let n = data.len() as f64;
    let legend_x = center.x + radius + theme::pie::LEGEND_DX;
    let legend_top = center.y - (n - 1.0) / 2.0 * theme::pie::LEGEND_ROW_H;
    let legend_ts = theme::text_style(
        Color::BLACK,
        theme::pie::LABEL_FONT,
        TextAlign::Left,
        TextBaseline::Middle,
    );
    for (idx, (label, value)) in data.iter().enumerate() {
        let color = theme::pie::COLORS[idx % theme::pie::COLORS.len()];
        let row_y = legend_top + idx as f64 * theme::pie::LEGEND_ROW_H;
        let swatch_top = row_y - theme::pie::LEGEND_SWATCH / 2.0;
        items.push(SceneItem::Shape {
            geometry: ShapeGeometry::Rect {
                at: Point::new(legend_x, swatch_top),
                size: Size::new(theme::pie::LEGEND_SWATCH, theme::pie::LEGEND_SWATCH),
            },
            fill: Some(Fill::Solid(color)),
            stroke: Some(Stroke {
                color,
                width: 1.0,
                line_cap: LineCap::Butt,
                line_join: LineJoin::Miter,
                dash_array: Vec::new(),
                dash_offset: 0.0,
                miter_limit: 4.0,
            }),
            name: None,
            z: theme::Z_SUBGRAPH,
        });
        let text = if gg.show_data {
            // 直接格式化 f64：Rust 的 Display 已给出最短十进制表示
            // （30.5 → "30.5"、30.0 → "30"），cast 成 i64 会静默截断小数。
            format!("{} [{}]", label, value)
        } else {
            label.clone()
        };
        let mut ts = legend_ts.clone();
        let spans = vec![RichSpan::new(text, ts.clone())];
        let layout = layout_text(&spans, None);
        let position = place_text(
            &layout,
            &mut ts,
            Point::new(legend_x + theme::pie::LEGEND_TEXT_DX, row_y),
            HAnchor::Left,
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

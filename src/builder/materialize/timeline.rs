use lievisual::geometry::{Color, Point};
use lievisual::scene::{Fill, LineCap, LineJoin, Stroke};
use lievisual::text::{RichSpan, TextAlign, TextBaseline, layout_text};

use crate::builder::ir::{
    self, SceneItem,
    geograph::{GGNode, Geograph},
    shape::{EdgeEnds, ShapeGeometry},
};
use crate::builder::theme;

use super::{HAnchor, VAnchor, place_text};

/// 绘制 timeline 图表（Linear 家族）：标题 + 时间轴 + section 块 + period 块 +
/// 事件块 + 连接虚线。
///
/// 坐标约定（由 engine 的 `linear_centers` 产生）：LR（默认）时各 section 节点中心
/// 在同一水平线（时间轴）上、x 递增；TD 时在同一垂直线（时间轴）上、y 递增。
///
/// 结构对齐官方 golden `timeline__basic`（实测）：
/// - 每列自上而下：section 块（轴上方 SECTION_DY）→ period 块（`events[0]`，
///   轴上方 PERIOD_DY）→ 主轴 → event 块（`events[1..]`，轴下方 EVENT_DY 起堆叠）；
/// - 主轴 4px 黑实线 + 末端箭头，**轴上无圆点**；
/// - 每列一条 2px 黑虚线（dash 5,5）从 period 块底穿过主轴延伸到末个 event 块下方；
/// - 标题 `4ex` 粗体，左对齐于主轴起点上方。
pub(super) fn emit_timeline(items: &mut Vec<SceneItem>, gg: &Geograph) {
    let sections: Vec<&GGNode> = gg
        .nodes
        .iter()
        .filter(|n| matches!(n.detail, ir::common::NodeDetail::TimelineSection { .. }))
        .collect();
    if sections.is_empty() {
        return;
    }
    use ir::common::NodeDetail;

    let axis_stroke = Stroke {
        color: theme::timeline::LINE,
        width: theme::timeline::AXIS_WIDTH,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        dash_array: Vec::new(),
        dash_offset: 0.0,
        miter_limit: 4.0,
    };

    // 主轴方向由节点分布推断：LR（水平轴）→ x 差异主导；TD（垂直轴）→ y 差异主导。
    let horizontal = if sections.len() >= 2 {
        let a = sections[0].center;
        let b = sections[1].center;
        (b.y - a.y).abs() < (b.x - a.x).abs()
    } else {
        true
    };
    let axis_c = if horizontal {
        sections[0].center.y
    } else {
        sections[0].center.x
    };
    let mut min_a = f64::INFINITY;
    let mut max_a = f64::NEG_INFINITY;
    for s in &sections {
        let c = if horizontal { s.center.x } else { s.center.y };
        min_a = min_a.min(c);
        max_a = max_a.max(c);
    }
    let span_mid = (min_a + max_a) / 2.0;
    let _ = span_mid;

    // 标题（官方 `<text x="轴起点" y="20" font-size="4ex" font-weight="bold">`）：
    // 左对齐于主轴起点，基线在 section 块顶上方 30px。
    if let Some(title) = &gg.title
        && !title.is_empty()
    {
        let mut ts = theme::text_style(
            theme::timeline::TITLE,
            theme::timeline::TITLE_SIZE,
            TextAlign::Left,
            TextBaseline::Alphabetic,
        );
        // section 块顶 = 轴 - SECTION_DY - BLOCK_H/2；官方标题基线在块顶上方 30px，
        // 4ex（64px）字号的 ink 顶约在基线上 48px 处 → ink 顶 = 块顶 - 78。
        let sec_top_off = theme::timeline::SECTION_DY + theme::timeline::BLOCK_H / 2.0 + 78.0;
        let axis_start_off = theme::timeline::BLOCK_W / 2.0 + theme::timeline::AXIS_HEAD;
        let pos = if horizontal {
            Point::new(min_a - axis_start_off, axis_c - sec_top_off)
        } else {
            Point::new(axis_c - sec_top_off, min_a - axis_start_off)
        };
        let spans = vec![RichSpan::new(title.clone(), ts.clone())];
        let layout = layout_text(&spans, None);
        let position = place_text(&layout, &mut ts, pos, HAnchor::Left, VAnchor::InkTop);
        items.push(SceneItem::Label {
            text: spans,
            position,
            style: ts,
            z: theme::Z_TITLE,
        });
    }

    // 主轴线（带末端箭头；官方轴上无圆点）。
    let arr = theme::timeline::ARROW_SIZE;
    if horizontal {
        let y = axis_c;
        let x0 = min_a - theme::timeline::BLOCK_W / 2.0 - theme::timeline::AXIS_HEAD;
        let x1 = max_a + theme::timeline::BLOCK_W / 2.0 + theme::timeline::AXIS_TAIL;
        let tip = x1 - arr * 1.5;
        items.push(SceneItem::Edge {
            path: ir::geograph::line_route(&[Point::new(x0, y), Point::new(tip, y)]),
            stroke: axis_stroke.clone(),
            ends: (EdgeEnds::None, EdgeEnds::None),
            z: theme::Z_BACKGROUND,
        });
        items.push(SceneItem::Edge {
            path: ir::geograph::line_route(&[
                Point::new(tip, y),
                Point::new(tip - arr * 0.7, y - arr * 0.5),
            ]),
            stroke: axis_stroke.clone(),
            ends: (EdgeEnds::None, EdgeEnds::None),
            z: theme::Z_BACKGROUND,
        });
        items.push(SceneItem::Edge {
            path: ir::geograph::line_route(&[
                Point::new(tip, y),
                Point::new(tip - arr * 0.7, y + arr * 0.5),
            ]),
            stroke: axis_stroke.clone(),
            ends: (EdgeEnds::None, EdgeEnds::None),
            z: theme::Z_BACKGROUND,
        });
    } else {
        let x = axis_c;
        let y0 = min_a - theme::timeline::BLOCK_W / 2.0 - theme::timeline::AXIS_HEAD;
        let y1 = max_a + theme::timeline::BLOCK_W / 2.0 + theme::timeline::AXIS_TAIL;
        let tip = y1 - arr * 1.5;
        items.push(SceneItem::Edge {
            path: ir::geograph::line_route(&[Point::new(x, y0), Point::new(x, tip)]),
            stroke: axis_stroke.clone(),
            ends: (EdgeEnds::None, EdgeEnds::None),
            z: theme::Z_BACKGROUND,
        });
        items.push(SceneItem::Edge {
            path: ir::geograph::line_route(&[
                Point::new(x, tip),
                Point::new(x - arr * 0.5, tip - arr * 0.7),
            ]),
            stroke: axis_stroke.clone(),
            ends: (EdgeEnds::None, EdgeEnds::None),
            z: theme::Z_BACKGROUND,
        });
        items.push(SceneItem::Edge {
            path: ir::geograph::line_route(&[
                Point::new(x, tip),
                Point::new(x + arr * 0.5, tip - arr * 0.7),
            ]),
            stroke: axis_stroke.clone(),
            ends: (EdgeEnds::None, EdgeEnds::None),
            z: theme::Z_BACKGROUND,
        });
    }

    // 每个 section 列：section 块 + period 块（轴上方）+ event 块（轴下方）+ 连接虚线。
    for (idx, s) in sections.iter().enumerate() {
        let color = theme::timeline::block_color(idx);
        let text_color = theme::timeline::block_text_color(idx);
        let (cx, cy) = if horizontal {
            (s.center.x, axis_c)
        } else {
            (axis_c, s.center.y)
        };
        let NodeDetail::TimelineSection { events } = &s.detail else {
            continue;
        };
        let label_text = s.label.as_ref().map(|l| l.text.clone()).unwrap_or_default();

        // section 块（轴上方）。
        let sec_center = if horizontal {
            Point::new(cx, cy - theme::timeline::SECTION_DY)
        } else {
            Point::new(cx - theme::timeline::SECTION_DY, cy)
        };
        emit_timeline_block(
            items,
            sec_center,
            color,
            text_color,
            idx,
            &label_text,
            theme::timeline::BLOCK_H,
        );

        // period 块（events[0]，轴上方近轴处）。
        let mut last_block_bottom = if horizontal {
            sec_center.y
        } else {
            sec_center.x
        };
        if let Some(period) = events.first() {
            let per_center = if horizontal {
                Point::new(cx, cy - theme::timeline::PERIOD_DY)
            } else {
                Point::new(cx - theme::timeline::PERIOD_DY, cy)
            };
            emit_timeline_block(
                items,
                per_center,
                color,
                text_color,
                idx,
                period,
                theme::timeline::BLOCK_H,
            );
            last_block_bottom = if horizontal {
                per_center.y
            } else {
                per_center.x
            };
        }

        // event 块（events[1..]，轴下方垂直堆叠）。
        let mut last_event_bottom: Option<f64> = None;
        for (j, ev) in events.iter().skip(1).enumerate() {
            let off = theme::timeline::EVENT_DY
                + j as f64 * (theme::timeline::EVENT_H + theme::timeline::EVENT_GAP);
            let ev_center = if horizontal {
                Point::new(cx, cy + off)
            } else {
                Point::new(cx + off, cy)
            };
            emit_timeline_block(
                items,
                ev_center,
                color,
                text_color,
                idx,
                ev,
                theme::timeline::EVENT_H,
            );
            last_event_bottom = Some(if horizontal { ev_center.y } else { ev_center.x });
        }

        // 连接虚线：period 块底 → 末个 event 块底 + TAIL（穿过主轴），带箭头。
        if let Some(ev_bottom) = last_event_bottom {
            let (from, to) = if horizontal {
                (
                    Point::new(cx, last_block_bottom + theme::timeline::BLOCK_H / 2.0),
                    Point::new(
                        cx,
                        ev_bottom
                            + theme::timeline::EVENT_H / 2.0
                            + theme::timeline::CONNECTOR_TAIL,
                    ),
                )
            } else {
                (
                    Point::new(last_block_bottom + theme::timeline::BLOCK_H / 2.0, cy),
                    Point::new(
                        ev_bottom
                            + theme::timeline::EVENT_H / 2.0
                            + theme::timeline::CONNECTOR_TAIL,
                        cy,
                    ),
                )
            };
            let stroke = Stroke {
                color: theme::timeline::LINE,
                width: theme::timeline::CONNECTOR_W,
                line_cap: LineCap::Butt,
                line_join: LineJoin::Miter,
                dash_array: vec![5.0, 5.0],
                dash_offset: 0.0,
                miter_limit: 4.0,
            };
            items.push(SceneItem::Edge {
                path: ir::geograph::line_route(&[from, to]),
                stroke,
                // 官方连接线箭头在**末端**（marker-end，位于 event 块下方）。
                ends: (EdgeEnds::None, EdgeEnds::Arrow),
                z: theme::Z_GRID,
            });
        }
    }
}

/// 画一个 timeline 任务块（section / period / event）：**顶角圆**、底角直角的彩色
/// 矩形 + 底部 3px 互补色线 + 居中文本。
///
/// 官方块路径 `M0 65.8 v-55.8 q0,-5,5,-5 h180 q5,0,5,5 v65.8 H0 Z` 仅上角倒圆；
/// paint 层会把 Path 拍平为多边形，故此处直接用采样圆弧构造多边形。
fn emit_timeline_block(
    items: &mut Vec<SceneItem>,
    center: Point,
    color: Color,
    text_color: Color,
    idx: usize,
    text: &str,
    height: f64,
) {
    let w = theme::timeline::BLOCK_W;
    let at = Point::new(center.x - w / 2.0, center.y - height / 2.0);
    // 顶角圆（r=5）的采样多边形：左下 → 左上 → 顶左弧 → 顶右弧 → 右下 → 回闭。
    // 弧心分别在 (at.x+r, at.y+r) 与 (at.x+w-r, at.y+r)：
    // 左弧角度 180°→270°（从左侧壁转到顶壁），右弧 270°→360°。
    let r = theme::timeline::BLOCK_RX.min(height / 2.0).min(w / 2.0);
    let steps = 4;
    let mut pts = vec![Point::new(at.x, at.y + height)];
    for i in 0..=steps {
        let t = std::f64::consts::PI * (1.0 + i as f64 / steps as f64); // 180° → 270°
        pts.push(Point::new(at.x + r + r * t.cos(), at.y + r + r * t.sin()));
    }
    for i in 0..=steps {
        let t = std::f64::consts::PI * (1.5 + i as f64 / steps as f64); // 270° → 360°
        pts.push(Point::new(
            at.x + w - r + r * t.cos(),
            at.y + r + r * t.sin(),
        ));
    }
    pts.push(Point::new(at.x + w, at.y + height));
    pts.push(Point::new(at.x, at.y + height));
    items.push(SceneItem::Shape {
        geometry: ShapeGeometry::Polygon { points: pts },
        fill: Some(Fill::Solid(color)),
        stroke: None,
        name: None,
        z: theme::Z_SERIES,
    });
    // 块底线（官方 `.section-N line{stroke-width:3}`，互补色提亮）。
    items.push(SceneItem::Edge {
        path: ir::geograph::line_route(&[
            Point::new(at.x, at.y + height),
            Point::new(at.x + w, at.y + height),
        ]),
        stroke: Stroke {
            color: theme::timeline::block_line_color(idx),
            width: theme::timeline::BLOCK_LINE_W,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Miter,
            dash_array: Vec::new(),
            dash_offset: 0.0,
            miter_limit: 4.0,
        },
        ends: (EdgeEnds::None, EdgeEnds::None),
        z: theme::Z_SERIES,
    });
    let mut ts = theme::text_style(
        text_color,
        theme::timeline::BLOCK_TEXT_SIZE,
        TextAlign::Center,
        TextBaseline::Middle,
    );
    let spans = vec![RichSpan::new(text.to_string(), ts.clone())];
    let layout = layout_text(&spans, None);
    let position = place_text(
        &layout,
        &mut ts,
        center,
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

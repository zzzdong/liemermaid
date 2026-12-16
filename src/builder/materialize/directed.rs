use lievisual::geometry::{Color, Point, Size};
use lievisual::scene::{Fill, LineCap, LineJoin, Stroke};
use lievisual::text::{RichSpan, TextAlign, TextBaseline, layout_text};

use crate::builder::ir::{
    self, SceneItem,
    geograph::Geograph,
    shape::{EdgeEnds, ShapeGeometry, ShapeKind},
    unigraph::EdgeKind,
};
use crate::builder::theme;

use super::{HAnchor, VAnchor, edge_ends, edge_style, place_text, text_bg_rect};
use super::{class::emit_class_box, er::emit_entity_box};

const NODE_STROKE_WIDTH: f64 = 1.0;

/// Directed / Grid 家族（flowchart、state、class、er）的通用绘制路径：
/// 子图容器 → 节点（形状 + 文本）→ 边（线型 + 端标记 + 基数 + 标签）。
pub(super) fn emit_directed(items: &mut Vec<SceneItem>, gg: &Geograph) {
    // —— 子图容器：背景 + 边框 + 标题（z 低于节点，保证节点覆盖其上）——
    // flowchart subgraph：`.cluster rect{fill:#ffffde;stroke:#aaaa33}`，标题在簇顶**居中**
    // （官方 golden `flowchart__subgraph`：label foreignObject 左缘 = 簇中心 - 文本宽/2）。
    // state 复合状态：官方双矩形 —— 外框 `.statediagram-cluster rect{fill:#ECECFF;
    // stroke:#9370DB}` + `rect.outer{rx:5}`，其下 26px 为标题行，内容区是
    // `.inner{fill:white;rx:0}` 白矩形（顶 26 / 底 4 内缩），标题居中于顶部。
    for c in &gg.containers {
        let r = c.bounds;
        let is_composite = c.kind == ir::common::ContainerKind::StateComposite;
        let (fill_color, stroke_color, title_pos) = if is_composite {
            (
                theme::flowchart::SUBGRAPH_FILL,
                theme::state::STROKE,
                Point::new(r.min_x() + r.width() / 2.0, r.min_y() + 13.0),
            )
        } else {
            (
                theme::flowchart::SUBGRAPH_FILL,
                theme::flowchart::SUBGRAPH_STROKE,
                Point::new(r.min_x() + r.width() / 2.0, r.min_y() + 12.0),
            )
        };
        let container_stroke = Stroke {
            color: stroke_color,
            width: 1.0,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Miter,
            dash_array: Vec::new(),
            dash_offset: 0.0,
            miter_limit: 4.0,
        };
        items.push(SceneItem::Shape {
            geometry: ShapeGeometry::RoundedRect {
                at: Point::new(r.min_x(), r.min_y()),
                size: Size::new(r.width(), r.height()),
                // 官方 `.statediagram-cluster rect.outer{rx:5px}`；flowchart 簇为直角。
                radius: if is_composite { 5.0 } else { 0.0 },
            },
            fill: Some(Fill::Solid(fill_color)),
            stroke: Some(container_stroke.clone()),
            name: None,
            z: -1,
        });
        if is_composite {
            // 官方 inner 白矩形：标题行（26px）之下、底边上缩 4px 的内容区。
            let inner_top = r.min_y() + 26.0;
            let inner_h = (r.max_y() - 4.0 - inner_top).max(0.0);
            if inner_h > 0.0 {
                items.push(SceneItem::Shape {
                    geometry: ShapeGeometry::Rect {
                        at: Point::new(r.min_x(), inner_top),
                        size: Size::new(r.width(), inner_h),
                    },
                    fill: Some(Fill::Solid(lievisual::geometry::Color::WHITE)),
                    stroke: None,
                    name: None,
                    z: -1,
                });
            }
        }
        if let Some(title) = &c.title
            && !title.is_empty()
        {
            let mut title_style = theme::text_style(
                theme::TEXT_COLOR,
                theme::FONT_SIZE,
                TextAlign::Center,
                TextBaseline::Middle,
            );
            let spans = vec![RichSpan::new(title.clone(), title_style.clone())];
            let layout = layout_text(&spans, None);
            let position = place_text(
                &layout,
                &mut title_style,
                title_pos,
                HAnchor::Center,
                VAnchor::InkMiddle,
            );
            items.push(SceneItem::Label {
                text: spans,
                position,
                style: title_style,
                z: theme::Z_BACKGROUND,
            });
        }
    }

    // —— 节点：形状 + 文本 ——
    // 本循环只服务 Directed / Grid 家族（其余家族已在上面提前返回）。
    for n in &gg.nodes {
        // 结构化节点（类框 / 实体框）走专用多栏绘制。
        match &n.detail {
            ir::common::NodeDetail::Class { .. } => {
                emit_class_box(items, n);
                continue;
            }
            ir::common::NodeDetail::Entity { .. } => {
                emit_entity_box(items, n);
                continue;
            }
            // 以下详情属于其他家族，在本循环不可达，仅为穷尽 match 保留。
            ir::common::NodeDetail::TimelineSection { .. }
            | ir::common::NodeDetail::SequenceNote { .. }
            | ir::common::NodeDetail::PieSlice { .. }
            | ir::common::NodeDetail::GitCommit { .. }
            | ir::common::NodeDetail::None => {}
        }
        // 节点填充/描边按形状语义取色（state 与 flowchart 同色系，此处统一用 flowchart 常量）。
        let (fill, stroke) = node_fill_stroke(n.shape);
        match n.shape {
            // 双环（EndDot / DoubleCircle）：外圈描边 + 内圈实心小圆，各占一个 Shape。
            ShapeKind::EndDot | ShapeKind::DoubleCircle => {
                let outer = Stroke {
                    color: theme::state::STROKE,
                    width: 1.5,
                    line_cap: LineCap::Butt,
                    line_join: LineJoin::Miter,
                    dash_array: Vec::new(),
                    dash_offset: 0.0,
                    miter_limit: 4.0,
                };
                items.push(SceneItem::Shape {
                    geometry: ShapeGeometry::Ellipse {
                        center: n.center,
                        rx: n.size.width / 2.0,
                        ry: n.size.height / 2.0,
                    },
                    fill: None,
                    stroke: Some(outer),
                    name: None,
                    z: theme::Z_BACKGROUND,
                });
                // 内圈实心小圆。
                let inner_r = (n.size.width / 2.0) * 0.6;
                items.push(SceneItem::Shape {
                    geometry: ShapeGeometry::Ellipse {
                        center: n.center,
                        rx: inner_r,
                        ry: inner_r,
                    },
                    fill: Some(Fill::Solid(theme::state::STROKE)),
                    stroke: None,
                    name: None,
                    z: theme::Z_BACKGROUND,
                });
            }
            _ => {
                let geometry = shape_to_geometry(n.shape, n.center, n.size);
                items.push(SceneItem::Shape {
                    geometry,
                    fill: Some(fill),
                    stroke: Some(stroke.clone()),
                    name: None,
                    z: theme::Z_BACKGROUND,
                });
                // 官方 subroutine（`[[X]]`）= 内矩形 + 左右各一条外竖线
                // （golden polygon 同时勾廓内外两个矩形，外侧各外扩 8px）。
                if n.shape == ShapeKind::Subroutine {
                    let half_w = n.size.width / 2.0;
                    let half_h = n.size.height / 2.0;
                    for sx in [-1.0, 1.0] {
                        let x = n.center.x + sx * half_w;
                        items.push(SceneItem::Edge {
                            path: ir::geograph::line_route(&[
                                Point::new(x, n.center.y - half_h),
                                Point::new(x, n.center.y + half_h),
                            ]),
                            stroke: stroke.clone(),
                            ends: (EdgeEnds::None, EdgeEnds::None),
                            z: theme::Z_BACKGROUND,
                        });
                    }
                }
            }
        }

        // 节点文本（Bar / StartDot / EndDot 无文本）。
        if let Some(label) = &n.label
            && !label.text.is_empty()
            && !matches!(n.shape, ShapeKind::Bar)
        {
            let mut style = theme::text_style(
                theme::flowchart::TEXT,
                theme::FONT_SIZE,
                TextAlign::Center,
                TextBaseline::Middle,
            );
            // 用主题样式重建 span：measure 的 spans 只用于排版测量，
            // 直接复用会让 PNG(vello，按 span.color 绘制) 与 SVG(块级样式) 不一致。
            let spans = vec![RichSpan::new(label.text.clone(), style.clone())];
            // 直接复用 measure 阶段的排版结果定位文本，避免二次 shaping。
            let position = place_text(
                &label.layout,
                &mut style,
                n.center,
                HAnchor::Center,
                VAnchor::InkMiddle,
            );
            items.push(SceneItem::Label {
                text: spans,
                position,
                style,
                z: theme::Z_SERIES,
            });
        }
    }

    // —— 边 ——
    for e in &gg.edges {
        // 线型决定颜色 / 宽度 / 虚线样式（Flow=实线，Dotted=虚线，Thick=粗线，Invisible=透明）。
        let (color, width) = edge_style(e.kind, e.line_kind);
        let dash_array = match e.line_kind {
            ir::common::LineKind::Dotted => vec![3.0, 4.0],
            _ => Vec::new(),
        };
        let color = if e.line_kind == ir::common::LineKind::Invisible {
            Color::new(0, 0, 0, 0)
        } else {
            color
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

        // ER 基数符号（source / target 端，沿「远离节点」方向排列）。
        let (cs, ct) = e.cardinality;
        if let Some(c) = cs {
            emit_cardinality(
                items,
                e.route.start(),
                e.route.first_direction(),
                c,
                &stroke,
                1,
            );
        }
        if let Some(c) = ct {
            let d = e.route.last_direction();
            emit_cardinality(items, e.route.end(), Point::new(-d.x, -d.y), c, &stroke, 1);
        }

        // class 基数文本（"1" / "*" 等），在关系线两端一侧。
        if let Some(t) = &e.cardinality_text.0 {
            emit_cardinality_text(items, e.route.start(), e.route.first_direction(), t, 2);
        }
        if let Some(t) = &e.cardinality_text.1 {
            let d = e.route.last_direction();
            emit_cardinality_text(items, e.route.end(), Point::new(-d.x, -d.y), t, 2);
        }

        // 边标签背景：按官方各图类型 `.labelBkg` 规则取色（golden 实测）——
        // flowchart `rgba(232,232,232,0.5)`、ER `rgba(248.67,255,236,0.5)`、
        // class `#ECECFF` 不透明、**state 无 labelBkg 规则 → 透明不画底**。
        let label_bg = match e.kind {
            EdgeKind::StateTransition => None,
            EdgeKind::Flow => Some(theme::flowchart::EDGE_LABEL_BG),
            EdgeKind::Generic => Some(theme::er::EDGE_LABEL_BG),
            EdgeKind::ClassExtends
            | EdgeKind::ClassComposition
            | EdgeKind::ClassAggregation
            | EdgeKind::ClassAssociation
            | EdgeKind::ClassDependency
            | EdgeKind::ClassRealization
            | EdgeKind::ClassLink
            | EdgeKind::ClassDashed => Some(theme::class::EDGE_LABEL_BG),
            _ => Some(theme::flowchart::EDGE_LABEL_BG),
        };
        // 边标签：半透明彩底 + 居中文本（锚点来自 route 中点）。
        if let (Some(label), Some(anchor)) = (&e.label, &e.label_anchor)
            && !label.text.is_empty()
        {
            let mut ts = theme::text_style(
                theme::flowchart::TEXT,
                theme::FONT_SIZE,
                TextAlign::Center,
                TextBaseline::Middle,
            );
            let spans = vec![RichSpan::new(label.text.clone(), ts.clone())];
            let layout = &label.layout;
            let position = place_text(
                layout,
                &mut ts,
                *anchor,
                HAnchor::Center,
                VAnchor::InkMiddle,
            );
            if let Some(bg_color) = label_bg {
                // 背景框纵向紧贴**墨迹**（而非含行距的排版盒），否则 24px 行高
                // 会让底色块比 12px 的字高出一大截、且文字不居中。
                let bg = text_bg_rect(layout, position, 4.0, 2.0);
                items.push(SceneItem::Shape {
                    geometry: ShapeGeometry::Rect {
                        at: Point::new(bg.min_x(), bg.min_y()),
                        size: Size::new(bg.width(), bg.height()),
                    },
                    fill: Some(Fill::Solid(bg_color)),
                    stroke: None,
                    name: Some("edge-label".to_string()),
                    z: theme::Z_SUBGRAPH,
                });
            }
            items.push(SceneItem::Label {
                text: spans,
                position,
                style: ts,
                z: theme::Z_SERIES,
            });
        }
    }
}

/// 绘制 ER 基数符号（`||` / `|o` / `}|` / `}o`）在边端点处。
/// `p` = 端点，`away` = 远离节点方向的单位向量，`card` = 基数类型。
fn emit_cardinality(
    items: &mut Vec<SceneItem>,
    p: Point,
    away: Point,
    card: ir::common::ErCardinality,
    stroke: &Stroke,
    z: i32,
) {
    use ir::common::ErCardinality::*;
    let perp = Point::new(-away.y, away.x);
    const SHORT_HALF: f64 = 4.0;
    const STEP: f64 = 6.0;
    let at = |idx: f64| Point::new(p.x + away.x * idx * STEP, p.y + away.y * idx * STEP);

    // 短线：沿 perp 方向、中心 `center`，半长 SHORT_HALF。
    let short = |items: &mut Vec<SceneItem>, center: Point| {
        let s = Point::new(
            center.x - perp.x * SHORT_HALF,
            center.y - perp.y * SHORT_HALF,
        );
        let e = Point::new(
            center.x + perp.x * SHORT_HALF,
            center.y + perp.y * SHORT_HALF,
        );
        items.push(SceneItem::Edge {
            path: ir::geograph::line_route(&[s, e]),
            stroke: stroke.clone(),
            ends: (EdgeEnds::None, EdgeEnds::None),
            z,
        });
    };
    // 空心圆：半径 3。
    let circle = |items: &mut Vec<SceneItem>, center: Point| {
        items.push(SceneItem::Shape {
            geometry: ShapeGeometry::Ellipse {
                center,
                rx: 3.0,
                ry: 3.0,
            },
            fill: None,
            stroke: Some(stroke.clone()),
            name: None,
            z,
        });
    };
    // 大括号 `}`：3 点折线（top/mid/bot），mid 沿 away 凸出。
    let brace = |items: &mut Vec<SceneItem>, center: Point| {
        let top = Point::new(center.x - perp.x * 4.0, center.y - perp.y * 4.0);
        let mid = Point::new(center.x + away.x * 3.5, center.y + away.y * 3.5);
        let bot = Point::new(center.x + perp.x * 4.0, center.y + perp.y * 4.0);
        items.push(SceneItem::Shape {
            geometry: ShapeGeometry::Polygon {
                points: vec![top, mid, bot],
            },
            fill: None,
            stroke: Some(stroke.clone()),
            name: None,
            z,
        });
    };

    match card {
        ExactlyOne => {
            short(items, at(0.0));
            short(items, at(1.0));
        }
        ZeroOrOne => {
            short(items, at(0.0));
            circle(items, at(1.0));
        }
        OneOrMany => {
            short(items, at(0.0));
            brace(items, at(1.0));
        }
        ZeroOrMany => {
            circle(items, at(0.0));
            brace(items, at(1.0));
        }
    }
}

/// 绘制 class 关系基数文本（`"1"` / `"*"` / `"many"` 等），放在关系线端点一侧。
fn emit_cardinality_text(items: &mut Vec<SceneItem>, p: Point, dir: Point, text: &str, z: i32) {
    // 沿垂直于边的方向偏移，避免压在关系线上。
    let perp = Point::new(-dir.y, dir.x);
    let pos = Point::new(p.x + perp.x * 12.0, p.y + perp.y * 12.0);
    // 用 theme::text_style 保证带官方行高，与 measure 阶段的排版盒一致。
    let mut ts = theme::text_style(
        theme::class::TEXT,
        theme::FONT_SIZE,
        TextAlign::Center,
        TextBaseline::Middle,
    );
    let spans = vec![RichSpan::new(text.to_string(), ts.clone())];
    let layout = layout_text(&spans, None);
    let position = place_text(&layout, &mut ts, pos, HAnchor::Center, VAnchor::InkMiddle);
    items.push(SceneItem::Label {
        text: spans,
        position,
        style: ts,
        z,
    });
}

/// 节点填充/描边按形状语义取色。
fn node_fill_stroke(shape: ShapeKind) -> (Fill, Stroke) {
    let default_stroke = Stroke {
        color: theme::flowchart::STROKE,
        width: NODE_STROKE_WIDTH,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        dash_array: Vec::new(),
        dash_offset: 0.0,
        miter_limit: 4.0,
    };
    match shape {
        // StartDot：实心深色圆（官方 `.node circle.state-start{fill:#333333}`）。
        ShapeKind::StartDot => (
            Fill::Solid(theme::state::SPECIAL),
            Stroke {
                width: 0.0,
                ..default_stroke
            },
        ),
        // Bar：fork/join 横条，实心深色（官方 `.node .fork-join{fill:#333333}`）。
        ShapeKind::Bar => (
            Fill::Solid(theme::state::SPECIAL),
            Stroke {
                width: 0.0,
                ..default_stroke
            },
        ),
        _ => (Fill::Solid(theme::flowchart::FILL), default_stroke),
    }
}

/// 平行四边形 / 梯形的斜移量（官方 golden 实测固定值 19.5px，不随宽度缩放）。
const PARALLELOGRAM_SKEW: f64 = 19.5;
/// subroutine 双侧竖线与内矩形的间距（官方 golden：内矩形左右各外扩 8px）。
const SUBROUTINE_BAR_GAP: f64 = 8.0;

/// 据 ShapeKind + center + size 生成抽象几何描述（paint 据此选 Element 变体）。
fn shape_to_geometry(shape: ShapeKind, center: Point, size: Size) -> ShapeGeometry {
    let half_w = size.width / 2.0;
    let half_h = size.height / 2.0;
    let tl = Point::new(center.x - half_w, center.y - half_h);
    match shape {
        ShapeKind::Rectangle | ShapeKind::Bar => ShapeGeometry::Rect { at: tl, size },
        ShapeKind::Rounded => ShapeGeometry::RoundedRect {
            at: tl,
            size,
            // 官方默认节点圆角 radius=5（theme::NODE_RADIUS）。
            radius: theme::NODE_RADIUS,
        },
        // 官方 subroutine（`[[X]]`）：内矩形（测量宽 - 16，即左右各内缩 8px），
        // 两条外竖线由节点绘制循环补画（见 emit 处的 Subroutine 分支）。
        ShapeKind::Subroutine => ShapeGeometry::Rect {
            at: Point::new(tl.x + SUBROUTINE_BAR_GAP, tl.y),
            size: Size::new(
                (size.width - 2.0 * SUBROUTINE_BAR_GAP).max(0.0),
                size.height,
            ),
        },
        ShapeKind::Stadium => ShapeGeometry::Stadium { at: tl, size },
        ShapeKind::Diamond => ShapeGeometry::Polygon {
            points: vec![
                Point::new(center.x, center.y - half_h),
                Point::new(center.x + half_w, center.y),
                Point::new(center.x, center.y + half_h),
                Point::new(center.x - half_w, center.y),
            ],
        },
        ShapeKind::Hexagon => {
            let w = half_w * 0.5;
            ShapeGeometry::Polygon {
                points: vec![
                    Point::new(center.x - w, center.y - half_h),
                    Point::new(center.x + w, center.y - half_h),
                    Point::new(center.x + half_w, center.y),
                    Point::new(center.x + w, center.y + half_h),
                    Point::new(center.x - w, center.y + half_h),
                    Point::new(center.x - half_w, center.y),
                ],
            }
        }
        ShapeKind::Circle | ShapeKind::StartDot | ShapeKind::EndDot | ShapeKind::DoubleCircle => {
            ShapeGeometry::Ellipse {
                center,
                rx: half_w,
                ry: half_h,
            }
        }
        ShapeKind::Asymmetric => {
            let skew = half_w * 0.25;
            ShapeGeometry::Polygon {
                points: vec![
                    Point::new(tl.x + skew, tl.y),
                    Point::new(tl.x + size.width, tl.y),
                    Point::new(tl.x + size.width - skew, tl.y + size.height),
                    Point::new(tl.x, tl.y + size.height),
                ],
            }
        }
        ShapeKind::Parallelogram => {
            // 官方 golden：平行四边形斜移量固定 19.5px（`H[/Parallelogram/]` 的
            // polygon points="-19.5,0 113.72,0 133.22,-39 0,-39"），且包围盒仅向
            // 单侧扩展 skew（测量宽 = 文本 + 2×17.25，绘制时整体宽 = 测量宽 + 19.5）。
            let skew = PARALLELOGRAM_SKEW;
            ShapeGeometry::Polygon {
                points: vec![
                    Point::new(tl.x - skew, tl.y),
                    Point::new(tl.x + size.width - skew, tl.y),
                    Point::new(tl.x + size.width, tl.y + size.height),
                    Point::new(tl.x, tl.y + size.height),
                ],
            }
        }
        ShapeKind::Trapezoid => {
            // 官方 golden：梯形下边单侧斜移 19.5px（`points="0,0 105.06,0 85.56,-39 -19.5,-39"`）。
            let skew = PARALLELOGRAM_SKEW;
            ShapeGeometry::Polygon {
                points: vec![
                    Point::new(tl.x, tl.y),
                    Point::new(tl.x + size.width, tl.y),
                    Point::new(tl.x + size.width - skew, tl.y + size.height),
                    Point::new(tl.x - skew, tl.y + size.height),
                ],
            }
        }
        ShapeKind::Cylinder => {
            // 官方 golden：`ry = 10.01`（总高 69.03 时占比 ≈ 0.29×半高），即上下
            // 椭圆弧各占总高约 14.5%；旧实现 half_h*0.2 弧顶偏平。
            let ry = half_h * 0.29;
            let top = center.y - half_h + ry;
            let bottom = center.y + half_h - ry;
            let mut pts = Vec::new();
            let steps = 12;
            for i in 0..=steps {
                let t = std::f64::consts::PI * (i as f64 / steps as f64);
                let x = center.x - half_w * (t.cos());
                let y = top - ry * (t.sin());
                pts.push(Point::new(x, y));
            }
            pts.push(Point::new(center.x + half_w, bottom));
            for i in 0..=steps {
                let t = std::f64::consts::PI * (i as f64 / steps as f64);
                let x = center.x + half_w * (t.cos());
                let y = bottom + ry * (t.sin());
                pts.push(Point::new(x, y));
            }
            pts.push(Point::new(center.x - half_w, top));
            ShapeGeometry::Polygon { points: pts }
        }
        ShapeKind::PieSlice => ShapeGeometry::Pie {
            center,
            radius: half_w.max(half_h),
            start_angle: 0.0,
            sweep_angle: std::f64::consts::FRAC_PI_2,
        },
    }
}

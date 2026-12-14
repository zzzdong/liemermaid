use std::collections::HashMap;

use lievisual::geometry::{Color, Point, Size};
use lievisual::scene::{Fill, LineCap, LineJoin, Stroke};
use lievisual::text::{RichSpan, TextAlign, TextBaseline, layout_text};

use crate::builder::ir::{
    self, SceneItem,
    geograph::{GGNode, Geograph},
    shape::{EdgeEnds, ShapeGeometry},
};
use crate::builder::theme;

use super::{HAnchor, VAnchor, place_text, text_bg_rect};

/// 官方 gitgraph 无显式 id 的提交标签为 `<序号>-<7位十六进制>`（每次渲染随机），
/// 此处用确定性 FNV-1a 由节点 id 派生同格式标签（渲染可复现）。
/// 例：`c0` → `0-28a41f8` 形态的 `<idx>-<7hex>`。
fn auto_commit_label(node_id: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in node_id.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    // splitmix64 收尾混合：短 id（c0/c1/...）的 FNV 前缀相近，avalanche 后
    // 低 28 位才分散得开（官方随机哈希观感）。
    h ^= h >> 30;
    h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^= h >> 31;
    let seq = node_id.trim_start_matches('c');
    format!("{seq}-{:07x}", h & 0x0fff_ffff)
}

/// 绘制 gitgraph 图表（Hierarchy 家族）：提交点 + 分支线 + 合并曲线 + 标签。
///
/// 几何由 engine `hierarchy_geometry` 产生：提交按声明序沿 x 推进、分支按容器序映射到 y 行；
/// 边（child → parent）留空路由，此处据两端节点中心画水平线（同分支）或曲线（跨分支）。
pub(super) fn emit_gitgraph(items: &mut Vec<SceneItem>, gg: &Geograph) {
    use ir::common::NodeDetail;
    use ir::geograph::RouteSegment;

    // 没有任何提交点（如空 `gitGraph`）时无事可画：此时节点坐标为空，
    // 下面的 min_x / max_x 会折叠成 ±∞，画出的路径会让栅格化器无限细分。
    if gg.nodes.is_empty() {
        return;
    }

    let node_by_id: HashMap<&str, &GGNode> = gg.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    // 分支列表（顺序 = 容器序，含 main）与行映射。
    let branches: Vec<(String, Vec<String>)> = gg
        .containers
        .iter()
        .filter(|c| c.kind == ir::common::ContainerKind::GitBranch)
        .map(|c| (c.title.clone().unwrap_or_default(), c.member_ids.clone()))
        .collect();
    let branch_row: HashMap<&str, usize> = branches
        .iter()
        .enumerate()
        .map(|(i, (n, _))| (n.as_str(), i))
        .collect();
    let branch_color = |name: &str| -> Color {
        let i = branch_row.get(name).copied().unwrap_or(0);
        theme::gitgraph::BRANCH_COLORS[i % theme::gitgraph::BRANCH_COLORS.len()]
    };
    let git_stroke = |color: Color, width: f64| Stroke {
        color,
        width,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        dash_array: Vec::new(),
        dash_offset: 0.0,
        miter_limit: 4.0,
    };
    let cr = theme::gitgraph::COMMIT_RADIUS;

    // —— 提交点（HIGHLIGHT 方框 / merge 白芯 / 普通实心）+ commit id 标签 + tag 标签 ——
    for n in &gg.nodes {
        let NodeDetail::GitCommit {
            branch,
            id,
            tag,
            commit_type,
            is_merge,
        } = &n.detail
        else {
            continue;
        };
        let color = branch_color(branch);
        let line_y = n.center.y;
        let is_highlight = commit_type.as_deref() == Some("HIGHLIGHT");
        if is_highlight {
            // HIGHLIGHT：深色外方框 + 浅色内方框（对齐官方 commit-highlight-outer / inner）。
            items.push(SceneItem::Shape {
                geometry: ShapeGeometry::Rect {
                    at: Point::new(n.center.x - 10.0, line_y - 10.0),
                    size: Size::new(20.0, 20.0),
                },
                fill: Some(Fill::Solid(theme::gitgraph::HIGHLIGHT_OUTER)),
                stroke: None,
                name: None,
                z: theme::Z_SUBGRAPH,
            });
            items.push(SceneItem::Shape {
                geometry: ShapeGeometry::Rect {
                    at: Point::new(n.center.x - 6.0, line_y - 6.0),
                    size: Size::new(12.0, 12.0),
                },
                fill: Some(Fill::Solid(theme::gitgraph::MERGE_INNER)),
                stroke: None,
                name: None,
                z: theme::Z_SUBGRAPH,
            });
        } else if *is_merge {
            // merge：分支色外圆 + 白芯（对齐官方 commit + commit-merge 双圆）。
            items.push(SceneItem::Shape {
                geometry: ShapeGeometry::Ellipse {
                    center: n.center,
                    rx: cr,
                    ry: cr,
                },
                fill: Some(Fill::Solid(color)),
                stroke: None,
                name: None,
                z: theme::Z_SUBGRAPH,
            });
            items.push(SceneItem::Shape {
                geometry: ShapeGeometry::Ellipse {
                    center: n.center,
                    rx: cr * 0.6,
                    ry: cr * 0.6,
                },
                fill: Some(Fill::Solid(theme::gitgraph::MERGE_INNER)),
                stroke: None,
                name: None,
                z: theme::Z_SUBGRAPH,
            });
        } else {
            items.push(SceneItem::Shape {
                geometry: ShapeGeometry::Ellipse {
                    center: n.center,
                    rx: cr,
                    ry: cr,
                },
                fill: Some(Fill::Solid(color)),
                stroke: None,
                name: None,
                z: theme::Z_SUBGRAPH,
            });
        }
        // commit id 标签：显式 id 优先；merge 无显式 id 不显示（官方 merge 无 id 时无 commit-label）；
        // 普通提交无 id 时显示官方同格式的 `<序号>-<7位十六进制>` 自动哈希标签。
        let commit_label = id.clone().or_else(|| {
            if *is_merge {
                None
            } else {
                Some(auto_commit_label(&n.id))
            }
        });
        if let Some(text) = commit_label {
            let mut ts = theme::text_style(
                theme::gitgraph::COMMIT_LABEL_FILL,
                theme::gitgraph::LABEL_FONT,
                TextAlign::Center,
                TextBaseline::Alphabetic,
            );
            let spans = vec![RichSpan::new(text, ts.clone())];
            let layout = layout_text(&spans, None);
            let position = place_text(
                &layout,
                &mut ts,
                Point::new(n.center.x, line_y + 25.0),
                HAnchor::Center,
                VAnchor::Baseline,
            );
            // 淡黄背景（官方 .commit-label-bkg #ffffde @0.5），纵向紧贴墨迹。
            let bg = text_bg_rect(&layout, position, 2.0, 2.0);
            items.push(SceneItem::Shape {
                geometry: ShapeGeometry::Rect {
                    at: Point::new(bg.min_x(), bg.min_y()),
                    size: Size::new(bg.width(), bg.height()),
                },
                fill: Some(Fill::Solid(theme::gitgraph::COMMIT_LABEL_BKG)),
                stroke: None,
                name: None,
                z: theme::Z_BACKGROUND,
            });
            items.push(SceneItem::Label {
                text: spans,
                position,
                style: ts,
                z: theme::Z_SERIES,
            });
        }
        // tag 标签：位于 commit 上方，灰色「左尖角矩形」背景（官方 tag 标签的简化），文字居中。
        if let Some(tag_text) = tag {
            let mut ts = theme::text_style(
                theme::gitgraph::TAG_LABEL_FILL,
                theme::gitgraph::LABEL_FONT,
                TextAlign::Center,
                TextBaseline::Alphabetic,
            );
            let spans = vec![RichSpan::new(tag_text.clone(), ts.clone())];
            let layout = layout_text(&spans, None);
            let position = place_text(
                &layout,
                &mut ts,
                Point::new(n.center.x, line_y - 16.0),
                HAnchor::Center,
                VAnchor::Baseline,
            );
            // 背景盒：主体矩形 + 左侧尖角（指向 commit 一侧），纵向紧贴墨迹（上下各留 ~2px）。
            let bg = text_bg_rect(&layout, position, 4.0, 2.0);
            let x_left = bg.min_x();
            let x_right = bg.max_x();
            let y_top = bg.min_y();
            let y_bottom = bg.max_y();
            let tip = 6.0;
            let cy = (y_top + y_bottom) / 2.0;
            items.push(SceneItem::Shape {
                geometry: ShapeGeometry::Polygon {
                    points: vec![
                        Point::new(x_left - tip, cy), // 左尖角
                        Point::new(x_left, y_top),
                        Point::new(x_right, y_top),
                        Point::new(x_right, y_bottom),
                        Point::new(x_left, y_bottom),
                    ],
                },
                fill: Some(Fill::Solid(theme::gitgraph::TAG_BKG)),
                stroke: Some(git_stroke(theme::gitgraph::TAG_BKG_STROKE, 1.0)),
                name: None,
                z: theme::Z_BACKGROUND,
            });
            items.push(SceneItem::Label {
                text: spans,
                position,
                style: ts,
                z: theme::Z_SERIES,
            });
        }
    }

    // —— 分支线 / 合并曲线（边：child → parent）——
    // 跨分支采用「直线 → 圆角贝塞尔 → 直线」的平滑连接，控制点落在与目标对齐的平行线 / 水平线上，
    // 曲线凸向 child 方向（不向内凹）：fork（child 在下）= 垂直下 → 弧（在 child 行平行线上
    // 对齐父 commit 点的控制点）→ 水平进 child；merge（child 在上）= 水平右 → 弧（在父行水平线
    // 上对齐 child commit 点的控制点）→ 垂直进 child（连线回到 commit）。
    let curve_r = theme::gitgraph::BRANCH_SPACING / 3.0;
    for e in &gg.edges {
        let (Some(child), Some(parent)) = (
            node_by_id.get(e.source.as_str()),
            node_by_id.get(e.target.as_str()),
        ) else {
            continue;
        };
        let (
            NodeDetail::GitCommit {
                branch: cb,
                is_merge: cm,
                ..
            },
            NodeDetail::GitCommit { branch: pb, .. },
        ) = (&child.detail, &parent.detail)
        else {
            continue;
        };
        if cb == pb {
            // 同分支：水平线（父分支色）。
            items.push(SceneItem::Edge {
                path: ir::geograph::line_route(&[parent.center, child.center]),
                stroke: git_stroke(branch_color(cb), theme::gitgraph::LINE_WIDTH),
                ends: (EdgeEnds::None, EdgeEnds::None),
                z: theme::Z_BACKGROUND,
            });
        } else {
            // 跨分支：颜色 = fork 用子分支色、merge 用父分支色（对齐官方箭头）。
            let color = if *cm {
                branch_color(pb)
            } else {
                branch_color(cb)
            };
            let (pc, cc) = (parent.center, child.center);
            let mut path = ir::geograph::RoutePath::new();
            if cc.y >= pc.y {
                // fork：父（上）→ 垂直下 → 弧（控制点 = child 行平行线上对齐父 commit 点）
                // → 水平进 child（下）。曲线先落到 child 行的平行线上，再平滑弯向水平进 child。
                let a = Point::new(pc.x, cc.y - curve_r);
                let p1 = Point::new(pc.x, cc.y); // 平行线（child 行）上对齐父 commit 点
                let p2 = Point::new((cc.x - curve_r).max(pc.x), cc.y); // 平行线上 child 左侧，保证水平入
                path.push(RouteSegment::Line { from: pc, to: a });
                path.push(RouteSegment::CubicBezier {
                    p0: a,
                    p1,
                    p2,
                    p3: cc,
                });
            } else {
                // merge：父（下）→ 水平右 → 弧（控制点 = 父行水平线上对齐 child commit 点）
                // → 垂直进 child（上）。曲线先沿水平线走到 child 正下方，再垂直连线回到 commit。
                let a = Point::new(cc.x - curve_r, pc.y);
                let p1 = Point::new(cc.x, pc.y); // 水平线（父行）上对齐 child commit 点
                let p2 = Point::new(cc.x, (pc.y - curve_r).max(cc.y)); // child 列上 commit 下方，保证垂直入
                path.push(RouteSegment::Line { from: pc, to: a });
                path.push(RouteSegment::CubicBezier {
                    p0: a,
                    p1,
                    p2,
                    p3: cc,
                });
            }
            items.push(SceneItem::Edge {
                path,
                stroke: git_stroke(color, theme::gitgraph::LINE_WIDTH),
                ends: (EdgeEnds::None, EdgeEnds::None),
                z: theme::Z_BACKGROUND,
            });
        }
    }

    // —— 分支虚线（每行贯穿，标识分支平行状态）——
    let min_x = gg
        .nodes
        .iter()
        .map(|n| n.center.x)
        .fold(f64::INFINITY, f64::min);
    let max_x = gg
        .nodes
        .iter()
        .map(|n| n.center.x)
        .fold(f64::NEG_INFINITY, f64::max);
    let branch_dash = Stroke {
        color: Color::new(51, 51, 51, 255), // #333（对齐官方 .branch stroke）
        width: 1.0,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        dash_array: vec![2.0, 2.0],
        dash_offset: 0.0,
        miter_limit: 4.0,
    };

    // —— 分支标签块 + 尾部延伸线 ——
    for (i, (name, members)) in branches.iter().enumerate() {
        let color = theme::gitgraph::BRANCH_COLORS[i % theme::gitgraph::BRANCH_COLORS.len()];
        let y = theme::gitgraph::TOP_MARGIN + i as f64 * theme::gitgraph::BRANCH_SPACING;
        // 分支行虚线（贯穿内容区，标识该分支的平行轨道）。
        items.push(SceneItem::Edge {
            path: ir::geograph::line_route(&[
                Point::new(min_x - 10.0, y),
                Point::new(max_x + 40.0, y),
            ]),
            stroke: branch_dash.clone(),
            ends: (EdgeEnds::None, EdgeEnds::None),
            z: theme::Z_BACKGROUND,
        });
        let mut ts_label = theme::text_style(
            Color::rgb(255, 255, 255),
            theme::FONT_SIZE,
            TextAlign::Center,
            TextBaseline::Middle,
        );
        let spans = vec![RichSpan::new(name.clone(), ts_label.clone())];
        let layout = layout_text(&spans, None);
        let pad_x = 12.0;
        let pad_y = 6.0;
        let lw = layout.width + pad_x * 2.0;
        // 色块高度按 **logical 盒**（ascent + descent，而非含行距的排版盒），
        // 避免标签块过高，且文字在块内居中。
        let logical_h = layout.logical_bounds().height();
        let lh = if logical_h > 0.0 {
            logical_h
        } else {
            layout.height
        } + pad_y * 2.0;
        let lx = theme::gitgraph::LEFT_MARGIN - lw - 16.0;
        let ly = y - lh / 2.0;
        let label_pos = place_text(
            &layout,
            &mut ts_label,
            Point::new(lx + lw / 2.0, y),
            HAnchor::Center,
            VAnchor::InkMiddle,
        );
        items.push(SceneItem::Shape {
            geometry: ShapeGeometry::RoundedRect {
                at: Point::new(lx, ly),
                size: Size::new(lw, lh),
                radius: 4.0,
            },
            fill: Some(Fill::Solid(color)),
            stroke: Some(git_stroke(color, 1.0)),
            name: None,
            z: theme::Z_BACKGROUND,
        });
        items.push(SceneItem::Label {
            text: spans,
            position: label_pos,
            style: ts_label,
            z: theme::Z_SERIES,
        });
        // 分支尾部延伸线（最后一个提交之后）。
        if let Some(last_id) = members.last()
            && let Some(last) = node_by_id.get(last_id.as_str())
        {
            items.push(SceneItem::Edge {
                path: ir::geograph::line_route(&[
                    Point::new(last.center.x + cr + 4.0, y),
                    Point::new(last.center.x + cr + 40.0, y),
                ]),
                stroke: git_stroke(Color::new(180, 180, 180, 255), 1.0),
                ends: (EdgeEnds::None, EdgeEnds::None),
                z: theme::Z_BACKGROUND,
            });
        }
    }
}

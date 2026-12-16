//! Stage 3: Materialize —— 视觉决策点（唯一消费主题常量的地方）。
//!
//! 消费 `Geograph`，把"几何 + 样式"解析成具体颜色 / 线型，
//! 产出视觉自足的 [`SceneGraph`]。之后 `paint` 不再有任何 theme 依赖、不再有任何图类型判断。
//!
//! 按图类型分模块（与 `extract` 同构）：
//! - `directed`（Directed / Grid）：flowchart、state、class、er 的通用节点 + 边路径，
//!   含类框 / 实体框绘制；
//! - `pie`（Radial）、`gitgraph`（Hierarchy）、`sequence`（Sequence）、
//!   `timeline`（Linear）：各自家族的整体绘制。
//!
//! 本模块只保留跨家族共享的文本定位与边样式辅助函数。

use lievisual::geometry::{Color, Point, Rect};
use lievisual::text::{
    LineMetrics, TextAlign, TextBaseline, TextLayout, TextStyle, layout_metrics,
};

use crate::builder::ir::{
    self, SceneGraph,
    common::{ArrowKind, ArrowSpec},
    geograph::Geograph,
    shape::EdgeEnds,
    unigraph::{EdgeKind, GraphFamily},
};
use crate::builder::theme;

mod class;
mod directed;
mod er;
mod gitgraph;
mod pie;
mod sequence;
mod timeline;

// ---------------------------------------------------------------------------
// 文本定位（以字体级视觉盒 cap/logical bounds 为基准）
// ---------------------------------------------------------------------------

/// 水平锚点：以**排版盒**（advance 宽度，即 [`TextLayout::width`]）为基准。
///
/// 刻意不用墨迹的水平边界：字形的左右侧边距（side bearing）因字符而异，
/// 且部分字形（如 `A`）的墨迹宽度甚至为 0、CJK 缺字形时会退化为负值。
/// 按墨迹左对齐会让多行文本参差不齐、居中会让不同文本左右晃动；
/// 按排版盒对齐才是排版学意义上的对齐。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HAnchor {
    /// 排版盒左边缘落在锚点 x（左对齐）。
    Left,
    /// 排版盒中心落在锚点 x（居中）。
    Center,
}

/// 垂直锚点：以**字体级视觉盒**为基准（[`TextLayout::cap_bounds`] / [`TextLayout::logical_bounds`]）。
///
/// 排版盒高度 [`TextLayout::height`] 含行距（leading）与字体的 ascent/descent
/// 设计边距，用它在固定高度的框/行内居中会让文本明显偏下。lievisual 0.3 起移除了
/// 逐字形墨迹盒（`ink_bounds`），改用字体级盒：居中 / 顶对齐取 **cap 盒**
/// （`baseline − cap_height → baseline`，字体级常量、不随文本内容跳动），底对齐取
/// **logical 盒**（含 descent，避免 `g`/`y`/`p`/`q` 下伸部被裁）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VAnchor {
    /// 墨迹垂直中心落在锚点 y（框内 / 行内垂直居中）。
    InkMiddle,
    /// 墨迹顶边落在锚点 y。
    InkTop,
    /// 墨迹底边落在锚点 y。
    InkBottom,
    /// 字母基线落在锚点 y（等价于 `TextBaseline::Alphabetic`）。
    Baseline,
}

/// 按锚点定位文本，返回 [`SceneItem::Label`] 应使用的 `position`。
///
/// 同时把 `style` 的 align / baseline **归一为 `Left` / `Top`**：这两个值的
/// [`lievisual::text::compute_text_offset`] 恒为 `(0, 0)`，且与渲染端完全同源
/// （实测 SVG 输出的 `y` 与预测值偏差为 0）。反之若交给渲染端解释
/// `TextBaseline::Middle`，渲染端与 `compute_text_offset` 的结果并不一致
/// （见 [`VAnchor`]）。归一之后，本函数返回的 position 即**排版盒左上角**，
/// 文本位置完全由调用方掌控，不再受后端对 baseline 的解释影响。
fn place_text(
    layout: &TextLayout,
    style: &mut TextStyle,
    anchor: Point,
    h: HAnchor,
    v: VAnchor,
) -> Point {
    style.align = TextAlign::Left;
    style.baseline = TextBaseline::Top;

    // lievisual 0.3 起移除逐字形墨迹盒：居中 / 顶对齐用字体级 cap 盒，底对齐用 logical 盒。
    let cb = layout.cap_bounds();
    let cap_h = cb.height().max(0.0);
    let x = match h {
        HAnchor::Left => anchor.x,
        HAnchor::Center => anchor.x - layout.width / 2.0,
    };
    let y = match v {
        // cap 盒退化（空白文本 / 缺字形）时回退到排版盒，避免除零与跳变。
        VAnchor::InkMiddle => {
            if cap_h > 0.0 {
                anchor.y - (cb.min_y() + cap_h / 2.0)
            } else {
                anchor.y - layout.height / 2.0
            }
        }
        VAnchor::InkTop => anchor.y - cb.min_y(),
        VAnchor::InkBottom => {
            let lb = layout.logical_bounds();
            if lb.height() > 0.0 {
                anchor.y - lb.max_y()
            } else {
                anchor.y - layout.height
            }
        }
        VAnchor::Baseline => anchor.y - layout_metrics(layout).alphabetic_baseline,
    };
    Point::new(x, y)
}

/// 返回文本首行的字体 metrics（ascent / descent / baseline / line_height）。
/// 用于基线对齐场景：取同行多列的最大值拼成公共行框。
fn line_metrics(layout: &TextLayout) -> LineMetrics {
    layout
        .lines
        .first()
        .map(|l| l.metrics)
        .unwrap_or_else(|| LineMetrics {
            line_height: 0.0,
            baseline: 0.0,
            block_min: 0.0,
            block_max: 0.0,
            content_block_min: 0.0,
            content_block_max: 0.0,
            cap_height: 0.0,
            x_height: 0.0,
        })
}

/// 文本配套背景框：水平取排版盒（宽度稳定）、垂直取 logical 盒（含 ascent/descent）。
///
/// `box_left_top` 为 [`place_text`] 的返回值（排版盒左上角）。
fn text_bg_rect(layout: &TextLayout, box_left_top: Point, pad_x: f64, pad_y: f64) -> Rect {
    let lb = layout.logical_bounds();
    let (top, bottom) = if lb.height() > 0.0 {
        (box_left_top.y + lb.min_y(), box_left_top.y + lb.max_y())
    } else {
        (box_left_top.y, box_left_top.y + layout.height)
    };
    Rect::new(
        box_left_top.x - pad_x,
        top - pad_y,
        box_left_top.x + layout.width + pad_x,
        bottom + pad_y,
    )
}

/// 几何 → 视觉自足的场景图。
pub fn run(gg: &Geograph) -> SceneGraph {
    let mut items = Vec::new();
    // 图类型分派：family 由 layout 从 UG 透传，这里只做一次 match，
    // 不再靠扫描节点详情（PieSlice / Lifeline / TimelineSection）猜类型。
    match gg.family {
        GraphFamily::Radial => pie::emit_pie(&mut items, gg),
        GraphFamily::Hierarchy => gitgraph::emit_gitgraph(&mut items, gg),
        GraphFamily::Sequence => sequence::emit_sequence(&mut items, gg),
        GraphFamily::Linear => timeline::emit_timeline(&mut items, gg),
        GraphFamily::Directed | GraphFamily::Grid => directed::emit_directed(&mut items, gg),
    }
    // 稳定排序：同 z 保持发射顺序（叠放语义），不同 z 由小到大绘制。
    // 这使得 painter 可以直接遍历 items，兑现 SceneGraph 的 z 序契约。
    items.sort_by_key(|item| item.z());
    SceneGraph {
        size: gg.size,
        background: theme::BACKGROUND,
        items,
    }
}

/// 边颜色/宽度按语义与线型取（flowchart 与 state 同色，class/er 用各自主题色）。
/// Thick 加粗，其余（Solid/Dotted/Invisible）用常规宽度。
fn edge_style(kind: EdgeKind, line: ir::common::LineKind) -> (Color, f64) {
    let width = if line == ir::common::LineKind::Thick {
        theme::EDGE_WIDTH_THICK
    } else {
        theme::EDGE_WIDTH
    };
    let color = match kind {
        EdgeKind::ClassExtends
        | EdgeKind::ClassComposition
        | EdgeKind::ClassAggregation
        | EdgeKind::ClassAssociation
        | EdgeKind::ClassDependency
        | EdgeKind::ClassRealization
        | EdgeKind::ClassLink
        | EdgeKind::ClassDashed => theme::class::EDGE,
        _ => theme::flowchart::EDGE,
    };
    (color, width)
}

/// 单端 ArrowKind → EdgeEnds（起止两端分别查表）。
fn map_ends(kind: ArrowKind) -> EdgeEnds {
    match kind {
        ArrowKind::Arrow => EdgeEnds::Arrow,
        ArrowKind::Open => EdgeEnds::ArrowOpen,
        ArrowKind::Circle => EdgeEnds::Circle,
        ArrowKind::Cross => EdgeEnds::Cross,
        ArrowKind::None => EdgeEnds::None,
    }
}

/// 边的起止标记：class 关系据 [`EdgeKind`] 生成特殊端点装饰（三角 / 菱形），
/// 其余据 [`ArrowSpec`] 映射。extract 阶段 class 关系的 arrow 为占位（None/Arrow），
/// 真正的三角 / 菱形在此据 kind 补出。
fn edge_ends(kind: EdgeKind, arrow: ArrowSpec) -> (EdgeEnds, EdgeEnds) {
    match kind {
        EdgeKind::ClassExtends => (EdgeEnds::Triangle, EdgeEnds::None),
        EdgeKind::ClassComposition => (EdgeEnds::DiamondFilled, EdgeEnds::None),
        EdgeKind::ClassAggregation => (EdgeEnds::DiamondHollow, EdgeEnds::None),
        EdgeKind::ClassAssociation => (EdgeEnds::None, EdgeEnds::TriangleFilled),
        EdgeKind::ClassDependency | EdgeKind::ClassRealization => {
            // 官方 class 依赖/实现用开口箭头（`classDiagram-dependencyEnd`，
            // marker `M 18,7 L9,13 L14,7 L9,1 Z` 内凹 chevron）。
            (EdgeEnds::None, EdgeEnds::ArrowOpen)
        }
        _ => (map_ends(arrow.start), map_ends(arrow.end)),
    }
}

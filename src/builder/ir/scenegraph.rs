//! 第三层 IR：[`SceneGraph`]（SG，视觉自足 IR）。
//!
//! 由 `materialize` 阶段（消费 GG + Theme）产出：颜色 / 线型 / 字体已解析，
//! 与 [`crate::ast`] 完全解耦。是 `paint` 的唯一输入；`paint` 将其纯机械翻译成
//! `lievisual::Scene` 原语，不再有任何图类型判断或 theme 硬编码。

use lievisual::geometry::{Color, Point, Size};
use lievisual::scene::{Fill, Stroke};
use lievisual::text::{RichSpan, TextStyle};

use super::geograph::RoutePath;
use super::shape::*;

/// 视觉自足的场景图。
#[derive(Debug, Clone, Default)]
pub struct SceneGraph {
    pub size: Size,
    pub background: Color,
    /// 按 z_index 升序，painter 直接遍历。
    pub items: Vec<SceneItem>,
}

/// 场景绘制项（视觉自足）。
#[derive(Debug, Clone)]
pub enum SceneItem {
    /// 形状（含容器 / 节点 / 扇区）。
    Shape {
        geometry: ShapeGeometry,
        fill: Option<Fill>,
        stroke: Option<Stroke>,
        /// 语义名（如 `edge-label`），用于 SVG 端标记（`<g id>`），
        /// 供测试 / 宿主识别特定几何；节点形状通常为 None。
        name: Option<String>,
        z: i32,
    },
    /// 连线（已含箭头标记作为 ends 描述）。
    /// `ends: (start_ends, end_ends)`：起、终两端各自的标记类型（多数边起点为 None）。
    /// `path` 为路由段序列（直线/贝塞尔段），paint 按段类型画折线或曲线。
    Edge {
        path: RoutePath,
        stroke: Stroke,
        ends: (EdgeEnds, EdgeEnds),
        z: i32,
    },
    /// 文本（已定位：`position` 为排版盒左上角，`style` 的 align / baseline 已归一）。
    Label {
        text: Vec<RichSpan>,
        position: Point,
        style: TextStyle,
        z: i32,
    },
    /// 分组（仅用于 z / clip 管理，子项已展平到 items）。
    Group { children: Vec<SceneItem>, z: i32 },
}

impl SceneItem {
    /// 绘制层级；`SceneGraph::items` 按此值升序（稳定排序）。
    pub fn z(&self) -> i32 {
        match self {
            SceneItem::Shape { z, .. }
            | SceneItem::Edge { z, .. }
            | SceneItem::Label { z, .. }
            | SceneItem::Group { z, .. } => *z,
        }
    }
}

//! 结构化节点（类框 / ER 实体框）的共享尺寸度量。
//!
//! `measure` 用它算节点包围盒，`materialize` 用它算 header / 栏高与行距。
//! 两边必须同源：这些值一旦在某一侧单独改动，分隔线位置与整框高度就会失配
//! （历史上曾因注解行高硬编码 16.0 与测量公式不一致而错位）。

/// 类框左右内边距（文本起点 / 最大宽度）。
pub(crate) const CLASS_PAD: f64 = 12.0;
/// ER 实体框左右内边距。
pub(crate) const ENTITY_PAD: f64 = 18.0;
/// 类图成员 / 类名字号（官方 CSS: `g.classGroup text{font-size:10px}`）。
pub(crate) const SMALL_FONT: f64 = crate::builder::theme::class::MEMBER_FONT_SIZE;
/// 成员 / 属性行高（16px 字号 × 1.5 行高）。
pub(crate) const ATTR_LINE_H: f64 = 24.0;
/// 空栏占位高度（官方空类成员 / 方法栏各 18px）。
pub(crate) const SECTION_MIN_H: f64 = 18.0;
/// ER 属性 type / name / constraint 列之间的间距。
pub(crate) const ER_ATTR_GAP: f64 = 32.0;
/// 类框 header 中类名上下的额外留白。
const CLASS_HEADER_PAD: f64 = 24.0;
/// 类框注解行与类名行之间的间距。
const ANNOTATION_GAP: f64 = 4.0;
/// ER 实体框 header 中实体名上下的额外留白。
const ENTITY_HEADER_PAD: f64 = 20.0;

/// 类框 header 高度 = 类名排版高 + 留白 + （可选）注解行高 + 注解间距。
pub(crate) fn class_header_h(name_h: f64, annotation_h: Option<f64>) -> f64 {
    name_h + CLASS_HEADER_PAD + annotation_h.map_or(0.0, |h| h + ANNOTATION_GAP)
}

/// 类框成员栏 / 方法栏高度：空栏取官方最小占位，否则按行高累加。
pub(crate) fn class_section_h(rows: usize) -> f64 {
    if rows == 0 {
        SECTION_MIN_H
    } else {
        rows as f64 * ATTR_LINE_H
    }
}

/// ER 实体框 header 高度 = 实体名排版高 + 留白。
pub(crate) fn entity_header_h(name_h: f64) -> f64 {
    name_h + ENTITY_HEADER_PAD
}

/// ER 属性栏高度（空栏也保留官方最小占位）。
pub(crate) fn entity_attrs_h(rows: usize) -> f64 {
    (rows as f64 * ATTR_LINE_H).max(SECTION_MIN_H)
}

/// ER 属性 type / name / constraint 三列的最大文本宽度。
///
/// measure 用它算整框宽度、materialize 用它定位各列；两侧必须同源，否则
/// 改了列间距或字号时框宽与列位置会失配。
pub(crate) fn er_attr_column_widths(
    attrs: &[crate::builder::ir::common::EntityAttr],
    style: &lievisual::text::TextStyle,
) -> (f64, f64, f64) {
    use lievisual::text::{RichSpan, layout_text};
    let mut type_w = 0.0f64;
    let mut name_w = 0.0f64;
    let mut constraint_w = 0.0f64;
    for a in attrs {
        type_w =
            type_w.max(layout_text(&[RichSpan::new(a.type_.clone(), style.clone())], None).width);
        name_w =
            name_w.max(layout_text(&[RichSpan::new(a.name.clone(), style.clone())], None).width);
        if let Some(c) = &a.constraint {
            constraint_w = constraint_w
                .max(layout_text(&[RichSpan::new(c.clone(), style.clone())], None).width);
        }
    }
    (type_w, name_w, constraint_w)
}

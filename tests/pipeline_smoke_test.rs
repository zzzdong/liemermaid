//! P0.3 端到端管线冒烟测试：验证 三层 IR（UG → GG → SG）贯通 + 最终产出 lievisual::Scene。
//!
//! 不比对 golden（视觉细节留 P1.3 完善），只断言：
//! - 管线全程不 panic；
//! - SG 的 items 数量符合预期（节点数×2[形状+文本] + 边数[线段]）；
//! - 最终 Scene 的图元数量与 SG 一致。

use liemermaid::MermaidParser;
use liemermaid::builder::extract;
use liemermaid::builder::ir::scenegraph::SceneItem;
use liemermaid::builder::layout::engine;
use liemermaid::builder::materialize;
use liemermaid::builder::measure;
use liemermaid::builder::paint;

#[test]
fn flowchart_pipeline_smoke() {
    let src = "graph TD\nA[Start]\nB[Proc]\nC[End]\nA --> B\nB --> C\nC --> A";
    let diagram = MermaidParser::parse_mermaid(src).expect("parse failed");

    // Stage 1: extract
    let ug = extract::run(&diagram).expect("extract failed");
    assert_eq!(ug.nodes.len(), 3, "应有 3 个节点");
    assert_eq!(ug.edges.len(), 3, "应有 3 条边");

    // Stage 1.5: measure
    let ug = measure::measure_all(ug);
    for n in &ug.nodes {
        assert!(n.label.is_measured(), "measure 后节点标签应已测量");
    }

    // Stage 2: layout
    let gg = engine::run(&ug);
    assert_eq!(gg.nodes.len(), 3);
    assert_eq!(gg.edges.len(), 3);

    // Stage 3: materialize
    let sg = materialize::run(&gg);
    // 预期 items：3 节点 × (形状 + 文本) + 3 边 = 9
    let shapes = sg
        .items
        .iter()
        .filter(|i| matches!(i, SceneItem::Shape { .. }))
        .count();
    let labels = sg
        .items
        .iter()
        .filter(|i| matches!(i, SceneItem::Label { .. }))
        .count();
    let edges = sg
        .items
        .iter()
        .filter(|i| matches!(i, SceneItem::Edge { .. }))
        .count();
    assert_eq!(shapes, 3, "应有 3 个形状项");
    assert_eq!(labels, 3, "应有 3 个文本项");
    assert_eq!(edges, 3, "应有 3 个边项");

    // Stage 4: paint
    let scene = paint::run(&sg);
    assert!(!scene.nodes.is_empty(), "Scene 应至少含一个图元");
    // 形状+文本为 z=0/2，边为 z=1；总图元数应等于 SG items 数（无 Group 包裹）
    assert_eq!(
        scene.nodes.len(),
        sg.items.len(),
        "Scene 图元数应与 SG items 一致"
    );
}

#[test]
fn all_diagram_types_extract_successfully() {
    // extract 已覆盖全部 8 种图类型；最后一类（gitgraph）也应返回 Ok。
    let src = "gitGraph\n    commit\n    branch dev\n    checkout dev\n    commit";
    let diagram = MermaidParser::parse_mermaid(src).expect("parse failed");
    let res = extract::run(&diagram);
    assert!(res.is_ok(), "gitgraph 应已接入新管线（extract Ok）");
}

/// 回归：没有任何消息 / 备注的 sequence（仅参与者）曾经把生命线倒画、
/// 底部参与者盒与顶部盒重叠。
#[test]
fn participant_only_sequence_keeps_bottom_actor_below_top_box() {
    use liemermaid::builder::ir::shape::ShapeGeometry;

    let diagram =
        MermaidParser::parse_mermaid("sequenceDiagram\n    participant A").expect("parse failed");
    let ug = measure::measure_all(extract::run(&diagram).expect("extract failed"));
    let gg = engine::run(&ug);
    let sg = materialize::run(&gg);

    let mut boxes: Vec<(f64, f64)> = sg
        .items
        .iter()
        .filter_map(|i| match i {
            SceneItem::Shape {
                geometry: ShapeGeometry::RoundedRect { at, size, .. },
                ..
            } => Some((at.y, at.y + size.height)),
            _ => None,
        })
        .collect();
    boxes.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(boxes.len(), 2, "应有顶部与底部两个参与者盒");
    assert!(
        boxes[1].0 >= boxes[0].1,
        "底部参与者盒不应与顶部重叠: {boxes:?}"
    );

    let lifeline = sg
        .items
        .iter()
        .find_map(|i| match i {
            SceneItem::Edge { path, .. } if path.len() == 1 => Some((path.start(), path.end())),
            _ => None,
        })
        .expect("应有一条生命线");
    assert!(
        lifeline.1.y > lifeline.0.y,
        "生命线应向下延伸: {lifeline:?}"
    );
}

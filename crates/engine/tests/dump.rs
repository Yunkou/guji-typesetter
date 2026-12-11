use guji_engine::*;

#[test]
fn layout_千字文_in_normal_mode() {
    let g = VerticalGrid::new(PageSpec::new(6, 10, 30.0));
    let src = "永天地玄黄，宇宙洪荒。日月盈昃，辰宿列张。寒来暑往，秋收冬藏。";
    let p = g.layout_punct(src, PunctMode::Normal);
    
    // 现代标点模式：所有字符都占格
    assert_eq!(p.items.len(), 31, "千字文片段应包含 31 个字符（含标点）");
    assert_eq!(p.text().chars().count(), 31);
    
    // 现代标点模式下没有句读标记
    let marks: Vec<_> = p.items.iter().filter(|i| matches!(i, Item::Mark(_))).collect();
    assert_eq!(marks.len(), 0, "Normal 模式不应产生句读标记");
}

#[test]
fn layout_千字文_in_judou_mode() {
    let g = VerticalGrid::new(PageSpec::new(6, 10, 30.0));
    let src = "永天地玄黄，宇宙洪荒。日月盈昃，辰宿列张。寒来暑往，秋收冬藏。";
    let p = g.layout_punct(src, PunctMode::Judou);
    
    // 句读模式：标点不占格，只有正文字符
    assert_eq!(p.text(), "永天地玄黄宇宙洪荒日月盈昃辰宿列张寒来暑往秋收冬藏");
    
    // 应产生 6 个句读标记（6 个标点）
    let marks: Vec<_> = p.items.iter().filter_map(|i| match i {
        Item::Mark(m) => Some(m),
        _ => None,
    }).collect();
    assert_eq!(marks.len(), 6, "源文本有 6 个标点应产生 6 个句读标记");
    
    // 验证句和读的区分：『，』应为实心点，『。』应为空心圈
    let dou_count = marks.iter().filter(|m| m.filled).count();
    let ju_count = marks.iter().filter(|m| !m.filled).count();
    assert_eq!(dou_count, 3, "应有 3 个读（逗号）");
    assert_eq!(ju_count, 3, "应有 3 个句（句号）");
}

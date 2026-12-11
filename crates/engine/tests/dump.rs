#[test]
fn dump_items() {
    use guji_engine::*;
    let g = VerticalGrid::new(PageSpec::new(6, 10, 30.0));
    let src = "永天地玄黄，宇宙洪荒。日月盈昃，辰宿列张。寒来暑往，秋收冬藏。";
    for mode in [PunctMode::Normal, PunctMode::Judou] {
        let p = g.layout_punct(src, mode);
        let marks = p.items.iter().filter(|i| matches!(i, Item::Mark(_))).count();
        println!("{mode:?}: items={} marks={} text={:?}", p.items.len(), marks, p.text());
        for it in p.items.iter() {
            if let Item::Mark(m) = it { println!("  MARK center=({:.1},{:.1}) r={:.1}", m.center.x, m.center.y, m.radius); }
        }
    }
}

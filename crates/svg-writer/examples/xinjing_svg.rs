//! 生成《般若波罗蜜多心经》的 SVG 样例

use guji_engine::{PageSpec, PunctMode, VerticalGrid};
use guji_svg_writer::{render_svg, SvgConfig};

fn main() {
    // 心经全文（简化版，不含扩展标记）
    let xinjing = "\
般若波罗蜜多心经

观自在菩萨，行深般若波罗蜜多时，照见五蕴皆空，度一切苦厄。

舍利子，色不异空，空不异色，色即是空，空即是色，受想行识，亦复如是。

舍利子，是诸法空相，不生不灭，不垢不净，不增不减。是故空中无色，无受想行识，无眼耳鼻舌身意，无色声香味触法，无眼界，乃至无意识界。

无无明，亦无无明尽，乃至无老死，亦无老死尽。无苦集灭道，无智亦无得。以无所得故。

菩提萨埵，依般若波罗蜜多故，心无罣碍。无罣碍故，无有恐怖，远离颠倒梦想，究竟涅槃。

三世诸佛，依般若波罗蜜多故，得阿耨多罗三藐三菩提。

故知般若波罗蜜多，是大神咒，是大明咒，是无上咒，是无等等咒，能除一切苦，真实不虚。

故说般若波罗蜜多咒，即说咒曰：揭谛揭谛，波罗揭谛，波罗僧揭谛，菩提萨婆诃。";

    // 版式：10 列 × 20 字，字号 11pt
    let spec = PageSpec::new(10, 20, 11.0);
    let grid = VerticalGrid::new(spec);
    
    let (block_width, block_height) = spec.block_size();

    println!("=== 《心经》SVG 生成示例 ===\n");
    println!("版式：{} 列 × {} 字/列，字号 {} pt", spec.columns, spec.chars_per_column, spec.font_size);
    println!("版心尺寸：{:.1} × {:.1} pt\n", block_width, block_height);

    // 生成三种模式的 SVG
    let modes = [
        (PunctMode::Normal, "xinjing_normal.svg", "现代整理本"),
        (PunctMode::Judou, "xinjing_judou.svg", "句读本"),
        (PunctMode::None, "xinjing_baiwen.svg", "白文本"),
    ];

    for (mode, filename, description) in modes {
        let list = grid.layout_punct(xinjing, mode);
        
        let config = SvgConfig {
            block_size: (block_width, block_height),
            font_family: "Noto Serif CJK SC, SimSun, Source Han Serif SC, serif".to_string(),
            pretty: true,
        };
        
        let svg = render_svg(&list, &config);
        
        // 输出到标准输出（实际使用时应写入文件）
        println!("--- {} ({}) ---", description, filename);
        println!("字形数：{}", list.glyphs().count());
        println!("句读标记数：{}", list.marks().count());
        println!("SVG 长度：{} 字节", svg.len());
        println!("预览（前 200 字符）：\n{}\n", &svg.chars().take(200).collect::<String>());
        
        // 可选：写入文件
        // std::fs::write(filename, svg).expect("写入 SVG 文件失败");
    }

    println!("✓ 生成完成");
    println!("\n提示：要将 SVG 写入文件，请取消注释示例代码中的 std::fs::write 行。");
}

//! 标点分类。`punct-mode` 三态决定这些字符在版面上怎么处理。
//!
//! 分类表照抄 luatex-cn 的 `tex/guji/luatex-cn-guji-judou.lua`，别改成「看起来对」的集合。

/// 标点模式，三选一、互斥。对齐 luatex-cn 的 `punct-mode`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PunctMode {
    /// 现代全角标点，占格。整叶文档排版（`BookSpec::layout_document`）做避头尾与挤压。
    #[default]
    Normal,
    /// 句读：标点不占格，在前一个字的右下角画圈或点。
    Judou,
    /// 白文：标点全部丢弃，什么都不画。
    None,
}

/// 句读圈点的画法（只在 [`PunctMode::Judou`] 下起作用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum JudouStyle {
    /// 句圈读点：句为空心圈、读为实心点，挂在锚字右下四分之一处（阶段 0 起的默认）
    #[default]
    Classic,
    /// 刻本细朱圈：句与读一律画成极细描边的朱色空心小圈（半径 0.12em），
    /// 圆心落在锚字右缘略外、底边上——即右下角的字间留白里；不越过右界行。
    /// 配合 `PageSpec::row_pitch` > 1em 时，小圈正好落在上下两字的字缝中
    HollowRing,
}

/// 一个字符在句读里的角色。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// 正文，占一格。
    Text,
    /// 句：。！？——… → 小圆圈
    Ju,
    /// 读（逗）：，：、；·・～ → 小实心点
    Dou,
    /// 成对标点（引号、书名号、括号）：句读模式下整只删掉。
    Pair,
}

pub fn classify(ch: char) -> Class {
    match ch {
        // SET_JU
        '。' | '！' | '？' | '—' | '…' => Class::Ju,
        // SET_DOU
        '，' | '：' | '、' | '；' | '·' | '・' | '～' => Class::Dou,
        // SET_OPEN_QUOTE / SET_CLOSE_QUOTE
        '“' | '‘' | '「' | '『' | '（' | '〈' | '《' | '【' | '〔' | '”' | '’' | '」' | '』'
        | '）' | '〉' | '》' | '】' | '〕' => Class::Pair,
        _ => Class::Text,
    }
}

/// 标点在竖排字格里的墨迹位置，决定挤压与避头尾。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PunctShape {
    /// 开始类（`「『《（〈【〔“‘`）：墨迹在下半格；不得留在列尾
    Opening,
    /// 结束类（`。，、；：！？」』》）〉】〕”’`）：墨迹在上半格；不得落在列首
    Closing,
    /// 其余（正文字、`—` `…` `·` 等）
    Other,
}

/// 按源字符（非竖排替代形）判断标点形状。
pub fn punct_shape(ch: char) -> PunctShape {
    match ch {
        '。' | '，' | '、' | '；' | '：' | '！' | '？' | '）' | '》' | '」' | '』' | '】'
        | '〉' | '”' | '’' | '〕' => PunctShape::Closing,
        '（' | '「' | '『' | '【' | '《' | '〈' | '“' | '‘' | '〔' => {
            PunctShape::Opening
        }
        _ => PunctShape::Other,
    }
}

/// 竖排时该用哪个字形（UAX #50 竖排替代形）。
///
/// 全角标点的墨迹偏在横排字格的左下角，直接竖排会飘在格子底部。
/// 思源宋体这些码位都有，所以不需要排版器自己做旋转或平移。
pub fn vertical_form(ch: char) -> char {
    match ch {
        '，' => '︐',
        '、' => '︑',
        '。' => '︒',
        '：' => '︓',
        '；' => '︔',
        '！' => '︕',
        '？' => '︖',
        '—' => '︱',
        '…' => '︙',
        '（' => '︵',
        '）' => '︶',
        '〔' => '︹',
        '〕' => '︺',
        '【' => '︻',
        '】' => '︼',
        '《' => '︽',
        '》' => '︾',
        '〈' => '︿',
        '〉' => '﹀',
        '「' => '﹁',
        '」' => '﹂',
        '『' => '﹃',
        '』' => '﹄',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ju_is_terminal_punctuation() {
        assert_eq!(classify('。'), Class::Ju);
        assert_eq!(classify('？'), Class::Ju);
        assert_eq!(classify('—'), Class::Ju);
    }

    #[test]
    fn dou_is_clause_punctuation() {
        assert_eq!(classify('，'), Class::Dou);
        assert_eq!(classify('、'), Class::Dou);
        assert_eq!(classify('：'), Class::Dou);
    }

    #[test]
    fn brackets_are_pairs_not_marks() {
        assert_eq!(classify('「'), Class::Pair);
        assert_eq!(classify('》'), Class::Pair);
    }

    #[test]
    fn shapes_split_opening_and_closing_punctuation() {
        assert_eq!(punct_shape('。'), PunctShape::Closing);
        assert_eq!(punct_shape('」'), PunctShape::Closing);
        assert_eq!(punct_shape('：'), PunctShape::Closing);
        assert_eq!(punct_shape('「'), PunctShape::Opening);
        assert_eq!(punct_shape('《'), PunctShape::Opening);
        assert_eq!(punct_shape('—'), PunctShape::Other);
        assert_eq!(punct_shape('天'), PunctShape::Other);
    }

    #[test]
    fn letters_are_text() {
        assert_eq!(classify('天'), Class::Text);
        assert_eq!(classify('a'), Class::Text);
    }
}

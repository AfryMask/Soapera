//! 画上的字：旗号、匾额、招牌。拿真字体写上去，不让画画的一点一点描。
use serde_json::Value;
use std::sync::LazyLock;
use swash::{
    FontRef,
    scale::{Render, ScaleContext, Source},
    zeno::Format,
};

/// 一个字占多宽多高
pub const SIZE: usize = 12;
static FONT: LazyLock<Option<FontRef<'static>>> =
    LazyLock::new(|| FontRef::from_index(include_bytes!("../assets/fusion-pixel-12px.ttf"), 0));

/// 一个字黑的是哪几个点：[列, 行]。字体里没有就是空的
pub fn glyph(c: char) -> Vec<[usize; 2]> {
    let Some(font) = *FONT else { return vec![] };
    let id = font.charmap().map(c);
    let mut cx = ScaleContext::new();
    let mut scaler = cx.builder(font).size(SIZE as f32).hint(false).build();
    let Some(img) = Render::new(&[Source::Outline]).format(Format::Alpha).render(&mut scaler, id).filter(|_| id != 0)
    else {
        return vec![];
    };
    let w = img.placement.width as usize;
    let at = |i: usize| [i % w + img.placement.left.max(0) as usize, i / w + (10 - img.placement.top).max(0) as usize];
    (0..img.data.len()).filter(|i| img.data[*i] > 127).map(at).collect()
}
/// 照 write 单子写字：[{"text":"漢","at":[列,行],"color":"Y","down":false}]
pub fn write(px: &mut [String], list: &Value, known: &dyn Fn(&str) -> bool) -> Result<(), String> {
    for t in list.as_array().into_iter().flatten() {
        let (text, color) = (t["text"].as_str().unwrap_or(""), t["color"].as_str().unwrap_or(""));
        if color.chars().count() != 1 || !known(color) {
            return Err(format!("write 里“{text}”的 color 要写颜色表里的一个字符"));
        }
        let ink = color.chars().next().unwrap();
        let mut rows: Vec<Vec<char>> = px.iter().map(|r| r.chars().collect()).collect();
        let [x, y] = [0, 1].map(|i| t["at"][i].as_u64().unwrap_or(0) as usize);
        for (i, c) in text.chars().enumerate() {
            let (ox, oy) = if t["down"] == true { (x, y + i * SIZE) } else { (x + i * SIZE, y) };
            for [a, b] in glyph(c) {
                let Some(p) = rows.get_mut(oy + b).and_then(|r| r.get_mut(ox + a)) else {
                    return Err(format!("“{text}”写到画外头去了：一个字占 12×12，地方不够就把牌子画大，或者不写字"));
                };
                *p = ink;
            }
        }
        for (r, n) in px.iter_mut().zip(rows) {
            *r = n.into_iter().collect();
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn han() {
        let mut px = vec![".".repeat(14); 14];
        write(&mut px, &serde_json::json!([{"text": "漢", "at": [1, 1], "color": "Y"}]), &|c| c == "Y").unwrap();
        println!("{}", px.join("\n"));
        assert!(px.iter().map(|r| r.matches('Y').count()).sum::<usize>() > 40);
        assert!(write(&mut px, &serde_json::json!([{"text": "漢字", "at": [1, 1], "color": "Y"}]), &|_| true).is_err());
    }
}

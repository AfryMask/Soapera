//! 把一份存档里的画都存成图：cargo run --example art -- 目录
//! 人存四个方向，地图存一整张；另外存三张自带的幕布和舞台。
use soapera::{art::*, saves, tools};

fn main() {
    let dir = std::env::args().nth(1).expect("写上存到哪个目录");
    let mut w = saves::sample();
    w.tidy();
    let save = |n: &str, w: usize, h: usize, px: &[u8], k: usize| {
        std::fs::write(format!("{dir}/{n}.png"), tools::png(w, h, px, k)).unwrap()
    };
    for (n, a) in &w.art {
        let (pw, ph, px) = tools::paint(&w, a, 0);
        if a.layout.is_some() || w.actor(n).is_none() {
            save(n, pw, ph, &px, if a.layout.is_some() { 2 } else { 6 });
            continue;
        }
        // 左、下、上三张挨着放
        let ways = ["", "下", "上"].map(|d| tools::person(&w, a, 0, d).2);
        let row = |y: usize| ways.iter().flat_map(move |p| p[y * pw * 4..(y + 1) * pw * 4].to_vec());
        save(n, pw * 3, ph, &(0..ph).flat_map(row).collect::<Vec<_>>(), 6);
    }
    let kit = Kit::default();
    for (i, (open, high)) in [(0.0, TALL), (0.3, 50), (0.65, FLOOR)].into_iter().enumerate() {
        let mut c = Canvas::new(320, 200);
        c.rect(0, 0, 320, 200, [70, 110, 90]);
        curtain(&mut c, 320, open, if open > 0.0 { 1.0 } else { 0.0 }, 1.0, high);
        floor(&mut c, 320, 24, high);
        kit.director(&mut c, 24, 184, 0.5, i == 1, false);
        save(&format!("幕布{i}"), 320, 200, &c.px, 3);
    }
}

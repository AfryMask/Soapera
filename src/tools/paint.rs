//! 把账本里的画拼成一张图：铺图块、贴大件、接边。
use super::draw::colour;
use crate::world::*;

/// 画成一张图：宽、高、像素
pub fn paint(w: &World, art: &Art, frame: usize) -> (usize, usize, Vec<u8>) {
    let get =
        |c: char| art.palette.get(&c.to_string()).or_else(|| w.palette.get(&c.to_string())).and_then(|s| colour(s));
    let (pw, ph) = match &art.layout {
        Some(l) => (l.rows[0].chars().count() * 16, l.rows.len() * 16),
        None => (art.frames[0][0].chars().count(), art.frames[0].len()),
    };
    let mut px = vec![0u8; pw * ph * 4];
    let mut put = |rows: &[String], ox: usize, oy: usize| {
        for (y, r) in rows.iter().enumerate() {
            for (x, c) in r.chars().enumerate() {
                if let (Some(c), true) = (get(c), ox + x < pw && oy + y < ph) {
                    let i = ((oy + y) * pw + ox + x) * 4;
                    px[i..i + 4].copy_from_slice(&c);
                }
            }
        }
    };
    if let Some(l) = &art.layout {
        for (y, r) in l.rows.iter().enumerate() {
            for (x, c) in r.chars().enumerate() {
                put(&l.tiles[&l.ground].px, x * 16, y * 16);
                put(&l.tiles[&c.to_string()].px, x * 16, y * 16);
            }
        }
        let base: Vec<Vec<char>> = l.tiles[&l.ground].px.iter().map(|r| r.chars().collect()).collect();
        rims(l, &mut px, pw, ph, &|x, y| base.get(y % 16).and_then(|r| get(*r.get(x % 16)?)).unwrap_or([0, 0, 0, 255]));
        let (raw, wall) = (px.clone(), super::wall::Wall::new(l, pw, ph));
        wall.body(&mut px);
        let mut put = |rows: &[String], ox: usize, oy: usize| {
            for (y, r) in rows.iter().enumerate() {
                for (x, c) in r.chars().enumerate() {
                    if let (Some(c), true) = (get(c), ox + x < pw && oy + y < ph) {
                        px[((oy + y) * pw + ox + x) * 4..][..4].copy_from_slice(&c);
                    }
                }
            }
        };
        for b in l.big.values() {
            for a in &b.at {
                put(&b.px, a[0] as usize * 16, a[1] as usize * 16);
            }
        }
        wall.crown(&mut px, &raw);
    } else {
        put(&art.frames[frame % art.frames.len()], 0, 0);
    }
    (pw, ph, px)
}
/// 一个人朝哪边的样子：way 空着是朝左的侧面，“下”是正面，“上”是背影
pub fn person(w: &World, art: &Art, frame: usize, way: &str) -> (usize, usize, Vec<u8>) {
    let own = match way {
        "下" => &art.front,
        "上" => &art.back,
        _ => &vec![],
    };
    if own.is_empty() {
        return paint(w, art, frame);
    }
    paint(w, &Art { frames: vec![own.clone()], palette: art.palette.clone(), ..Default::default() }, 0)
}
/// 成片的地面，边和拐角在这儿接：先算出每个点在不在片里，拐角磨圆、边上带点毛，再照高低上明暗
pub(super) fn rims(l: &Layout, px: &mut [u8], pw: usize, ph: usize, soil: &dyn Fn(usize, usize) -> [u8; 4]) {
    if l.tiles.values().all(|t| t.edge.is_empty()) {
        return;
    }
    let cells: Vec<Vec<&Tile>> = l.rows.iter().map(|r| r.chars().map(|c| &l.tiles[&c.to_string()]).collect()).collect();
    // 跟旁边那格是不是一片。地图外头、挡路的都不算边，墙根不用收口；水从桥底下过，也不收
    let apart = |x: usize, y: usize, dx: i32, dy: i32| {
        let (me, o) = (cells[y][x], cells.get((y as i32 + dy) as usize).and_then(|r| r.get((x as i32 + dx) as usize)));
        o.is_some_and(|o| {
            !o.solid
                && if me.edge == "平" {
                    o.name != me.name && !me.name.contains('桥')
                } else {
                    o.edge != me.edge && !(me.edge == "沉" && ["桥", "栈"].iter().any(|c| o.name.contains(c)))
                }
        })
    };
    // 墙另外砌
    let kind = |t: &Tile| ["", "平", "沉", "高"].iter().position(|e| *e == t.edge).unwrap_or(0) as u8;
    let old = px.to_vec();
    let mut mask = vec![0u8; pw * ph];
    for y in 0..ph {
        for x in 0..pw {
            let (cx, cy, lx, ly) = (x / 16, y / 16, x as i32 % 16, y as i32 % 16);
            let k = kind(cells[cy][cx]);
            if k == 0 {
                continue;
            }
            let rough = ((x / 2) as u32).wrapping_mul(374_761_393) ^ ((y / 2) as u32).wrapping_mul(668_265_263);
            let rough = ((rough ^ (rough >> 13)).wrapping_mul(1_274_126_177) >> 16) as i32 % 2;
            let j = rough + (k == 1) as i32;
            let (sx, sy) = (if lx < 8 { -1 } else { 1 }, if ly < 8 { -1 } else { 1 });
            let (dx, dy) = (if lx < 8 { lx } else { 15 - lx }, if ly < 8 { ly } else { 15 - ly });
            let (h, v) = (apart(cx, cy, sx, 0), apart(cx, cy, 0, sy));
            let round = h && v && (7 - dx).max(0).pow(2) + (7 - dy).max(0).pow(2) > 49 - rough * 8;
            let nick = !h && !v && dx + dy < 2 && apart(cx, cy, sx, sy);
            if (h && dx < j) || (v && dy < j) || round || nick {
                // 露出旁边那格的地面
                let (ox, oy) = if h && (!v || dx <= dy) {
                    (sx, 0)
                } else if v {
                    (0, sy)
                } else {
                    (sx, sy)
                };
                let (nx, ny) = ((x as i32 + ox * 16) as usize, (y as i32 + oy * 16) as usize);
                let from = (ny * pw + nx) * 4;
                // 旁边那片自己也要收边的，就露底下的地面
                let c = if cells[ny / 16][nx / 16].edge.is_empty() {
                    old[from..from + 4].try_into().unwrap()
                } else {
                    soil(x, y)
                };
                px[(y * pw + x) * 4..][..4].copy_from_slice(&c);
            } else {
                mask[y * pw + x] = k;
            }
        }
    }
    let flat = px.to_vec();
    let at = |x: i32, y: i32| {
        if x < 0 || y < 0 || x >= pw as i32 || y >= ph as i32 { None } else { Some(mask[y as usize * pw + x as usize]) }
    };
    for y in 0..ph as i32 {
        for x in 0..pw as i32 {
            let k = mask[y as usize * pw + x as usize];
            let i = (y as usize * pw + x as usize) * 4;
            // 往那头走几步出片，最多看八步
            let far = |dx: i32, dy: i32| {
                (0..8).find(|n| at(x + dx * (n + 1), y + dy * (n + 1)).is_some_and(|m| m != k)).unwrap_or(8)
            };
            let mut own: [u8; 4] = flat[i..i + 4].try_into().unwrap();
            let mut f = 1.0;
            match k {
                0 => {
                    let near = |dx: i32, dy: i32, k: u8| at(x + dx, y + dy) == Some(k);
                    if cells[y as usize / 16][x as usize / 16].solid {
                    } else if [(0, 1), (1, 0), (-1, 0), (0, -1)].iter().any(|d| near(d.0, d.1, 2)) {
                        f = 1.16;
                    } else if near(0, -1, 3) || near(0, -2, 3) || near(-1, 0, 3) {
                        f = 0.72;
                    }
                }
                1 => {
                    if far(0, -1) == 0 || far(-1, 0) == 0 {
                        f = 0.87
                    }
                }
                2 => {
                    let (u, l, r, d) = (far(0, -1), far(-1, 0), far(1, 0), far(0, 1));
                    if u == 0 || l == 0 || r == 0 || d == 0 {
                        f = 0.42;
                    } else if u <= 5 {
                        // 沟壁：拿地面的颜色压暗
                        own = soil(x as usize, y as usize);
                        f = 0.66 - 0.05 * u as f32;
                    } else if u <= 7 || l <= 2 {
                        f = 0.68;
                    }
                }
                _ => {
                    let (u, l, r, d) = (far(0, -1), far(-1, 0), far(1, 0), far(0, 1));
                    if d == 0 {
                        f = 0.38;
                    } else if d <= 5 {
                        f = 0.64;
                    } else if d == 6 || u == 0 || l == 0 {
                        f = 1.18;
                    } else if r == 0 {
                        f = 0.7;
                    }
                }
            }
            if f != 1.0 {
                for c in 0..3 {
                    px[i + c] = (own[c] as f32 * f).min(255.0) as u8;
                }
            }
        }
    }
}
pub fn png(w: usize, h: usize, px: &[u8], k: usize) -> Vec<u8> {
    let mut big = Vec::with_capacity(w * h * k * k * 4);
    for y in 0..h * k {
        for x in 0..w * k {
            let i = (y / k * w + x / k) * 4;
            big.extend(if px[i + 3] == 0 { [120, 130, 120, 255] } else { [px[i], px[i + 1], px[i + 2], 255] });
        }
    }
    let mut out = vec![];
    let mut e = png::Encoder::new(&mut out, (w * k) as u32, (h * k) as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&big).unwrap();
    out
}

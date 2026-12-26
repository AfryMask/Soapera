//! 砌墙：画的人只画一块砖面，垛口、墙沿的影子、墙根、墙角、门洞都在这儿接。
use crate::world::{Layout, bow};

type Px = [u8; 4];
fn dim(c: Px, f: f32) -> Px {
    [0, 1, 2, 3].map(|i| if i == 3 { 255 } else { (c[i] as f32 * f).min(255.0) as u8 })
}

pub(super) struct Wall<'a> {
    l: &'a Layout,
    w: i32,
    h: i32,
}
impl<'a> Wall<'a> {
    pub fn new(l: &'a Layout, pw: usize, ph: usize) -> Self {
        Wall { l, w: pw as i32, h: ph as i32 }
    }
    fn at(&self, px: &[u8], x: i32, y: i32) -> Px {
        px[((y * self.w + x) * 4) as usize..][..4].try_into().unwrap()
    }
    fn put(&self, px: &mut [u8], x: i32, y: i32, c: Px) {
        if (0..self.w).contains(&x) && (0..self.h).contains(&y) {
            px[((y * self.w + x) * 4) as usize..][..4].copy_from_slice(&c);
        }
    }
    fn shade(&self, px: &mut [u8], x: i32, y: i32, f: f32) {
        if (0..self.w).contains(&x) && (0..self.h).contains(&y) {
            let c = dim(self.at(px, x, y), f);
            self.put(px, x, y, c);
        }
    }
    /// 这一格砖的平均颜色
    fn tone(&self, px: &[u8], cx: i32, cy: i32) -> Px {
        let mut s = [0u32; 3];
        for y in 0..16 {
            for x in 0..16 {
                let c = self.at(px, cx * 16 + x, cy * 16 + y);
                (0..3).for_each(|i| s[i] += c[i] as u32);
            }
        }
        [(s[0] / 256) as u8, (s[1] / 256) as u8, (s[2] / 256) as u8, 255]
    }
    /// 贴大件之前：墙面的明暗、墙角、墙根、门洞
    pub fn body(&self, px: &mut [u8]) {
        let l = self.l;
        let (cols, rows) = (self.w / 16, self.h / 16);
        if !(0..rows).any(|y| (0..cols).any(|x| l.face(x, y))) {
            return;
        }
        let holes = l.holes();
        let hole =
            |x: i32, y: i32| holes.iter().any(|o| (0..o[2]).contains(&(x - o[0])) && (0..o[3]).contains(&(y - o[1])));
        let raw = px.to_vec();
        for cy in 0..rows {
            for cx in 0..cols {
                let (ox, oy) = (cx * 16, cy * 16);
                if !l.face(cx, cy) {
                    // 墙根投在地上的影子，越远越淡，隔点断开
                    let floor = l.tile([cx, cy]).is_some_and(|t| !t.1.solid) && !hole(cx, cy);
                    if floor && cy > 0 && l.face(cx, cy - 1) {
                        for (y, f) in [0.5, 0.58, 0.68, 0.76, 0.84, 0.84].into_iter().enumerate() {
                            for x in 0..16 {
                                if y < 4 || (x + y as i32) % 2 == 0 {
                                    self.shade(px, ox + x, oy + y as i32, f);
                                }
                            }
                        }
                    }
                    continue;
                }
                // 这一面墙从哪行到哪行。洞口底下接着算，明暗才连得上
                let whole = |y: i32| l.face(cx, y) || hole(cx, y);
                let top = (0..=cy).rev().take_while(|&y| whole(y)).last().unwrap_or(cy);
                let foot = (cy..rows).take_while(|&y| whole(y)).last().unwrap_or(cy);
                let tall = ((foot - top + 1) * 16) as f32;
                // 高墙越往下越暗一点，看着才有分量
                let deep = if foot - top >= 2 { 0.24 } else { 0.1 };
                let ground = l.tile([cx, foot + 1]).is_some_and(|t| !t.1.solid);
                let side = |d: i32| l.tile([cx + d, cy]).is_some_and(|t| !t.1.solid) && !hole(cx + d, cy);
                for y in 0..16 {
                    let down = (cy - top) * 16 + y;
                    let up = (foot - cy) * 16 + 15 - y;
                    let mut f = 1.08 - deep * down as f32 / tall;
                    if top > 0 {
                        f *= [0.45, 0.6, 0.7, 0.8, 0.9].get(down as usize).copied().unwrap_or(1.0);
                    }
                    if ground {
                        f *= [0.45, 0.72, 0.8, 0.86, 1.2].get(up as usize).copied().unwrap_or(1.0);
                    }
                    for x in 0..16 {
                        let e = match (x, side(-1), side(1)) {
                            (0, true, _) | (15, _, true) => 0.4,
                            (1, true, _) => 1.25,
                            (13 | 14, _, true) => 0.75,
                            _ => 1.0,
                        };
                        self.shade(px, ox + x, oy + y, f * e);
                    }
                }
            }
        }
        for o in &holes {
            self.gate(px, &raw, o);
        }
    }
    fn gate(&self, px: &mut [u8], raw: &[u8], o: &[i32; 4]) {
        let l = self.l;
        let (ox, oy, w, h) = (o[0] * 16, o[1] * 16, o[2] * 16, o[3] * 16);
        let arch = l.tile([o[0] - 1, o[1]]).is_some_and(|t| t.1.edge == "城墙");
        let tone = self.tone(raw, o[0] - 1, o[1]);
        let ring = if arch { 6 } else { 3 };
        for y in -ring..h {
            for x in -ring..w + ring {
                let d = if arch {
                    bow(x, y, w, h)
                } else {
                    [-x, x - w + 1, -y].into_iter().max().unwrap() as f32
                        - if x < 0 || x >= w || y < 0 { 0.0 } else { 1.0 }
                };
                let (gx, gy) = (ox + x, oy + y);
                if !(0..self.w).contains(&gx) || !(0..self.h).contains(&gy) {
                    continue;
                }
                let c = if d <= 0.0 {
                    // 洞里头：越往里越黑，脚下还看得见一截地面，两边露出墙的厚度
                    let from = h - 1 - y;
                    let deep = -d;
                    if from < 7 {
                        dim(self.at(raw, gx, gy), [0.62, 0.55, 0.47, 0.38, 0.3, 0.22, 0.16][from as usize])
                    } else if deep < 1.5 {
                        dim(tone, 0.16)
                    } else if deep < if arch { 5.0 } else { 3.0 } {
                        dim(tone, if x < w / 2 { 0.3 } else { 0.42 })
                    } else {
                        dim(tone, 0.13)
                    }
                } else if d < ring as f32 {
                    // 一圈石头，隔一段一道缝
                    let seam = if arch && y < h.min(w) / 2 {
                        let a = (y as f32 - w as f32 / 2.0).atan2(x as f32 + 0.5 - w as f32 / 2.0);
                        ((a / 0.33).rem_euclid(1.0)) < 0.14
                    } else {
                        arch && y % 8 == 0
                    };
                    let f = if d >= ring as f32 - 1.0 || seam {
                        0.55
                    } else if d < 1.6 {
                        1.5
                    } else {
                        1.28
                    };
                    dim(tone, f)
                } else if (0..w).contains(&x) && y >= 0 {
                    // 拱门两个肩膀，补上砖
                    let (bx, by) = ((o[0] - 1) * 16 + gx.rem_euclid(16), gy);
                    self.at(px, bx, by)
                } else {
                    continue;
                };
                self.put(px, gx, gy, c);
            }
        }
    }
    /// 贴完大件：城墙顶上的垛口，站在上头的城楼、人都在它后面
    pub fn crown(&self, px: &mut [u8], raw: &[u8]) {
        let l = self.l;
        for cy in 1..self.h / 16 {
            for cx in 0..self.w / 16 {
                let city = l.tile([cx, cy]).is_some_and(|t| t.1.edge == "城墙");
                let on = |b: &crate::world::Big, y: i32| {
                    b.at.iter().any(|a| (0..b.size[0]).contains(&(cx - a[0])) && (0..b.size[1]).contains(&(y - a[1])))
                };
                // 一整张大件从墙顶盖到墙面的，它自己画了
                if !city || l.face(cx, cy - 1) || l.big.values().any(|b| on(b, cy) && on(b, cy - 1)) {
                    continue;
                }
                let tone = self.tone(raw, cx, cy);
                let (ox, oy) = (cx * 16, cy * 16 - 13);
                for x in 0..16 {
                    let solid = (2..13).contains(&x);
                    for y in 0..13 {
                        let f = if solid {
                            match (x, y) {
                                (2 | 12, _) | (_, 0) => 0.34,
                                (_, 1 | 2) => 1.55,
                                (_, 3) => 0.62,
                                (3, _) => 1.25,
                                (11, _) => 0.78,
                                (_, 7) => 0.8,
                                (7, 4..=6) | (5 | 9, 8..=11) => 0.8,
                                _ => 1.06,
                            }
                        } else {
                            match y {
                                0..=6 => continue,
                                7 => 0.4,
                                8 | 9 => 1.45,
                                10 => 0.66,
                                _ => 1.0,
                            }
                        };
                        self.put(px, ox + x, oy + y, dim(tone, f));
                    }
                    // 墙顶下头挑出来的一道沿
                    self.put(px, ox + x, oy + 13, dim(tone, 1.4));
                    self.put(px, ox + x, oy + 14, dim(tone, 0.5));
                }
            }
        }
    }
}

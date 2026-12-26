//! 墙归引擎砌：哪些格子是墙面，哪儿是门洞，画的人留错了的豁口补上。
use super::*;

/// 名字像门窗、要嵌进洞口的
pub const DOORS: [&str; 5] = ["门", "窗", "闸", "栅", "帘"];

impl Layout {
    /// 这一格是不是墙的正面
    pub fn face(&self, x: i32, y: i32) -> bool {
        self.tile([x, y]).is_some_and(|t| t.1.edge.ends_with('墙'))
    }
    /// 墙面上留的门洞：左、上、宽、高。两边是墙面，上头是墙面或者墙顶，底下通到平地
    pub fn holes(&self) -> Vec<[i32; 4]> {
        let (w, h) = (self.rows.first().map_or(0, |r| r.chars().count()) as i32, self.rows.len() as i32);
        let gap = |x: i32, y: i32| self.tile([x, y]).is_some_and(|t| !t.1.solid);
        let roof = |x: i32, y: i32| self.tile([x, y]).is_some_and(|t| t.1.solid);
        let mut out = vec![];
        for y in 1..h {
            let mut x = 1;
            while x < w {
                let wide = (x..w).take_while(|&i| gap(i, y) && roof(i, y - 1)).count() as i32;
                let row = |y: i32| self.face(x - 1, y) && self.face(x + wide, y) && (x..x + wide).all(|i| gap(i, y));
                let tall = if wide > 0 { (y..h).take_while(|&j| row(j)).count() as i32 } else { 0 };
                // 屋里头四面是墙，不是门洞：洞底下得是敞开的平地
                let open = (x - 1..=x + wide).all(|i| self.tile([i, y + tall]).is_none_or(|t| !t.1.solid));
                if (1..=6).contains(&wide) && (1..=6).contains(&tall) && open {
                    out.push([x, y, wide, tall]);
                }
                x += wide.max(1);
            }
        }
        out
    }
    fn set(&mut self, x: i32, y: i32, to: char) {
        if let Some(r) = self.rows.get_mut(y as usize) {
            *r = r.chars().enumerate().map(|(i, c)| if i as i32 == x { to } else { c }).collect();
        }
    }
    /// 收下地图以后理一遍墙：该引擎接的写明白；画成大件的门洞改成真洞；洞边上多留的豁口拿墙补上。理过的再理一遍也不变
    pub fn mason(&mut self) {
        for t in self.tiles.values_mut().filter(|t| t.solid && t.edge.is_empty()) {
            let is = |v: &[&str]| v.iter().any(|c| t.name.contains(c));
            if is(&["墙"]) && !is(&["顶", "檐", "角", "垛", "头", "脊"]) {
                t.edge = if is(&["城墙", "城砖"]) { "城墙" } else { "墙" }.into();
            }
        }
        let (w, h) = (self.rows.first().map_or(0, |r| r.chars().count()) as i32, self.rows.len() as i32);
        // 垛口引擎来砌，画成图块的那一行换成墙顶
        for y in 1..h {
            for x in 0..w {
                let (Some((c, t)), Some((up, o))) = (self.tile([x, y]), self.tile([x, y - 1])) else { continue };
                if t.name.contains('垛') && !o.name.contains('垛') && up != c && self.face(x, y + 1) {
                    self.set(x, y, up);
                }
            }
        }
        // 门洞画成了大件：换成墙上的洞，上头至少留一行墙
        let mut made: Vec<[i32; 4]> = vec![];
        for k in self.big.keys().filter(|k| k.contains("门洞") || k.contains("洞门")).cloned().collect::<Vec<_>>() {
            let b = &self.big[&k];
            let ([bw, bh], ats) = (b.size, b.at.clone());
            let mut keep = vec![];
            for a in ats {
                let foot = a[1] + bh - 1;
                // 往两边找到墙
                let l = (1..8).find(|d| self.face(a[0] - d, foot)).map(|d| a[0] - d);
                let r = (0..8).find(|d| self.face(a[0] + bw + d, foot)).map(|d| a[0] + bw + d);
                let floor = self.tile([a[0] + bw / 2, foot + 1]).filter(|t| !t.1.solid).map(|t| t.0);
                let (Some(l), Some(_), Some(floor)) = (l, r, floor) else {
                    keep.push(a);
                    continue;
                };
                let tall = (0..12).take_while(|d| self.face(l, foot - d)).count() as i32;
                let top = a[1].max(foot - tall + 2);
                if top > foot {
                    keep.push(a);
                    continue;
                }
                for y in a[1]..=foot {
                    for x in a[0]..a[0] + bw {
                        let c = if y >= top { floor } else { self.tile([l, y]).map_or(floor, |t| t.0) };
                        self.set(x, y, c);
                    }
                }
                made.push([a[0], top, bw, foot - top + 1]);
            }
            if keep.is_empty() {
                self.big.remove(&k);
            } else {
                self.big.get_mut(&k).unwrap().at = keep;
            }
        }
        // 墙根那几行的豁口：贴着大件的、贴着门洞的，不是有意留的，补上
        let on = |s: &Self, x: i32, y: i32| {
            s.big.values().any(|b| {
                b.solid
                    && b.at.iter().any(|a| (0..b.size[0]).contains(&(x - a[0])) && (0..b.size[1]).contains(&(y - a[1])))
            })
        };
        let door =
            |x: i32, y: i32| made.iter().any(|m| (0..m[2]).contains(&(x - m[0])) && (0..m[3]).contains(&(y - m[1])));
        for y in 1..h {
            let mut x = 1;
            while x < w {
                let n = (x..w).take_while(|&i| !self.face(i, y)).count() as i32;
                let bound = n > 0 && n <= 16 && x + n < w && self.face(x - 1, y);
                let roof = bound && (x..x + n).all(|i| self.face(i, y - 1) || door(i, y - 1));
                if roof && (x..x + n).any(|i| door(i, y) || on(self, i, y)) {
                    let c = self.tile([x - 1, y]).unwrap().0;
                    for i in (x..x + n).filter(|&i| !door(i, y)).collect::<Vec<_>>() {
                        self.set(i, y, c);
                    }
                }
                x += n.max(1);
            }
        }
    }
}
impl World {
    /// 门窗嵌进墙上的洞：画得大了小了按洞口拉齐，拱门把两个肩膀裁掉
    pub(super) fn hang(&mut self, n: &str) {
        let Some(t) = self.things.get(n).filter(|t| t.actor.is_none() && t.holder.is_empty()) else { return };
        let (Some(p), Some(l)) = (t.pos, self.layout(&t.place)) else { return };
        if !DOORS.iter().any(|c| n.contains(c)) {
            return;
        }
        let near = |o: &[i32; 4]| (-1..=o[2]).contains(&(p[0] - o[0])) && (0..=o[3]).contains(&(p[1] - o[1]));
        let Some(o) = l.holes().into_iter().find(near) else { return };
        let arch = l.tile([o[0] - 1, o[1]]).is_some_and(|t| t.1.edge == "城墙");
        let (w, h) = ((o[2] * 16) as usize, (o[3] * 16) as usize);
        let Some(a) = self.art.get_mut(n).filter(|a| a.layout.is_none()) else { return };
        for f in &mut a.frames {
            let old: Vec<Vec<char>> = f.iter().map(|r| r.chars().collect()).collect();
            let (ow, oh) = (old.first().map_or(0, |r| r.len()), old.len());
            // 差得太远的不是这个洞的门
            if ow * 2 < w || oh * 2 < h || ow > w * 2 || oh > h * 2 {
                return;
            }
            *f =
                (0..h)
                    .map(|y| {
                        let r = &old[y * oh / h];
                        (0..w)
                            .map(|x| {
                                if arch && !inside(x as i32, y as i32, w as i32, h as i32) {
                                    '.'
                                } else {
                                    r[x * ow / w]
                                }
                            })
                            .collect()
                    })
                    .collect();
        }
        self.things.get_mut(n).unwrap().pos = Some([o[0] + (o[2] - 1) / 2, o[1] + o[3] - 1]);
    }
}
/// 拱门的轮廓：上头半圆，底下直的
pub fn inside(x: i32, y: i32, w: i32, h: i32) -> bool {
    (0..w).contains(&x) && y < h && bow(x, y, w, h) <= 0.0
}
/// 离拱门的边有多远：里头是负的，外头是正的
pub fn bow(x: i32, y: i32, w: i32, h: i32) -> f32 {
    let r = w as f32 / 2.0;
    let ry = r.min(h as f32 * 0.6);
    let (dx, dy) = (x as f32 + 0.5 - r, ry - y as f32 - 0.5);
    if dy <= 0.0 { dx.abs() - r } else { ((dx / r).powi(2) + (dy / ry).powi(2)).sqrt() * r - r }
}

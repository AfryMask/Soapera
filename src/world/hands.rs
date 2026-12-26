//! 拿在手里、背在身上的，画在哪儿：找到柄，放进手心。
use super::*;

impl World {
    /// 叠着的时候往前、往上挪几个点，画在不画在前面
    pub fn lean_of(&self, n: &str) -> ([i32; 2], bool) {
        let t = &self.things[n];
        if let (true, None, Some(g)) = (t.hand, t.lean, self.grip(n)) {
            return g;
        }
        let back = !t.holder.is_empty() && self.actor(&t.holder).is_some();
        let k = self.big(&t.holder);
        let mount = t.actor.is_some() && self.things.get(&t.holder).is_some_and(|h| h.ride > 0.0);
        let d = if let Some(up) = mount.then(|| self.saddle(&t.holder)).flatten() {
            return (t.lean.unwrap_or([0, up]), t.front.unwrap_or(true));
        } else if back {
            [-4 * k, 7 * k]
        } else if t.holder.is_empty() && !t.over {
            [0, 0]
        } else {
            [0, 5]
        };
        (t.lean.unwrap_or(d), t.front.unwrap_or(!back))
    }
    /// 骑上去脚底离地多高：找背上最凹的那一处，坐下去两条腿垂在两边；矮的、平的就站在上头
    fn saddle(&self, n: &str) -> Option<i32> {
        let [w, h, l, r, ..] = self.bounds(n)?;
        let f = &self.art[n].frames[0];
        let mid = (l + r) / 2;
        let back = (mid - 3..=mid + 3)
            .filter(|x| (0..w).contains(x))
            .filter_map(|x| f.iter().position(|row| row.chars().nth(x as usize).is_some_and(|c| c != '.')))
            .max()
            .map(|y| h - y as i32)?;
        Some(if back < 10 { back - 2 } else { back - 7 }.max(0))
    }
    /// 他手里拿着的
    pub fn hands(&self, who: &str) -> Vec<String> {
        self.things.iter().filter(|(_, t)| t.hand && t.holder == who).map(|(n, _)| n.clone()).collect()
    }
    /// 画出来的那一块，别管四周的空白：宽、高，左、右、上、下边在哪儿
    pub fn bounds(&self, n: &str) -> Option<[i32; 6]> {
        let f = self.art.get(n).filter(|a| a.layout.is_none())?.frames.first()?;
        let (h, w) = (f.len() as i32, f.iter().map(|r| r.chars().count()).max()? as i32);
        let (mut l, mut r, mut t, mut b) = (w, 0, h, 0);
        for (y, row) in f.iter().enumerate() {
            for (x, _) in row.chars().enumerate().filter(|(_, c)| *c != '.') {
                (l, r, t, b) = (l.min(x as i32), r.max(x as i32 + 1), t.min(y as i32), b.max(y as i32 + 1));
            }
        }
        (r > l).then_some([w, h, l, r, t, b])
    }
    /// 拿在手里画在哪儿。头一样伸在身前，第二样在另一只手，大件举过头顶；人倒了就落在他手边
    pub(super) fn grip(&self, n: &str) -> Option<([i32; 2], bool)> {
        let [w, h, l, r, t, b] = self.bounds(n)?;
        // 大个子的手也高、也远
        let k = self.big(&self.things[n].holder);
        if self.things.get(&self.things[n].holder).is_some_and(|o| o.down) {
            return Some(([r - w / 2 + 10 * k, b - h], true));
        }
        // 桌子、石头这种大件才举着；枪、棍、大刀再长也是握在手里
        if r - l > 20 * k && b - t > 14 * k && self.shaft(n).is_none() {
            return Some(([(l + r - w) / 2, 21 * k - (h - b)], true));
        }
        // 手心在身前 4 个点、离地 8 个点；东西握着的那一点放到手心里
        let first = self.hands(&self.things[n].holder).first().is_none_or(|x| x == n);
        let (x, y) = match self.hold(n) {
            Some([x, y]) => (if self.mirror(n) { w - x } else { x }, y),
            // 碗、信、帽子这些，前手拿着后边沿，后手拿着前边沿
            None => (if first { r + 1 } else { l }, (t + b) / 2 + 1),
        };
        Some(([if first { 4 * k } else { -4 * k } + x - w / 2, (8 * k - h + y).max(b - h)], first))
    }
    /// 手握着哪一点：道具组写了就照他的，没写就自己找。刀剑找护手那一头，别的长东西握下头；不长的没有
    pub(super) fn hold(&self, n: &str) -> Option<[i32; 2]> {
        let (own, long) = (self.art.get(n)?.hold, self.shaft(n));
        let k = self.things.get(n).map_or(1, |t| self.big(&t.holder)) as f32;
        let Some([tip, end, wide]) = long else { return own };
        let long = (tip[0] - end[0]).hypot(tip[1] - end[1]);
        let on = |f: f32| [0, 1].map(|i| (tip[i] + (end[i] - tip[i]) * f) as i32);
        // 枪、棍、长柄刀比人还高，握在杆子当中，不然整根都悬在头上
        if long > 20.0 * k && wide[0] < 0.45 {
            return Some(on(0.6));
        }
        own.or(Some(on(wide[1])))
    }
    /// 细长的东西：尖在哪儿、柄头在哪儿，最宽的那一段在几成的地方、手该握在几成的地方。不细长的没有
    fn shaft(&self, n: &str) -> Option<[[f32; 2]; 3]> {
        let a = self.art.get(n)?;
        let px: Vec<(f32, f32)> = a
            .frames
            .first()?
            .iter()
            .enumerate()
            .flat_map(|(y, r)| {
                r.chars().enumerate().filter(|(_, c)| *c != '.').map(move |(x, _)| (x as f32 + 0.5, y as f32 + 0.5))
            })
            .collect();
        let k = px.len().max(1) as f32;
        let (mx, my) = (px.iter().map(|p| p.0).sum::<f32>() / k, px.iter().map(|p| p.1).sum::<f32>() / k);
        if n.contains('弓') || n.contains('盾') {
            return Some([[mx, my], [mx, my], [0.5, 0.5]]);
        }
        let sum = |f: &dyn Fn(f32, f32) -> f32| px.iter().map(|p| f(p.0 - mx, p.1 - my)).sum::<f32>() / k;
        let (xx, yy, xy) = (sum(&|x, _| x * x), sum(&|_, y| y * y), sum(&|x, y| x * y));
        let d = ((xx - yy).powi(2) / 4.0 + xy * xy).sqrt();
        let (big, small) = ((xx + yy) / 2.0 + d, (xx + yy) / 2.0 - d);
        if big < small.max(0.3) * 3.0 {
            return None;
        }
        // 顺着长的那个方向量，下头算末尾
        let th = 0.5 * (2.0 * xy).atan2(xx - yy);
        let (mut ex, mut ey) = (th.cos(), th.sin());
        if ey < -0.05 {
            (ex, ey) = (-ex, -ey);
        }
        let along = |p: &(f32, f32)| (p.0 - mx) * ex + (p.1 - my) * ey;
        let (lo, hi) = px.iter().map(along).fold((f32::MAX, f32::MIN), |a, v| (a.0.min(v), a.1.max(v)));
        // 每一段有多宽，最宽的是护手
        let mut wide = vec![(f32::MAX, f32::MIN); (hi - lo) as usize + 1];
        for p in &px {
            let (i, v) = ((along(p) - lo) as usize, (p.1 - my) * ex - (p.0 - mx) * ey);
            wide[i] = (wide[i].0.min(v), wide[i].1.max(v));
        }
        let most = (0..wide.len()).max_by(|a, b| (wide[*a].1 - wide[*a].0).total_cmp(&(wide[*b].1 - wide[*b].0)))?
            as f32
            + 0.5;
        let pole = (most - 0.5) / (hi - lo);
        let blade = ["剑", "刀", "匕", "刃"].iter().any(|c| n.contains(c));
        let at = if !blade {
            hi - (hi - lo) * 0.25
        } else if most * 2.0 < hi - lo {
            lo + (most / 2.0).clamp(1.0, 3.5)
        } else {
            hi - ((hi - lo - most) / 2.0).clamp(1.0, 3.5)
        };
        let on = |v: f32| [mx + ex * v, my + ey * v];
        // 手握着的那头是柄，另一头是尖
        if at < (lo + hi) / 2.0 {
            return Some([on(hi), on(lo), [1.0 - pole, (hi - at) / (hi - lo)]]);
        }
        Some([on(lo), on(hi), [pole, (at - lo) / (hi - lo)]])
    }
    /// 画反了：该冲着前头（左边）的那一头冲着右边，拿的时候翻过来
    pub fn mirror(&self, n: &str) -> bool {
        let (Some([x, _]), Some([_, _, l, r, _, _])) = (self.hold(n), self.bounds(n)) else { return false };
        let back = self.things.get(n).is_some_and(|t| self.hands(&t.holder).first().is_some_and(|f| f != n));
        (l + r > 2 * x + 3) != (back && (l + r - 2 * x).abs() > 3)
    }
}

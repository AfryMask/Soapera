//! 谁占哪几格：能不能站、怎么走、被谁堵着、挨着谁。
use super::*;

impl World {
    /// 个头是平常人的几倍
    pub fn big(&self, n: &str) -> i32 {
        self.actor(n).map_or(1, |a| a.size.clamp(1, 3))
    }
    /// 脚底下占哪几列，从他站的那一格算起。大个子占得宽
    pub fn feet(&self, n: &str) -> &'static [i32] {
        [&[0][..], &[0, 1], &[-1, 0, 1]][self.big(n) as usize - 1]
    }
    /// 他占着的格子；在别人身上的，算底下那个人的
    pub fn cells_of(&self, n: &str) -> Vec<[i32; 2]> {
        let under = self.under(n);
        let n = under.last().map_or(n, |s| s.as_str());
        self.pos_of(n).map_or(vec![], |p| self.feet(n).iter().map(|d| [p[0] + d, p[1]]).collect())
    }
    /// 大个子站在 p，两边伸出去的脚有没有地方；过道、门口窄，挤一挤也让过
    pub(super) fn roomy(&self, place: &str, p: [i32; 2], me: &str) -> bool {
        self.feet(me).iter().all(|d| *d == 0 || !self.wall(place, [p[0] + d, p[1]])) || self.choke(place, p, me)
    }
    /// 画多宽多高；还没画的按一格算
    pub(super) fn size(&self, n: &str) -> (i32, i32) {
        let man = self.actor(n).is_some();
        if self.big(n) > 1 {
            return (16 * self.big(n), 24 * self.big(n));
        }
        self.art
            .get(n)
            .and_then(|a| a.frames.first())
            .filter(|f| !f.is_empty())
            .map_or((16, if man { 24 } else { 16 }), |f| (f[0].chars().count() as i32, f.len() as i32))
    }
    /// 躺在地上的人，死的活的都算：不挡路，迈得过去
    pub fn lying(&self, n: &str) -> bool {
        self.things
            .get(n)
            .is_some_and(|t| if t.actor.is_some() { t.down } else { t.body || self.art.get(n).is_some_and(|a| a.left) })
    }
    /// 占几格宽、几格高
    pub(super) fn cells(&self, n: &str) -> [i32; 2] {
        let (w, h) = self.size(n);
        [((w + 4) / 16).max(1), ((h + 4) / 16).max(1)]
    }
    /// 摆在地上的大件要跟格子对齐：占双数格的往右挪半格，底边落在格子线上
    pub fn shift(&self, n: &str) -> [i32; 2] {
        if self.big(n) > 1 {
            return [if self.big(n) == 2 { 8 } else { 0 }, 0];
        }
        if self.things.get(n).is_none_or(|t| t.actor.is_some() || !t.holder.is_empty() || t.ride > 0.0) {
            return [0, 0];
        }
        let [w, h] = self.cells(n);
        [if w % 2 == 0 { 8 } else { 0 }, (w > 1 && h > 1) as i32]
    }
    /// 跟洞口一样大的东西（门、窗、栅栏），正好嵌进去
    pub fn snug(&mut self, n: &str) {
        self.hang(n);
        let Some(t) = self.things.get(n).filter(|t| t.actor.is_none() && t.holder.is_empty() && t.ride == 0.0) else {
            return;
        };
        let (Some(p), Some(l), [w, h]) = (t.pos, self.layout(&t.place), self.cells(n)) else { return };
        if !self.art.contains_key(n) {
            return;
        }
        if let Some([x, y, a, b]) = [p, [p[0], p[1] - 1]]
            .into_iter()
            .filter_map(|p| l.hole(p))
            .find(|o| (o[2] - w).abs() <= (w > 1) as i32 && (o[3] - h).abs() <= 1 && w * h > 1)
        {
            self.things.get_mut(n).unwrap().pos = Some([x + (a - w).max(0) / 2 + (w - 1) / 2, y + b - 1]);
        }
    }
    /// 哪些地名从别处走不过去，得导演把人挪上去
    pub fn cut_off(&self, map: &str) -> String {
        let Some(l) = self.layout(map) else { return String::new() };
        let all: Vec<_> = l.spots.iter().collect();
        let off: Vec<&str> = all
            .iter()
            .filter(|(_, p)| {
                all.iter().filter(|(_, q)| p != q && !self.route(**p, **q, |c| !l.solid(c)).is_empty()).count() * 2
                    < all.len() - 1
            })
            .map(|(k, _)| k.as_str())
            .collect();
        if off.is_empty() {
            String::new()
        } else {
            format!("。走不过去、要用 force 挪的：{}", off.join("、"))
        }
    }
    /// 名字像门窗、要嵌进地图洞口的：洞口多宽多高。地图只打了样也算得出来；None 是地图还没影
    pub fn opening(&self, n: &str) -> Option<Option<[i32; 2]>> {
        let Some(t) = self
            .things
            .get(n)
            .filter(|t| t.actor.is_none() && !t.place.is_empty() && DOORS.iter().any(|c| n.contains(c)))
        else {
            return Some(None);
        };
        let l = self.layout(&t.place).or_else(|| self.drafts.get(&t.place)?.0.layout.as_ref())?;
        let p = t.pos.or_else(|| match &t.at {
            Value::String(s) => l.spots.get(s).copied(),
            v => Some([v[0].as_i64()? as i32, v[1].as_i64()? as i32]),
        });
        Some(
            p.and_then(|p| [p, [p[0], p[1] - 1]].into_iter().find_map(|p| l.hole(p)))
                .filter(|o| o[2] * o[3] > 1)
                .map(|o| [o[2], o[3]]),
        )
    }
    /// 摆在 p 这一格时，画出来占哪一块：左、上、右、下
    pub(super) fn frame(&self, n: &str, p: [i32; 2]) -> [i32; 4] {
        let ([dx, dy], (w, h)) = (self.shift(n), self.size(n));
        let (x, y) = (p[0] * 16 + 8 + dx, p[1] * 16 + 15 + dy);
        [x - w / 2, y - h, x + w / 2, y]
    }
    /// 东西摆在 q，底下压不压着 p 这一格
    pub(super) fn covers(&self, n: &str, q: [i32; 2], p: [i32; 2]) -> bool {
        let f = self.frame(n, q);
        q[1] == p[1] && f[0].max(p[0] * 16 + 2) + 4 <= f[2].min(p[0] * 16 + 14)
    }
    /// 露在台面上的，除了自己
    pub(super) fn others<'a>(
        &'a self,
        place: &'a str,
        me: &'a str,
    ) -> impl Iterator<Item = (&'a String, &'a Thing, [i32; 2])> {
        self.things
            .iter()
            .filter(move |(n, t)| *n != me && t.place == place && t.holder.is_empty() && !t.hidden)
            .filter_map(|(n, t)| Some((n, t, t.pos?)))
    }
    pub(super) fn wall(&self, place: &str, p: [i32; 2]) -> bool {
        let Some(l) = self.layout(place) else { return false };
        l.solid(p)
    }
    /// 过道口上的格子：堵上了两边就不通，所以摆了东西也让人过
    pub(super) fn choke(&self, place: &str, p: [i32; 2], me: &str) -> bool {
        if self
            .layout(place)
            .is_some_and(|l| l.spots.iter().any(|(k, q)| *q == p && k != place && self.layout(k).is_some()))
        {
            return true;
        }
        let ring = [[0, -1], [1, -1], [1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0], [-1, -1]].map(|d| {
            let q = [p[0] + d[0], p[1] + d[1]];
            !self.wall(place, q)
                && !self
                    .others(place, me)
                    .any(|(n, t, at)| t.actor.is_none() && !self.lying(n) && self.covers(n, at, q))
        });
        let gaps = (0..8).filter(|&i| ring[i] && !ring[(i + 1) % 8]).count();
        gaps > 1
    }
    /// 人能不能站在 p：墙、人、东西都占地方
    pub fn free(&self, place: &str, p: [i32; 2], me: &str) -> bool {
        if self.layout(place).is_none() {
            return true;
        }
        let mine: Vec<[i32; 2]> = self.feet(me).iter().map(|d| [p[0] + d, p[1]]).collect();
        !self.wall(place, p)
            && self.roomy(place, p, me)
            && !self.things.iter().any(|(n, t)| {
                n != me
                    && t.place == place
                    && t.holder.is_empty()
                    && t.pos
                        .is_some_and(|q| q[1] == p[1] && self.feet(n).iter().any(|d| mine.contains(&[q[0] + d, q[1]])))
                    && !self.lying(n)
                    && (t.solid || (t.actor.is_some() && !t.down && !(t.over && self.actor(me).is_none())))
            })
            && !self.others(place, me).any(|(n, t, q)| {
                t.actor.is_none()
                    && !self.lying(n)
                    && mine.iter().any(|m| self.covers(n, q, *m))
                    && !self.choke(place, p, n)
            })
    }
    /// 摆在这儿行不行。人不踩东西，东西不压人
    pub(super) fn fits(&self, place: &str, p: [i32; 2], me: &str) -> bool {
        if self.things.get(me).is_some_and(|t| t.actor.is_some() || t.solid) {
            return self.free(place, p, me);
        }
        self.lying(me)
            || !self.others(place, me).any(|(_, t, q)| t.actor.is_some() && !t.down && !t.over && self.covers(me, p, q))
    }
    /// 画出来会不会跟别的叠上：人比格子高，会挡住身后的脸和东西
    pub(super) fn crowd(&self, place: &str, p: [i32; 2], me: &str) -> bool {
        let man = self.actor(me).is_some();
        let a = self.frame(me, p);
        self.others(place, me).any(|(n, t, q)| {
            let b = self.frame(n, q);
            !self.lying(n)
                && !self.lying(me)
                && (man || t.actor.is_some())
                && a[0].max(b[0]) + 4 < a[2].min(b[2])
                && a[1].max(b[1]) + 4 < a[3].min(b[3])
        })
    }
    /// 跟 p 连成一片、中间不隔墙的格子。p 自己是墙，就从离它最近的空地算起
    fn region(&self, place: &str, p: [i32; 2]) -> HashSet<[i32; 2]> {
        let Some(l) = self.layout(place) else { return Default::default() };
        let all =
            l.rows.iter().enumerate().flat_map(|(y, r)| (0..r.chars().count()).map(move |x| [x as i32, y as i32]));
        let open: HashSet<[i32; 2]> = all.filter(|q| !l.solid(*q)).collect();
        let far = |q: &[i32; 2]| ((q[0] - p[0]).pow(2) + (q[1] - p[1]).pow(2), *q);
        let mut todo: Vec<_> = open.iter().copied().min_by_key(far).into_iter().collect();
        let mut out: HashSet<_> = todo.iter().copied().collect();
        while let Some([x, y]) = todo.pop() {
            for q in [[x + 1, y], [x - 1, y], [x, y + 1], [x, y - 1]] {
                if open.contains(&q) && out.insert(q) {
                    todo.push(q);
                }
            }
        }
        out
    }
    /// 离 p 最近、站得下的一格。先在这一片里找，别隔着墙：城楼上挤不下，不能挪到城门洞里去
    pub fn near(&self, place: &str, p: [i32; 2], me: &str) -> Option<[i32; 2]> {
        let here = self.region(place, p);
        self.nearest(place, p, me, |q| here.contains(&q)).or_else(|| self.nearest(place, p, me, |_| true))
    }
    fn nearest(&self, place: &str, p: [i32; 2], me: &str, ok: impl Fn([i32; 2]) -> bool) -> Option<[i32; 2]> {
        let mut best: Option<(i32, [i32; 2])> = None;
        let l = self.layout(place)?;
        let man = self.actor(me).is_some();
        for (y, r) in l.rows.iter().enumerate() {
            for x in 0..r.chars().count() {
                let q = [x as i32, y as i32];
                let d = (q[0] - p[0]).pow(2)
                    + (q[1] - p[1]).pow(2)
                    + if self.crowd(place, q, me) { 7 } else { 0 }
                    + if man && q != p && self.choke(place, q, me) { 7 } else { 0 };
                // 东西找地方，别摞在别的东西上，也别堵着过道
                let ok = || {
                    ok(q)
                        && self.free(place, q, me)
                        && self.fits(place, q, me)
                        && (man || (!self.choke(place, q, me) && !self.others(place, me).any(|(_, _, o)| o == q)))
                };
                if best.is_none_or(|(b, _)| d < b) && ok() {
                    best = Some((d, q));
                }
            }
        }
        best.map(|(_, q)| q)
    }
    /// 把导演写的位置变成格子。地图还没画好就先记着
    pub fn locate(&self, name: &str, place: &str, at: &Value) -> Result<Option<[i32; 2]>, String> {
        let Some(l) = self.layout(place) else { return Ok(None) };
        let over = self.things.get(name).is_some_and(|t| t.over);
        let solo = self.things.get(name).is_some_and(|t| t.actor.is_some() || t.solid);
        match at {
            Value::Array(a) if a.len() == 2 => {
                let p = [a[0].as_i64().unwrap_or(-1) as i32, a[1].as_i64().unwrap_or(-1) as i32];
                let (w, h) = (l.rows[0].chars().count(), l.rows.len());
                if p[0] < 0 || p[1] < 0 || p[0] as usize >= w || p[1] as usize >= h {
                    return Err(format!("“{place}”只有 {w} 列 {h} 行，从 0 数起，没有 {p:?} 这一格"));
                }
                if over {
                    return Ok(Some(p));
                }
                if solo && !self.free(place, p, name) {
                    return Err(format!("{p:?} 这一格站不下，最近的空格是 {:?}", self.near(place, p, name)));
                }
                // 东西可以摆在柜台、桌子上，就是别叠着人
                Ok(if self.crowd(place, p, name) || !self.fits(place, p, name) {
                    self.near(place, p, name).or(Some(p))
                } else {
                    Some(p)
                })
            }
            Value::String(s) if !s.is_empty() => {
                let spot = l.spots.get(s).copied();
                let p = spot.or_else(|| Some(s).filter(|s| self.place_of(s) == place).and_then(|s| self.pos_of(s)));
                let Some(p) = p else {
                    return Err(format!(
                        "“{place}”里没有“{s}”这个地方，也没有这样东西。有名字的地方：{}",
                        l.spots.keys().cloned().collect::<Vec<_>>().join("、")
                    ));
                };
                // 摆在另一样东西上面可以，压着人不行
                if over || !solo && self.fits(place, p, name) && !self.crowd(place, p, name) {
                    Ok(Some(p))
                } else {
                    Ok(self.near(place, p, name).or(Some(p)))
                }
            }
            _ => {
                let c = [l.rows[0].chars().count() as i32 / 2, l.rows.len() as i32 / 2];
                Ok(self.near(place, c, name))
            }
        }
    }
    /// 地图画好了，把早先摆在这里的都落到格子上；落不了的随便找一格，报上去
    pub fn settle(&mut self, place: &str) -> Vec<String> {
        let mut lost = vec![];
        for n in self.inside(place) {
            // 改画的时候，还站得住的就别挪
            if self.things[&n].pos.is_some_and(|p| self.things[&n].over || self.fits(place, p, &n)) {
                continue;
            }
            let at = self.things[&n].at.clone();
            let p = match self.locate(&n, place, &at) {
                Ok(p) => p,
                Err(_) => {
                    lost.push(n.clone());
                    self.locate(&n, place, &Value::Null).unwrap_or(None)
                }
            };
            self.things.get_mut(&n).unwrap().pos = p;
        }
        for n in self.inside(place) {
            self.snug(&n);
        }
        lost
    }
    /// 翻开旧戏，或者一样东西刚画好、比原先大：重新看一遍有没有压着人
    pub fn tidy(&mut self) {
        let all: Vec<String> = self.art.iter().filter(|(_, a)| a.layout.is_some()).map(|(n, _)| n.clone()).collect();
        for p in all {
            if let Some(l) = self.art.get_mut(&p).and_then(|a| a.layout.as_mut()) {
                l.mason();
                let cut = l.trim();
                for t in self.things.values_mut().filter(|t| t.place == p) {
                    for y in &cut {
                        t.pos.iter_mut().filter(|q| q[1] >= *y).for_each(|q| q[1] -= 1);
                        if let Some(v) = t.at.get(1).and_then(Value::as_i64).filter(|v| *v >= *y as i64) {
                            t.at[1] = (v - 1).into();
                        }
                    }
                }
            }
            // 早先隔着墙挪错了地方的东西，照导演写的地名重新摆
            for n in self.inside(&p) {
                let t = &self.things[&n];
                let spot = t.at.as_str().and_then(|s| self.layout(&p)?.spots.get(s).copied());
                if let (None, false, Some(at), Some(s)) = (&t.actor, t.solid || t.over, t.pos, spot)
                    && !self.wall(&p, at)
                    && !self.region(&p, s).contains(&at)
                {
                    self.things.get_mut(&n).unwrap().pos = None;
                }
            }
            self.settle(&p);
        }
    }
    /// 从 a 走到 b 经过的格子，绕开 avoid 和地上的东西；实在绕不过东西才从上面过。走不通就是空的
    pub fn path(&self, place: &str, a: [i32; 2], b: [i32; 2], avoid: &[[i32; 2]], me: &str) -> Vec<[i32; 2]> {
        if self.layout(place).is_none() {
            return vec![];
        }
        let feet = self.feet(me);
        let ok = |p: [i32; 2]| {
            !self.wall(place, p) && !feet.iter().any(|d| avoid.contains(&[p[0] + d, p[1]])) && self.roomy(place, p, me)
        };
        let full: std::collections::HashSet<[i32; 2]> = self
            .others(place, "")
            .filter(|(n, t, _)| t.actor.is_none() && !self.lying(n))
            .flat_map(|(n, _, q)| (-3..=3).map(move |d| [q[0] + d, q[1]]).filter(move |p| self.covers(n, q, *p)))
            .collect();
        let way = self.route(a, b, |p| ok(p) && !feet.iter().any(|d| full.contains(&[p[0] + d, p[1]])));
        if way.is_empty() { self.route(a, b, ok) } else { way }
    }
    /// me 从 a 走不走得到 b。走不到是因为有人堵着，就说是谁
    pub fn blocked(&self, place: &str, a: [i32; 2], b: [i32; 2], me: &str) -> Vec<String> {
        let men: Vec<(&String, [i32; 2])> = self
            .others(place, me)
            .filter(|(_, t, _)| t.actor.is_some())
            .flat_map(|(n, _, _)| self.cells_of(n).into_iter().map(move |q| (n, q)))
            .collect();
        let cells: Vec<[i32; 2]> = men.iter().map(|m| m.1).collect();
        if a == b || self.layout(place).is_none() || !self.path(place, a, b, &cells, me).is_empty() {
            return vec![];
        }
        // 谁一让开就通了，就是谁堵的
        let mut who: Vec<String> = men
            .iter()
            .filter(|m| {
                !self
                    .path(place, a, b, &men.iter().filter(|o| o.0 != m.0).map(|o| o.1).collect::<Vec<_>>(), me)
                    .is_empty()
            })
            .map(|m| m.0.clone())
            .collect();
        who.dedup();
        if !who.is_empty() {
            return who;
        }
        // 几个人一起堵的：没人的时候要从哪儿过，站在那条路上的都算
        let way = self.path(place, a, b, &[], me);
        let feet = self.feet(me);
        who.extend(
            men.into_iter()
                .filter(|m| way.iter().any(|q| feet.iter().any(|d| [q[0] + d, q[1]] == m.1)))
                .map(|m| m.0.clone()),
        );
        who.dedup();
        who
    }
    pub(super) fn route(&self, a: [i32; 2], b: [i32; 2], ok: impl Fn([i32; 2]) -> bool) -> Vec<[i32; 2]> {
        let mut from = std::collections::HashMap::from([(b, b)]);
        let mut todo = std::collections::VecDeque::from([b]);
        while let Some(p) = todo.pop_front() {
            if p == a {
                let (mut out, mut p) = (vec![], a);
                while p != b {
                    p = from[&p];
                    out.push(p);
                }
                return out;
            }
            for q in [[p[0] + 1, p[1]], [p[0] - 1, p[1]], [p[0], p[1] + 1], [p[0], p[1] - 1]] {
                if (ok(q) || q == a) && !from.contains_key(&q) {
                    from.insert(q, p);
                    todo.push_back(q);
                }
            }
        }
        vec![]
    }
    /// 离他两格以内、看得见的
    pub fn beside(&self, n: &str) -> Vec<String> {
        let mine = self.cells_of(n);
        self.present(&self.place_of(n))
            .into_iter()
            .filter(|o| {
                o != n
                    && !self.things[o].hidden
                    && self
                        .cells_of(o)
                        .iter()
                        .any(|q| mine.iter().any(|p| (q[0] - p[0]).abs().max((q[1] - p[1]).abs()) <= 2))
            })
            .collect()
    }
    /// 他面朝哪边，正前方两格以内是谁、是什么
    pub fn facing(&self, n: &str) -> String {
        let (Some(t), mine) = (self.things.get(n), self.cells_of(n)) else { return String::new() };
        let f = t.turn.unwrap_or(t.face);
        if f == [0, 0] || t.down || mine.is_empty() {
            return String::new();
        }
        let here = self.present(&self.place_of(n));
        let hit = (1..=2).find_map(|i| {
            let q: Vec<[i32; 2]> = mine.iter().map(|p| [p[0] + f[0] * i, p[1] + f[1] * i]).collect();
            let v: Vec<_> = here
                .iter()
                .filter(|o| *o != n && !self.things[*o].hidden && self.cells_of(o).iter().any(|c| q.contains(c)))
                .cloned()
                .collect();
            (!v.is_empty()).then(|| v.join("、"))
        });
        format!(
            "他面朝{}，正前方{}；",
            WAYS.iter().find(|w| w.1 == f).map_or("", |w| w.0),
            hit.map_or("两格内没有人和东西".into(), |v| format!("是{v}"))
        )
    }
}

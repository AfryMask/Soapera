//! 账本。人、沙发、宗门、一段关系，全是“东西”。
mod hands;
mod space;
mod wall;
pub use wall::{DOORS, bow};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Actor {
    /// 个头：1 是平常人，2 是两倍，3 是三倍；0 当 1 算
    pub size: i32,
    pub appearance: String,
    pub brief: String,
    pub active: bool,
    pub player: bool,
    pub memory: Vec<Memo>,
    /// 前面多少条已经告诉过他了
    pub told: usize,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Memo {
    pub when: String,
    pub text: String,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Thing {
    /// 在哪样东西里面，空着就是不在场
    pub place: String,
    /// 导演写的位置：[列,行]、地名，或者挨着谁
    pub at: Value,
    pub pos: Option<[i32; 2]>,
    /// 在谁身上：东西拿着揣着，人背着抱着
    pub holder: String,
    /// 倒在地上：人昏了、死了、被打趴下，东西翻了
    pub down: bool,
    /// 是具尸体：原先是演员，人留在原地，不再是演员
    pub body: bool,
    /// 拿在手里，看得见；揣着、挂着、收起来的不画
    pub hand: bool,
    /// 脸朝哪边：[-1,0] 左、[1,0] 右、[0,-1] 上、[0,1] 下。玩家是最后按的那个方向
    pub face: [i32; 2],
    /// 导演要他转过去，走到了再转
    pub turn: Option<[i32; 2]>,
    /// 人在别人身上时画在哪儿：往他脸朝的那边、往上，各几个点
    pub lean: Option<[i32; 2]>,
    /// 画在底下那个的前面还是后面；不写就是背在后头、坐在前头
    pub front: Option<bool>,
    /// 不是在上面，是在里面：跳进井里、钻进柜子，到了就看不见
    pub within: bool,
    /// 就在那一格上，不管底下是什么：坐在画进地图的椅子上
    pub over: bool,
    /// 骑上去、开起来有走路几倍快；0 是骑不走的
    pub ride: f32,
    pub props: Map<String, Value>,
    /// 每个钟头涨多少
    pub rate: BTreeMap<String, f64>,
    /// 到了这个值就叫导演
    pub wake: BTreeMap<String, f64>,
    pub solid: bool,
    pub hidden: bool,
    pub actor: Option<Actor>,
}
pub const WAYS: [(&str, [i32; 2]); 4] = [("左", [-1, 0]), ("右", [1, 0]), ("上", [0, -1]), ("下", [0, 1])];
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tile {
    pub name: String,
    pub solid: bool,
    pub px: Vec<String>,
    /// 打样的时候写的：画成什么样
    pub desc: String,
    /// 边由引擎接的：平（路、草、雪）、沉（沟、水、坑）、高（台子、土坡），墙、城墙（正面，垛口、墙根、门洞引擎砌）；不写就是不接
    pub edge: String,
}
/// 占好几格的大件：整张画，整张贴，不切块
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Big {
    /// 几格宽、几格高
    pub size: [i32; 2],
    /// 左上角在哪几格
    pub at: Vec<[i32; 2]>,
    pub solid: bool,
    pub px: Vec<String>,
    pub desc: String,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Layout {
    pub tiles: BTreeMap<String, Tile>,
    pub ground: String,
    pub rows: Vec<String>,
    pub spots: BTreeMap<String, [i32; 2]>,
    #[serde(default)]
    pub big: BTreeMap<String, Big>,
}
impl Layout {
    pub fn tile(&self, p: [i32; 2]) -> Option<(char, &Tile)> {
        let c = self.rows.get(usize::try_from(p[1]).ok()?)?.chars().nth(usize::try_from(p[0]).ok()?)?;
        Some((c, self.tiles.get(&c.to_string())?))
    }
    /// 过不去：墙、挡路的大件、地图外头
    pub fn solid(&self, p: [i32; 2]) -> bool {
        let Some((_, t)) = self.tile(p) else { return true };
        let on = |b: &Big| {
            b.at.iter().any(|a| (0..b.size[0]).contains(&(p[0] - a[0])) && (0..b.size[1]).contains(&(p[1] - a[1])))
        };
        // 墙上贴了门洞、楼梯，那几格就走得通
        let way = |k: &str| ["门", "洞", "梯", "马道", "桥"].iter().any(|c| k.contains(c)) && !k.contains('窗');
        self.big.values().any(|b| b.solid && on(b))
            || (t.solid && !self.big.iter().any(|(k, b)| !b.solid && way(k) && on(b)))
    }
    /// 还没画的：图块写字符，大件写“大件:名字”
    pub fn blank(&self) -> Vec<String> {
        self.tiles
            .iter()
            .filter(|(_, t)| t.px.is_empty())
            .map(|(k, _)| k.clone())
            .chain(self.big.iter().filter(|(_, b)| b.px.is_empty()).map(|(k, _)| format!("大件:{k}")))
            .collect()
    }
    /// p 这一格在一个方方正正的洞口里：左、上、宽、高
    pub fn hole(&self, p: [i32; 2]) -> Option<[i32; 4]> {
        let has = |o: &[i32; 4]| (0..o[2]).contains(&(p[0] - o[0])) && (0..o[3]).contains(&(p[1] - o[1]));
        if let Some(o) = self.holes().into_iter().find(has) {
            return Some(o);
        }
        for b in self.big.values() {
            if let Some(a) =
                b.at.iter().find(|a| (0..b.size[0]).contains(&(p[0] - a[0])) && (0..b.size[1]).contains(&(p[1] - a[1])))
            {
                return Some([a[0], a[1], b.size[0], b.size[1]]);
            }
        }
        // 单画了一种图块、方方正正的一小片
        let c = self.tile(p)?.0;
        if c.to_string() != self.ground {
            let (mut seen, mut todo) = (HashSet::from([p]), vec![p]);
            while let Some([x, y]) = todo.pop().filter(|_| seen.len() < 30) {
                for q in [[x + 1, y], [x - 1, y], [x, y + 1], [x, y - 1]] {
                    if self.tile(q).is_some_and(|t| t.0 == c) && seen.insert(q) {
                        todo.push(q);
                    }
                }
            }
            let span = |i: usize| (seen.iter().map(|q| q[i]).min().unwrap(), seen.iter().map(|q| q[i]).max().unwrap());
            let ((l, r), (t, b)) = (span(0), span(1));
            if seen.len() > 1 && seen.len() < 30 && seen.len() as i32 == (r - l + 1) * (b - t + 1) {
                return Some([l, t, r - l + 1, b - t + 1]);
            }
        }
        // 墙上留的空当：左右、上头都到了别的图块，一行行一样宽
        let name = &self.tile(p)?.1.name;
        let mine = |x: i32, y: i32| self.tile([x, y]).is_some_and(|t| t.1.name == *name && !t.1.solid);
        let run = |y: i32| {
            if !mine(p[0], y) {
                return None;
            }
            let l = (0..8).find(|d| !mine(p[0] - d - 1, y)).map(|d| p[0] - d)?;
            let r = (0..8).find(|d| !mine(p[0] + d + 1, y)).map(|d| p[0] + d)?;
            (r - l < 6 && (self.solid([l - 1, y]) || self.solid([r + 1, y]))).then_some((l, r))
        };
        let (l, r) = run(p[1])?;
        let same = |y: &i32| run(*y) == Some((l, r));
        let t = (p[1] - 6..=p[1]).rev().take_while(same).last()?;
        let b = (p[1]..p[1] + 6).take_while(same).last()?;
        (b - t < 6 && !(l..=r).any(|x| mine(x, t - 1))).then_some([l, t, r - l + 1, b - t + 1])
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Art {
    /// 拿在手里时握着哪一点：列、行
    pub hold: Option<[i32; 2]>,
    pub palette: BTreeMap<String, String>,
    pub frames: Vec<Vec<String>>,
    /// 人是朝左画的，朝右就翻过来。早先的存档画的是正面，没有这一项
    #[serde(default)]
    pub left: bool,
    /// 人的正面、背影，跟侧面一样大。空着就是还没画，先用侧面顶着
    #[serde(default)]
    pub front: Vec<String>,
    #[serde(default)]
    pub back: Vec<String>,
    pub layout: Option<Layout>,
}
/// 发生过的事。secret 的不给玩家看
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Line {
    pub when: String,
    pub kind: String,
    pub who: String,
    pub to: String,
    pub place: String,
    pub text: String,
    pub secret: bool,
    /// 怎么说出来的，配音照这个念
    #[serde(default)]
    pub tone: String,
}
/// 要画面去做的一下。账本变了也算一下：画面照先后一样样演，没演到的，看上去还是原先的样子
#[derive(Clone, Default)]
pub struct Fx {
    /// 排在经过的第几条后头
    pub after: usize,
    pub kind: String,
    pub at: String,
    pub text: String,
    pub color: String,
    /// 账本变了的，原先什么样；原先没有就空着
    pub old: Option<Thing>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Alarm {
    pub at: f64,
    pub why: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct World {
    pub title: String,
    pub things: BTreeMap<String, Thing>,
    pub art: BTreeMap<String, Art>,
    pub palette: BTreeMap<String, String>,
    pub log: Vec<Line>,
    pub script: String,
    pub panels: BTreeMap<String, Value>,
    pub hint: String,
    /// 开戏以来过了几个钟头
    pub hours: f64,
    pub clock: String,
    /// 现实一秒，戏里过几分钟
    pub speed: f64,
    /// 没人动静，几秒叫一次导演；0 就照平常
    pub beat: f32,
    pub stopped: Option<String>,
    pub alarms: Vec<Alarm>,
    pub curtain: bool,
    pub ended: bool,
    /// 谁是什么声音：描述，和定嗓子的那句话
    pub voices: BTreeMap<String, [String; 2]>,
    /// 曲子：名字、描述
    pub tunes: BTreeMap<String, String>,
    /// 音效：名字、英文描述、几秒
    pub noises: BTreeMap<String, (String, f64)>,
    /// 特效：名字，几层东西；loop 的写一圈几秒
    pub magic: BTreeMap<String, (Value, Option<f32>)>,
    /// 一直挂着的特效：哪种、在谁身上
    pub aura: Vec<[String; 2]>,
    /// 正在放哪一首，空着就是没放
    pub tune: String,
    /// 玩家嫌吵，关了配音、关了音乐
    pub no_voice: bool,
    pub no_music: bool,
    /// 剧组正在忙的和忙完的：说法、完了没有
    #[serde(skip)]
    pub jobs: Vec<(String, bool)>,
    /// 等着画面去做的效果：哪种、在哪、什么字、什么颜色
    #[serde(skip)]
    pub fx: Vec<Fx>,
    /// 正在现场做的招：哪种、谁放的、打向谁
    #[serde(skip)]
    pub asked: Vec<[String; 3]>,
    /// 只打了样、图块还没画的地图，外加分几份画：每份画什么、有哪几块
    #[serde(skip)]
    pub drafts: BTreeMap<String, (Art, Vec<(String, Vec<String>)>)>,
    /// 画换过几回，画面好知道该重画
    #[serde(skip)]
    pub rev: u32,
}
impl Default for World {
    fn default() -> Self {
        World {
            title: String::new(),
            things: BTreeMap::new(),
            art: BTreeMap::new(),
            palette: BTreeMap::new(),
            log: vec![],
            script: String::new(),
            panels: BTreeMap::new(),
            hint: String::new(),
            hours: 0.0,
            clock: String::new(),
            speed: 0.1,
            beat: 0.0,
            stopped: None,
            alarms: vec![],
            curtain: true,
            ended: false,
            voices: BTreeMap::new(),
            tunes: BTreeMap::new(),
            tune: String::new(),
            noises: BTreeMap::new(),
            magic: BTreeMap::new(),
            aura: vec![],
            no_voice: false,
            no_music: false,
            jobs: vec![],
            fx: vec![],
            asked: vec![],
            drafts: BTreeMap::new(),
            rev: 0,
        }
    }
}

pub fn show(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Bool(true) => "是".into(),
        Value::Bool(false) => "否".into(),
        Value::Number(n) => {
            n.as_f64().filter(|f| f.fract() != 0.0).map(|f| format!("{f:.1}")).unwrap_or_else(|| n.to_string())
        }
        v => v.to_string(),
    }
}

impl World {
    pub fn when(&self) -> String {
        let m = (self.hours * 60.0).round() as i64;
        let gone = if m >= 1440 {
            format!("第{}天{}时{}分", m / 1440 + 1, m / 60 % 24, m % 60)
        } else {
            format!("{}时{}分", m / 60, m % 60)
        };
        if self.clock.is_empty() { format!("开戏后{gone}") } else { format!("{}（开戏后{gone}）", self.clock) }
    }
    pub fn actor(&self, n: &str) -> Option<&Actor> {
        self.things.get(n)?.actor.as_ref()
    }
    pub fn player(&self) -> Option<String> {
        self.things.iter().find(|(_, t)| t.actor.as_ref().is_some_and(|a| a.player)).map(|(n, _)| n.clone())
    }
    /// 这样东西在哪个地方：拿在手里的，跟着那个人走
    pub fn place_of(&self, n: &str) -> String {
        let mut n = n.to_string();
        for _ in 0..8 {
            let Some(t) = self.things.get(&n) else { break };
            if t.holder.is_empty() {
                return t.place.clone();
            }
            n = t.holder.clone();
        }
        String::new()
    }
    pub fn inside(&self, place: &str) -> Vec<String> {
        self.things
            .iter()
            .filter(|(_, t)| !place.is_empty() && t.place == place && t.holder.is_empty())
            .map(|(n, _)| n.clone())
            .collect()
    }
    /// 在这儿的，连被人背着抱着的人也算
    pub fn present(&self, place: &str) -> Vec<String> {
        let up = |n: &String, t: &Thing| {
            (t.actor.is_some() || t.lean.is_some() || t.hand) && !t.holder.is_empty() && self.place_of(n) == place
        };
        self.things
            .iter()
            .filter(|(n, t)| !place.is_empty() && ((t.place == place && t.holder.is_empty()) || up(n, t)))
            .map(|(n, _)| n.clone())
            .collect()
    }
    /// 从他往下数：背他的人、背那个人的人……最后一个是脚踩着地的
    pub fn under(&self, n: &str) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        let mut n = n;
        while let Some(t) = self.things.get(n).filter(|t| !t.holder.is_empty() && out.len() < 8) {
            out.push(t.holder.clone());
            n = &t.holder;
        }
        out
    }
    /// 他骑着、开着的那样：方向由他管。跟别人挤在一个人背上的不算
    pub fn steed(&self, n: &str) -> Option<String> {
        let h = &self.things.get(n)?.holder;
        self.things.get(h).filter(|t| t.ride > 0.0 && !t.down && t.holder.is_empty()).map(|_| h.clone())
    }
    /// 在什么里面，看不见；背着抱着的也跟着进去了
    pub fn inner(&self, n: &str) -> bool {
        self.things.get(n).is_some_and(|t| t.within)
            || self.under(n).iter().any(|u| self.things.get(u).is_some_and(|t| t.within))
    }
    /// 是一样装得下人的东西，不是一处地方：画的是图，不是地图
    pub fn object(&self, n: &str) -> bool {
        self.things.get(n).is_some_and(|t| t.actor.is_none()) && self.art.get(n).is_some_and(|a| a.layout.is_none())
    }
    /// 在谁身上、在什么上面、在什么里面
    pub fn on(&self, t: &Thing) -> String {
        format!(
            "在{}{}",
            t.holder,
            if t.within {
                "里面"
            } else if t.hand {
                "手里"
            } else if self.actor(&t.holder).is_some() {
                "身上"
            } else {
                "上面"
            }
        )
    }
    /// 站在哪一格；在别人身上的，跟着那个人算
    pub fn pos_of(&self, n: &str) -> Option<[i32; 2]> {
        let under = self.under(n);
        self.things.get(under.last().map_or(n, |s| s.as_str()))?.pos
    }
    pub fn layout(&self, place: &str) -> Option<&Layout> {
        self.art.get(place)?.layout.as_ref()
    }
    pub fn cue(&mut self, kind: &str, at: &str, text: &str, color: &str) {
        let [kind, at, text, color] = [kind, at, text, color].map(String::from);
        self.fx.push(Fx { after: self.log.len(), kind, at, text, color, old: None });
    }
    /// 跟原先比，看得出来的变化一样样报给画面
    pub fn changed(&mut self, old: BTreeMap<String, Thing>) {
        let look = |t: &Thing| {
            let a = t.actor.as_ref().map(|a| (a.player, a.size));
            (
                (t.place.clone(), t.pos, t.holder.clone(), t.turn, t.lean, t.front, a),
                (t.down, t.body, t.hand, t.within, t.over, t.hidden, t.props.clone()),
            )
        };
        let mut names: Vec<String> = old.keys().filter(|n| !self.things.contains_key(*n)).cloned().collect();
        names
            .extend(self.things.iter().filter(|(n, t)| old.get(*n).map(look) != Some(look(t))).map(|(n, _)| n.clone()));
        let mut old = old;
        for n in names {
            self.cue("账", &n, "", "");
            self.fx.last_mut().unwrap().old = old.remove(&n);
        }
    }
    pub fn job(&mut self, what: &str) {
        self.jobs.retain(|j| j.0 != what);
        self.jobs.push((what.into(), false));
    }
    pub fn done(&mut self, what: &str) {
        self.jobs.iter_mut().filter(|j| j.0 == what).for_each(|j| j.1 = true);
    }
    pub fn remember(&mut self, n: &str, text: &str) {
        let when = self.when();
        if let Some(a) = self.things.get_mut(n).and_then(|t| t.actor.as_mut()) {
            a.memory.push(Memo { when, text: text.into() });
        }
    }
    /// 在场的人都看见、听见
    pub fn witness(&mut self, place: &str, skip: &str, f: impl Fn(&str) -> String) {
        for n in self.present(place) {
            if n != skip && self.things[&n].actor.is_some() {
                let t = f(&n);
                self.remember(&n, &t);
            }
        }
    }
    pub fn note(&mut self, kind: &str, who: &str, to: &str, place: &str, text: &str, secret: bool) {
        let when = self.when();
        self.log.push(Line {
            when,
            kind: kind.into(),
            who: who.into(),
            to: to.into(),
            place: place.into(),
            text: text.into(),
            secret,
            tone: String::new(),
        });
    }
    pub fn describe(&self, n: &str, full: bool) -> String {
        let Some(t) = self.things.get(n) else { return format!("没有“{n}”") };
        let mut s = format!("{n}：");
        if let Some(a) = &t.actor {
            s += &format!(
                "演员，{}，",
                if a.player {
                    "玩家扮的"
                } else if a.active {
                    "active"
                } else {
                    "不 active"
                }
            );
            if self.big(n) > 1 {
                s += &format!("个头是平常人的 {} 倍，", self.big(n));
            }
        }
        s += &if !t.holder.is_empty() {
            self.on(t)
        } else if t.place.is_empty() {
            "没有放在哪儿".into()
        } else {
            format!("在{}{}", t.place, t.pos.map(|p| format!("{p:?}")).unwrap_or_default())
        };
        if !t.props.is_empty() {
            s += &format!(
                "；{}",
                t.props.iter().map(|(k, v)| format!("{k}={}", show(v))).collect::<Vec<_>>().join("，")
            );
        }
        if !t.rate.is_empty() {
            s += &format!(
                "；每个钟头：{}",
                t.rate.iter().map(|(k, v)| format!("{k}{v:+}")).collect::<Vec<_>>().join("，")
            );
        }
        for (k, v) in &t.wake {
            s += &format!("；{k}到{v}叫导演");
        }
        if t.down {
            s += "；倒在地上";
        }
        if let Some(w) = WAYS.iter().find(|w| t.actor.is_some() && !t.down && w.1 == t.turn.unwrap_or(t.face)) {
            s += &format!("；面朝{}", w.0);
        }
        if t.ride > 0.0 {
            s += &format!("；能骑能开，有走路 {} 倍快", t.ride);
        }
        if t.hidden {
            s += "；玩家看不见";
        }
        let hold = self.hands(n);
        if !hold.is_empty() {
            s += &format!("；手里拿着：{}", hold.join("、"));
        }
        let has: Vec<_> =
            self.things.iter().filter(|(_, o)| o.holder == n && !o.hand).map(|(k, _)| k.clone()).collect();
        if !has.is_empty() {
            s += &format!("；身上有：{}", has.join("、"));
        }
        if full {
            if let Some(a) = &t.actor {
                s += &format!(
                    "\n  长相：{}\n  底细：{}\n  memory（最近的）：\n{}",
                    a.appearance,
                    a.brief,
                    a.memory
                        .iter()
                        .rev()
                        .take(12)
                        .rev()
                        .map(|m| format!("  - [{}] {}", m.when, m.text))
                        .collect::<Vec<_>>()
                        .join("\n")
                );
            }
            let within = self.inside(n);
            if !within.is_empty() {
                s += &format!("\n  里面有：{}", within.join("、"));
            }
            if let Some(l) = self.layout(n) {
                s += &format!(
                    "\n  地图 {} 列 {} 行，有名字的地方：{}",
                    l.rows[0].chars().count(),
                    l.rows.len(),
                    l.spots.iter().map(|(k, p)| format!("{k}{p:?}")).collect::<Vec<_>>().join("、")
                );
            }
        }
        if !self.art.contains_key(n) && (t.actor.is_some() || full) {
            s += "；还没画";
        }
        s
    }
    /// 时间往前走，返回该叫导演的事
    pub fn pass(&mut self, hours: f64) -> Vec<String> {
        self.hours += hours;
        let mut out = vec![];
        for (n, t) in &mut self.things {
            for (k, r) in &t.rate {
                let old = t.props.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                let new = old + r * hours;
                t.props.insert(k.clone(), serde_json::json!(new));
                if let Some(&goal) = t.wake.get(k)
                    && ((old < goal && new >= goal) || (old > goal && new <= goal))
                {
                    out.push(format!("{n}的{k}到{goal}了"));
                }
            }
        }
        let now = self.hours;
        self.alarms.retain(|a| {
            if a.at <= now {
                out.push(format!("到点了：{}", a.why));
            }
            a.at > now
        });
        out
    }
}

#[cfg(test)]
mod tests;

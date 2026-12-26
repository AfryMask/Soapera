//! 照账本算出每样东西该画在哪：地图和人交给显卡平滑地移，幕布和舞台画在自己的画布上，再加上要写的字摆在哪。
use super::lens::Lens;
use soapera::{
    art::{CREW, Canvas, DWARF, FLOOR, Kit, TALL, curtain, floor},
    magic,
    sound::{Clip, DIRECTOR, Sound},
    tools::Relief,
    world::{Fx, World},
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Side {
    /// 正中在上
    Up,
    /// 左边对齐，在上
    Left,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Name,
    Bubble,
    Float,
}
/// 地图上的一张画。x、y 是左上角，单位是地图上的像素，可以带小数
pub struct Pic {
    pub key: String,
    pub frame: usize,
    pub x: f32,
    pub y: f32,
    /// 立在地图的哪一行上：离镜头多远看它
    pub base: f32,
    pub flip: bool,
    pub tint: [u8; 3],
    /// 绕着正中转多少度，顺着钟走
    pub spin: f32,
}
/// 台上一处亮光，照着旁边的人和地
pub struct Light {
    pub x: f32,
    pub base: f32,
    pub up: f32,
    pub color: [u8; 3],
    pub power: f32,
}
pub struct Label {
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub side: Side,
    pub kind: Kind,
    pub color: Option<[u8; 3]>,
    /// 气泡第一行写谁说的
    pub name: String,
}
pub const FONT: f32 = 18.0;
/// 气泡最宽多少，字离边多远
pub const WIDE: f32 = 380.0;
pub const PAD: (f32, f32) = (12.0, 7.0);
/// 每个人一种颜色：深底上用前一个，气泡里用后一个
pub const HUES: [([u8; 3], [u8; 3]); 8] = [
    ([240, 206, 120], [146, 92, 10]),
    ([126, 200, 240], [20, 92, 150]),
    ([246, 150, 140], [176, 44, 44]),
    ([150, 220, 140], [36, 112, 48]),
    ([214, 168, 246], [112, 52, 158]),
    ([250, 176, 104], [170, 78, 14]),
    ([124, 222, 206], [10, 108, 102]),
    ([246, 160, 206], [166, 36, 104]),
];
/// 一个气泡大概占多大
fn bubble(name: &str, text: &str) -> (f32, f32) {
    let wide = |s: &str| s.chars().map(|c| if c.is_ascii() { FONT / 2.0 } else { FONT }).sum::<f32>();
    let most = WIDE - 2.0 * PAD.0 - 6.0;
    let rows: f32 = text.lines().map(|l| (wide(l) / (most - FONT)).ceil().max(1.0)).sum::<f32>().max(1.0);
    let w = if rows > 1.0 { most } else { wide(text) }.max(wide(name));
    (w + 2.0 * PAD.0 + 6.0, (rows + if name.is_empty() { 0.0 } else { 1.0 }) * FONT * 1.2 + 2.0 * PAD.1 + 6.0)
}
/// 走到 (x, y) 的人压没压着 q 这一格
fn over(x: f32, y: f32, q: [i32; 2]) -> bool {
    (x - q[0] as f32).abs() < 0.75 && (y - q[1] as f32).abs() < 0.75
}
/// 这个人站着、正要踩进去的格子，跟要去 q 的人撞不撞。两边各占几列
fn clash(x: f32, y: f32, into: [i32; 2], his: &[i32], q: [i32; 2], mine: &[i32]) -> bool {
    his.iter().any(|h| {
        mine.iter().any(|d| {
            let q = [q[0] + d - h, q[1]];
            over(x, y, q) || into == q
        })
    })
}
fn hit(a: &[f32; 4], b: &[f32; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}
/// 路走完了，最后一下是凑上去、跳进去
const HOP: [i32; 2] = [-9, -9];
struct Walker {
    /// 前面有人，站着等了多久
    wait: f32,
    /// 是个看得见的人
    man: bool,
    /// 上场以后转过身没有
    met: bool,
    place: String,
    x: f32,
    y: f32,
    goal: [i32; 2],
    path: Vec<[i32; 2]>,
    /// 朝着左边。正对着、背对着的时候，管右手在哪边
    flip: bool,
    /// 脸朝哪边，没转过身是 [0,0]
    face: [i32; 2],
    /// 导演挪着他走，不是玩家自己按的
    led: bool,
    /// 倒了几成：0 站着，1 躺平
    fall: f32,
    /// 脚底下占哪几列
    feet: &'static [i32],
    /// 正被打飞：从哪儿飞起、飞了几成、要飞多远
    fling: Option<[f32; 4]>,
    /// 最近一回挪步是什么时候
    ran: f32,
}
impl Walker {
    fn turn(&mut self, f: [i32; 2]) {
        if f != [0, 0] {
            (self.face, self.flip) = (f, f[0] < 0 || f[1] > 0);
        }
    }
    /// 朝着那一头：横着差得多就侧过去
    fn toward(&mut self, dx: f32, dy: f32, side: bool) {
        self.turn(if side { [if dx < 0.0 { -1 } else { 1 }, 0] } else { [0, if dy < 0.0 { -1 } else { 1 }] });
    }
    fn lie(&mut self, down: bool, dt: f32) {
        self.fall = (self.fall + if down { dt / 0.28 } else { -dt / 0.4 }).clamp(0.0, 1.0);
    }
    /// 正往哪一格迈脚：已经迈出去的，那一格就算他的
    fn into(&self) -> [i32; 2] {
        let at = [self.x.round() as i32, self.y.round() as i32];
        self.path
            .first()
            .copied()
            .filter(|q| (q[0] as f32 - self.x).abs() + (q[1] as f32 - self.y).abs() < 0.98)
            .unwrap_or(at)
    }
}
/// 人已经不在这儿了
const GONE: [i32; 2] = [-9, -9];
/// 排着队要说的一句：话音做好了，气泡和声音一起出来
struct Cue {
    kind: &'static str,
    who: String,
    text: String,
    tone: String,
    /// 取货的号
    key: Option<String>,
    /// 轮到它以后等了多久：等招做好、等话音
    wait: f32,
    /// 等别的凑齐，等了多久
    held: f32,
    born: f32,
    /// 只出字不出声
    mute: bool,
    to: String,
    /// 画面上的一下、账本的一处变化
    fx: Option<Fx>,
}
/// 特效自带的音效，取货的号
fn hum(s: &std::sync::Arc<Sound>, l: &serde_json::Value) -> Option<String> {
    s.noise(l["sound"].as_str().unwrap_or(""), l["secs"].as_f64().unwrap_or(1.5))
}
struct Say {
    to: String,
    text: String,
    born: f32,
    till: f32,
}
#[derive(Default)]
pub struct Show {
    pub k: f32,
    /// 屏幕上一个点等于几个真实的点
    pub sf: f32,
    /// 戏里一个像素放多大，滚轮能调；舞台照旧用 k
    pub z: f32,
    /// 玩家自己滚到了多大，没滚过就看地图定
    zoom: Option<f32>,
    /// 滚了还没用掉的
    pub roll: f32,
    zooming: bool,
    /// 上一帧在哪张地图
    was: String,
    /// 戏的那块画面在地图上有多宽多高
    room: (i32, i32),
    /// 立起来的地图：哪一张、账本第几版、换过几回
    pub relief: Option<(String, u32, Arc<Relief>)>,
    pub stamp: u32,
    /// 从哪儿往下看
    pub lens: Lens,
    /// 对焦对在哪一行
    pub sharp: f32,
    pub lights: Vec<Light>,
    /// 台面有多宽
    pub vw: i32,
    /// 幕拉开多少
    pub open: f32,
    /// 拉开过幕没有
    pub seen: bool,
    /// 导演在幕前站着：还没开演，或者落幕了
    pub front: bool,
    pub dir: (i32, i32),
    /// 舞台现在多高
    pub stage: i32,
    pub labels: Vec<Label>,
    /// 前头这么多个字是戏里的（名字、气泡、飘字），幕没拉开就在幕后头
    pub behind: usize,
    /// 从后往前一张张叠
    pub pics: Vec<Pic>,
    /// 舞台上站的演员，叠在画布上面
    pub cast: Vec<Pic>,
    /// 镜头带着谁，为他挪开了多少
    focus: Option<String>,
    pan: (f32, f32),
    /// 特效画在这张上，跟戏的画面一样大，贴在镜头前头
    pub glow: Option<Canvas>,
    /// 正在放的特效：哪种、谁放的、打向谁、放了几秒
    casts: Vec<(String, String, String, f32)>,
    /// 招还在现场做，谁先聚着气
    charge: Option<String>,
    /// 有东西在动，画勤一点
    pub lively: bool,
    pub jobs: String,
    /// 曲子是谁写的，单写一行，点了能去它的网站
    pub credit: String,
    /// 哪种声音，最近什么时候还在做
    making: HashMap<&'static str, f32>,
    /// 台上站了几排
    pub rows: usize,
    /// 有人刚说的话跟导演的气泡压上了，导演的先收一收
    yield_: bool,
    /// 谁先出场，颜色按这个排
    folk: Vec<String>,
    /// 站在舞台上的一排，先来的站前头
    queue: Vec<String>,
    /// 走到半道被堵住的：谁、停在哪一格、被谁堵的
    pub stuck: Vec<(String, [i32; 2], String)>,
    /// 走到半道倒下的：谁、倒在哪一格
    pub fell: Vec<(String, [i32; 2])>,
    /// 谁转了身，朝哪边
    pub turned: Vec<(String, [i32; 2])>,
    pub card: Option<(String, f32)>,
    t: f32,
    dt: f32,
    kit: Kit,
    men: HashMap<String, Walker>,
    said: HashMap<String, Say>,
    pub sound: Option<std::sync::Arc<Sound>>,
    cues: VecDeque<Cue>,
    /// 这一句说到什么时候
    until: f32,
    /// 特效、音效最早什么时候能放：不用等上一句话说完，开口一秒后就行
    free: f32,
    /// 最近那一招什么时候打中
    hit: f32,
    /// 这一口气的东西凑齐了，后头的接着演就行
    set: bool,
    /// 谁想动手，等着导演判：什么时候说的
    pend: HashMap<String, f32>,
    /// 导演正在想
    boss: bool,
    /// 剧组谁手上有活，和写到什么时候才停笔
    pub crew: [bool; 4],
    pens: [f32; 4],
    quiet: bool,
    /// 晚到的音效：取货的号，过了什么时候就不要了
    late: Vec<(String, f32)>,
    /// 画面上幕合着没有、落幕了没有
    shut: bool,
    over: bool,
    /// 该出声的文件，画面那边拿去放
    pub play: Vec<std::path::PathBuf>,
    /// 立刻闭嘴
    pub hush: bool,
    greeted: bool,
    read: Option<usize>,
    shake: f32,
    flash: f32,
    dark: (f32, f32),
    floats: Vec<(String, String, [u8; 3], f32)>,
    sparks: Vec<(f32, f32, f32, f32, f32, [u8; 3])>,
    me: String,
    /// 玩家骑着的、开着的
    steed: Option<String>,
    /// 玩家正打着字：戏里的一切停在原地，导演和小矮人照常动
    pub still: bool,
    /// 真走的钟。t 是戏里的，停戏的时候不走
    now: f32,
}

/// 剧组进展。同一种活并成一行，说做到第几个、还差谁
fn progress(jobs: &[(String, bool)]) -> String {
    let mut all: Vec<(&str, Vec<(&str, bool)>)> = vec![];
    for (j, d) in jobs {
        let (kind, who) = j.split_once('：').unwrap_or((j, ""));
        match all.iter_mut().find(|a| a.0 == kind) {
            Some(a) => a.1.push((who, *d)),
            None => all.push((kind, vec![(who, *d)])),
        }
    }
    let one = |(kind, v): &(&str, Vec<(&str, bool)>)| {
        let (n, left) = (v.len(), v.iter().filter(|x| !x.1).map(|x| x.0).collect::<Vec<_>>());
        let short = |s: &str| {
            if s.chars().count() > 10 { s.chars().take(9).collect::<String>() + "…" } else { s.to_string() }
        };
        let who = if n == 1 { vec![v[0].0] } else { left.iter().copied().take(3).collect() }
            .into_iter()
            .map(short)
            .collect::<Vec<_>>()
            .join("、");
        let mut s = format!("{} {kind}", if left.is_empty() { "●" } else { "○" });
        if n > 1 {
            s += &format!(" {}/{n}", n - left.len());
        }
        if !who.is_empty() {
            s += &format!("：{who}{}", if left.len() > 3 { "…" } else { "" });
        }
        s
    };
    all[all.len().saturating_sub(9)..].iter().map(one).collect::<Vec<_>>().join("\n")
}

fn hash(s: &str) -> u32 {
    s.bytes().fold(7, |a, b| a.wrapping_mul(31).wrapping_add(b as u32))
}

impl Show {
    pub fn with(sound: std::sync::Arc<Sound>) -> Self {
        Show { sound: Some(sound), ..Default::default() }
    }
    /// 玩家的小人走到格子上了，可以迈下一步
    pub fn arrived(&self) -> bool {
        [Some(&self.me), self.steed.as_ref()].into_iter().flatten().filter_map(|n| self.men.get(n)).all(|m| {
            m.path.is_empty()
                || (m.path.len() == 1 && (m.path[0][0] as f32 - m.x).abs() + (m.path[0][1] as f32 - m.y).abs() < 0.12)
        })
    }
    /// 台上有人正说着，或者还有话没说
    pub fn talking(&self) -> bool {
        self.t < self.until || self.cues.iter().any(|c| c.fx.is_none())
    }
    /// 这一格上正有人经过
    pub fn taken(&self, q: [i32; 2]) -> bool {
        let (place, feet) = self.men.get(&self.me).map_or(("", &[0][..]), |m| (m.place.as_str(), m.feet));
        self.men.iter().any(|(n, m)| {
            *n != self.me
                && self.steed.as_ref() != Some(n)
                && m.man
                && m.fall < 0.5
                && m.place == place
                && clash(m.x, m.y, m.into(), m.feet, q, feet)
        })
    }
    /// 这个人用第几种颜色。玩家永远是金色
    pub fn hue(&mut self, n: &str) -> usize {
        if n == self.me {
            return 0;
        }
        let i = self.folk.iter().position(|x| x == n).unwrap_or_else(|| {
            self.folk.push(n.into());
            self.folk.len() - 1
        });
        1 + i % (HUES.len() - 1)
    }
    /// 幕还在动
    pub fn leaving(&self) -> bool {
        self.open > 0.0
    }
    pub fn frame(&mut self, w: &mut World, c: &mut Canvas, dt: f32, busy: (bool, Option<String>)) {
        if self.dark.0 == 0.0 {
            self.dark = (1.0, 1.0);
        }
        let real = dt;
        let dt = if self.still { 0.0 } else { dt };
        self.now += real;
        self.t += dt;
        self.dt = dt;
        let t = self.t;
        self.me = w.player().unwrap_or_default();
        self.hear(w);
        self.voices(w, &busy);
        self.flip(w);
        self.front = w.curtain && self.open <= 0.0 && (!self.seen || w.ended);
        // 幕
        let to = if w.curtain { 0.0 } else { 1.0 };
        let was = self.open;
        self.open += (to - self.open).clamp(-real / 2.4, real / 2.8);
        self.seen |= !w.curtain;
        let moving = (self.open - was).abs() > 1e-5;
        let e = (self.open / 0.8).min(1.0);
        self.stage = TALL - ((TALL - FLOOR) as f32 * e * e * (3.0 - 2.0 * e)).round() as i32;
        self.vw = c.w;
        let vw = self.vw;
        self.labels.clear();
        self.pics.clear();
        self.cast.clear();
        self.lights.clear();
        self.glow = None;
        if self.open > 0.0 {
            self.scene(w, c.h, dt, &busy.1);
            // 戏里的字跟着戏的大小算，换成舞台的
            let r = self.z / self.k;
            for l in &mut self.labels {
                (l.x, l.y) = (l.x * r, l.y * r);
            }
        }
        self.behind = if self.open < 1.0 { self.labels.len() } else { 0 };
        self.dark.0 += (self.dark.1 - self.dark.0).clamp(-dt, dt);
        self.flash = (self.flash - dt * 2.2).max(0.0);
        if self.flash > 0.0 {
            c.veil([255, 250, 232], self.flash);
        } else if self.dark.0 < 0.995 {
            c.veil([0, 0, 0], 1.0 - self.dark.0);
        }
        self.shake = (self.shake - dt).max(0.0);
        if self.shake > 0.0 {
            let a = (self.shake * 7.0).min(4.0);
            self.lens.mid.0 += (t * 61.0).sin() * a;
            self.lens.mid.1 += (t * 47.0).cos() * a * 0.7;
        }
        self.lively = moving
            || self.zooming
            || self.shake > 0.0
            || self.flash > 0.0
            || !self.sparks.is_empty()
            || !self.floats.is_empty()
            || self.glow.is_some()
            || self.men.values().any(|m| !m.path.is_empty() || m.fling.is_some() || (m.fall > 0.0 && m.fall < 1.0));

        // 幕布，底下一直留着的台口，站在左边的导演
        if self.open < 1.0 {
            curtain(c, vw, self.open, if moving { 1.0 } else { 0.0 }, t, self.stage);
        }
        // 脚底下要留出写名字的地方
        let feet = c.h - self.stage + ((self.stage - 4) as f32 * 0.86) as i32;
        self.dir = (22, feet.min(c.h - self.tag()));
        floor(c, vw, self.dir.0, self.stage);
        if self.front && !w.jobs.is_empty() {
            self.lineup(w, c, vw, dt);
        }
        self.kit.director(c, self.dir.0, self.dir.1, self.now, busy.0, false);
        self.dwarfs(c);
        self.speech(w, !busy.0 && busy.1.is_none());
        (self.jobs, self.credit) = Default::default();
        if self.front && !w.jobs.is_empty() {
            self.jobs = progress(&w.jobs);
            // 声音是拿什么做的，只在搭台的时候写。声音是一条一条做的，歇了几秒才算做完，免得来回跳
            let mut by = |any: bool, mark: &'static str, what: &str, who: &str| {
                let on = self.sound.as_ref().filter(|_| any)?.making(mark)?;
                let last = self.making.entry(mark).or_insert(t);
                if on {
                    *last = t;
                }
                Some(format!("{} 正在用 {who} 生成{what}", if t - *last < 4.0 { "○" } else { "●" }))
            };
            let lines = [
                by(!w.voices.is_empty(), "声", "配音", "VoxCPM2"),
                by(!w.noises.is_empty(), "响", "音效", "Stable Audio 3"),
            ];
            self.credit = by(!w.tunes.is_empty(), "曲", "配乐", "ACE Music").unwrap_or_default();
            for l in lines.into_iter().flatten() {
                self.jobs += &format!("\n{l}");
            }
        }
        if self.card.as_ref().is_some_and(|c| self.t > c.1 + 2.4) {
            self.card = None;
        }
        self.flip(w);
        // 盖着的那些，画面上走到哪儿、朝哪边都不算数
        let old = |n: &String| self.cues.iter().filter_map(|c| c.fx.as_ref()).any(|f| f.kind == "账" && f.at == *n);
        self.stuck.retain(|x| !old(&x.0));
        self.fell.retain(|x| !old(&x.0));
        self.turned.retain(|x| !old(&x.0));
    }

    /// 账本上新添的事，照先后排好队：台词、特效、音效、震一下、谁倒了、谁挪了窝
    fn hear(&mut self, w: &mut World) {
        let mut fx: VecDeque<Fx> = std::mem::take(&mut w.fx).into();
        // 换了一出：前头的都不要了
        if let Some(i) = fx.iter().rposition(|f| f.kind == "清台") {
            self.read = fx.drain(..=i).next_back().map(|f| f.after);
            self.seen = false;
            self.men.clear();
            self.said.clear();
            self.cues.clear();
            self.casts.clear();
            self.pend.clear();
            self.late.clear();
            (self.until, self.free, self.hit, self.hush) = (0.0, 0.0, 0.0, true);
            self.folk.clear();
            self.queue.clear();
        }
        if !self.cues.iter().any(|c| c.kind == "幕") && !fx.iter().any(|f| f.kind == "幕") {
            (self.shut, self.over) = (w.curtain, w.ended);
        }
        // 翻开存档时，以前的不再说一遍
        let from = self.read.unwrap_or(if w.log.len() > 12 { w.log.len() } else { 0 }).min(w.log.len());
        let on = !w.no_voice && self.sound.as_ref().is_some_and(|s| s.on);
        // 开场那句问话也念出来
        if on && !self.greeted && w.log.is_empty() {
            self.cues.push_back(self.cue("导演", "导演", "", "今天想来点什么节目？", ""));
        }
        self.greeted = true;
        for i in from..=w.log.len() {
            while let Some(f) = fx.pop_front_if(|f| f.after <= i || i == w.log.len()) {
                // 幕合着，后头搭台子，不用排
                if self.shut && self.open <= 0.0 && !self.cues.iter().any(|c| c.fx.is_some()) {
                    self.apply(w, f);
                } else {
                    let kind = ["幕", "曲", "账"].into_iter().find(|k| *k == f.kind).unwrap_or("画");
                    self.cues.push_back(Cue { fx: Some(f), ..self.cue(kind, "", "", "", "") });
                }
            }
            let Some(l) = w.log.get(i) else { break };
            // 导演有动静了，等着他的就不用等了
            if ["特效", "音效", "旁白", "画面"].contains(&l.kind.as_str()) || l.kind == "账本" && l.who.is_empty()
            {
                self.pend.clear();
            }
            match l.kind.as_str() {
                // 玩家自己的，说了就算
                _ if !l.secret && (l.who == self.me || l.who == "玩家") => {
                    if l.kind == "说" {
                        let (t, n) = (self.t, l.text.chars().count() as f32);
                        self.said.insert(
                            l.who.clone(),
                            Say { to: l.to.clone(), text: l.text.clone(), born: t, till: t + 2.0 + n * 0.12 },
                        );
                    }
                }
                "想做" => drop(self.pend.insert(l.who.clone(), self.t)),
                "说" if !l.secret => self.cues.push_back(self.cue("说", &l.who, &l.to, &l.text, &l.tone)),
                // 旁白也是导演说的，一张嘴
                "导演" => self.cues.push_back(self.cue("导演", "导演", "", &l.text, &l.tone)),
                "旁白" => self.cues.push_back(self.cue("旁白", "导演", "", &l.text, &l.tone)),
                "画面" if l.text.starts_with("过了") => {
                    self.cues.push_back(Cue { mute: true, ..self.cue("旁白", "导演", "", &l.text, "") })
                }
                "特效" => self.cues.push_back(self.cue("特效", &l.who, "", &l.text, &l.to)),
                "音效" if self.sound.as_ref().is_some_and(|s| s.on) => {
                    self.cues.push_back(self.cue("音效", &l.who, "", &l.text, &l.to))
                }
                _ => {}
            }
        }
        self.read = Some(w.log.len());
    }
    fn cue(&self, kind: &'static str, who: &str, to: &str, text: &str, tone: &str) -> Cue {
        let [who, to, text, tone] = [who, to, text, tone].map(String::from);
        Cue { kind, who, to, text, tone, key: None, wait: 0.0, held: 0.0, born: self.t, mute: false, fx: None }
    }
    /// 轮到了，做出来
    fn apply(&mut self, w: &World, f: Fx) {
        let (t, Fx { kind, at, text, color, .. }) = (self.t, f);
        let col = u32::from_str_radix(color.trim_start_matches('#'), 16)
            .ok()
            .filter(|_| color.len() == 7)
            .map(|v| [(v >> 16) as u8, (v >> 8) as u8, v as u8]);
        match kind.as_str() {
            "幕" => (self.shut, self.over) = (text != "开", text == "落"),
            "震" => self.shake = 0.7,
            "闪" => self.flash = 0.85,
            "变暗" => self.dark.1 = 0.42,
            "变亮" => self.dark.1 = 1.0,
            "飘字" => self.floats.push((at, text, col.unwrap_or([255, 226, 140]), t)),
            "动画" => {
                if let Some(m) = w.pos_of(&at) {
                    for i in 0..26 {
                        let a = i as f32 * 0.61;
                        self.sparks.push((
                            m[0] as f32 * 16.0 + 8.0,
                            m[1] as f32 * 16.0 + 4.0,
                            a.cos() * (14.0 + (i % 5) as f32 * 7.0),
                            a.sin() * (14.0 + (i % 4) as f32 * 7.0) - 14.0,
                            t,
                            col.unwrap_or([255, 200, 96]),
                        ));
                    }
                }
            }
            "挪" => match self.men.get_mut(&at) {
                Some(m) if m.goal[0] >= 0 && w.things.get(&at).is_some_and(|t| t.place == m.place) => {
                    m.fling = Some([m.x, m.y, 0.0, 0.0])
                }
                _ => drop(self.men.remove(&at)),
            },
            "拉幕" => {
                self.dark = (1.0, 1.0);
                if !text.is_empty() {
                    self.card = Some((text, t + 2.0));
                }
            }
            _ => {}
        }
    }
    /// 还没演到的变化先盖住，换成原先的样子；再叫一次就换回来。中间不能松开账本的锁
    pub fn flip(&mut self, w: &mut World) {
        std::mem::swap(&mut w.curtain, &mut self.shut);
        std::mem::swap(&mut w.ended, &mut self.over);
        if let Some(f) = self.cues.iter_mut().filter_map(|c| c.fx.as_mut()).find(|f| f.kind == "曲") {
            std::mem::swap(&mut w.tune, &mut f.text);
        }
        let mut done = HashSet::new();
        for f in self.cues.iter_mut().filter_map(|c| c.fx.as_mut()).filter(|f| f.kind == "账") {
            if done.insert(f.at.clone()) {
                let real = w.things.remove(&f.at);
                if let Some(t) = f.old.take() {
                    w.things.insert(f.at.clone(), t);
                }
                f.old = real;
            }
        }
    }
    /// 玩家走了一步。他身上有还没演到的变化，只要不是要挪他，就从新地方算起。得在 flip 过的时候叫
    pub fn follow(&mut self, me: &str, from: &(String, Option<[i32; 2]>), to: &(String, Option<[i32; 2]>)) {
        for f in self.cues.iter_mut().filter_map(|c| c.fx.as_mut()).filter(|f| f.kind == "账" && f.at == me) {
            if let Some(t) = f.old.as_mut().filter(|t| (&t.place, t.pos) == (&from.0, from.1)) {
                (t.place, t.pos) = to.clone();
            }
        }
    }

    /// 下一个轮到谁。幕没拉开，戏里的话先不说；幕全合上了，搭台子的事不用等前头的话
    fn next(&self) -> Option<usize> {
        let first = self.cues.front()?;
        if self.open >= 0.9 && !self.shut || self.front || first.kind == "导演" {
            return Some(0);
        }
        self.cues.iter().position(|c| c.fx.is_some()).filter(|_| self.shut && self.open <= 0.0)
    }
    /// 从第 i 个起、到下一句话为止，是一口气演的。还差什么：没做好的招是谁放的、差不差音效、差不差那句话的声音
    fn lack(&self, w: &World, s: &std::sync::Arc<Sound>, i: usize) -> (Option<String>, bool, bool) {
        let making = |k: &Option<String>| k.as_ref().is_some_and(|k| s.get(k) == Clip::Wait);
        let (mut noise, mut cast) = (false, self.cues[i].kind == "特效");
        for (j, c) in self.cues.iter().enumerate().skip(i) {
            match c.kind {
                "特效" if j > i && cast => break,
                "特效" => {
                    cast = true;
                    match w.magic.get(&c.text) {
                        None if w.asked.iter().any(|a| a[0] == c.text) => return (Some(c.who.clone()), false, false),
                        Some((layers, None)) => {
                            for l in layers.as_array().into_iter().flatten().filter(|l| l["type"] == "音效") {
                                noise |= making(&hum(s, l));
                            }
                        }
                        _ => {}
                    }
                }
                "音效" => noise |= making(&c.key),
                _ if c.fx.is_none() => return (None, noise, j > i && !w.no_voice && making(&c.key)),
                _ => {}
            }
        }
        (None, noise, false)
    }

    /// 照先后演。话一句说完才轮到下一句；特效、音效、挨打、倒下是一口气的，凑齐了一起来，落在招打中的那一下
    fn voices(&mut self, w: &World, busy: &(bool, Option<String>)) {
        let Some(s) = self.sound.clone() else { return };
        self.hush |= w.no_voice && !std::mem::replace(&mut self.quiet, w.no_voice);
        self.quiet = w.no_voice;
        // 导演这一轮想完了，没提他的事，就不等了
        if std::mem::replace(&mut self.boss, busy.0) && !busy.0 {
            self.pend.clear();
        }
        for c in self.cues.iter_mut().filter(|c| c.fx.is_none() && c.key.is_none() && c.kind != "特效" && !c.mute) {
            if c.kind == "音效" {
                c.key = w.noises.get(&c.text).and_then(|(d, t)| s.noise(d, *t));
                continue;
            }
            let card = if c.kind != "说" {
                Some((DIRECTOR.0, DIRECTOR.1))
            } else {
                w.voices.get(&c.who).map(|v| (v[0].as_str(), v[1].as_str()))
            };
            if let Some((d, l)) = card {
                c.key = s.say(d, l, &c.tone, &c.text);
                c.mute = c.key.is_none();
            }
        }
        // 晚做好一点的音效，还赶得上就补上
        let t = self.t;
        self.late.retain(|(k, till)| match s.get(k) {
            Clip::Ready(f, _) => {
                self.play.push(f);
                false
            }
            c => c == Clip::Wait && t < *till,
        });
        if self.still {
            return;
        }
        self.charge = None;
        let mut asking = false;
        while let Some(i) = self.next() {
            let c = &self.cues[i];
            if c.fx.is_none() && !["特效", "音效"].contains(&c.kind) {
                if t < self.until {
                    break;
                }
                if c.kind == "说" {
                    // 他还要动手：等导演判了、招做好了，喊和放一起来，免得喊完半天才打过来
                    let mine = self.cues.iter().skip(i + 1).find(|x| x.fx.is_none() && x.kind != "音效");
                    let brew = mine.is_some_and(|x| {
                        x.kind == "特效"
                            && x.who == c.who
                            && !w.magic.contains_key(&x.text)
                            && w.asked.iter().any(|a| a[0] == x.text)
                    });
                    let act = busy.1.as_ref() == Some(&c.who) && t - c.born < 1.5;
                    asking = act || self.pend.get(&c.who).is_some_and(|b| t - b < 10.0);
                    if asking || brew && c.held < 12.0 {
                        self.charge = brew.then(|| c.who.clone());
                        self.cues[i].held += self.dt;
                        break;
                    }
                }
                self.speak(w, &s, i);
                break;
            }
            if t < self.free || t < self.hit || (c.kind == "特效" && t < self.hit + 0.25) {
                break;
            }
            let cast = c.kind == "特效";
            if self.open > 0.0 && (cast || !self.set) {
                let (who, noise, voice) = self.lack(w, &s, i);
                // 导演的安排是一样样送来的，他正说着，就等他把这一口气说完，说到旁白就齐了
                let last = self.cues.back().map_or(t, |c| c.born);
                let talk = self.cues.iter().skip(i).any(|c| c.fx.is_none() && !["特效", "音效"].contains(&c.kind));
                let more = busy.0 && !talk && t - last < 2.0 && t - self.cues[i].born < 4.5;
                let c = &mut self.cues[i];
                if let Some(who) = who.filter(|_| c.wait < 20.0) {
                    c.wait += self.dt;
                    self.charge = Some(who);
                    break;
                }
                if noise && c.held < 2.5 || voice && c.held < if cast { 1.2 } else { 2.0 } || more {
                    c.held += self.dt;
                    break;
                }
            }
            if self.cues[i].fx.as_ref().is_some_and(|f| f.kind == "幕" && f.text != "开")
                && (t < self.until || !self.casts.is_empty() && self.cues[i].wait < 4.0)
            {
                self.cues[i].wait += self.dt;
                break;
            }
            let c = self.cues.remove(i).unwrap();
            self.set = true;
            if std::env::var("CUES").is_ok() {
                println!(
                    "{t:.2} {} {} {}{}",
                    c.kind,
                    c.who,
                    c.text,
                    c.fx.as_ref().map_or(String::new(), |f| format!("{} {}", f.kind, f.at))
                );
            }
            if let Some(f) = c.fx {
                self.apply(w, f);
            } else if cast {
                // 没做成的算了；一直挂着的已经挂上了
                if let Some((layers, None)) = w.magic.get(&c.text) {
                    self.hit = t + magic::lands(layers);
                    self.until = self.until.max(t + magic::length(layers) * 0.6).max(self.hit + 0.3);
                    self.casts.push((c.text, c.who, c.tone, 0.0));
                }
            } else if let Some(k) = c.key {
                self.late.push((k, t + 1.5));
            }
        }
        let count = self.cues.iter().filter(|c| c.fx.is_none()).count() + (t < self.until) as usize;
        // 正等着导演的，别反过来叫导演等
        let left = if self.next().is_none() { 0 } else { count.min(if asking { 1 } else { usize::MAX }) };
        s.left.store(left, std::sync::atomic::Ordering::Relaxed);
    }
    /// 说第 i 句；声音等太久、没做成，就光出字
    fn speak(&mut self, w: &World, s: &std::sync::Arc<Sound>, i: usize) {
        let c = &mut self.cues[i];
        c.wait += self.dt;
        let got = c.key.as_ref().map(|k| s.get(k));
        if s.on && !c.mute && !w.no_voice && c.wait < 9.0 && got.as_ref().is_none_or(|g| *g == Clip::Wait) {
            return;
        }
        let c = self.cues.remove(i).unwrap();
        let n = c.text.chars().count() as f32;
        let secs = match got {
            Some(Clip::Ready(f, secs)) if !w.no_voice => {
                self.play.push(f);
                secs
            }
            _ => 0.9 + n * 0.1,
        };
        if std::env::var("CUES").is_ok() {
            println!("{:.2} {} {} {}（{secs:.1} 秒）", self.t, c.kind, c.who, c.text);
        }
        // 特效、音效不用等这句说完：平常开口一秒后就行，喊着放招的更快
        let quick = self.cues.get(i).is_some_and(|x| x.kind == "特效" && x.who == c.who);
        self.until = self.t + secs + 0.2;
        self.free = self.t + if quick { 0.5 } else { 1.0 };
        self.set = false;
        let till = self.until + 2.0;
        self.said.insert(c.who, Say { to: c.to, text: c.text, born: self.t, till });
    }

    /// 画好的演员从右边走出来，在台上站一排
    fn lineup(&mut self, w: &World, c: &mut Canvas, vw: i32, dt: f32) {
        let place = w.place_of(&self.me);
        let here: Vec<String> = w
            .things
            .iter()
            .filter(|(n, t)| {
                t.actor.is_some() && !t.hidden && w.art.contains_key(*n) && (w.place_of(n) == place || !self.seen)
            })
            .map(|(n, _)| n.clone())
            .collect();
        // 来了就占住自己的位子，后来的往后站
        self.queue.retain(|n| here.contains(n));
        for n in here {
            if !self.queue.contains(&n) {
                self.queue.push(n);
            }
        }
        // 前排站满了站后排，后排错开半个身位；两排还不够就挤一挤
        let n = self.queue.len().min(40);
        // 左边让出导演和他的气泡
        let left = 118;
        let wide = vw - 14 - left;
        let per = ((wide - 13) / 27 + 1).max(n.div_ceil(2) as i32).max(1);
        let gap = ((wide - 13) as f32 / (per - 1).max(1) as f32).min(27.0);
        self.rows = if n as i32 > per { 2 } else { 1 };
        let mut names: Vec<(f32, f32, f32)> = vec![];
        let men: Vec<(usize, String)> = self.queue.iter().take(n).cloned().enumerate().collect();
        // 先画后排，前排盖在上面
        let (front, back) = men.split_at(men.len().min(per as usize));
        for (i, n) in back.iter().chain(front) {
            let far = *i as i32 >= per;
            let x = left as f32 + (*i as i32 % per) as f32 * gap + if far { gap / 2.0 } else { 0.0 };
            let step = dt * 110.0;
            let m = self.men.entry(format!("台:{n}")).or_insert(Walker {
                wait: 0.0,
                man: false,
                met: false,
                place: String::new(),
                x: vw as f32 + 12.0,
                y: 0.0,
                goal: [0, 0],
                path: vec![],
                flip: false,
                face: [0, 0],
                led: false,
                fall: 0.0,
                fling: None,
                feet: &[0],
                ran: -9.0,
            });
            let dx = x - m.x;
            m.x += dx.clamp(-step, step);
            self.lively |= dx.abs() > 0.01;
            let x = m.x;
            let y = c.h - self.stage + if far { 5 } else { 28 };
            let (sw, sh) = size(w, n);
            c.shadow(x as i32, y - 1, 6 * w.big(n));
            self.cast.push(Pic {
                key: n.clone(),
                frame: 0,
                x: x - sw / 2.0,
                y: y as f32 - sh,
                base: y as f32,
                flip: dx > 0.01,
                tint: WHITE,
                spin: 0.0,
            });
            // 挤在一起的名字往上错一行，一个都不藏
            let half = n.chars().count() as f32 * FONT / 2.0 / self.k + 1.0;
            let row = 22.0 / self.k;
            let mut up = y as f32 - 24.0 * w.big(n) as f32 - 1.0;
            while names.iter().any(|o| (o.2 - up).abs() < row - 0.1 && o.0 < x + half && x - half < o.1) {
                up -= row;
            }
            names.push((x - half, x + half, up));
            self.labels.push(Label {
                x,
                y: up,
                text: n.clone(),
                side: Side::Up,
                kind: Kind::Name,
                color: None,
                name: String::new(),
            });
        }
    }

    fn scene(&mut self, w: &World, high: i32, dt: f32, busy: &Option<String>) {
        let place = w.place_of(&self.me);
        let Some(l) = w.layout(&place) else { return };
        let (mw, mh) = (l.rows[0].chars().count() as i32 * 16, l.rows.len() as i32 * 16);
        let t = self.t;
        // 换了地图、改了画，把地图重新立一遍；看着没变的就不折腾显卡
        if self.relief.as_ref().is_none_or(|r| (r.0.as_str(), r.1) != (place.as_str(), w.rev)) {
            let Some(new) = Relief::new(w, &w.art[&place]) else { return };
            let same = |o: &Relief| o.px == new.px && o.cols == new.cols && o.cards.len() == new.cards.len();
            match &mut self.relief {
                Some(r) if r.0 == place && same(&r.2) => r.1 = w.rev,
                r => {
                    *r = Some((place.clone(), w.rev, Arc::new(new)));
                    self.stamp += 1;
                }
            }
        }
        let relief = self.relief.as_ref().unwrap().2.clone();
        // 一开始尽量让整张地图的高都看得见，最多比平常小四分之一；玩家滚了滚轮就听他的，
        // 最远看到整张地图，最近放大一倍。停下来的时候每个像素都是整数个真实的点
        let (wide, deep) = (self.vw as f32 * self.k, (high - FLOOR) as f32 * self.k);
        let fit = |v: f32| ((v * self.sf).floor() as i32).max(1);
        let (base, tall) = (fit(self.k), fit(deep / mh as f32));
        let least = (base * 3 + 3) / 4;
        let auto = tall.clamp(least, base);
        let step = self.roll.trunc() as i32;
        self.roll -= step as f32;
        if step != 0 {
            let far = least.min(tall.min(fit(wide / mw as f32)));
            let now = self.zoom.map_or(auto, |z| (z * self.sf).round() as i32);
            self.zoom = Some((now + step).clamp(far, base * 2) as f32 / self.sf);
        }
        let to = self.zoom.unwrap_or(auto as f32 / self.sf);
        self.z += (to - self.z) * (1.0 - (-dt * 16.0).exp());
        if self.was != place || (to - self.z).abs() < 0.03 {
            (self.z, self.was) = (to, place.clone());
        }
        self.zooming = self.z != to;
        self.room = ((wide / self.z).ceil() as i32, (deep / self.z).ceil() as i32);
        // 被删掉的、去了别处的不再占地方；位置留着，他身上没放完的特效还要用
        for (n, m) in self.men.iter_mut().filter(|(n, m)| m.place == place && w.place_of(n) != place) {
            if !n.starts_with("台:") {
                (m.man, m.goal, m.path, m.fling) = (false, GONE, vec![], None);
            }
        }
        self.steed = w.steed(&self.me);
        // 人往该去的格子走，能骑的也是
        for n in w.inside(&place) {
            let Some(p) = w.things[&n].pos else { continue };
            let mine = n == self.me || self.steed.as_ref() == Some(&n);
            let ride = w.things[&n].ride;
            let man = w.things[&n].actor.is_some() && !w.things[&n].hidden;
            // 别的人这会儿站在哪儿
            let rest: Vec<(String, f32, f32, [i32; 2], &[i32])> = self
                .men
                .iter()
                .filter(|(o, m)| {
                    **o != n
                        && m.man
                        && m.place == place
                        && w.things
                            .get(*o)
                            .is_some_and(|t| t.place == place && t.holder.is_empty() && !t.hidden && !t.down)
                })
                .map(|(o, m)| (o.clone(), m.x, m.y, m.into(), m.feet))
                .collect();
            let cells: Vec<[i32; 2]> = rest
                .iter()
                .flat_map(|r| {
                    [[r.1.round() as i32, r.2.round() as i32], r.3]
                        .into_iter()
                        .flat_map(|c| r.4.iter().map(move |d| [c[0] + d, c[1]]))
                })
                .collect();
            let m = self.men.entry(n.clone()).or_insert_with(|| Walker {
                wait: 0.0,
                man,
                met: false,
                place: String::new(),
                x: p[0] as f32,
                y: p[1] as f32,
                goal: p,
                path: vec![],
                flip: false,
                face: [0, 0],
                led: false,
                fall: if w.things[&n].down { 1.0 } else { 0.0 },
                fling: None,
                feet: &[0],
                ran: -9.0,
            });
            (m.man, m.feet) = (man, w.feet(&n));
            let side = m.flip;
            m.lie(w.things[&n].down, dt);
            if (man || ride > 0.0) && m.path.is_empty() {
                m.led = false;
                m.met |= w.things[&n].turn.is_some();
                m.turn(w.things[&n].turn.unwrap_or(w.things[&n].face));
            }
            if m.place != place || m.goal == GONE || (w.things[&n].actor.is_none() && ride == 0.0 && m.fling.is_none())
            {
                (m.place, m.x, m.y, m.goal, m.path) = (place.clone(), p[0] as f32, p[1] as f32, p, vec![]);
            }
            if m.goal[0] < 0 {
                // 刚从别人身上下来
                let way = w.path(&place, [m.x.round() as i32, m.y.round() as i32], p, &cells, &n);
                (m.goal, m.path) = (p, if way.is_empty() { vec![p] } else { way });
            }
            // 倒了的不会自己走：走到半道就倒在当地；一边倒一边换了地方，是被打飞的
            if w.things[&n].down && m.fling.is_none() {
                if m.goal != p {
                    m.fling = Some([m.x, m.y, 0.0, 0.0]);
                } else if !m.path.is_empty() {
                    m.path.clear();
                    self.fell.push((n.clone(), [m.x.round() as i32, m.y.round() as i32]));
                }
            }
            // 被打飞的：直直飞过去，落地
            if let Some([fx, fy, u, _]) = m.fling {
                let (dx, dy) = (p[0] as f32 - fx, p[1] as f32 - fy);
                let far = (dx * dx + dy * dy).sqrt();
                let u = u + dt / (far / 15.0).clamp(0.12, 0.6);
                (m.x, m.y, m.goal, m.path) = (fx + dx * u.min(1.0), fy + dy * u.min(1.0), p, vec![]);
                m.fling = (u < 1.0).then_some([fx, fy, u, far]);
                continue;
            }
            if m.goal != p {
                let at = [m.x.round() as i32, m.y.round() as i32];
                m.led = !mine || (p[0] - at[0]).abs() + (p[1] - at[1]).abs() > 1;
                m.path = if !m.led {
                    vec![p]
                } else {
                    let way = w.path(&place, at, p, &cells, &n);
                    if way.is_empty() { w.path(&place, at, p, &[], &n) } else { way }
                };
                m.goal = p;
                if m.path.is_empty() {
                    (m.x, m.y) = (p[0] as f32, p[1] as f32);
                }
            }
            let mut left = dt * if mine { 5.6 } else { 3.6 } * if ride > 0.0 { ride } else { 1.0 };
            if !m.path.is_empty() {
                m.ran = t;
            }
            while let Some(&q) = m.path.first() {
                let (dx, dy) = (q[0] as f32 - m.x, q[1] as f32 - m.y);
                let far = dx.abs() + dy.abs();
                // 要迈进的那一格上有人：先试着绕，绕不开就等，等不来就停在这儿
                if !mine && far > 0.98 && !(q == p && w.things[&n].over) {
                    if let Some(by) = rest.iter().find(|r| clash(r.1, r.2, r.3, r.4, q, w.feet(&n))) {
                        let at = [m.x.round() as i32, m.y.round() as i32];
                        let way = w.path(&place, at, p, &cells, &n);
                        if !way.is_empty() && way.first() != Some(&q) {
                            m.path = way;
                            continue;
                        }
                        m.wait += dt;
                        if m.wait > 1.2 {
                            (m.wait, m.goal, m.path) = (0.0, at, vec![]);
                            self.stuck.push((n.clone(), at, by.0.clone()));
                        }
                        break;
                    }
                    m.wait = 0.0;
                }
                if !m.led {
                    m.turn(w.things[&n].face);
                } else if far > 0.02 {
                    m.toward(dx, dy, dx.abs() >= dy.abs());
                }
                if far <= left {
                    (m.x, m.y) = (q[0] as f32, q[1] as f32);
                    left -= far;
                    m.path.remove(0);
                    if left <= 0.0 {
                        break;
                    }
                } else {
                    m.x += dx / far * left;
                    m.y += dy / far * left;
                    break;
                }
            }
            // 能骑的只画了侧面：往上往下跑，头还冲着原来那边
            if ride > 0.0 && m.face[0] == 0 {
                m.flip = side;
            }
        }
        // 在别人身上的跟着那个人，先算底下的，再算上头的
        let mut up: Vec<(Vec<String>, String)> =
            w.present(&place).into_iter().map(|n| (w.under(&n), n)).filter(|(u, _)| !u.is_empty()).collect();
        up.sort_by_key(|(u, _)| u.len());
        // 谁叠在谁前面
        let mut stack: HashMap<String, f32> = HashMap::new();
        for (u, n) in &up {
            let Some((x, y, flip, face)) =
                self.men.get(&u[0]).filter(|b| b.place == place).map(|b| (b.x, b.y, b.flip, b.face))
            else {
                continue;
            };
            let ([mut dx, dy], mut front) = w.lean_of(n);
            // 底下那个正对着、背对着：手里的朝下都在身前、朝上都在身后，背上的到正中去
            let man = w.actor(&u[0]).is_some();
            let ride = w.things[&u[0]].ride > 0.0;
            if man && !ride && face[1] != 0 && self.men[&u[0]].fall < 0.5 {
                let hand = w.things[n].hand;
                (dx, front) = (if hand { dx } else { 0 }, if hand { face[1] > 0 } else { front == (face[1] > 0) });
            }
            let [sx, sy] = w.shift(&u[0]).map(|v| v as f32 / 16.0);
            let (x, y) = (x + sx, y + sy);
            let (tx, ty) = (x + if flip { -dx } else { dx } as f32 / 16.0, y - dy as f32 / 16.0);
            let d = stack.get(&u[0]).copied().unwrap_or(0.0);
            stack.insert(n.clone(), d + dy as f32 / 16.0 + if front { 0.01 } else { -0.01 });
            let m = self.men.entry(n.clone()).or_insert_with(|| Walker {
                wait: 0.0,
                man: false,
                met: false,
                place: place.clone(),
                x: tx,
                y: ty,
                goal: [-1, -1],
                path: vec![],
                flip,
                face: [0, 0],
                led: false,
                fall: 0.0,
                fling: None,
                feet: &[0],
                ran: -9.0,
            });
            m.man = false;
            m.lie(w.things[n].down, dt);
            // 坐着东西的自己转；在人身上的跟着那个人
            let face = if ride {
                [if flip { -1 } else { 1 }, 0]
            } else if man {
                face
            } else {
                w.things[n].turn.unwrap_or(w.things[n].face)
            };
            let settle = |m: &mut Walker| {
                m.flip = flip;
                m.face = [0, 0];
                m.turn(face);
            };
            let (gx, gy) = (tx - m.x, ty - m.y);
            if m.place != place || m.goal == [-1, -1] {
                (m.x, m.y, m.goal, m.path) = (tx, ty, [-1, -1], vec![]);
                settle(m);
                m.place = place.clone();
                continue;
            }
            // 先走到跟前，再凑过去、爬上去、跳进去，之后就贴着走
            if m.goal != [-2, -2] {
                let to = w.pos_of(n).filter(|_| w.things[n].actor.is_some());
                let at = [m.x.round() as i32, m.y.round() as i32];
                let mut way = to.map_or(vec![], |b| {
                    w.path(
                        &place,
                        at,
                        b,
                        &w.present(&place)
                            .iter()
                            .filter(|o| *o != n && w.actor(o).is_some())
                            .flat_map(|o| w.cells_of(o))
                            .collect::<Vec<_>>(),
                        n,
                    )
                });
                way.pop();
                way.push(HOP);
                (m.goal, m.path) = ([-2, -2], way);
            }
            let q = m.path[0];
            let (dx, dy, left) = if q == HOP {
                (gx, gy, dt * 6.0)
            } else {
                (q[0] as f32 - m.x, q[1] as f32 - m.y, dt * if *n == self.me { 5.6 } else { 3.6 })
            };
            let gone = (dx * dx + dy * dy).sqrt();
            if gone > 0.1 {
                m.toward(dx, dy, dx.abs() >= dy.abs());
            }
            if gone > left {
                (m.x, m.y) = (m.x + dx / gone * left, m.y + dy / gone * left);
            } else if q == HOP {
                (m.x, m.y, m.goal, m.path) = (tx, ty, [-1, -1], vec![]);
                settle(m);
            } else {
                (m.x, m.y) = (q[0] as f32, q[1] as f32);
                m.path.remove(0);
            }
        }
        // 说话的时候转过去，对着他说的那个人；站着没动过的，先对着玩家
        let eyes: Vec<(String, f32, f32)> = self
            .men
            .iter()
            .filter(|(n, m)| {
                m.place == place
                    && m.path.is_empty()
                    && **n != self.me
                    && w.things.get(*n).is_some_and(|t| t.actor.is_some() && t.holder.is_empty() && !t.down)
            })
            .filter_map(|(n, m)| {
                let to = self
                    .said
                    .get(n)
                    .filter(|s| t < s.till && !s.to.is_empty())
                    .map(|s| &s.to)
                    .or((!m.met).then_some(&self.me))?;
                let o = self.men.get(to).filter(|o| o.place == place)?;
                Some((n.clone(), o.x - m.x, o.y - m.y))
            })
            .collect();
        for (n, dx, dy) in eyes {
            let m = self.men.get_mut(&n).unwrap();
            m.met = true;
            if dx.abs() + dy.abs() > 0.3 {
                m.toward(dx, dy, dx.abs() > 0.9);
            }
        }
        // 转成什么样，记回账本：导演看得见，存下来再开也还是这样
        self.turned = self
            .men
            .iter()
            .filter(|(n, m)| {
                m.place == place
                    && m.path.is_empty()
                    && m.face != [0, 0]
                    && w.things.get(*n).is_some_and(|t| {
                        (t.actor.is_some() || t.ride > 0.0)
                            && w.steed(n).is_none()
                            && (t.turn.is_some() || t.face != m.face)
                    })
            })
            .map(|(n, m)| (n.clone(), m.face))
            .collect();
        // 镜头跟着玩家，地图小就居中
        let (px, py) =
            self.men.get(&self.me).map_or((mw as f32 / 2.0, mh as f32 / 2.0), |m| (m.x * 16.0 + 8.0, m.y * 16.0 + 4.0));
        let view = self.room.0;
        let tall = self.room.1;
        let mut lens = Lens::new((px, py), (wide / self.z, deep / self.z));
        // 斜着看，远处看得多、近处看得少：地图的上下边刚好贴着画面的上下边
        let (over, under) = lens.reach(relief.brow());
        let (lo, hi) = (over, mh as f32 - under);
        let hold = |p: f32, lo: f32, hi: f32| if lo >= hi { (lo + hi) / 2.0 } else { p.clamp(lo, hi) };
        lens.mid.1 = hold(py, lo, hi);
        let half = lens.side();
        let (left, right) = (half, mw as f32 - half);
        lens.mid.0 = hold(px, left, right);
        let home = lens.mid;
        // 说话的人在画面外头，镜头朝他挪一点，玩家还留在画面里；玩家一走就回来
        let here = |n: &str| self.men.get(n).filter(|m| m.place == place && w.pos_of(n).is_some());
        if let Some((n, _)) = self
            .said
            .iter()
            .filter(|(n, s)| t < s.till && here(n).is_some())
            .max_by(|a, b| a.1.born.total_cmp(&b.1.born))
        {
            self.focus = Some(n.clone());
        }
        let still = self.men.get(&self.me).is_none_or(|m| m.path.is_empty());
        let to = self.focus.as_deref().filter(|_| still).and_then(here).map_or((0.0, 0.0), |m| {
            // 这一边看得见 near 到 far，要连 from、to 也看见
            let pan = |home: f32, me: f32, from: f32, to: f32, reach: (f32, f32), lo: f32, hi: f32| {
                if lo >= hi {
                    return 0.0;
                }
                let at = home + (from - home + reach.0).min(0.0) + (to - home - reach.1).max(0.0);
                at.clamp(me + 24.0 - reach.1, me - 40.0 + reach.0).clamp(lo, hi) - home
            };
            let (x, y) = (m.x * 16.0 + 8.0, m.y * 16.0 + 16.0);
            (
                pan(home.0, px, x - 40.0, x + 40.0, (half, half), left, right),
                pan(home.1, py, y - 56.0, y + 8.0, (over, under), lo, hi),
            )
        });
        if !still {
            self.focus = None;
        }
        let ease = 1.0 - (-dt * 4.0).exp();
        self.pan.0 += (to.0 - self.pan.0) * ease;
        self.pan.1 += (to.1 - self.pan.1) * ease;
        lens.mid = (home.0 + self.pan.0, home.1 + self.pan.1);
        self.lens = lens;
        // 对焦在画面正中，人走动时哪儿清楚哪儿虚都不变
        self.sharp = lens.mid.1;
        let see = |x: f32, y: f32, base: f32| lens.see(&relief, x, y, base);
        let pic = |key: &str, frame: usize, x: f32, y: f32, base: f32| Pic {
            key: key.into(),
            frame,
            x,
            y,
            base,
            flip: false,
            tint: WHITE,
            spin: 0.0,
        };
        let mut all: Vec<(f32, String)> = w
            .present(&place)
            .into_iter()
            .filter(|n| {
                self.men.get(n).is_some_and(|m| {
                    m.place == place && (!w.things[n].hidden || (w.things[n].over && !m.path.is_empty()))
                }) && w.pos_of(n).is_some()
            })
            .map(|n| {
                (
                    self.men[&n].y + stack.get(&n).copied().unwrap_or(0.0) - if w.things[&n].down { 0.3 } else { 0.0 }
                        + if w.things[&n].over && w.things[&n].front == Some(false) {
                            -0.01
                        } else if w.things[&n].actor.is_some()
                            || !w.things[&n].holder.is_empty()
                            || w.things.values().any(|t| t.holder == n && t.actor.is_some())
                        {
                            0.1
                        } else {
                            0.0
                        },
                    n,
                )
            })
            .collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let near = w.beside(&self.me);
        // 谁站在哪儿：脚底正中、头顶，都是画面上的点
        let mut heads: Vec<(String, f32, f32, f32)> = vec![];
        for (_, n) in all {
            let m = &self.men[&n];
            // 脚底正中
            let [sx, sy] = w.shift(&n).map(|v| v as f32);
            let (mut x, mut y) = (m.x * 16.0 + 8.0 + sx, m.y * 16.0 + 15.0 + sy);
            // 在人身上的、骑着的，跟底下那个站在同一处
            let root = w.under(&n).pop().unwrap_or(n.clone());
            let base = self
                .men
                .get(&root)
                .filter(|_| root != n && m.goal[0] < 0 && m.path.is_empty())
                .map_or(y, |r| r.y * 16.0 + 15.0 + w.shift(&root)[1] as f32);
            let (man, held) = (w.things[&n].actor.is_some(), !w.things[&n].holder.is_empty());
            if w.inner(&n) && m.path.is_empty() {
                // 在里面，看不见，声音还从那儿出来
                let (p, q) = (see(x, y - 14.0, base), see(x, y, base));
                heads.push((n, q.0, p.1, q.1));
                continue;
            }
            if w.things[&n].over && m.path.is_empty() {
                let [dx, dy] = w.lean_of(&n).0;
                (x, y) = (x + if m.flip { -dx } else { dx } as f32, y - dy as f32);
            }
            // 跑起来一颠一颠的，骑着的人跟着颠，脚后头扬土
            let ride = w.things[&n].ride > 0.0;
            let runs = w.things[&root].ride > 0.0 && self.men.get(&root).is_some_and(|r| t - r.ran < 0.12);
            if runs {
                if ride && (t * 11.0) as i32 != ((t - dt) * 11.0) as i32 {
                    let back = if m.flip { 1.0 } else { -1.0 };
                    let up = (t * 53.0).sin();
                    self.sparks.push((
                        x + back * (9.0 + up * 3.0),
                        y - 2.0,
                        back * 12.0,
                        -9.0 - up * 4.0,
                        t,
                        [214, 200, 176],
                    ));
                }
                y -= ((t * 9.0) as i32 % 2) as f32;
            }
            let mut tall = 16.0;
            let bare = !w.art.contains_key(&n);
            let hand = w.things[&n].hand;
            if !bare {
                let (sw, sh) = size(w, &n);
                // 越倒越快；往背后倒，脸朝上
                // 早先画成躺着的，就不再放倒一回
                let a = if sw > sh && (man || w.lying(&n)) { 0.0 } else { m.fall * m.fall };
                let folk = man || ride || w.lying(&n);
                let left = !folk || m.flip;
                let gap = w.bounds(&n).map_or(0.0, |b| (b[0] - b[3]) as f32);
                let mid = sh / 2.0 + (sw / 2.0 - gap - sh / 2.0) * a;
                let lift = m.fling.map_or(0.0, |f| (f[2] * std::f32::consts::PI).sin() * (f[3] * 4.0).min(18.0));
                tall = sh + (sw - sh) * a;
                y -= lift;
                if man && m.fall < 0.5 && !w.things[&n].over && (!held || !m.path.is_empty()) {
                    let k = w.big(&n);
                    for i in 0..k * 2 - 1 {
                        self.pics.push(pic("·影", 0, x - 7.0 * k as f32 + 7.0 * i as f32, y - 3.0, y));
                    }
                }
                // 正面、背影是另外两张；倒下去的时候都用侧面
                let way = if man && !ride && m.fall < 0.05 { m.face[1] } else { 0 };
                let key = if way == 0 {
                    n.clone()
                } else {
                    format!("{n}{}{}", soapera::art::WAY, if way < 0 { "上" } else { "下" })
                };
                self.pics.push(Pic {
                    flip: (folk || hand) && way == 0 && (!m.flip != (hand && w.mirror(&n))),
                    spin: if left { 90.0 } else { -90.0 } * a,
                    ..pic(
                        &key,
                        if !ride {
                            (t * 4.0) as usize
                        } else if runs {
                            (t * 9.0) as usize
                        } else {
                            0
                        },
                        x - sw / 2.0,
                        y - mid - sh / 2.0,
                        base,
                    )
                });
            }
            let mine = held && w.actor(&w.things[&n].holder).is_some();
            let under = self.steed.as_ref() == Some(&n);
            if !man && !mine && !under {
                // 能碰的东西隔一会儿闪一下；还没画的就只有这点光
                let p = (t * 0.45 + (hash(&n) % 97) as f32 / 97.0).fract();
                if p < 0.16 || bare {
                    let two = if bare { (t * 3.0) as i32 % 2 == 1 } else { (p / 0.055) as i32 == 1 };
                    self.pics.push(pic(if two { "·闪2" } else { "·闪1" }, 0, x + 2.0, y - tall + 2.0, base));
                }
            }
            if man || (near.contains(&n) && !mine && !under) {
                let (p, q) = (see(x, y - tall.max(10.0) + 1.0, base), see(x, y, base));
                heads.push((n, q.0, p.1, q.1));
            }
        }
        // 叠在一起的几个人，名字从最高的头顶往上一行一行排，不写在别人脸上
        for i in 0..heads.len() {
            let base = |n: &str| {
                if w.inner(n) || self.men[n].path.last() == Some(&HOP) {
                    n.to_string()
                } else {
                    w.under(n).pop().unwrap_or(n.to_string())
                }
            };
            let root = base(&heads[i].0);
            if up.is_empty() || heads[..i].iter().any(|h| base(&h.0) == root) {
                continue;
            }
            let mut pile: Vec<usize> = (i..heads.len()).filter(|&j| base(&heads[j].0) == root).collect();
            pile.sort_by(|&a, &b| heads[a].2.total_cmp(&heads[b].2));
            let high = heads[pile[0]].2;
            for (row, j) in pile.into_iter().enumerate() {
                heads[j].2 = high - row as f32 * 6.0;
            }
        }
        // 先摆刚说的，再摆早一点的；早的要是跟新的压上了就收掉
        let k = self.z;
        let mut talks: Vec<(f32, usize, String, String)> = vec![];
        for (i, (n, ..)) in heads.iter().enumerate() {
            let talk = self.said.get(n).filter(|s| t < s.till);
            // 轮到他了，话音还没做好，也算在想
            let think = busy.as_deref() == Some(n)
                || (t >= self.until && self.cues.front().is_some_and(|c| &c.who == n && c.kind == "说"));
            if let Some(s) = talk {
                talks.push((
                    s.born,
                    i,
                    if s.to.is_empty() || s.to == *n { n.clone() } else { format!("{n} → {}", s.to) },
                    s.text.clone(),
                ));
            } else if think {
                talks.push((-1.0, i, n.clone(), "· · ·".into()));
            }
        }
        talks.sort_by(|a, b| b.0.total_cmp(&a.0));
        let boss = self.said.get("导演").filter(|s| t < s.till || w.stopped.is_some()).map(|s| {
            let (bw, bh) = bubble("", &s.text);
            let (l, b) = ((self.dir.0 as f32 - 14.0) * self.k, (self.dir.1 as f32 - 27.0) * self.k);
            (s.born, [l, b - bh, l + bw, b])
        });
        self.yield_ = false;
        let (mut full, mut speak) = (vec![], std::collections::HashSet::new());
        for (born, i, name, text) in talks {
            let (n, x, head, foot) = &heads[i];
            let (bw, bh) = bubble(&name, &text);
            let right = view as f32 * k;
            let mid = (x * k).clamp(bw / 2.0 + 8.0, (right - bw / 2.0 - 8.0).max(bw / 2.0 + 8.0));
            // 头顶放不下就放脚底下
            let up = (head - 4.0) * k - bh >= 8.0;
            let low = if up { (head - 4.0) * k } else { foot * k + 8.0 + bh };
            // 人在画面外头，话也留在画面里
            let floor = ((high - FLOOR) as f32 * self.k - 4.0).max(bh + 8.0);
            let out = low > floor || low < bh + 8.0;
            let low = low.clamp(bh + 8.0, floor);
            let at = [mid - bw / 2.0, low - bh, mid + bw / 2.0, low];
            if full.iter().any(|f| hit(f, &at)) {
                continue;
            }
            if let Some((b, _)) = boss.as_ref().filter(|b| hit(&b.1, &at)) {
                if *b > born {
                    continue;
                }
                self.yield_ = true;
            }
            full.push(at);
            speak.insert(i);
            // 气泡的小尖画在字那一层，幕没全开就先不画
            if up && !out && self.open >= 1.0 {
                let r = k / self.k;
                let at = (x * r - 4.5, (head - 4.0) * r);
                self.cast.push(pic("·尖", 0, at.0, at.1, 0.0));
            }
            let n = n.clone();
            let color = Some(HUES[self.hue(&n)].1);
            self.labels.push(Label { x: mid / k, y: low / k, text, side: Side::Up, kind: Kind::Bubble, color, name });
        }
        // 写好的名字占着哪儿：左、上、右、下
        let mut names: Vec<[f32; 4]> = vec![];
        for (_, (n, x, head, foot)) in heads.iter().enumerate().filter(|(i, _)| !speak.contains(i)) {
            if w.inner(n) && self.men[n].path.is_empty() {
                continue;
            }
            if w.things[n].actor.is_some() && !w.art.contains_key(n) {
                continue; // 还没画好的演员算没上场，不单挂个名字
            }
            let (x, mut y) = (*x, head - 1.0);
            // 人贴着画面上边，头顶没地方了，名字也留在画面里
            if foot * k > 12.0 {
                y = y.max(24.0 / k);
            }
            if y > tall as f32 {
                continue; // 人在舞台后头，名字也别露出来
            }
            let half = n.chars().count() as f32 * FONT / 2.0;
            if full.iter().any(|f| hit(f, &[x * k - half, y * k - 22.0, x * k + half, y * k])) {
                continue; // 气泡压着的名字就不写了
            }
            // 挨得近，名字压上了就往上错一行；上头没地方就往下错
            let spot = |y: f32| [x * k - half - 5.0, y * k - 21.0, x * k + half + 5.0, y * k];
            let clear = |y: f32| y * k >= 22.0 && !names.iter().any(|o| hit(o, &spot(y)));
            let rows = [0.0, -1.0, -2.0, 1.0, 2.0, -3.0, 3.0];
            y = rows.iter().map(|r| y + r * 22.0 / k).find(|y| clear(*y)).unwrap_or(y);
            names.push(spot(y));
            let color = if w.things[n].actor.is_some() { Some(HUES[self.hue(n)].0) } else { None };
            self.labels.push(Label {
                x,
                y,
                text: n.clone(),
                side: Side::Up,
                kind: Kind::Name,
                color,
                name: String::new(),
            });
        }
        self.floats.retain(|f| t - f.3 < 1.8);
        for (at, text, col, born) in &self.floats {
            let (x, y) = self.men.get(at).map_or((self.room.0 as f32 / 2.0, tall as f32 / 2.0), |m| {
                let base = m.y * 16.0 + 15.0;
                let p = see(m.x * 16.0 + 8.0 + w.shift(at)[0] as f32, base - 3.0 - 24.0 * w.big(at) as f32, base);
                (p.0, p.1)
            });
            self.labels.push(Label {
                x,
                y: y.min(tall as f32) - (t - born) * 12.0,
                text: text.clone(),
                side: Side::Up,
                kind: Kind::Float,
                color: Some(*col),
                name: String::new(),
            });
        }
        self.sparks.retain(|s| t - s.4 < 0.8);
        for (x, y, vx, vy, born, col) in &self.sparks {
            let a = t - born;
            self.pics.push(Pic { tint: *col, ..pic("·花", 0, x + vx * a, y + vy * a + 40.0 * a * a, y + 8.0) });
        }
        self.magic(w, dt);
        self.said.retain(|n, s| t < s.till + 1.0 || (n == "导演" && w.stopped.is_some()));
    }

    /// 特效：放一下的、一直挂着的，都画在一张跟地图对齐的画布上
    fn magic(&mut self, w: &World, dt: f32) {
        if self.casts.is_empty() && w.aura.is_empty() && self.charge.is_none() {
            return;
        }
        let Some((_, _, relief)) = &self.relief else { return };
        let (relief, lens) = (relief.clone(), self.lens);
        let mut c = Canvas::new(self.room.0 + 2, self.room.1 + 2);
        let art = |n: &str| w.art.get(n).filter(|a| a.layout.is_none()).map(|a| soapera::tools::paint(w, a, 0));
        // 在地图上的脚底正中，和有多高、朝哪边；拿在手里的算在那个人身上
        let place = w.place_of(&self.me);
        let foot = |n: &str| {
            // 整个场面，或者地图上有名字的一处
            if n == place {
                return Some(((lens.mid.0, lens.mid.1 + self.room.1 as f32 * 0.2), 24.0, false, 0));
            }
            if let Some(q) = w.layout(&place).filter(|_| !w.things.contains_key(n)).and_then(|l| l.spots.get(n)) {
                return Some((((q[0] * 16 + 8) as f32, (q[1] * 16 + 15) as f32), 16.0, false, 0));
            }
            let mut n = n.to_string();
            while let Some(t) = w.things.get(&n).filter(|t| !t.holder.is_empty() && t.actor.is_none()) {
                n = t.holder.clone();
            }
            self.men.get(&n).filter(|m| m.place == place).map(|m| {
                let (x, y) = (m.x * 16.0 + 8.0 + w.shift(&n)[0] as f32, m.y * 16.0 + 15.0);
                ((x, y), size(w, &n).1, m.flip, m.face[1])
            })
        };
        // 地图上的一处，落在画面的哪儿，近大远小几倍
        let seen = |p: (f32, f32)| lens.see(&relief, p.0, p.1, p.1);
        let mut lights = vec![];
        let mut hits = vec![];
        let mut one = |name: &str, at: &str, to: &str, t: f32, was: f32| {
            let made = w.magic.get(name).map(|m| (&m.0, m.1)).or(name.is_empty().then(|| (magic::gather(), Some(0.9))));
            let (Some((layers, around)), Some((from, tall, flip, up))) = (made, foot(at)) else { return };
            let man = w.actor(at).is_some();
            // 没说打谁，就照他脸朝的那边打出去
            let ahead = if !man {
                from
            } else if up != 0 {
                (from.0, from.1 + up as f32 * 72.0)
            } else {
                (from.0 + if flip { -80.0 } else { 80.0 }, from.1)
            };
            let (to, to_tall) = foot(to).map_or((ahead, tall), |f| (f.0, f.1));
            let way = if !man || up == 0 {
                ""
            } else if up < 0 {
                "上"
            } else {
                "下"
            };
            let body = art(at)
                .filter(|_| !w.things.get(at).is_some_and(|t| t.down))
                .map(|(bw, bh, px)| if man { soapera::tools::person(w, &w.art[at], 0, way) } else { (bw, bh, px) });
            let view = [(self.room.0 + 2) as f32, (self.room.1 + 2) as f32, lens.corner().0, lens.corner().1];
            let flat = magic::Scene { from, to, tall, to_tall, body: None, art: &art, left: flip, up, view };
            for (p, up, color, power) in magic::lights(layers, t, around, &flat) {
                lights.push(Light { x: p.0, base: p.1, up, color, power });
            }
            // 光照着地图算，画照着画面算
            let (p, q) = (seen(from), seen(to));
            let body = body.map(|b| zoomed(b, p.2));
            let sc = magic::Scene {
                from: (p.0, p.1),
                to: (q.0, q.1),
                tall: tall * p.2,
                to_tall: to_tall * q.2,
                body: body.as_ref().map(|(bw, bh, px)| {
                    (p.0 - *bw as f32 / 2.0, p.1 - *bh as f32, *bw, px.as_slice(), man && up == 0 && !flip)
                }),
                ..flat
            };
            magic::draw(layers, t, around, &sc, &mut c);
            if around.is_none() {
                hits.extend(magic::beats(layers, was, t).into_iter().cloned());
            }
        };
        if let Some(who) = &self.charge {
            one("", who, "", self.t, self.t);
        }
        for a in &w.aura {
            one(&a[0], &a[1], "", self.t, self.t);
        }
        for x in &mut self.casts {
            let was = x.3;
            x.3 += dt;
            one(&x.0, &x.1, &x.2, x.3, was);
        }
        self.casts.retain(|x| w.magic.get(&x.0).is_some_and(|m| x.3 < magic::length(&m.0)));
        for l in hits {
            match l["type"].as_str() {
                Some("震") => self.shake = 0.6,
                Some("闪") => self.flash = 0.7,
                _ => {
                    if let Some(s) = &self.sound {
                        self.late.extend(hum(s, &l).map(|k| (k, self.t + 0.7)));
                    }
                }
            }
        }
        self.lights = lights;
        self.glow = Some(c);
    }

    /// 脚底下的名字占多高
    fn tag(&self) -> i32 {
        ((FONT + 6.0) / self.k.max(1.0)).ceil() as i32 + 1
    }
    /// 小矮人站几格远一个：脚下的名字不能挨着
    fn apart(&self) -> i32 {
        ((FONT * 2.0 + 14.0) / self.k.max(1.0)).ceil().max(13.0) as i32
    }
    /// 第几个小矮人站在哪儿
    fn post(&self, i: usize) -> i32 {
        DWARF.max(self.dir.0 + self.apart()) + self.apart() * i as i32
    }
    /// 小矮人一直站到哪儿，输入框从这儿往右摆
    pub fn crowd(&self) -> i32 {
        self.post(CREW.len() - 1) + self.apart() / 2 + 3
    }
    /// 导演旁边的剧组：谁有活谁趴着写。名字一直写在脚下，导演的也是
    fn dwarfs(&mut self, c: &mut Canvas) {
        let (y, low) = (self.dir.1, (self.dir.1 + self.tag()) as f32);
        let mut names = vec![(self.dir.0, "导演", [240, 200, 110])];
        for (i, (name, dye)) in CREW.iter().enumerate() {
            if self.crew[i] {
                // 手上的活一件接一件，中间空一小会儿不算停
                self.pens[i] = self.now + 1.5;
            }
            let x = self.post(i);
            self.kit.dwarf(c, i, x, y, self.now, self.now < self.pens[i]);
            names.push((x, name, dye[0]));
        }
        self.labels.extend(names.into_iter().map(|(x, name, color)| Label {
            x: x as f32,
            y: low,
            text: name.into(),
            side: Side::Up,
            kind: Kind::Name,
            color: Some(color),
            name: String::new(),
        }));
    }
    /// 导演头上的话
    fn speech(&mut self, w: &World, idle: bool) {
        let (x, y) = self.dir;
        // 停下来等玩家的时候，最后那句一直留着，免得他不知道等什么
        let said = self
            .said
            .get("导演")
            .filter(|s| self.t < s.till || self.front || w.stopped.is_some())
            .map(|s| (s.text.clone(), s.born));
        let text = match said {
            Some(s) => s.0,
            None if self.front && w.log.is_empty() => "今天想来点什么节目？".into(),
            None if self.front && w.ended && idle => "落幕了。还想接着演吗？".into(),
            None => return,
        };
        if self.yield_ && !self.front {
            return;
        }
        self.labels.push(Label {
            x: x as f32 - 14.0,
            y: y as f32 - 27.0,
            text,
            side: Side::Left,
            kind: Kind::Bubble,
            color: None,
            name: String::new(),
        });
    }
}
const WHITE: [u8; 3] = [255; 3];
/// 描边、染色要跟台上的人一样大，近大远小也跟着变
fn zoomed((w, h, px): (usize, usize, Vec<u8>), k: f32) -> (usize, usize, Vec<u8>) {
    let (nw, nh) = ((w as f32 * k).round().max(1.0) as usize, (h as f32 * k).round().max(1.0) as usize);
    if (nw, nh) == (w, h) {
        return (w, h, px);
    }
    let at = |x: usize, y: usize| ((y * h / nh) * w + x * w / nw) * 4;
    let new = (0..nh * nw).flat_map(|i| px[at(i % nw, i / nw)..][..4].to_vec()).collect();
    (nw, nh, new)
}
/// 这张画多宽多高
fn size(w: &World, n: &str) -> (f32, f32) {
    w.art.get(n).and_then(|a| a.frames.first()).map_or((16.0, 16.0), |f| (f[0].chars().count() as f32, f.len() as f32))
}

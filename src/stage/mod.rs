//! 后台：谁什么时候醒。只有导演由引擎叫醒，别人都由导演叫。台上同时只有一个在想，编剧和道具组在后台干。
mod crew;
mod hints;

pub use hints::changes;

use crate::{
    agents::{Claude, Codex, Halt, cut},
    mcp,
    sound::Sound,
    tools::{self, Who},
    world::World,
};
use parking_lot::{Condvar, Mutex};
use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    path::PathBuf,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

const COLD: f32 = 15.0; // 冷场多久叫一次导演
const ACTOR: &str = "sonnet";
const AWAY: f32 = 300.0; // 玩家多久没动静就歇着

pub struct Queue {
    pub events: Vec<String>,
    /// 后台交的活，等戏不停着的时候再报
    pub later: Vec<String>,
    pub actors: VecDeque<(String, String)>,
    pub painting: BTreeSet<String>,
    pub painted: Vec<String>,
    /// 导演正在想
    pub on_stage: bool,
    /// 轮到哪个演员了
    pub acting: Option<String>,
    pub last: Instant,
    pub player: Instant,
    pub quit: bool,
    /// 玩家刚说了做了什么，别等话说完，马上接
    rush: bool,
    /// 玩家在戏里打开了输入框：戏停住，谁都先不出下一招
    pub hold: bool,
    /// 玩家正在写戏里要说的、要做的，别抢着落幕
    pub typing: bool,
    nudged: bool,
    /// 编剧先交了地方和人，剧情还没写完
    pub early: bool,
    /// 导演想拉幕，还差人，等齐了叫他
    pub eager: bool,
}
impl Queue {
    pub fn painted_all(&self) -> bool {
        self.painting.is_empty()
    }
}
/// 手头的一份活：谁、做什么、做了多久。导演能随时叫停
struct Run {
    who: String,
    what: String,
    born: Instant,
    /// 悄悄先备着的，不报给导演
    show: bool,
    halt: Halt,
}
/// 在台上演过的：走 codex 的一人一段对话，走 claude 的一人一个
#[derive(Default)]
struct Cast {
    codex: Option<Codex>,
    threads: HashMap<String, [String; 2]>,
    own: Vec<(String, Claude)>,
}
type Made = (serde_json::Value, Option<f32>);
struct Guess {
    id: String,
    halt: Halt,
    born: Instant,
    /// 做好了没有
    made: Option<Made>,
    /// 用不着特效，或者没做成
    over: bool,
    /// 导演已经点了名：叫什么、没做成的话照什么重做
    claim: Option<(String, String)>,
}
pub struct Core {
    pub w: Mutex<World>,
    pub q: Mutex<Queue>,
    cv: Condvar,
    pub keys: Mutex<HashMap<String, Who>>,
    port: u16,
    /// 谁、几秒、折合几美元
    pub spent: Mutex<Vec<(String, f32, f64)>>,
    writer: Mutex<mpsc::Sender<(String, Halt)>>,
    singer: Mutex<mpsc::Sender<(String, String, Halt)>>,
    mage: Mutex<mpsc::Sender<(String, String, Halt)>>,
    runs: Mutex<Vec<Run>>,
    /// 哪把钥匙归哪块牌子管：叫停以后，他再交东西也不收
    halts: Mutex<HashMap<String, Halt>>,
    /// 谁刚说要做什么，特效组先照着做的
    guess: Mutex<HashMap<String, Guess>>,
    /// 站着等活的画师
    spare: Mutex<Vec<Claude>>,
    /// 台上这个，话说了、事也做了，就算演完
    did: Mutex<(String, bool, bool, Halt)>,
    /// 站着等戏的演员
    extras: Mutex<Vec<Claude>>,
    pub sound: Arc<Sound>,
    colours: Mutex<()>,
    me: std::sync::Weak<Core>,
    /// 存在哪儿，空着就不存
    pub file: Mutex<Option<PathBuf>>,
}

/// 一份活的短名字
fn short(t: &str) -> String {
    t.chars().take(18).collect()
}
impl Run {
    fn name(&self) -> String {
        match self.who.as_str() {
            "编剧" => "编剧在写剧本".into(),
            "道具组" => format!("道具组在画“{}”", short(&self.what)),
            "配音组" => format!("配音组在配“{}”", short(&self.what)),
            "特效组" => format!("特效组在做“{}”", short(&self.what)),
            w => format!("{w}正在演"),
        }
    }
}

fn model(k: &str, d: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| d.into())
}

impl Core {
    pub fn start(w: World, live: bool, file: Option<PathBuf>) -> Result<Arc<Core>, String> {
        let http = tiny_http::Server::http("127.0.0.1:0").map_err(|e| format!("本机接口开不了：{e}"))?;
        let port = http.server_addr().to_ip().unwrap().port();
        let (tx, rx) = mpsc::channel::<(String, Halt)>();
        let (sing, song) = mpsc::channel();
        let (mage, spell) = mpsc::channel();
        let mut w = w;
        w.tidy();
        let core = Arc::new_cyclic(|me| Core {
            w: Mutex::new(w),
            q: Mutex::new(Queue {
                events: vec![],
                later: vec![],
                actors: VecDeque::new(),
                painting: BTreeSet::new(),
                painted: vec![],
                on_stage: false,
                acting: None,
                last: Instant::now(),
                player: Instant::now(),
                quit: false,
                rush: false,
                hold: false,
                typing: false,
                nudged: false,
                early: false,
                eager: false,
            }),
            cv: Condvar::new(),
            keys: Mutex::default(),
            port,
            spent: Mutex::default(),
            writer: Mutex::new(tx),
            singer: Mutex::new(sing),
            mage: Mutex::new(mage),
            runs: Mutex::default(),
            halts: Mutex::default(),
            guess: Mutex::default(),
            spare: Mutex::default(),
            did: Mutex::default(),
            extras: Mutex::default(),
            sound: Sound::new(live || std::env::var("SOUND").is_ok()),
            colours: Mutex::new(()),
            me: me.clone(),
            file: Mutex::new(file),
        });
        if !live {
            return Ok(core); // 只看画面，不叫人
        }
        mcp::serve(core.clone(), http);
        let c = core.clone();
        std::thread::spawn(move || c.write_loop(rx));
        let c = core.clone();
        std::thread::spawn(move || c.voice_loop(song));
        // 三个人手，两边同时放招也来得及
        let spell = Arc::new(Mutex::new(spell));
        for _ in 0..3 {
            let (c, spell) = (core.clone(), spell.clone());
            std::thread::spawn(move || c.magic_loop(&spell));
        }
        let c = core.clone();
        std::thread::spawn(move || c.conduct());
        let c = core.clone();
        std::thread::spawn(move || c.act_loop());
        let c = core.clone();
        std::thread::spawn(move || c.tick());
        // 接着演存下的戏：上回没画完的人补上
        let (miss, old) = {
            let w = core.w.lock();
            (
                w.things
                    .iter()
                    .filter(|(n, t)| t.actor.is_some() && !w.art.contains_key(*n))
                    .map(|(n, _)| n.clone())
                    .collect::<Vec<_>>(),
                !w.log.is_empty(),
            )
        };
        miss.iter().for_each(|n| core.paint(n, ""));
        let dumb: Vec<String> = {
            let w = core.w.lock();
            w.things
                .iter()
                .filter(|(n, t)| t.actor.as_ref().is_some_and(|a| !a.player) && !w.voices.contains_key(*n))
                .map(|(n, _)| n.clone())
                .collect()
        };
        dumb.iter().for_each(|n| core.voice(n, ""));
        if old {
            core.stock();
            core.warm();
            core.wake("玩家打开了存下的戏，接着演".into());
        }
        Ok(core)
    }
    /// 给一个 agent 发钥匙
    fn url(&self, who: Who) -> String {
        let k: String = (0..24).map(|_| fastrand::alphanumeric()).collect();
        self.keys.lock().insert(k.clone(), who);
        format!("http://127.0.0.1:{}/{k}", self.port)
    }
    pub fn touch(&self) {
        self.q.lock().last = Instant::now();
    }
    pub fn wake(&self, e: String) {
        self.q.lock().events.push(e);
        self.cv.notify_all();
    }
    /// 后台交活这一类：正停着等玩家的话先攒着，等他动了再一起报，免得导演醒过来替他做了
    pub fn later(&self, e: String) {
        self.q.lock().later.push(e);
    }
    pub fn quit(&self) {
        self.q.lock().quit = true;
        self.cv.notify_all();
        let _ = self.writer.lock().send(Default::default());
    }
    pub fn unqueue(&self, who: &str) {
        self.q.lock().actors.retain(|(n, _)| n != who);
    }
    /// 台上、后台都没人在忙
    pub fn idle(&self) -> bool {
        let q = self.q.lock();
        q.events.is_empty()
            && q.later.is_empty()
            && q.actors.is_empty()
            && !q.on_stage
            && q.acting.is_none()
            && q.painting.is_empty()
            && !self.busy("")
    }
    /// 台上这个说了一句，或者动了手。两样都有了就算演完，不等他收尾
    pub fn did(&self, who: &str, say: bool) {
        let mut d = self.did.lock();
        if d.0 != who {
            return;
        }
        if say {
            d.1 = true
        } else {
            d.2 = true
        }
        if d.1 && d.2 {
            d.3.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }
    /// 接一份活
    pub fn begin(&self, who: &str, what: &str, show: bool) -> Halt {
        let halt = Halt::default();
        self.runs.lock().push(Run {
            who: who.into(),
            what: what.into(),
            born: Instant::now(),
            show,
            halt: halt.clone(),
        });
        halt
    }
    fn end(&self, h: &Halt) {
        self.runs.lock().retain(|r| !Arc::ptr_eq(&r.halt, h));
    }
    /// 拉幕还差谁、差什么。玩家和地图非有不可；有台词的等一等，等久了就不等；龙套不等，画好了自己上场
    pub fn lacking(&self, w: &World) -> Vec<String> {
        let p = w.player().unwrap_or_default();
        let place = w.place_of(&p);
        let soon = |n: &str| {
            let runs = self.runs.lock();
            runs.iter().any(|r| r.who == "道具组" && r.what == n && r.born.elapsed().as_secs() < 45)
        };
        let mut miss: Vec<String> = w
            .present(&place)
            .into_iter()
            .filter(|n| !w.art.contains_key(n))
            .filter(|n| *n == p || w.actor(n).is_some_and(|a| a.active && soon(n)))
            .collect();
        if w.layout(&place).is_none() {
            miss.push(format!("{place}的地图"));
        }
        miss
    }
    /// 把活交到一个人手里
    fn give(&self, c: &mut Claude, h: &Halt) {
        c.halt = h.clone();
        self.halts.lock().insert(c.key().into(), h.clone());
    }
    pub fn stopped(&self, key: &str) -> bool {
        self.halts.lock().get(key).is_some_and(cut)
    }
    /// 有没有人手上有活。who 空着就是不论谁
    pub fn busy(&self, who: &str) -> bool {
        self.runs.lock().iter().any(|r| r.show && (who.is_empty() || r.who == who))
    }
    /// 导演叫停：在做的马上停手，排着的不做了，做了一半的不要。返回停了哪些
    pub fn halt(&self, w: &mut World, who: &str, what: &str) -> Vec<String> {
        let what = if who == "配音组" { "" } else { what }; // 他们是凑一起配的，停就一起停
        self.halt_if(w, |a, b| {
            (who.is_empty() || a == who) && (what.is_empty() || b.contains(what) || what.contains(b))
        })
    }
    pub fn halt_if(&self, w: &mut World, f: impl Fn(&str, &str) -> bool) -> Vec<String> {
        let (hit, rest) =
            std::mem::take(&mut *self.runs.lock()).into_iter().partition::<Vec<_>, _>(|r| f(&r.who, &r.what));
        self.runs.lock().extend(rest);
        hit.iter().for_each(|r| r.halt.store(true, std::sync::atomic::Ordering::SeqCst));
        // 有人等着放的特效，也别等了
        w.asked.retain(|x| !hit.iter().any(|r| r.who == "特效组" && r.what == x[0]));
        self.guess.lock().retain(|_, g| !cut(&g.halt));
        let mut q = self.q.lock();
        let mut out: Vec<String> = hit.iter().filter(|r| r.show).map(Run::name).collect();
        q.actors.retain(|(n, t)| {
            let go = f(n, t);
            if go {
                out.push(format!("{n}（还没上）"));
            }
            !go
        });
        for r in hit.iter().filter(|r| r.who == "道具组") {
            q.painting.remove(&short(&r.what));
        }
        if hit.iter().any(|r| r.who == "编剧") {
            q.early = false;
        }
        if q.painting.is_empty() && !q.painted.is_empty() {
            let done = std::mem::take(&mut q.painted).join("、");
            q.later.push(format!("道具组交活了：{done}"));
        }
        self.cv.notify_all();
        out
    }
    /// 眼下谁手上有什么活
    pub fn jobs(&self) -> Vec<String> {
        self.runs
            .lock()
            .iter()
            .filter(|r| r.show)
            .map(|r| format!("{}，{} 秒了", r.name(), r.born.elapsed().as_secs()))
            .collect()
    }
    fn paid(&self, who: &str, secs: f32, usd: f64) {
        self.spent.lock().push((who.into(), secs, usd));
    }

    /// 玩家：说、做、跟导演说
    pub fn player(&self, kind: &str, text: &str) {
        let mut w = self.w.lock();
        // 幕都合上了，戏里的话、戏里的动作就不算了，更不能当成他回导演的话
        if w.curtain && matches!(kind, "说" | "做") {
            return;
        }
        let me = w.player();
        let ahead = me.as_ref().map(|m| w.facing(m)).unwrap_or_default();
        let near = me
            .as_ref()
            .map(|m| w.beside(m).join("、"))
            .filter(|s| !s.is_empty())
            .map(|s| format!("（{ahead}两格以内有：{s}）"))
            .unwrap_or(if ahead.is_empty() {
                ahead.clone()
            } else {
                format!("（{}）", ahead.trim_end_matches('；'))
            });
        let e = match (kind, me) {
            ("说", Some(me)) if !w.curtain => {
                tools::speak(&mut w, &me, "", text);
                format!("玩家（{me}）说：“{text}”{near}")
            }
            ("做", Some(me)) if !w.curtain => {
                let p = w.place_of(&me);
                w.note("想做", &me, "", &p, text, false);
                self.guess(&me, text);
                w.remember(&me, &format!("你想做：{text}"));
                format!("玩家（{me}）想做：{text}{near}{}", changes(&me, text))
            }
            ("跳过", _) => "你停下来等玩家，他按了跳过：什么也不说，什么也不做。照这个往下走，该有的后果照算".into(),
            _ => {
                w.note("戏外", "玩家", "导演", "", text, false);
                if w.curtain {
                    self.stock();
                }
                if w.title.is_empty() && w.things.is_empty() && w.script.is_empty() {
                    let old: Vec<_> = crate::saves::list()
                        .into_iter()
                        .map(|(_, w)| format!("《{}》{}", w.title, if w.ended { "（落幕了）" } else { "（没演完）" }))
                        .collect();
                    format!(
                        "玩家点戏：“{text}”{}",
                        if old.is_empty() {
                            String::new()
                        } else {
                            format!("\n  （存着的旧戏，新的在前：{}）", old.join("、"))
                        }
                    )
                } else if w.ended {
                    format!("落幕以后，玩家说：“{text}”")
                } else {
                    format!("玩家对你说戏外的话，先回他一句（say，who 写导演）：“{text}”")
                }
            }
        };
        w.stopped = None;
        drop(w);
        let mut q = self.q.lock();
        let left: Vec<_> = q.actors.drain(..).map(|(n, _)| n).collect();
        q.events.push(if left.is_empty() {
            e
        } else {
            format!("{e}\n  （你排着还没上的先停了：{}）", left.join("、"))
        });
        (q.last, q.player, q.rush) = (Instant::now(), Instant::now(), true);
        self.cv.notify_all();
    }
    /// 玩家按了方向：身子先转过去，前头堵着走不动也转
    pub fn turn(&self, w: &mut World, d: [i32; 2]) {
        let Some(me) = w.player() else { return };
        let (t, steed) = (&w.things[&me], w.steed(&me));
        if !t.down && (t.holder.is_empty() || steed.is_some() || w.actor(&t.holder).is_none()) {
            for n in [Some(me), steed].into_iter().flatten() {
                let t = w.things.get_mut(&n).unwrap();
                (t.face, t.turn) = (d, None);
            }
        }
    }
    /// 玩家走一步。走上跟别处同名的地方，就到了那一处
    pub fn step(&self, w: &mut World, d: [i32; 2], taken: impl Fn([i32; 2]) -> bool) -> bool {
        let Some(me) = w.player() else { return false };
        self.q.lock().player = Instant::now();
        // 骑着马、开着车，走的是它。坐着别的东西，一迈脚就下来了；在人身上、在什么里面，得等人放
        let steed = w.steed(&me);
        let t = &w.things[&me];
        if t.down {
            return false;
        }
        if steed.is_none() && !t.holder.is_empty() && (t.within || w.actor(&t.holder).is_some()) {
            return false;
        }
        let (from, Some(p)) = (w.place_of(&me), w.pos_of(&me)) else { return false };
        let q = [p[0] + d[0], p[1] + d[1]];
        let who = steed.clone().unwrap_or(me.clone());
        // 有人挡着就是过不去，走到半道的人也算
        if !w.free(&from, q, &who) || taken(q) {
            return false;
        }
        let t = w.things.get_mut(&who).unwrap();
        (t.pos, t.place, t.holder) = (Some(q), from.clone(), String::new());
        if steed.is_none() {
            (t.over, t.lean, t.front) = (false, None, None);
        }
        let to = w
            .layout(&from)
            .and_then(|l| l.spots.iter().find(|(_, s)| **s == q))
            .map(|(k, _)| k.clone())
            .filter(|k| *k != from && w.layout(k).is_some());
        if let Some(to) = to {
            let at = serde_json::json!(from);
            let at = if w.layout(&to).unwrap().spots.contains_key(&from) { at } else { serde_json::Value::Null };
            w.things.get_mut(&who).unwrap().place = to.clone();
            let pos = w.locate(&who, &to, &at).unwrap_or(None);
            // 别正好落在回去的那一格上
            w.things.get_mut(&who).unwrap().pos = pos;
            w.note("账本", &me, "", &to, &format!("从{from}到了{to}"), true);
            self.wake(format!("玩家（{me}）从{from}走到了{to}"));
        }
        true
    }
    pub fn save(&self, w: &World) {
        if let Some(f) = self.file.lock().as_ref().filter(|_| !w.title.is_empty()) {
            crate::saves::write(f, w);
        }
    }
    pub fn hold(&self, on: bool, typing: bool) {
        let mut q = self.q.lock();
        (q.hold, q.typing) = (on, typing);
        self.cv.notify_all();
    }
    /// 谁正在想：导演、台上的演员，可能两个都在想
    pub fn thinking(&self) -> (bool, Option<String>) {
        let q = self.q.lock();
        (q.on_stage, q.acting.clone())
    }
    /// 剧组谁手上有活：编剧、道具组、配音组、特效组
    pub fn crew(&self) -> [bool; 4] {
        let on = {
            let runs = self.runs.lock();
            ["编剧", "道具组", "配音组", "特效组"].map(|n| runs.iter().any(|r| r.who == n))
        };
        let sings = ["声", "曲", "响"].iter().any(|m| self.sound.making(m) == Some(true));
        [on[0], on[1], on[2] || sings, on[3]]
    }
    pub fn ask(&self, who: &str, text: &str) {
        match who {
            "编剧" => {
                let halt = self.begin("编剧", text, true);
                let _ = self.writer.lock().send((text.into(), halt));
                let (core, text) = (self.me.upgrade().unwrap(), text.to_string());
                std::thread::spawn(move || core.colour(&text)); // 趁他写的时候先把颜色定了
            }
            "道具组" => self.paint("", text),
            "配音组" => self.voice("", text),
            "特效组" => {
                self.conjure("", text);
            }
            _ => {
                let mut q = self.q.lock();
                // 还排着没上的，照新的来
                match q.actors.iter_mut().find(|x| x.0 == who) {
                    Some(x) => x.1 = text.into(),
                    None => q.actors.push_back((who.into(), text.into())),
                }
                self.cv.notify_all();
            }
        }
    }

    /// 时间往前走；冷场了叫导演
    fn tick(&self) {
        let mut t = Instant::now();
        let mut saved = (0, Instant::now());
        loop {
            std::thread::sleep(Duration::from_millis(250));
            let dt = t.elapsed().as_secs_f64();
            t = Instant::now();
            let mut w = self.w.lock();
            let waiting = w.stopped.is_some();
            let run = !w.curtain && !waiting && !self.q.lock().hold;
            // 打得正急就勤叫几回；玩家半分钟没动，还照平常，别趁他不在一直打他
            let cold = if w.beat > 0.0 && self.q.lock().player.elapsed().as_secs() < 30 { w.beat } else { COLD };
            let due = if run {
                let h = dt * w.speed / 60.0;
                w.pass(h)
            } else {
                vec![]
            };
            if w.log.len() != saved.0 && saved.1.elapsed().as_secs() > 3 {
                saved = (w.log.len(), Instant::now());
                self.save(&w);
            }
            let set = w.curtain && w.player().is_some() && self.lacking(&w).is_empty();
            let shut = w.curtain;
            drop(w);
            let mut q = self.q.lock();
            if q.quit {
                return;
            }
            // 早先没让他拉幕，现在能拉了
            if q.eager && (set || !shut) {
                q.eager = false;
                if shut {
                    q.events.push("现在可以拉幕了。还没画好的不等了，画好自己上场".into());
                }
            }
            q.events.extend(due);
            if !waiting {
                let l = std::mem::take(&mut q.later);
                q.events.extend(l);
            }
            if !run || q.on_stage || q.acting.is_some() || !q.actors.is_empty() || self.sound.left() > 0 {
                q.last = Instant::now();
            } else if q.events.is_empty()
                && q.last.elapsed().as_secs_f32() > cold
                && q.player.elapsed().as_secs_f32() < AWAY
            {
                q.last = Instant::now();
                q.events.push(format!("冷场了 {cold:.0} 秒，没人说话，也没人做事"));
            }
            if !q.events.is_empty() {
                self.cv.notify_all();
            }
        }
    }

    /// 导演：排着的演员上完，把攒下的事一次交给他。玩家一开口就不等了，台上那个还演着也先叫他
    fn conduct(&self) {
        let mut dir = Claude::new(
            &model("DIRECTOR", "sonnet"),
            &model("DIRECTOR_EFFORT", "不想"),
            include_str!("../../prompts/director.md").into(),
            self.url(Who::Director),
        );
        let mut fails = 0;
        loop {
            let mut q = self.q.lock();
            while (q.events.is_empty() || !(q.rush || q.acting.is_none() && q.actors.is_empty())) && !q.quit {
                self.cv.wait(&mut q);
            }
            // 台上的话还没说完两句，先别往下赶，免得戏跑到话前头去
            let t = Instant::now();
            // 玩家正打着字，戏停着，等他打完
            while !q.quit && (q.hold || !q.rush && self.sound.left() > 1 && t.elapsed().as_secs() < 25) {
                self.cv.wait_for(&mut q, Duration::from_millis(150));
            }
            q.rush = false;
            if q.quit {
                return;
            }
            let mut ev = std::mem::take(&mut q.later);
            ev.append(&mut q.events);
            q.on_stage = true;
            drop(q);
            let msg = self.brief(&ev, dir.fresh);
            let r = dir.turn(&msg, Duration::from_secs(240));
            let shut = self.w.lock().curtain;
            let asked = self
                .w
                .lock()
                .log
                .iter()
                .rev()
                .find(|l| l.kind != "剧组" && l.kind != "账本")
                .is_some_and(|l| l.kind == "导演");
            let ended = self.w.lock().ended;
            let mut q = self.q.lock();
            q.on_stage = false;
            q.last = Instant::now();
            self.cv.notify_all();
            match r {
                Ok(d) => {
                    fails = 0;
                    let calm = q.events.is_empty()
                        && q.later.is_empty()
                        && q.actors.is_empty()
                        && q.painting.is_empty()
                        && !self.busy("编剧");
                    if shut && calm && !asked && !ended && !q.nudged {
                        q.nudged = true;
                        q.events.push("幕还合着，后台也没人在忙。差什么就叫人做，都齐了就拉幕".into());
                    } else if !calm {
                        q.nudged = false;
                    }
                    drop(q);
                    self.paid("导演", d.secs, d.usd);
                }
                Err(e) => {
                    fails += 1;
                    if fails < 3 {
                        q.events.splice(0..0, ev);
                    }
                    drop(q);
                    self.w.lock().note("出错", "导演", "", "", &e, false);
                    std::thread::sleep(Duration::from_secs(2));
                }
            }
        }
    }
    /// 交给导演的话：发生了什么，眼下什么样
    fn brief(&self, ev: &[String], fresh: bool) -> String {
        let w = self.w.lock();
        let q = self.q.lock();
        let mut s = String::new();
        if fresh && !w.things.is_empty() {
            s += "（你刚换了一段新对话，前面的不记得了。先用 look 看“剧本”“全部”“经过”，再接着导。）\n\n";
        }
        s += &format!(
            "【刚发生】\n{}\n\n【眼下】\n幕：{}。时间：{}，现实一秒戏里过 {} 分钟。",
            ev.iter().map(|e| format!("- {e}")).collect::<Vec<_>>().join("\n"),
            if w.ended {
                "落了，这一场演完了"
            } else if w.curtain {
                "合着"
            } else {
                "开着"
            },
            w.when(),
            w.speed
        );
        if let Some(p) = w.player() {
            let pl = w.place_of(&p);
            s += &format!("\n玩家扮{p}，在{}。", if pl.is_empty() { "台下" } else { &pl });
            for n in w.present(&pl) {
                s += &format!("\n- {}", w.describe(&n, false));
            }
            if let Some(why) = &w.stopped {
                s += &format!("\n**戏正停着等玩家（{why}），他还没动。** 这一下是他的：别替他做、别往下演、别落幕。");
            }
            s += &format!("\n灰字：{}", if w.hint.is_empty() { "还没写" } else { &w.hint });
        }
        if !w.tunes.is_empty() {
            s += &format!(
                "\n曲子：{}。正放着：{}。",
                w.tunes.keys().cloned().collect::<Vec<_>>().join("、"),
                if w.tune.is_empty() { "没放" } else { &w.tune }
            );
        }
        if !w.magic.is_empty() {
            s += &format!(
                "\n特效：{}。挂着的：{}。",
                w.magic.keys().cloned().collect::<Vec<_>>().join("、"),
                if w.aura.is_empty() {
                    "没有".into()
                } else {
                    w.aura.iter().map(|a| format!("{}身上的{}", a[1], a[0])).collect::<Vec<_>>().join("、")
                }
            );
        }
        let busy = self.jobs();
        s += &format!("\n手上有活的：{}。", if busy.is_empty() { "没有".into() } else { busy.join("；") });
        if !q.actors.is_empty() {
            s += &format!("\n排着还没上的：{}。", q.actors.iter().map(|x| x.0.clone()).collect::<Vec<_>>().join("、"));
        }
        s
    }
}

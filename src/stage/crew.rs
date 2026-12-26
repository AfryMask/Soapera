//! 剧组干活：演员、编剧、配音组、特效组、道具组，各开各的，干完报给导演。
use super::{
    hints::{doors, held},
    *,
};

impl Core {
    /// 叫一个画师，再补一个站着等
    pub(super) fn painter(&self) -> Claude {
        let c = self.spare.lock().pop();
        self.stock();
        c.unwrap_or_else(|| self.hire())
    }
    pub(super) fn hire(&self) -> Claude {
        Claude::new(
            &model("PROPS", "sonnet"),
            "low",
            include_str!("../../prompts/props.md").into(),
            self.url(Who::Props(String::new())),
        )
    }
    pub(super) fn recruit(&self) -> Claude {
        Claude::new(
            &model("ACTOR", ACTOR),
            &model("ACTOR_EFFORT", "不想"),
            include_str!("../../prompts/actor.md").into(),
            self.url(Who::Actor(String::new())),
        )
    }
    pub fn stock(&self) {
        let core = self.me.upgrade().unwrap();
        std::thread::spawn(move || {
            while core.spare.lock().len() < 3 && !core.q.lock().quit {
                let mut c = core.hire();
                c.warm();
                core.spare.lock().push(c);
            }
            while !model("ACTOR", ACTOR).starts_with("gpt") && core.extras.lock().len() < 2 && !core.q.lock().quit {
                let mut c = core.recruit();
                c.warm();
                core.extras.lock().push(c);
            }
        });
    }
    /// 开演了，特效组先站好，要的时候少等几秒
    pub fn warm(&self) {
        for _ in 0..3 {
            let _ = self.mage.lock().send(Default::default());
        }
    }
    /// 做一个特效。name 有值就是有人正等着放
    pub fn conjure(&self, name: &str, text: &str) {
        let halt = self.begin("特效组", if name.is_empty() { text } else { name }, true);
        let _ = self.mage.lock().send((name.into(), text.into(), halt));
    }
    /// 有人说了要做什么：不等导演，特效组先照着做一个备着
    pub fn guess(&self, who: &str, text: &str) {
        let id = fastrand::u32(100_000..1_000_000).to_string();
        let halt = self.begin("特效组", &format!("预备{id}"), false);
        self.guess.lock().insert(
            who.into(),
            Guess { id: id.clone(), halt: halt.clone(), born: Instant::now(), made: None, over: false, claim: None },
        );
        let _ = self.mage.lock().send((format!("预备{id}"), format!("【先备着】{who}刚说要做：“{text}”。要是放招、施法、爆炸、变身、变天这一类，马上照他说的做一个，name 写“预备{id}”。要是走路、拿东西、打量、说话这些用不着特效的，什么 tool 都不用，只回“无”。"), halt));
    }
    /// 备着的交上来了。导演已经点过名，就返回那个名字
    pub fn guessed(&self, id: &str, made: &Made) -> Option<String> {
        let mut all = self.guess.lock();
        let g = all.values_mut().find(|g| g.id == id)?;
        let n = g.claim.take().map(|c| c.0);
        if n.is_none() {
            g.made = Some(made.clone());
        }
        g.over = true;
        n
    }
    /// 他名下备好的那一个，拿走就没了
    pub fn ready(&self, who: &str) -> Option<Made> {
        let mut all = self.guess.lock();
        all.retain(|_, g| g.born.elapsed().as_secs() < 60);
        let m = all.get_mut(who)?.made.take();
        if m.is_some() {
            all.remove(who);
        }
        m
    }
    /// 还在做着，就先把名字占上
    pub fn claim(&self, who: &str, name: &str, job: &str) -> bool {
        let mut all = self.guess.lock();
        let Some(g) = all.get_mut(who).filter(|g| !g.over && g.claim.is_none() && g.born.elapsed().as_secs() < 30)
        else {
            return false;
        };
        g.claim = Some((name.into(), job.into()));
        if let Some(r) = self.runs.lock().iter_mut().find(|r| Arc::ptr_eq(&r.halt, &g.halt)) {
            (r.what, r.show) = (name.into(), true);
        }
        true
    }
    /// 台上：演员照顺序一个个上。导演想完了才上
    pub(super) fn act_loop(&self) {
        let mut cast = Cast::default();
        loop {
            let mut q = self.q.lock();
            while (q.actors.is_empty() || q.on_stage) && !q.quit {
                self.cv.wait(&mut q);
            }
            let t = Instant::now();
            while !q.quit && (q.hold || !q.rush && self.sound.left() > 1 && t.elapsed().as_secs() < 25) {
                self.cv.wait_for(&mut q, Duration::from_millis(150));
            }
            if q.quit {
                return;
            }
            // 等话说完的工夫，玩家插了嘴，或者导演叫停了
            if q.on_stage {
                continue;
            }
            let Some((who, text)) = q.actors.pop_front() else { continue };
            q.acting = Some(who.clone());
            let halt = self.begin(&who, &text, true);
            drop(q);
            let r = self.act(&mut cast, &who, &text, &halt);
            self.end(&halt);
            let mut q = self.q.lock();
            q.acting = None;
            q.last = Instant::now();
            match r {
                _ if cut(&halt) => {}
                Ok(s) => q.events.push(s),
                Err(e) => q.events.push(format!("{who}没演成：{e}")),
            }
            self.cv.notify_all();
        }
    }
    pub(super) fn act(&self, cast: &mut Cast, who: &str, text: &str, halt: &Halt) -> Result<String, String> {
        let m = model("ACTOR", ACTOR);
        let gpt = m.starts_with("gpt");
        // 头一回上台，或者换了一出戏、只是同名
        let mut new = self.w.lock().actor(who).is_none_or(|a| a.told == 0);
        if gpt && cast.codex.is_none() {
            cast.codex = Some(Codex::new()?);
            cast.threads.clear();
        }
        if !gpt {
            let old =
                cast.own.iter().position(|x| x.0 == who).map(|i| cast.own.remove(i).1).filter(|c| !new && !c.fresh);
            new = old.is_none();
            let mut c = old.unwrap_or_else(|| {
                let c = self.extras.lock().pop();
                self.stock();
                c.unwrap_or_else(|| self.recruit())
            });
            self.keys.lock().insert(c.key().into(), Who::Actor(who.into()));
            self.give(&mut c, halt);
            c.enough = Halt::default();
            *self.did.lock() = (who.into(), false, false, c.enough.clone());
            cast.own.push((who.into(), c));
            // 最多留八个，最久没上台的先歇了，再上台照 memory 接着演
            if cast.own.len() > 8 {
                cast.own.remove(0);
            }
        } else if new || !cast.threads.contains_key(who) {
            new = true;
            let cx = cast.codex.as_mut().unwrap();
            let url = self.url(Who::Actor(who.into()));
            let id = cx.open(&m, include_str!("../../prompts/actor.md"), &url)?;
            cast.threads.insert(who.into(), [id, url.rsplit('/').next().unwrap().into()]);
        }
        if gpt {
            self.halts.lock().insert(cast.threads[who][1].clone(), halt.clone());
        }
        let (msg, from) = {
            let mut w = self.w.lock();
            let place = w.place_of(who);
            let near: Vec<String> = w
                .present(&place)
                .into_iter()
                .filter(|n| n != who && !w.things[n].hidden)
                .map(|n| {
                    let t = &w.things[&n];
                    let has: Vec<_> = w
                        .things
                        .iter()
                        .filter(|(_, o)| o.holder == n && !o.hidden && !o.hand)
                        .map(|(k, _)| k.clone())
                        .collect();
                    let hold = w.hands(&n);
                    format!(
                        "- {n}{}{}{}{}",
                        t.actor.as_ref().map(|a| format!("：{}", a.appearance)).unwrap_or_default(),
                        if t.holder.is_empty() {
                            if t.down { "，倒在地上".into() } else { String::new() }
                        } else {
                            format!("，{}", w.on(t))
                        },
                        if hold.is_empty() { String::new() } else { format!("，手里拿着{}", hold.join("、")) },
                        if has.is_empty() { String::new() } else { format!("，身上有{}", has.join("、")) }
                    )
                })
                .collect();
            let mine = w.describe(who, false);
            let a = w.things.get_mut(who).and_then(|t| t.actor.as_mut()).ok_or("他不在这出戏里了")?;
            let from = if new { a.memory.len().saturating_sub(40) } else { a.told.min(a.memory.len()) };
            let mem =
                a.memory[from..].iter().map(|m| format!("- [{}] {}", m.when, m.text)).collect::<Vec<_>>().join("\n");
            a.told = a.memory.len();
            (
                format!(
                    "【你是谁】{who}。{}\n\n【你眼下】{mine}\n\n【同在{place}的】\n{}\n\n【{}】\n{}\n\n【这会儿】{text}",
                    a.brief,
                    if near.is_empty() { "没有别人".into() } else { near.join("\n") },
                    if new { "你记得的事" } else { "上回之后你看见、听见的" },
                    if mem.is_empty() { "没有什么" } else { &mem }
                ),
                w.log.len(),
            )
        };
        let r = if gpt {
            cast.codex.as_mut().unwrap().turn(&cast.threads[who][0], &msg, Duration::from_secs(60), halt)
        } else {
            let c = &mut cast.own.last_mut().unwrap().1;
            let r = c.turn(&msg, Duration::from_secs(60));
            // 没回音就再叫一遍，已经说了做了的不再来
            let mute = !self.w.lock().log[from..].iter().any(|l| l.who == who);
            if r.is_err() && mute && !cut(halt) { c.turn(&msg, Duration::from_secs(60)) } else { r }
        };
        if gpt && r.is_err() && !cut(halt) {
            cast.codex = None; // 断了就重开一个，下回再叫
        }
        let d = r?;
        self.paid(who, d.secs, d.usd);
        // 他偶尔忘了用 tool，把“say ……”“do ……”当字写出来，替他补上
        let mute = !self.w.lock().log[from..].iter().any(|l| l.who == who && (l.kind == "说" || l.kind == "想做"));
        for l in d.text.lines().map(str::trim).filter(|l| mute && !l.is_empty()) {
            let cut = |k: &str| {
                l.strip_prefix(k)
                    .filter(|r| r.starts_with([' ', ':', '：']))
                    .map(|r| r.trim_start_matches([' ', ':', '：']).trim_matches(['“', '”', '"']).to_string())
            };
            let (name, t) = if let Some(t) = cut("do").or(cut("做")) {
                ("do", t)
            } else if let Some(t) = cut("say").or(cut("说")) {
                ("say", t)
            } else {
                continue;
            };
            let _ = tools::call(self, &Who::Actor(who.into()), name, &serde_json::json!({"text": t, "to": ""}));
        }
        let w = self.w.lock();
        let did: Vec<String> = w.log[from.min(w.log.len())..]
            .iter()
            .filter(|l| l.who == who && (l.kind == "说" || l.kind == "想做"))
            .map(tools::line)
            .collect();
        // “想做”已经单独报过了，这里只说他演完了
        Ok(if did.is_empty() {
            format!("{who}没说话，也没动")
        } else {
            format!("{who}演完了：{}", did.join("；"))
        })
    }
    pub(super) fn write_loop(&self, rx: mpsc::Receiver<(String, Halt)>) {
        let mut c = Claude::new(
            &model("WRITER", "opus"),
            "low",
            include_str!("../../prompts/writer.md").into(),
            self.url(Who::Writer),
        );
        while let Ok((t, halt)) = rx.recv() {
            if self.q.lock().quit {
                return;
            }
            if cut(&halt) {
                continue;
            }
            self.give(&mut c, &halt);
            {
                let mut w = self.w.lock();
                w.note("剧组", "编剧", "", "", "正在写剧本", false);
                w.job("编剧正在设计剧情");
            }
            let mut r = c.turn(&t, Duration::from_secs(240));
            if r.is_err() && !cut(&halt) && !self.q.lock().quit {
                r = c.turn(&t, Duration::from_secs(240));
            }
            if cut(&halt) {
                self.w.lock().done("编剧正在设计剧情");
                continue;
            }
            self.end(&halt);
            self.q.lock().early = false;
            match r {
                Ok(d) => {
                    self.paid("编剧", d.secs, d.usd);
                    let mut w = self.w.lock();
                    w.note("剧组", "编剧", "", "", "写好了", false);
                    w.done("编剧正在设计剧情");
                    drop(w);
                    self.later(format!(
                        "编剧交活了，用 look 看“剧本”。他说：{}",
                        d.text.chars().take(400).collect::<String>()
                    ));
                }
                Err(e) => self.later(format!("编剧没写成：{e}")),
            }
        }
    }
    /// 给一个人配声音；name 空着就是导演单独交代的活
    pub fn voice(&self, name: &str, text: &str) {
        if self.sound.on {
            let halt = self.begin("配音组", if name.is_empty() { text } else { name }, true);
            let _ = self.singer.lock().send((name.into(), text.into(), halt));
        } else if name.is_empty() {
            self.later("这台机器没装配音，没有声音和音乐，照样演".into());
        }
    }
    pub(super) fn magic_loop(&self, rx: &Mutex<mpsc::Receiver<(String, String, Halt)>>) {
        let mut c = Claude::new(
            &model("MAGIC", "sonnet"),
            "low",
            include_str!("../../prompts/effects.md").into(),
            self.url(Who::Magic),
        );
        loop {
            let Ok((name, ask, halt)) = ({ rx.lock().recv() }) else { return };
            if self.q.lock().quit {
                return;
            }
            if ask.is_empty() {
                c.warm();
                continue;
            }
            if cut(&halt) {
                continue;
            }
            self.give(&mut c, &halt);
            if let Some(id) = name.strip_prefix("预备") {
                if let Ok(d) = c.turn(&ask, Duration::from_secs(45)) {
                    self.paid("特效组", d.secs, d.usd);
                }
                self.end(&halt);
                if cut(&halt) {
                    continue;
                }
                // 导演点了名却没做出来的，照导演说的重做
                let again = self.guess.lock().values_mut().find(|g| g.id == id).and_then(|g| {
                    g.over = true;
                    g.claim.take()
                });
                if let Some((n, job)) = again {
                    self.conjure(&n, &job);
                }
                continue;
            }
            let job = if name.is_empty() {
                "特效组正在做特效".to_string()
            } else {
                format!("特效组正在做{name}")
            };
            {
                let mut w = self.w.lock();
                w.job(&job);
                w.note("剧组", "特效组", "", "", "正在做特效", false);
            }
            let r = c.turn(
                &if name.is_empty() { format!("【提前备】{ask}") } else { ask },
                Duration::from_secs(if name.is_empty() { 200 } else { 45 }),
            );
            let flop = {
                let mut w = self.w.lock();
                w.done(&job);
                let n = w.asked.len();
                w.asked.retain(|x| x[0] != name || cut(&halt));
                n != w.asked.len()
            };
            self.end(&halt);
            if self.q.lock().quit {
                return;
            }
            if cut(&halt) {
                continue;
            }
            let e = match &r {
                Ok(d) => {
                    self.paid("特效组", d.secs, d.usd);
                    format!("特效组交活了：{}", d.text.chars().take(200).collect::<String>())
                }
                Err(e) => format!("特效组没做成：{e}"),
            };
            // 当场做的，放出去就完了，不用惊动导演
            if name.is_empty() {
                self.later(e);
            } else if flop {
                self.later(format!("“{name}”没做出来，没放成"));
            }
        }
    }
    pub(super) fn voice_loop(&self, rx: mpsc::Receiver<(String, String, Halt)>) {
        let mut c: Option<Claude> = None;
        while let Ok(first) = rx.recv() {
            // 前后脚来的几个人凑一起配，声音才好错开
            let mut all = vec![first];
            while let Ok(x) = rx.recv_timeout(Duration::from_millis(2500)) {
                all.push(x);
            }
            all.retain(|x| !cut(&x.2));
            let Some(halt) = all.first().map(|x| x.2.clone()) else { continue };
            let (ask, songs) = {
                let mut w = self.w.lock();
                let need: Vec<String> = all
                    .iter()
                    .filter(|x| !x.0.is_empty())
                    .filter_map(|x| {
                        w.actor(&x.0).map(|a| format!("- {}：长相：{}。底细：{}", x.0, a.appearance, a.brief))
                    })
                    .collect();
                let told: Vec<String> = all.iter().filter(|x| x.0.is_empty()).map(|x| x.1.clone()).collect();
                let has: Vec<String> = w.voices.iter().map(|(n, v)| format!("- {n}：{}", v[0])).collect();
                w.job("配音组正在找声音");
                w.note("剧组", "配音组", "", "", "正在找声音", false);
                (
                    format!(
                        "【要配声音的】\n{}\n\n【已经有的声音】\n{}\n\n【导演交代的】\n{}\n\n【剧本开头】\n{}",
                        if need.is_empty() { "没有".into() } else { need.join("\n") },
                        if has.is_empty() { "还没有".into() } else { has.join("\n") },
                        if told.is_empty() { "没有别的".into() } else { told.join("\n") },
                        w.script.chars().take(600).collect::<String>()
                    ),
                    !told.is_empty(),
                )
            };
            let c = c.get_or_insert_with(|| {
                Claude::new(
                    &model("VOICE", "opus"),
                    "low",
                    include_str!("../../prompts/voice.md").into(),
                    self.url(Who::Voice),
                )
            });
            self.give(c, &halt);
            let mut r = c.turn(&ask, Duration::from_secs(120));
            if r.is_err() && !cut(&halt) && !self.q.lock().quit {
                r = c.turn(&ask, Duration::from_secs(120));
            }
            self.w.lock().done("配音组正在找声音");
            all.iter().for_each(|x| self.end(&x.2));
            if self.q.lock().quit {
                return;
            }
            if cut(&halt) {
                continue;
            }
            match r {
                Ok(d) => {
                    self.paid("配音组", d.secs, d.usd);
                    if songs {
                        self.later(format!("配音组交活了：{}", d.text.chars().take(200).collect::<String>()));
                    }
                }
                Err(e) => self.w.lock().note("出错", "配音组", "", "", &e, true),
            }
        }
    }
    /// 开一份道具组。name 空着就是导演单独交代的活
    pub fn paint(&self, name: &str, text: &str) {
        let what = if name.is_empty() { text } else { name };
        let (job, halt) = (short(what), self.begin("道具组", what, true));
        self.q.lock().painting.insert(job.clone());
        let core = self.me.upgrade().unwrap();
        let (name, text) = (name.to_string(), text.to_string());
        std::thread::spawn(move || {
            core.colour(&text);
            if cut(&halt) {
                return;
            }
            // 门窗要照洞口的大小画：地图正在打样的话，等它几秒
            let t = Instant::now();
            while t.elapsed().as_secs() < 25 && !cut(&halt) && {
                let w = core.w.lock();
                doors(&w, &name, &text).iter().any(|n| w.opening(n).is_none() && !text.contains(&w.things[n].place))
            } {
                std::thread::sleep(Duration::from_millis(200));
            }
            let ask = {
                let w = core.w.lock();
                let pal = w.palette.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ");
                let what = match w.actor(&name) {
                    Some(a) => {
                        let k = w.big(&name);
                        let more = if k > 1 {
                            format!(
                                "他是大个子，有平常人的 {k} 倍大：每行 {} 个字符，一共 {} 行，个头撑满，脚踩最底下一行。轮廓、五官、衣服、机关都按这个大小画细，别把小图放大。",
                                16 * k,
                                24 * k
                            )
                        } else {
                            String::new()
                        };
                        format!(
                            "画演员“{name}”：{}。{text}\n{} 宽 {} 高。先交侧身朝左站着的，一帧；收下以后马上再交正面和背影。{more}",
                            a.appearance,
                            16 * k,
                            24 * k
                        )
                    }
                    // 要嵌进墙上洞口的，照洞口的大小画
                    None => format!(
                        "导演交代的：{text}{}{}",
                        held(&w, &name, &text),
                        doors(&w, &name, &text)
                            .into_iter()
                            .filter_map(|n| Some((w.opening(&n)??, n)))
                            .map(|(o, n)| format!(
                                "\n“{n}”正好嵌进地图上 {} 格宽 {} 格高的洞口，画成 {}×{}，铺满，四边不留空，**只画门板**：别画墙、门框、门洞，拱形的引擎会裁。",
                                o[0],
                                o[1],
                                o[0] * 16,
                                o[1] * 16
                            ))
                            .collect::<String>()
                    ),
                };
                // 改已经有的，照着原来的改
                let mut old = String::new();
                for (n, a) in w.art.iter().filter(|(n, _)| **n == name || text.contains(n.as_str())) {
                    let own = a.palette.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ");
                    old += &format!("\n\n【“{n}”现在的样子】{own}\n");
                    match &a.layout {
                        None => {
                            old += &a.frames.iter().map(|f| f.join("\n")).collect::<Vec<_>>().join("\n\n");
                            for (k, f) in [("正面（front）", &a.front), ("背影（back）", &a.back)] {
                                if !f.is_empty() {
                                    old += &format!("\n\n{k}：\n{}", f.join("\n"));
                                }
                            }
                        }
                        Some(l) => {
                            old += &format!("铺法：\n{}\n", l.rows.join("\n"));
                            for (k, t) in &l.tiles {
                                old += &format!(
                                    "图块 {k}，{}{}：\n{}\n",
                                    t.name,
                                    if t.solid { "，挡路" } else { "" },
                                    t.px.join("\n")
                                );
                            }
                            for (k, b) in &l.big {
                                old += &format!(
                                    "大件 {k}，{:?} 格，左上角在 {:?}{}：\n{}\n",
                                    b.size,
                                    b.at,
                                    if b.solid { "，挡路" } else { "" },
                                    b.px.join("\n")
                                );
                            }
                        }
                    }
                }
                format!("【共用颜色表】{pal}\n\n{what}{old}")
            };
            let r = core.prop(&job, &ask, &halt);
            core.end(&halt);
            if cut(&halt) {
                return; // 账在叫停的时候就清了
            }
            let ok = name.is_empty() || core.w.lock().art.contains_key(&name);
            let ready = {
                let w = core.w.lock();
                w.curtain && w.player().is_some() && core.lacking(&w).is_empty()
            };
            let mut q = core.q.lock();
            q.painting.remove(&job);
            q.painted.push(match r {
                Ok(t) if ok => {
                    if name.is_empty() {
                        format!("{job}……（{}）", t.chars().take(120).collect::<String>())
                    } else {
                        name.clone()
                    }
                }
                Ok(_) => format!("{job}（没画成，再叫一次）"),
                Err(e) => format!("{job}（没画成：{e}）"),
            });
            // 幕合着的时候，第一场要的齐了就叫导演，后面的边演边画；其余的攒齐了一起报
            let first = ready && !q.nudged && !q.painting.is_empty();
            if q.painting.is_empty() || first {
                let done = std::mem::take(&mut q.painted).join("、");
                q.nudged |= first;
                q.later.push(if first {
                    format!("道具组交活了：{done}。玩家在的地方，地图和人都画好了，可以拉幕。还在画的不耽误")
                } else {
                    format!("道具组交活了：{done}")
                });
                core.cv.notify_all();
            }
        });
    }
    /// 全戏共用一套颜色，动笔前先定好。已经定了就直接过
    pub(super) fn colour(&self, about: &str) {
        let _one = self.colours.lock();
        if self.w.lock().palette.is_empty() {
            let ask = format!(
                "这回只定颜色，别的都有别人画：给整出戏定一套共用的颜色，用 draw 交，name 写“颜色”，只写 palette，交完就停。24 到 32 种，每样东西都要有暗、中、亮三档：肤色、头发、布料、木头、石头、金属、草木、水、火光，再加一个很深的描边色。照这出戏的味道配。\n\n这出戏：{about}"
            );
            let halt = self.begin("道具组", "颜色", true);
            let _ = self.prop("颜色", &ask, &halt); // 没定成，下一份活再定
            self.end(&halt);
        }
    }
    pub(super) fn prop(&self, job: &str, ask: &str, halt: &Halt) -> Result<String, String> {
        let name = {
            let mut w = self.w.lock();
            // 只报名字，不报导演怎么交代的，免得剧透
            let name = if w.actor(job).is_some() {
                format!("正在创建演员：{job}")
            } else if job == "颜色" {
                "道具组正在定整出戏的色调".into()
            } else {
                ask.rsplit("导演交代的：")
                    .next()
                    .and_then(|t| t.split(['“', '「']).nth(1))
                    .and_then(|t| t.split(['”', '」']).next())
                    .filter(|t| t.chars().count() < 12)
                    .map(|t| format!("道具组正在画：{t}"))
                    .unwrap_or("道具组正在画道具".into())
            };
            w.note("剧组", "道具组", "", "", &name, false);
            w.job(&name);
            name
        };
        let mut c = self.painter();
        self.give(&mut c, halt);
        // 平常画一个人二三十秒。那头有时候没了回音，到点就换一个人重画，别把整出戏拖住
        let limit = if ask.contains("地图") {
            200
        } else if name.starts_with("正在创建") || job == "颜色" {
            70
        } else {
            100
        };
        // 改已经有的画，得看这回交没交新的
        let look = |w: &World| {
            let a = w.art.get(job).map(|a| (a.frames.clone(), a.front.clone(), a.back.clone()));
            (a, w.drafts.keys().any(|k| ask.contains(k.as_str())))
        };
        let was = look(&self.w.lock());
        let mut r = c.turn(ask, Duration::from_secs(limit));
        if r.is_err() && !cut(halt) && look(&self.w.lock()) == was {
            c = self.painter();
            self.give(&mut c, halt);
            r = c.turn(ask, Duration::from_secs(limit * 2));
        }
        // 他只打了样的地图：几个人同时画图块，拼好再让他看一眼
        while let Some((map, n)) = {
            let w = self.w.lock();
            w.drafts.iter().find(|(k, _)| ask.contains(k.as_str())).map(|(k, d)| (k.clone(), d.1.len()))
        }
        .filter(|_| r.is_ok())
        {
            let Some((art, parts)) = self.w.lock().drafts.get(&map).cloned() else { break };
            let l = art.layout.clone().unwrap();
            let pal: Vec<String> = {
                let w = self.w.lock();
                w.palette.iter().chain(&art.palette).map(|(k, v)| format!("{k}={v}")).collect()
            };
            let head = format!(
                "【共用颜色表】{}\n\n这是地图“{map}”的打样，图块由几个人分着画，要拼得上。光都从左上来，明暗、描边、纹理粗细照精致的老掌机游戏来。\n\n图块：\n{}\n\n铺法：\n{}\n",
                pal.join(" "),
                l.tiles
                    .iter()
                    .map(|(k, t)| format!(
                        "{k}={}{}：{}",
                        t.name,
                        match t.edge.as_str() {
                            "墙" | "城墙" => "（墙的正面，墙根、影子、垛口、门洞由引擎接）",
                            _ if t.solid => "（挡路）",
                            "" => "",
                            _ => "（成片的，边由引擎接）",
                        },
                        t.desc
                    ))
                    .chain(l.big.iter().map(|(k, b)| format!(
                        "大件“{k}”，{} 格宽 {} 格高，左上角在 {:?}：{}",
                        b.size[0], b.size[1], b.at, b.desc
                    )))
                    .collect::<Vec<_>>()
                    .join("\n"),
                l.rows.join("\n")
            );
            std::thread::scope(|s| {
                for (what, ks) in &parts {
                    let bigs = &l.big;
                    let head = &head;
                    let map = &map;
                    s.spawn(move || {
                        let mut c = Claude::new(
                            &model("TILES", "sonnet"),
                            "low",
                            include_str!("../../prompts/tiles.md").into(),
                            self.url(Who::Props(map.clone())),
                        );
                        self.give(&mut c, halt);
                        let (big, small): (Vec<&String>, Vec<&String>) =
                            ks.iter().partition(|k| k.starts_with("大件:"));
                        let mut mine = vec![];
                        if !small.is_empty() {
                            mine.push(format!(
                                "图块 {}，写在 map.tiles 里，每块 16×16",
                                small.iter().map(|k| k.as_str()).collect::<Vec<_>>().join("、")
                            ));
                        }
                        for k in big {
                            let k = &k["大件:".len()..];
                            if let Some(b) = bigs.get(k) {
                                mine.push(format!(
                                    "大件“{k}”，写在 map.big 里，一整张 {} 宽 {} 高",
                                    b.size[0] * 16,
                                    b.size[1] * 16
                                ));
                            }
                        }
                        let ask = format!(
                            "{head}\n你只画这几样（{what}）：{}。用 draw 交，name 写“{map}”，每样只写 px。",
                            mine.join("；")
                        );
                        let r = c.turn(&ask, Duration::from_secs(200));
                        if let Ok(d) = r {
                            self.paid("道具组", d.secs, d.usd);
                        }
                    });
                }
            });
            if cut(halt) {
                r = Err(String::new());
            } else if self.w.lock().drafts.contains_key(&map) {
                // 还有漏的，交回打样的人自己补
                let left: Vec<String> = self.w.lock().drafts[&map].0.layout.as_ref().unwrap().blank();
                r = c.turn(
                    &format!("“{map}”分成 {n} 份画完了，还缺图块：{}。你把这几块的 px 补上。", left.join("、")),
                    Duration::from_secs(300),
                );
                if self.w.lock().drafts.remove(&map).is_some() {
                    r = Err("地图没拼齐".into());
                }
            }
            if r.is_ok() {
                let spots = self
                    .w
                    .lock()
                    .layout(&map)
                    .map(|l| l.spots.keys().cloned().collect::<Vec<_>>().join("、"))
                    .unwrap_or_default();
                r = r.map(|d| crate::agents::Done {
                    text: format!("{map}画好了，地名：{spots}{}", self.w.lock().cut_off(&map)),
                    ..d
                });
            }
        }
        {
            let mut w = self.w.lock();
            w.done(&name);
            if cut(halt) {
                w.drafts.retain(|k, _| !ask.contains(k.as_str()));
            }
        }
        if let Ok(d) = &r {
            self.paid("道具组", d.secs, d.usd);
        }
        r.map(|d| d.text)
    }
}

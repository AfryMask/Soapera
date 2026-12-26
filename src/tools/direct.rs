//! 导演的 tools：改账本、管演员、放效果、定节奏。
use super::*;

/// 导演手里的账本。合上的时候看看改了什么，报给画面，跟台词、特效排着队演
struct Held<'a> {
    w: parking_lot::MutexGuard<'a, World>,
    was: (std::collections::BTreeMap<String, crate::world::Thing>, String, (bool, bool)),
}
impl Drop for Held<'_> {
    fn drop(&mut self) {
        let (things, tune, shut) = std::mem::take(&mut self.was);
        let w = &mut *self.w;
        if w.fx.last().is_some_and(|f| f.kind == "清台") {
            return;
        }
        w.changed(things);
        if w.tune != tune {
            w.cue("曲", "", &tune, "");
        }
        if (w.curtain, w.ended) != shut {
            let to = if w.ended {
                "落"
            } else if w.curtain {
                "合"
            } else {
                "开"
            };
            w.cue("幕", "", to, "");
        }
    }
}

pub(super) fn direct(core: &Core, name: &str, a: &Value) -> Out {
    // 挪骑着马的人，就是叫他骑着过去；打飞、打倒的才从马上下来
    let (mut own, mut rode) = (a.clone(), None);
    if name == "set"
        && ["at", "place"].iter().any(|k| a.get(k).is_some())
        && ["on", "holder"].iter().all(|k| a.get(k).is_none())
        && a["force"] != true
        && a["down"] != true
    {
        let steed = {
            let w = core.w.lock();
            w.steed(st(a, "name")).filter(|_| !w.object(st(a, "place")))
        };
        if let Some(s) = steed {
            let mut m = json!({"name": s});
            for k in ["at", "place"] {
                if let Some(v) = own.as_object_mut().and_then(|o| o.remove(k)) {
                    m[k] = v;
                }
            }
            rode = Some(direct(core, "set", &m)?);
        }
    }
    if let Some(r) = rode.filter(|_| own.as_object().is_some_and(|o| o.keys().all(|k| k == "name" || k == "force"))) {
        return Ok(r);
    }
    let a = &own;
    let early = core.q.lock().early;
    let w = core.w.lock();
    let mut held = Held { was: (w.things.clone(), w.tune.clone(), (w.curtain, w.ended)), w };
    let w = &mut *held.w;
    let me = st(a, "name").to_string();
    match name {
        "set" => {
            if me.is_empty() {
                return Err("要写 name".into());
            }
            let new = !w.things.contains_key(&me);
            let mut t = w.things.get(&me).cloned().unwrap_or_default();
            let mut a = a.clone();
            // 谁叠在谁上面：底下是人是东西就跟着它走，是地图上的一处就待在那一格
            let on = a["on"].as_str().unwrap_or("").to_string();
            let drawn = w.things.contains_key(&on);
            if drawn {
                if w.layout(&on).is_some() {
                    return Err(format!("“{on}”是一处地方，人和东西在里面用 place"));
                }
                a["holder"] = json!(on);
            } else if !on.is_empty() || a["on"].is_array() {
                (a["at"], a["over"]) = (a["on"].clone(), json!(true));
            } else if a["on"] == "" && !t.holder.is_empty() {
                a["holder"] = json!("");
            } else if let (true, true, Some(p)) = (a["on"] == "" && a.get("at").is_none(), t.over, t.pos) {
                t.over = false;
                w.things.insert(me.clone(), t.clone());
                a["at"] = json!(w.near(&t.place, p, &me).unwrap_or(p));
            }
            let a = &a;
            // 人在一样东西里面，就是钻进去、跳进去了
            let within = t.actor.is_some() && st(a, "holder").is_empty() && w.object(st(a, "place"));
            let h = st(a, if within { "place" } else { "holder" });
            let held = !h.is_empty();
            let down = !t.holder.is_empty() && !held && ["holder", "place", "at"].iter().any(|k| a.get(k).is_some());
            if held {
                has(w, h)?;
                if h == me {
                    return Err("不能在自己身上".into());
                }
                if w.under(h).contains(&me) {
                    return Err(format!("{h}正在{me}身上，先放下来"));
                }
                // 上去、进去之前，也得先走到跟前
                if let (Some(q), Some(p), true) =
                    (t.pos, w.pos_of(h), t.actor.is_some() && a["force"] != true && t.place == w.place_of(h))
                {
                    clear(&me, w.blocked(&t.place, q, p, &me))?;
                }
                if t.holder != h || t.within != within {
                    (t.lean, t.front) = (None, None);
                }
                // 从地上捡起来的、别人递过来的，就在手里
                t.hand = t.actor.is_none()
                    && !drawn
                    && w.actor(h).is_some()
                    && if t.holder == h { t.hand } else { t.hand || t.pos.is_some() };
                (t.within, t.over) = (within, false);
                (t.holder, t.place, t.pos, t.at) = (h.into(), String::new(), None, Value::Null);
            } else if down {
                // 放下来，没说放哪儿就在他旁边
                (t.place, t.at) = (w.place_of(&t.holder), json!(t.holder));
                t.holder.clear();
                (t.within, t.hand) = (false, false);
            }
            let moved = !held && (down || a.get("place").is_some() || a.get("at").is_some());
            if moved {
                (t.lean, t.front, t.over) = (None, None, false);
            }
            if let Some(b) = a["over"].as_bool().filter(|_| !held) {
                t.over = b;
            }
            if held && !within && (drawn || a["holder"].is_string()) && a.get("lean").is_none() && t.actor.is_none() {
                // 叠着的画出来，拿着揣着的不画
                t.lean = drawn.then(|| t.lean.unwrap_or(if w.actor(h).is_some() { [-4, 7] } else { [0, 5] }));
            }
            if let Some(v) = a["lean"].as_array().filter(|v| v.len() == 2) {
                t.lean = Some([0, 1].map(|i| v[i].as_f64().unwrap_or(0.0).clamp(-48.0, 48.0) as i32));
            }
            if let Some(b) = a["front"].as_bool() {
                t.front = Some(b);
            }
            if let Some(b) = a["hand"].as_bool() {
                if b && (t.actor.is_some() || w.actor(&t.holder).is_none()) {
                    return Err(format!("拿在手里得先有人拿着：holder 写谁拿着{me}"));
                }
                t.hand = b;
                if b {
                    t.lean = None;
                }
            }
            if let Some(p) = a["place"].as_str().filter(|_| !held) {
                if !p.is_empty() {
                    has(w, p)?;
                    if p == me {
                        return Err("不能在自己里面".into());
                    }
                }
                if t.place != p {
                    (t.at, t.pos) = (Value::Null, None);
                }
                t.place = p.into();
            }
            if let Some(b) = a["solid"].as_bool() {
                t.solid = b;
            }
            if let Some(b) = a["down"].as_bool() {
                t.down = b;
            }
            if let Some(v) = a["ride"].as_f64() {
                t.ride = if v > 0.0 { v.clamp(0.3, 6.0) as f32 } else { 0.0 };
            }
            if let Some(v) = a["face"].as_str().filter(|v| !v.is_empty()) {
                t.turn = Some(crate::world::WAYS.iter().find(|w| w.0 == v).ok_or("face 只能写上、下、左、右")?.1);
            }
            if let Some(b) = a["hidden"].as_bool() {
                t.hidden = b;
            }
            for (k, v) in a["props"].as_object().into_iter().flatten() {
                if v.is_null() {
                    t.props.shift_remove(k);
                } else {
                    t.props.insert(k.clone(), v.clone());
                }
            }
            for (k, v) in a["rate"].as_object().into_iter().flatten() {
                match v.as_f64() {
                    Some(r) if r != 0.0 => {
                        if t.props.get(k).and_then(Value::as_f64).is_none() {
                            return Err(format!("“{k}”不是一个数，不能自己涨。先在 props 里给它一个数"));
                        }
                        t.rate.insert(k.clone(), r);
                    }
                    _ => drop(t.rate.remove(k)),
                }
            }
            for (k, v) in a["wake"].as_object().into_iter().flatten() {
                match v.as_f64() {
                    Some(r) => drop(t.wake.insert(k.clone(), r)),
                    None => drop(t.wake.remove(k)),
                }
            }
            // 就两只手，再拿一样，先前的那样就收起来
            let full = if t.hand { w.hands(&t.holder).into_iter().filter(|x| *x != me).collect() } else { vec![] };
            if full.len() > 1 {
                w.things.get_mut(&full[0]).unwrap().hand = false;
            }
            let old = w.things.insert(me.clone(), t.clone());
            if moved {
                let at = a.get("at").cloned().unwrap_or(t.at.clone());
                let r = if t.place.is_empty() { Ok(None) } else { w.locate(&me, &t.place, &at) };
                // 演员得自己走过去，路上有人堵着就过不去
                let r = r.and_then(|p| {
                    let from = old
                        .as_ref()
                        .filter(|o| (o.actor.is_some() || t.ride > 0.0) && a["force"] != true && !t.down)
                        .and_then(|o| Some((o.place.clone(), o.pos?)));
                    let who = match (from, p) {
                        (Some((at, q)), Some(p)) if at == t.place => w.blocked(&at, q, p, &me),
                        (Some((at, q)), _) => w
                            .layout(&at)
                            .and_then(|l| l.spots.get(&t.place).copied())
                            .map(|p| w.blocked(&at, q, p, &me))
                            .unwrap_or_default(),
                        _ => vec![],
                    };
                    clear(&me, who).map(|_| p)
                });
                match r {
                    Ok(p) => {
                        if a["force"] == true {
                            w.cue("挪", &me, "", "");
                        }
                        let t = w.things.get_mut(&me).unwrap();
                        (t.pos, t.at) = (p, at);
                    }
                    Err(e) => {
                        match old {
                            Some(o) => drop(w.things.insert(me, o)),
                            None => drop(w.things.remove(&me)),
                        }
                        return Err(e);
                    }
                }
            }
            w.snug(&me);
            let d = w.describe(&me, false);
            w.note("账本", "", "", "", &d, true);
            // 摆在人跟前的东西，多半是他拿着的
            let by = w.things[&me]
                .at
                .as_str()
                .filter(|n| w.things[&me].holder.is_empty() && w.things[&me].actor.is_none() && w.actor(n).is_some())
                .unwrap_or("");
            text(
                format!(
                    "{}{d}{}",
                    if new { "新建了。" } else { "" },
                    if by.is_empty() {
                        String::new()
                    } else {
                        format!("。它现在搁在{by}旁边的地上；要是在{by}身上，改用 holder")
                    }
                ) + if held
                    && w.things[&me].actor.is_some()
                    && w.things[h].ride == 0.0
                    && w.actor(h).is_none()
                    && ["马", "驴", "骡", "驼", "车", "船", "舟", "艇", "鹤", "剑", "云"].iter().any(|c| h.contains(c))
                {
                    "。它要是能骑着、开着跑，给它写上 ride，不然一迈步就下来了"
                } else if held && w.steed(&me).is_some() {
                    ""
                } else if held && w.player().as_ref() == Some(&me) {
                    if within || w.actor(h).is_some() {
                        "。玩家这会儿自己走不了，你放他下来、出来才行"
                    } else {
                        ""
                    }
                } else {
                    ""
                },
            )
        }
        "remove" => {
            has(w, &me)?;
            if w.actor(&me).is_some() {
                return Err("他是演员，用 remove_actor".into());
            }
            let gone = w.things.remove(&me).unwrap();
            for t in w.things.values_mut().filter(|t| t.holder == me || t.place == me) {
                (t.holder, t.place, t.pos, t.hand) = (gone.holder.clone(), gone.place.clone(), gone.pos, false);
            }
            w.tidy();
            w.note("账本", "", "", "", &format!("抹掉了{me}"), true);
            text("抹掉了")
        }
        "add_actor" => {
            if me.is_empty()
                || w.things.contains_key(&me)
                || ["编剧", "道具组", "配音组", "特效组", "导演", "旁白", "大伙", "颜色"].contains(&me.as_str())
            {
                return Err(format!("“{me}”这个名字已经有了，或者不能用"));
            }
            let player = a["player"] == true;
            if player && w.player().is_some() {
                return Err(format!("玩家已经在扮{}了", w.player().unwrap()));
            }
            let place = st(a, "place").to_string();
            if !place.is_empty() {
                has(w, &place)?;
            }
            let at = a.get("at").cloned().unwrap_or_default();
            let mut t = Thing {
                place: place.clone(),
                at: at.clone(),
                props: a["props"].as_object().cloned().unwrap_or_default(),
                ..Default::default()
            };
            t.actor = Some(Actor {
                appearance: st(a, "appearance").into(),
                brief: st(a, "brief").into(),
                active: a["active"] == true && !player,
                player,
                size: a["size"].as_i64().unwrap_or(1).clamp(1, 3) as i32,
                ..Default::default()
            });
            w.things.insert(me.clone(), t);
            match w.locate(&me, &place, &at) {
                Ok(p) => w.things.get_mut(&me).unwrap().pos = p,
                Err(e) => {
                    w.things.remove(&me);
                    return Err(e);
                }
            }
            for m in a["memory"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                w.remember(&me, m);
            }
            w.note("剧组", "导演", "", "", &format!("加了演员{me}"), false);
            drop(held);
            core.paint(&me, "");
            if !player {
                core.voice(&me, "");
            }
            text(format!("{me}加进来了，道具组正在画"))
        }
        "set_actor" => {
            let Some(x) = w.things.get_mut(&me).and_then(|t| t.actor.as_mut()) else {
                return Err(format!("没有“{me}”这个演员"));
            };
            if let Some(v) = a["brief"].as_str() {
                x.brief = v.into();
            }
            if let Some(v) = a["active"].as_bool() {
                if v && x.player {
                    return Err("玩家扮的人不能 active".into());
                }
                x.active = v;
            }
            if !st(a, "forget").is_empty() {
                let i =
                    x.memory.iter().rposition(|m| m.text.contains(st(a, "forget"))).ok_or("他 memory 里没有这一条")?;
                x.memory.remove(i);
                x.told = x.told.min(x.memory.len());
            }
            let mut redraw = !st(a, "appearance").is_empty();
            if redraw {
                x.appearance = st(a, "appearance").into();
            }
            let size = a["size"].as_i64().map_or(x.size.max(1), |v| v.clamp(1, 3) as i32);
            let grown = size != x.size.max(1);
            x.size = size;
            if grown {
                redraw = true;
                // 占的地方变了，站不下就挪一挪
                w.tidy();
            }
            if !st(a, "remember").is_empty() {
                w.remember(&me, st(a, "remember"));
            }
            // 不归他自己演了：死了、昏了，手上正想着的、排着的都不算
            if a["active"] == false {
                core.halt_if(w, |who, _| who == me);
            }
            let d = w.describe(&me, true);
            w.note("账本", "", "", "", &format!("改了演员{me}"), true);
            drop(held);
            if redraw {
                core.paint(&me, "长相改了，照新的重画");
            }
            text(d)
        }
        "remove_actor" => {
            if w.actor(&me).is_none() {
                return Err(format!("没有“{me}”这个演员"));
            }
            if w.player().as_deref() == Some(&me) {
                return Err("这是玩家扮的，删了就没人玩了。要散场用 effect 的“结局”".into());
            }
            if a["body"] == true {
                let t = w.things.get_mut(&me).unwrap();
                (t.actor, t.body, t.down) = (None, true, true);
            } else {
                let gone = w.things.remove(&me).unwrap();
                for t in w.things.values_mut().filter(|t| t.holder == me) {
                    (t.holder, t.place, t.pos, t.hand) = (String::new(), gone.place.clone(), gone.pos, false);
                }
            }
            w.tidy();
            w.note("剧组", "导演", "", "", &format!("删了演员{me}"), true);
            let body = a["body"] == true;
            core.halt_if(w, |who, what| who == me || (!body && who == "道具组" && what == me));
            drop(held);
            core.unqueue(&me);
            text("删掉了")
        }
        "ask" => {
            let (who, t) = (st(a, "who").to_string(), st(a, "text").to_string());
            if !["编剧", "道具组", "配音组", "特效组"].contains(&who.as_str()) {
                match w.actor(&who) {
                    None => {
                        return Err(format!(
                            "没有“{who}”。能叫的：编剧、道具组、配音组、特效组、{}",
                            w.things
                                .iter()
                                .filter(|(_, t)| t.actor.as_ref().is_some_and(|a| a.active))
                                .map(|(n, _)| n.clone())
                                .collect::<Vec<_>>()
                                .join("、")
                        ));
                    }
                    Some(x) if x.player => return Err("这是玩家扮的，叫不动，只能等他".into()),
                    Some(x) if !x.active => {
                        return Err(format!("{who}不 active。先用 set_actor 改成 active，或者用 say 替他说"));
                    }
                    _ => {}
                }
                if w.place_of(&who).is_empty() {
                    return Err(format!("{who}不在场，先用 set 给他一个 place"));
                }
            }
            w.note("剧组", "导演", &who, "", &format!("叫{who}：{t}"), true);
            drop(held);
            core.ask(&who, &t);
            text(format!("叫了{who}"))
        }
        "stop" => {
            let (who, what) = (st(a, "who").to_string(), st(a, "what").to_string());
            if who.is_empty() {
                return Err("要写叫停谁".into());
            }
            let off = core.halt(w, &who, &what);
            if off.is_empty() {
                let busy = core.jobs();
                return Err(format!(
                    "{who}手上没有{}。手上有活的：{}",
                    if what.is_empty() { "活".into() } else { format!("“{what}”") },
                    if busy.is_empty() { "没有".into() } else { busy.join("；") }
                ));
            }
            w.note("剧组", "导演", &who, "", &format!("叫停了：{}", off.join("、")), true);
            text(format!("停了：{}", off.join("、")))
        }
        "say" => {
            let (who, t, to) = (st(a, "who").to_string(), st(a, "text").to_string(), st(a, "to").to_string());
            if t.is_empty() {
                return Err("话不能空着".into());
            }
            match who.as_str() {
                "导演" => w.note("导演", "导演", "玩家", "", &t, false),
                "旁白" => {
                    if t.chars().count() > 50 {
                        return Err(format!(
                            "旁白{}个字，太长了，压到三十字上下，只留玩家非知道不可的",
                            t.chars().count()
                        ));
                    }
                    let p = w.player().map(|x| w.place_of(&x)).unwrap_or_default();
                    w.note("旁白", "", "", &p, &t, false);
                    w.witness(&p, "", |_| format!("（眼前）{t}"));
                }
                _ => match w.actor(&who) {
                    None => return Err(format!("没有“{who}”。旁白写“旁白”，戏外的话写“导演”")),
                    Some(x) if x.player => return Err("玩家的话只能玩家自己说".into()),
                    Some(x) if x.active => return Err(format!("{who}是 active 的，话由他自己说，用 ask 叫他")),
                    _ => speak(w, &who, &to, &t),
                },
            }
            w.log.last_mut().unwrap().tone = st(a, "tone").into();
            text("说了")
        }
        "panel" => {
            let id = st(a, "id").to_string();
            let items = a["items"].as_array().cloned().unwrap_or_default();
            for i in &items {
                match i["type"].as_str().unwrap_or("") {
                    "条" | "数" => {
                        let of = i["of"].as_str().unwrap_or("");
                        let (n, k) = of.rsplit_once('.').ok_or("of 要写成“名字.属性”")?;
                        has(w, n)?;
                        if !w.things[n].props.contains_key(k) {
                            return Err(format!("{n}没有“{k}”这一项，先用 set 给他加上"));
                        }
                    }
                    "列表" => has(w, i["of"].as_str().unwrap_or(""))?,
                    "图" => {
                        let n = i["of"].as_str().unwrap_or("");
                        if !n.is_empty() && !w.art.contains_key(n) {
                            return Err(format!("“{n}”还没画，先叫道具组画"));
                        }
                    }
                    "字" | "按钮" => {}
                    t => return Err(format!("没有“{t}”这种，只有：条、数、字、按钮、列表、图")),
                }
            }
            if items.is_empty() {
                w.panels.remove(&id);
            } else {
                w.panels.insert(id, a.clone());
            }
            text("摆好了")
        }
        "effect" => {
            let k = st(a, "kind").to_string();
            let mut said = "好了".to_string();
            if k == "特效" || k == "停特效" {
                let (t, at, to) = (st(a, "text"), st(a, "at"), st(a, "to"));
                if k == "停特效" {
                    w.aura.retain(|x| !((t.is_empty() || x[0] == t) && (at.is_empty() || x[1] == at)));
                    return text("撤了");
                }
                // 人、东西、地图上有名字的一处、整个地方，都行
                let here = |n: &str| {
                    w.things.contains_key(n)
                        || w.art.values().filter_map(|a| a.layout.as_ref()).any(|l| l.spots.contains_key(n))
                };
                for n in [at, to] {
                    if !here(n) && !(n.is_empty() && !at.is_empty()) {
                        return Err(format!(
                            "at 和 to 要写人、东西、地图上有名字的地方，或者整个地方的名字，没有“{n}”"
                        ));
                    }
                }
                // 多半已经照他刚说的先做好了
                if let Some(made) = (!t.is_empty() && !w.magic.contains_key(t)).then(|| core.ready(at)).flatten() {
                    w.magic.insert(t.into(), made);
                }
                let Some((_, around)) = w.magic.get(t) else {
                    let look = st(a, "look");
                    if t.is_empty() || (look.is_empty() && !w.asked.iter().any(|x| x[0] == t)) {
                        return Err(format!(
                            "没做过“{t}”。做好的：{}。要当场做，就在 look 里写一句什么样",
                            w.magic.keys().cloned().collect::<Vec<_>>().join("、")
                        ));
                    }
                    let (new, job) = (
                        !w.asked.iter().any(|x| x[0] == t),
                        format!(
                            "【当场要】名字：{t}。样子：{look}。谁放的：{at}{}",
                            if to.is_empty() { String::new() } else { format!("，冲着{to}") }
                        ),
                    );
                    w.asked.push([t.into(), at.into(), to.into()]);
                    w.note("特效", at, to, "", t, true);
                    let (t, at) = (t.to_string(), at.to_string());
                    drop(held);
                    if new && !core.claim(&at, &t, &job) {
                        core.conjure(&t, &job);
                    }
                    return text(
                        "当场做，几秒钟，做好自己就放出来。你后面写的震、音效、挨打、倒下、旁白，都会等它打中了再来，接着往下导就行，不用等",
                    );
                };
                let hang = around.is_some();
                if hang {
                    if !w.aura.iter().any(|x| x[0] == t && x[1] == at) {
                        w.aura.push([t.into(), at.into()]);
                    }
                } else {
                    w.note("特效", at, to, "", t, true);
                }
                return text("好了");
            }
            if k == "音效" {
                let (t, d) = (st(a, "text"), st(a, "sound"));
                if t.is_empty() {
                    return Err("text 要写音效名".into());
                }
                if !d.is_empty() {
                    w.noises.insert(t.into(), (d.into(), 2.0));
                } else if !w.noises.contains_key(t) {
                    return Err(format!(
                        "没备过“{t}”。备好的：{}。要现做，就在 sound 里用英文写是什么响",
                        w.noises.keys().cloned().collect::<Vec<_>>().join("、")
                    ));
                }
                let (d, n) = w.noises[t].clone();
                core.sound.noise(&d, n);
                w.note("音效", "", "", "", t, true);
                return text("好了");
            }
            if k == "音乐" || k == "停音乐" {
                let t = st(a, "text").trim_matches(['《', '》']);
                if k == "音乐" && !w.tunes.contains_key(t) {
                    return Err(format!(
                        "没有叫“{t}”的曲子。有的：{}。要新的就叫配音组写",
                        w.tunes.keys().cloned().collect::<Vec<_>>().join("、")
                    ));
                }
                w.tune = if k == "音乐" { t.into() } else { String::new() };
                return text("好了");
            }
            if k == "拉幕" && early {
                return Err("编剧还没写完，等他交活再拉幕".into());
            }
            if k == "拉幕" {
                let p = w.player().ok_or("还没有玩家扮的人。先 add_actor，player 写 true")?;
                let pl = w.place_of(&p);
                if pl.is_empty() {
                    return Err(format!("{p}还没有 place"));
                }
                let miss = core.lacking(w);
                if !miss.is_empty() {
                    core.q.lock().eager = true;
                    return Err(format!("还没画好：{}。画好引擎会叫你；没叫道具组画的，用 ask 叫", miss.join("、")));
                }
                (w.curtain, w.ended) = (false, false);
                core.warm();
                if w.title.is_empty() {
                    w.title = st(a, "text").into();
                }
                let late: Vec<String> = w
                    .present(&pl)
                    .into_iter()
                    .filter(|n| w.things[n].actor.is_some() && !w.art.contains_key(n))
                    .collect();
                if !late.is_empty() {
                    said = format!("好了。{}还没画好，画好自己上场，那以前别叫他们说话、做事", late.join("、"));
                }
            }
            if k == "合幕" || k == "落幕" {
                // 正等着玩家，或者他正打着字，不能抢在他前头把戏收了
                if let Some(why) = &w.stopped {
                    return Err(format!("戏正停着等玩家（{why}），他还没动，不能{k}。等他说了、做了再说"));
                }
                if core.q.lock().typing {
                    return Err(format!("玩家正在打字，这一下还没做完，先别{k}。他打完引擎会叫你"));
                }
                w.curtain = true;
                w.ended = k == "落幕";
                w.beat = 0.0;
            }
            if w.ended {
                w.jobs.clear();
                w.stopped = None;
                w.alarms.clear();
            }
            if k == "清台" || k == "翻旧戏" {
                if !w.curtain {
                    return Err("幕还开着，先落幕或者合幕".into());
                }
                let old = if k == "清台" {
                    None
                } else {
                    let t = st(a, "text").trim_matches(['《', '》']).to_string();
                    let all = crate::saves::list();
                    let names = all.iter().map(|(_, w)| w.title.clone()).collect::<Vec<_>>().join("、");
                    Some(
                        all.into_iter()
                            .find(|(_, w)| w.title == t)
                            .ok_or(format!("没有存着叫“{t}”的戏。存着的：{names}"))?,
                    )
                };
                // 上一出没做完的活都不要了；台上这出先存好，再换
                core.halt(w, "", "");
                core.save(w);
                let rev = w.rev + 1;
                let last = w.log.iter().rev().find(|l| l.kind == "戏外").cloned();
                let (file, new) = old.unwrap_or_else(|| {
                    (crate::saves::fresh(), World { log: last.into_iter().collect(), ..Default::default() })
                });
                *w = World { rev, curtain: true, ended: false, no_voice: w.no_voice, no_music: w.no_music, ..new };
                w.tidy();
                let mut f = core.file.lock();
                if f.is_some() {
                    *f = Some(file);
                }
                w.cue("清台", "", "", "");
                return text(if k == "清台" {
                    "台子清空了"
                } else {
                    "搬回来了，用 look 看看演到哪了，再拉幕"
                });
            }
            w.cue(&k, st(a, "at"), st(a, "text"), st(a, "color"));
            w.note("画面", "", "", "", format!("{k} {} {}", st(a, "at"), st(a, "text")).trim(), false);
            text(said)
        }
        "control" => {
            if let Some(v) = a["voice"].as_bool() {
                w.no_voice = !v;
            }
            if let Some(v) = a["music"].as_bool() {
                w.no_music = !v;
            }
            if let Some(h) = a["hint"].as_str() {
                w.hint = h.into();
            }
            text("好了")
        }
        "time" => {
            if let Some(v) = a["speed"].as_f64() {
                w.speed = v.max(0.0);
            }
            if let Some(v) = a["beat"].as_f64() {
                w.beat = v.clamp(2.0, 60.0) as f32;
            }
            if let Some(v) = a["clock"].as_str() {
                w.clock = v.into();
            }
            if let (Some(h), Some(y)) = (a["alarm"]["after"].as_f64(), a["alarm"]["why"].as_str()) {
                let at = w.hours + h;
                w.alarms.push(Alarm { at, why: y.into() });
            }
            let mut due = vec![];
            if let Some(h) = a["skip"].as_f64().filter(|h| *h > 0.0) {
                due = w.pass(h);
                w.note("画面", "", "", "", &format!("过了{h}个钟头"), false);
            }
            if a["go"] == true {
                w.stopped = None;
            }
            if !st(a, "stop").is_empty() {
                w.stopped = Some(st(a, "stop").into());
                w.note("画面", "", "", "", &format!("停下来等玩家：{}", st(a, "stop")), true);
            }
            text(format!(
                "现在{}{}",
                w.when(),
                if due.is_empty() { String::new() } else { format!("。这段时间里：{}", due.join("；")) }
            ))
        }
        "roll" => {
            let c = a["chance"].as_f64().unwrap_or(-1.0);
            if !(0.0..=1.0).contains(&c) {
                return Err("chance 要在 0 到 1 之间".into());
            }
            let ok = fastrand::f64() < c;
            let what = st(a, "what").to_string();
            w.note(
                "骰子",
                "",
                "",
                "",
                &format!("{what}，{:.0}% 把握，{}", c * 100.0, if ok { "成了" } else { "没成" }),
                true,
            );
            text(if ok { "成了" } else { "没成" })
        }
        _ => Err("没有这个 tool".into()),
    }
}

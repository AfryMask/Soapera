//! 各个 agent 手里的 tools。手里没有，就管不了这件事；填错了就退回去说清楚哪儿错。
mod direct;
mod draw;
mod paint;
mod relief;
mod schema;
mod wall;

pub use paint::{paint, person, png};
pub use relief::Relief;
pub use schema::list;
use {direct::direct, draw::draw};

use crate::{stage::Core, world::*};
use base64::Engine as _;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub enum Who {
    Director,
    Writer,
    Props(String),
    Voice,
    Magic,
    Actor(String),
}
type Out = Result<Vec<Value>, String>;

fn text(t: impl Into<String>) -> Out {
    Ok(vec![json!({"type": "text", "text": t.into()})])
}
fn st<'a>(a: &'a Value, k: &str) -> &'a str {
    a[k].as_str().unwrap_or("").trim()
}
fn has(w: &World, n: &str) -> Result<(), String> {
    if w.things.contains_key(n) {
        Ok(())
    } else {
        Err(format!("没有“{n}”。现有的：{}", w.things.keys().cloned().collect::<Vec<_>>().join("、")))
    }
}

pub fn call(core: &Core, who: &Who, name: &str, a: &Value) -> Out {
    if !list(who).iter().any(|t| t["name"] == name) {
        return Err(format!("你没有 {name} 这个 tool"));
    }
    core.touch();
    match (who, name) {
        (Who::Actor(me), "say") => {
            let (t, to) = (st(a, "text"), st(a, "to"));
            if t.is_empty() {
                return Err("话不能空着".into());
            }
            let mut w = core.w.lock();
            speak(&mut w, me, to, t);
            w.log.last_mut().unwrap().tone = st(a, "tone").into();
            drop(w);
            core.did(me, true);
            text("说出去了。没有要做的，就只回“好”")
        }
        (Who::Actor(me), "do") => {
            let t = st(a, "text").to_string();
            if t.is_empty() {
                return Err("要写做什么".into());
            }
            let mut w = core.w.lock();
            let p = w.place_of(me);
            w.note("想做", me, "", &p, &t, true);
            drop(w);
            core.guess(me, &t);
            core.wake(format!("{me}想做：{t}{}", crate::stage::changes(me, &t)));
            core.did(me, false);
            text("动手了。结果如何，过一会儿才知道。没有要说的，就只回“好”")
        }
        (Who::Actor(me), _) => {
            let mut w = core.w.lock();
            if !st(a, "add").is_empty() {
                w.remember(me, &format!("（自己记下的）{}", st(a, "add")));
            }
            let f = st(a, "find").to_string();
            let m = &w.actor(me).ok_or("你已经不在这出戏里了")?.memory;
            let v: Vec<_> = m
                .iter()
                .filter(|m| f.is_empty() || m.text.contains(&f))
                .rev()
                .take(25)
                .map(|m| format!("[{}] {}", m.when, m.text))
                .collect();
            text(if v.is_empty() {
                "没有这样的记忆".into()
            } else {
                v.into_iter().rev().collect::<Vec<_>>().join("\n")
            })
        }
        (_, "look") => looks(&core.w.lock(), a),
        (Who::Writer, _) => {
            let mut w = core.w.lock();
            let (t, old) = (a["text"].as_str().unwrap_or(""), a["old"].as_str().unwrap_or(""));
            if a["add"] == true {
                w.script = format!("{}\n\n{t}", w.script.trim_end());
            } else if old.is_empty() {
                w.script = t.into();
            } else {
                match w.script.matches(old).count() {
                    1 => w.script = w.script.replacen(old, t, 1),
                    c => return Err(format!("这段原文在剧本里出现了 {c} 次，要正好一次")),
                }
            }
            w.note("剧组", "编剧", "", "", "改了剧本", true);
            let early = a["more"] == true && w.curtain;
            drop(w);
            if early {
                core.q.lock().early = true;
                core.wake(format!("编剧先把地方和人交了，剧情他接着写。现在就能搭台：set 建地方、叫道具组画地图和要紧的东西、add_actor 加演员。剧本没写完拉不了幕，写完会再叫你。他交的：\n{t}"));
            }
            text("收下了")
        }
        (Who::Props(_), "draw") => draw(&mut core.w.lock(), a),
        (Who::Props(_), "panel") => direct(core, name, a),
        (Who::Props(_), _) => {
            let w = core.w.lock();
            let art = w.art.get(st(a, "name")).ok_or("还没有这张画")?;
            let (pw, ph, px) = paint(&w, art, 0);
            let png = base64::engine::general_purpose::STANDARD.encode(png(
                pw,
                ph,
                &px,
                if art.layout.is_some() { 2 } else { 8 },
            ));
            Ok(vec![json!({"type": "image", "data": png, "mimeType": "image/png"})])
        }
        (Who::Magic, "magic") => {
            let me = st(a, "name");
            if me.is_empty() {
                return Err("要写 name".into());
            }
            let layers = crate::magic::mend(&a["layers"])?;
            let mut w = core.w.lock();
            // 打出去的东西没画出来，这招就看不出是什么，叫他补上
            if !layers.as_array().unwrap().iter().all(|l| crate::magic::drawn(l, &|n| w.art.contains_key(n))) {
                return Err("“图”那一层没有画：在 px 里自己画（一行一串字符，数字 1 到 4 是第几个颜色，. 是空的，最大 48×48），画好整个再交一遍".into());
            }
            for l in layers.as_array().unwrap().iter().filter(|l| l["type"] == "音效") {
                core.sound.noise(st(l, "sound"), l["secs"].as_f64().unwrap_or(1.5));
            }
            let made = (layers, (a["loop"] == true).then(|| a["secs"].as_f64().unwrap_or(1.5).clamp(0.2, 10.0) as f32));
            // 照着人家刚说的先做出来的：导演叫了名字才放，没叫就先收着
            let me = if let Some(id) = me.strip_prefix("预备") {
                match core.guessed(id, &made) {
                    Some(n) => n,
                    None => return text("收下了。只回“好”"),
                }
            } else {
                me.to_string()
            };
            let me = me.as_str();
            w.magic.insert(me.into(), made);
            // 有人等着放的：一直挂着的挂上，打一下的画面那边自己会放
            let (mine, rest) = std::mem::take(&mut w.asked).into_iter().partition::<Vec<_>, _>(|x| x[0] == me);
            w.asked = rest;
            if a["loop"] == true {
                for x in &mine {
                    if !w.aura.iter().any(|y| y[0] == me && y[1] == x[1]) {
                        w.aura.push([me.into(), x[1].clone()]);
                    }
                }
            }
            text(if mine.is_empty() {
                "收下了，用 preview 看一眼"
            } else {
                "收下了，已经放出去了。只回“好”"
            })
        }
        (Who::Magic, _) => {
            let w = core.w.lock();
            let (l, around) = w.magic.get(st(a, "name")).ok_or("还没有这个特效")?;
            let art = |n: &str| w.art.get(n).filter(|a| a.layout.is_none()).map(|a| paint(&w, a, 0));
            let body = w
                .things
                .iter()
                .filter(|(_, t)| t.actor.is_some())
                .find_map(|(n, _)| art(n))
                .unwrap_or_else(crate::art::Kit::stand_in);
            let (pw, ph, px) = crate::magic::sheet(l, *around, body, &art);
            Ok(vec![
                json!({"type": "image", "data": base64::engine::general_purpose::STANDARD.encode(png(pw, ph, &px, 3)), "mimeType": "image/png"}),
            ])
        }
        (Who::Voice, "voice") => {
            let (n, d, l) = (st(a, "name"), st(a, "desc"), st(a, "line"));
            let mut w = core.w.lock();
            if w.actor(n).is_none() {
                return Err(format!("没有“{n}”这个演员"));
            }
            if d.is_empty() || l.chars().count() < 6 {
                return Err("desc 和 line 都要写，line 至少写成一整句".into());
            }
            w.voices.insert(n.into(), [d.into(), l.into()]);
            core.sound.cast(d, l);
            text("定了")
        }
        (Who::Voice, "noise") => {
            let (n, d, t) = (st(a, "name"), st(a, "desc"), a["secs"].as_f64().unwrap_or(2.0));
            if n.is_empty() || d.is_empty() {
                return Err("name 和 desc 都要写".into());
            }
            core.w.lock().noises.insert(n.into(), (d.into(), t));
            core.sound.noise(d, t);
            text("交上去了")
        }
        (Who::Voice, _) => {
            let (n, d) = (st(a, "name"), st(a, "desc"));
            if n.is_empty() || d.is_empty() {
                return Err("name 和 desc 都要写".into());
            }
            core.w.lock().tunes.insert(n.into(), d.into());
            core.sound.tune(d);
            text("交上去了，一会儿就能放")
        }
        (Who::Director, _) => direct(core, name, a),
    }
}

/// 说话：同一处的人都听见
pub fn speak(w: &mut World, me: &str, to: &str, t: &str) {
    let p = w.place_of(me);
    let far = w.player().is_none_or(|x| w.place_of(&x) != p);
    w.note("说", me, to, &p, t, far);
    let (me_, to_, t_) = (me.to_string(), to.to_string(), t.to_string());
    w.witness(&p, me, |n| {
        if n == to_ {
            format!("{me_}对你说：“{t_}”")
        } else if to_.is_empty() || to_ == "大伙" {
            format!("{me_}说：“{t_}”")
        } else {
            format!("{me_}对{to_}说：“{t_}”")
        }
    });
    w.remember(me, &format!("你{}说：“{t}”", if to.is_empty() { String::new() } else { format!("对{to}") }));
}

fn looks(w: &World, a: &Value) -> Out {
    let find = st(a, "find");
    let mut out = vec![];
    for q in a["about"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        out.push(match q {
            "全部" => w.things.keys().map(|n| format!("- {}", w.describe(n, false))).collect::<Vec<_>>().join("\n"),
            "剧本" => {
                if w.script.is_empty() {
                    "剧本还没写".into()
                } else {
                    w.script.clone()
                }
            }
            "经过" => {
                let v: Vec<_> =
                    w.log.iter().filter(|l| find.is_empty() || l.text.contains(find) || l.who.contains(find)).collect();
                v[v.len().saturating_sub(70)..]
                    .iter()
                    .map(|l| format!("[{}] {}", l.when, line(l)))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
            n => w.describe(n, true),
        });
    }
    text(if out.is_empty() { "about 要写点什么".into() } else { out.join("\n\n") })
}
pub fn line(l: &Line) -> String {
    match l.kind.as_str() {
        "说" => {
            format!("{}{}：“{}”", l.who, if l.to.is_empty() { String::new() } else { format!("对{}", l.to) }, l.text)
        }
        "旁白" => format!("（{}）", l.text),
        k => format!("〔{k}〕{}{}{}", l.who, if l.who.is_empty() { "" } else { "：" }, l.text),
    }
}

/// 路上有没有人堵着
fn clear(me: &str, who: Vec<String>) -> Result<(), String> {
    if who.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{me}过不去，路被{}堵着，他还在原处。推开、绕开、劝开还是僵着，你来判；人让开了再走",
            who.join("、")
        ))
    }
}

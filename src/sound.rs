//! 声音：配音和背景音乐。活交给本机的 python 去做，做好了是一个个 wav；没装就静静地演。
use crate::agents;
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    hash::{Hash, Hasher},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::ChildStdin,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

#[derive(Clone, Debug, PartialEq)]
pub enum Clip {
    Wait,
    Ready(PathBuf, f32),
    Fail,
}
/// 导演的声音，旁白也是他说。每出戏都一样
pub const DIRECTOR: (&str, &str) = (
    "四十多岁的男导演，嗓音温厚，略带一点沙哑，说话利索，亲切，有点风趣，标准普通话",
    "好，今晚这出戏交给我，你只管坐下来，好好演。",
);

pub struct Sound {
    home: PathBuf,
    /// 装了没有
    pub on: bool,
    clips: Mutex<HashMap<String, Clip>>,
    desks: [Mutex<Option<ChildStdin>>; 3],
    /// 还有几句没说完，导演看着这个，免得戏跑到话前头去
    pub left: AtomicUsize,
}
fn key(s: &str) -> String {
    let mut h = std::hash::DefaultHasher::new();
    s.hash(&mut h);
    format!("{:016x}", h.finish())
}
/// wav 有多少秒
fn length(f: &Path) -> Option<f32> {
    use std::io::Read;
    let mut h = [0u8; 44];
    let mut r = std::fs::File::open(f).ok()?;
    r.read_exact(&mut h).ok()?;
    let rate = u32::from_le_bytes(h[28..32].try_into().ok()?);
    Some(r.metadata().ok()?.len().saturating_sub(44) as f32 / rate.max(1) as f32)
}
/// 念出来的字：括号里的不念
fn spoken(t: &str) -> String {
    let mut deep = 0;
    t.chars()
        .filter(|c| {
            match c {
                '（' | '(' | '【' => deep += 1,
                '）' | ')' | '】' => {
                    deep = (deep - 1).max(0);
                    return false;
                }
                _ => {}
            }
            deep == 0 && !"“”\"《》*".contains(*c)
        })
        .collect::<String>()
        .trim()
        .to_string()
}

impl Sound {
    pub fn new(on: bool) -> Arc<Sound> {
        let home = crate::paths::data().join("配音");
        let on = on
            && std::env::var("NOSOUND").is_err()
            && home.join("env/bin/python").exists()
            && home.join("模型/VoxCPM2-bf16").exists()
            && home.join("试过了").exists();
        if on {
            for d in ["样音", "台词", "曲子", "音效"] {
                let _ = std::fs::create_dir_all(home.join(d));
            }
            let _ = std::fs::write(home.join("配音.py"), include_str!("../scripts/voice.py"));
            // 说过的台词留一个礼拜，免得越攒越多
            let old = std::time::Duration::from_secs(7 * 86400);
            for f in std::fs::read_dir(home.join("台词")).into_iter().flatten().flatten() {
                if f.path().extension().is_some_and(|x| x == "wav")
                    && f.metadata()
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|t| t > old)
                {
                    let _ = std::fs::remove_file(f.path());
                }
            }
        }
        Arc::new(Sound { home, on, clips: Mutex::default(), desks: Default::default(), left: AtomicUsize::new(0) })
    }
    fn order(self: &Arc<Self>, desk: usize, k: &str, file: PathBuf, job: Value) {
        if !self.on {
            return;
        }
        {
            let mut c = self.clips.lock();
            match c.get(k) {
                Some(Clip::Wait) => return,
                Some(Clip::Ready(f, _)) if f.exists() => return,
                _ => {}
            }
            if let Some(s) = length(&file) {
                c.insert(k.into(), Clip::Ready(file, s));
                return;
            }
            c.insert(k.into(), Clip::Wait);
        }
        let mut pipe = self.desks[desk].lock();
        for _ in 0..2 {
            if pipe.is_none() {
                *pipe = self.open(desk);
            }
            let ok = pipe
                .as_mut()
                .is_some_and(|p| p.write_all(format!("{job}\n").as_bytes()).and_then(|_| p.flush()).is_ok());
            if ok {
                return;
            }
            *pipe = None; // 歇着退了的，重开一个
        }
        self.clips.lock().insert(k.into(), Clip::Fail);
    }
    fn open(self: &Arc<Self>, desk: usize) -> Option<ChildStdin> {
        let mut c = agents::command(&self.home.join("env/bin/python").display().to_string());
        c.args(["-I", "-u"])
            .arg(self.home.join("配音.py"))
            .arg(["声音", "曲子", "音效"][desk])
            .env("HF_HUB_OFFLINE", "1")
            .env("PYTHONIOENCODING", "utf-8");
        if let Ok(f) = std::fs::File::create(self.home.join(["声音.log", "曲子.log", "音效.log"][desk])) {
            c.stderr(f);
        }
        let mut kid = c.spawn().ok()?;
        agents::born(&kid);
        let (i, o) = (kid.stdin.take()?, kid.stdout.take()?);
        let me = self.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(o).lines().map_while(Result::ok) {
                let Ok(m) = serde_json::from_str::<Value>(&l) else { continue };
                agents::trace(["声音", "曲子", "音效"][desk], &format!("{l}\n"));
                let k = m["key"].as_str().unwrap_or("").to_string();
                let f = me.file(&k);
                let r = length(&f).filter(|_| m["ok"] == true).map_or(Clip::Fail, |s| Clip::Ready(f, s));
                me.clips.lock().insert(k, r);
            }
            agents::gone(&kid);
            let _ = kid.wait();
            // 半道退了，等着它的别傻等
            let mark = ["声", "曲", "响"][desk];
            me.clips
                .lock()
                .iter_mut()
                .filter(|(k, c)| k.starts_with(mark) && **c == Clip::Wait)
                .for_each(|(_, c)| *c = Clip::Fail);
        });
        Some(i)
    }
    fn file(&self, k: &str) -> PathBuf {
        let d = if k.starts_with("曲") {
            "曲子"
        } else if k.starts_with("响") {
            "音效"
        } else if k.starts_with("声样") {
            "样音"
        } else {
            "台词"
        };
        self.home.join(d).join(format!("{k}.wav"))
    }
    pub fn get(&self, k: &str) -> Clip {
        self.clips.lock().get(k).cloned().unwrap_or(Clip::Fail)
    }
    /// 照描述造一个声音，先备好样音
    pub fn cast(self: &Arc<Self>, desc: &str, line: &str) {
        let k = format!("声样{}", key(&format!("{desc}|{line}")));
        let f = self.file(&k);
        self.order(0, &k, f.clone(), json!({"key": k, "rank": 1, "ref": f, "desc": desc, "line": line}));
    }
    /// 说一句。回来的是取货的号
    pub fn say(self: &Arc<Self>, desc: &str, line: &str, tone: &str, text: &str) -> Option<String> {
        let text = spoken(text);
        if !self.on || !text.chars().any(char::is_alphanumeric) {
            return None;
        }
        let r = self.file(&format!("声样{}", key(&format!("{desc}|{line}"))));
        let k = format!("声{}", key(&format!("{desc}|{line}|{tone}|{text}")));
        let f = self.file(&k);
        self.order(
            0,
            &k,
            f.clone(),
            json!({"key": k, "rank": 0, "file": f, "ref": r, "desc": desc, "line": line, "tone": tone, "text": text}),
        );
        Some(k)
    }
    /// 做一个音效
    pub fn noise(self: &Arc<Self>, desc: &str, secs: f64) -> Option<String> {
        if !self.on || desc.is_empty() || !self.home.join("模型/stable-audio-3-small-sfx").exists() {
            return None;
        }
        let secs = secs.clamp(0.6, 8.0);
        let k = format!("响{}", key(&format!("{desc}|{secs}")));
        let f = self.file(&k);
        self.order(2, &k, f.clone(), json!({"key": k, "file": f, "desc": desc, "secs": secs}));
        Some(k)
    }
    /// 写一首曲子
    pub fn tune(self: &Arc<Self>, desc: &str) -> Option<String> {
        if !self.on || !self.home.join("模型/ACE-Music-V1-Flash").exists() {
            return None;
        }
        let k = format!("曲{}", key(desc));
        let f = self.file(&k);
        self.order(1, &k, f.clone(), json!({"key": k, "file": f, "desc": desc, "secs": 60}));
        Some(k)
    }
    /// 这一种声音做过没有，还有没有在做的。mark：声、曲、响
    pub fn making(&self, mark: &str) -> Option<bool> {
        let c = self.clips.lock();
        let mut all = c.iter().filter(|(k, _)| k.starts_with(mark)).map(|(_, c)| *c == Clip::Wait).peekable();
        all.peek()?;
        Some(all.any(|x| x))
    }
    pub fn left(&self) -> usize {
        self.left.load(Ordering::Relaxed)
    }
}

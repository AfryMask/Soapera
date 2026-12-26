//! 两种 agent：本机的 claude 命令行（导演、编剧、道具组），本机的 codex（演员）。都用用户自己的登录，不带用户的设置，不留记录。
use crate::paths;
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

/// 自己开的命令行都记在这儿，关窗口、换戏的时候一起关掉，不留尾巴
static KIDS: Mutex<Vec<u32>> = Mutex::new(vec![]);
static CLOSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn close_all(last: bool) {
    CLOSED.store(last, std::sync::atomic::Ordering::SeqCst);
    for p in KIDS.lock().drain(..) {
        let _ = Command::new("/bin/kill").arg(p.to_string()).stderr(Stdio::null()).status();
    }
}
pub(crate) fn born(c: &Child) {
    KIDS.lock().push(c.id());
}
pub(crate) fn gone(c: &Child) {
    KIDS.lock().retain(|p| *p != c.id());
}

/// 查毛病用：TRACE 写个目录，来往的原话就记在里面
pub(crate) fn trace(who: &str, line: &str) {
    if let Ok(d) = std::env::var("TRACE")
        && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(format!("{d}/{who}.jsonl"))
    {
        let _ = f.write_all(line.as_bytes());
    }
}

pub struct Done {
    pub text: String,
    pub secs: f32,
    pub usd: f64,
}
/// 双击打开的程序拿不到终端里的 PATH，常见的几处自己补上
pub fn path() -> String {
    format!(
        "{}/.local/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:{}",
        paths::home().display(),
        std::env::var("PATH").unwrap_or_default()
    )
}
/// 连着这么久没有一点回音，就当断了，换人重来
const SILENT: Duration = Duration::from_secs(30);
/// 起一个命令行。环境清干净，只留用得着的几样：登录要 HOME，联网可能要代理
pub(crate) fn command(bin: &str) -> Command {
    let dir = paths::scratch();
    let _ = std::fs::create_dir_all(&dir);
    let keep = |k: &str| std::env::var(k).ok().map(|v| (k.to_string(), v));
    let mut c = Command::new(bin);
    c.env_clear()
        .envs(["HOME", "USER"].into_iter().filter_map(keep))
        .envs(["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "NO_PROXY"].into_iter().filter_map(keep))
        .envs(["http_proxy", "https_proxy", "all_proxy", "no_proxy"].into_iter().filter_map(keep))
        .env("LANG", "zh_CN.UTF-8")
        .env("ENABLE_TOOL_SEARCH", "false")
        .env("PATH", path())
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    c
}

/// 叫停的牌子：举起来，正干着的那一个马上停手。话还记得，下回接着用
pub type Halt = Arc<AtomicBool>;
pub fn cut(h: &Halt) -> bool {
    h.load(Ordering::SeqCst)
}
const CUT: &str = "叫停了";

/// 一段从头到尾的对话
pub struct Claude {
    model: String,
    effort: String,
    system: String,
    url: String,
    live: Option<(Arc<Mutex<Child>>, Arc<Mutex<ChildStdin>>, BufReader<ChildStdout>)>,
    /// 模型名是 gpt 开头的，走 codex
    codex: Option<(Codex, String)>,
    pub fresh: bool,
    paid: f64,
    pub halt: Halt,
    /// 该交的都交了，后头的客套话不用等
    pub enough: Halt,
}
impl Claude {
    pub fn new(model: &str, effort: &str, system: String, url: String) -> Self {
        Claude {
            model: model.into(),
            effort: effort.into(),
            system,
            url,
            live: None,
            codex: None,
            fresh: true,
            paid: 0.0,
            halt: Halt::default(),
            enough: Halt::default(),
        }
    }
    /// 他拿 tools 用的那把钥匙
    pub fn key(&self) -> &str {
        self.url.rsplit('/').next().unwrap_or("")
    }
    fn start(&mut self) -> Result<(), String> {
        if CLOSED.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("要关了".into());
        }
        let mcp = json!({"mcpServers": {"game": {"type": "http", "url": self.url}}}).to_string();
        let mut c = command("claude");
        // effort 写“不想”，就是直接动手
        let effort = if self.effort == "不想" { "low" } else { &self.effort };
        if self.effort == "不想" {
            c.env("MAX_THINKING_TOKENS", "0");
        }
        let mut c = c
            .args([
                "-p",
                "--model",
                &self.model,
                "--effort",
                effort,
                "--tools",
                "",
                "--strict-mcp-config",
                "--mcp-config",
                &mcp,
                "--allowedTools",
                "mcp__game",
            ])
            .args([
                "--setting-sources",
                "",
                "--disable-slash-commands",
                "--no-session-persistence",
                "--include-partial-messages", // 一个字一个字报，好知道他还活着
                "--system-prompt",
                &self.system,
            ])
            .args(["--input-format", "stream-json", "--output-format", "stream-json", "--verbose"])
            .spawn()
            .map_err(|e| format!("claude 命令行起不来：{e}"))?;
        born(&c);
        let (i, o) = (Arc::new(Mutex::new(c.stdin.take().unwrap())), BufReader::new(c.stdout.take().unwrap()));
        self.live = Some((Arc::new(Mutex::new(c)), i, o));
        (self.fresh, self.paid) = (true, 0.0);
        Ok(())
    }
    fn gpt(&self) -> bool {
        self.model.starts_with("gpt")
    }
    fn thread(&mut self) -> Result<(), String> {
        if self.codex.is_none() {
            let mut c = Codex::new()?;
            let t = c.open(&self.model, &self.system, &self.url)?;
            self.codex = Some((c, t));
            self.fresh = true;
        }
        Ok(())
    }
    /// 先把人叫起来站着
    pub fn warm(&mut self) {
        if self.gpt() {
            let _ = self.thread();
        } else if self.live.is_none() {
            let _ = self.start();
        }
    }
    pub fn turn(&mut self, msg: &str, limit: Duration) -> Result<Done, String> {
        if self.gpt() {
            self.thread()?;
            let (c, t) = self.codex.as_mut().unwrap();
            let r = c.turn(t, msg, limit, &self.halt);
            match r {
                Ok(_) => self.fresh = false,
                Err(_) if cut(&self.halt) => {}
                Err(_) => self.codex = None,
            }
            return r;
        }
        if self.live.is_none() {
            self.start()?;
        }
        let t = Instant::now();
        let (child, i, o) = self.live.as_mut().unwrap();
        let line = json!({"type": "user", "message": {"role": "user", "content": [{"type": "text", "text": msg}]}})
            .to_string()
            + "\n";
        let (tx, rx) = mpsc::channel::<()>();
        let (c2, i2, halt, enough) = (child.clone(), i.clone(), self.halt.clone(), self.enough.clone());
        let heard = Arc::new(Mutex::new(Instant::now()));
        let last = heard.clone();
        std::thread::spawn(move || {
            let mut left = limit;
            let mut told = false;
            while rx.recv_timeout(Duration::from_millis(50)) == Err(mpsc::RecvTimeoutError::Timeout) {
                left = left.saturating_sub(Duration::from_millis(50));
                if (cut(&halt) || cut(&enough)) && !told {
                    (told, left) = (true, Duration::from_secs(4)); // 好好说一声，不听再关
                    let _ = writeln!(
                        i2.lock(),
                        "{}",
                        json!({"type": "control_request", "request_id": "halt", "request": {"subtype": "interrupt"}})
                    );
                }
                // 半天没有一点回音，多半是网断了，别傻等
                if left.is_zero() || last.lock().elapsed() > SILENT {
                    let _ = c2.lock().kill();
                    return;
                }
            }
        });
        let mut out = Err("claude 断了，或者想得太久".to_string());
        let mut whole = false;
        let was = self.paid;
        let sent = {
            let mut i = i.lock();
            i.write_all(line.as_bytes()).and_then(|_| i.flush()).is_ok()
        };
        if sent {
            let mut b = String::new();
            while o.read_line(&mut b).is_ok_and(|n| n > 0) {
                *heard.lock() = Instant::now();
                if b.starts_with(r#"{"type":"stream_event""#) {
                    b.clear();
                    continue;
                }
                trace(self.url.rsplit('/').next().unwrap_or(""), &format!("{:.1} {b}", t.elapsed().as_secs_f32()));
                let v: Value = serde_json::from_str(&b).unwrap_or_default();
                b.clear();
                if v["type"] == "result" {
                    whole = true;
                    let text = v["result"].as_str().unwrap_or("").to_string();
                    out = if v["is_error"] == true {
                        Err(format!("claude 出错：{}", text.chars().take(200).collect::<String>()))
                    } else {
                        Ok(Done {
                            text,
                            secs: t.elapsed().as_secs_f32(),
                            usd: v["total_cost_usd"].as_f64().unwrap_or(0.0) - self.paid,
                        })
                    };
                    self.paid = v["total_cost_usd"].as_f64().unwrap_or(self.paid); // 它报的是从头累计的
                    break;
                }
            }
        }
        let _ = tx.send(());
        if cut(&self.halt) {
            if !whole {
                self.stop();
            }
            return Err(CUT.into());
        }
        if cut(&self.enough) && whole {
            out = out.or(Ok(Done { text: String::new(), secs: t.elapsed().as_secs_f32(), usd: self.paid - was }));
        }
        match out {
            Ok(_) => self.fresh = false,
            Err(_) => self.stop(),
        }
        out
    }
    pub fn stop(&mut self) {
        if let Some((c, ..)) = self.live.take() {
            let mut c = c.lock();
            gone(&c);
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
impl Drop for Claude {
    fn drop(&mut self) {
        self.stop();
    }
}

/// 用户自己给 codex 配的那些外接工具，演员一个都不要
fn foreign() -> Vec<String> {
    let conf = std::fs::read_to_string(paths::home().join(".codex/config.toml")).unwrap_or_default();
    conf.lines()
        .filter_map(|l| l.strip_prefix("[mcp_servers.")?.strip_suffix(']'))
        .filter(|n| !n.contains('.'))
        .map(Into::into)
        .collect()
}

type Reply = mpsc::Sender<Result<Value, String>>;
/// 一直开着的一个 codex，每个演员在里面有自己的一段对话
pub struct Codex {
    child: Child,
    stdin: Arc<Mutex<ChildStdin>>,
    wait: Arc<Mutex<HashMap<u64, Reply>>>,
    turns: Arc<Mutex<HashMap<String, Reply>>>,
    next: u64,
}
impl Codex {
    pub fn new() -> Result<Self, String> {
        let mut c = command("codex");
        c.arg("app-server");
        for x in [
            "shell_tool",
            "plugins",
            "apps",
            "image_generation",
            "goals",
            "hooks",
            "shell_snapshot",
            "browser_use",
            "browser_use_external",
            "computer_use",
            "in_app_browser",
            "multi_agent",
            "memories",
        ] {
            c.args(["--disable", x]);
        }
        for n in foreign() {
            c.args(["-c", &format!("mcp_servers.{n}.enabled=false")]);
        }
        let mut child = c
            .args([
                "-c",
                "skills.include_instructions=false",
                "-c",
                "project_doc_max_bytes=0",
                "-c",
                "web_search=\"disabled\"",
            ])
            .spawn()
            .map_err(|e| format!("codex 起不来：{e}"))?;
        born(&child);
        let stdin = Arc::new(Mutex::new(child.stdin.take().unwrap()));
        let out = BufReader::new(child.stdout.take().unwrap());
        let (wait, turns): (Arc<Mutex<HashMap<u64, Reply>>>, Arc<Mutex<HashMap<String, Reply>>>) = Default::default();
        let (w, t, i) = (wait.clone(), turns.clone(), stdin.clone());
        std::thread::spawn(move || {
            for l in out.lines().map_while(Result::ok) {
                trace("codex", &format!("{l}\n"));
                let Ok(o) = serde_json::from_str::<Value>(&l) else { continue };
                if o.get("method").is_some() && o.get("id").is_some() {
                    let _ = writeln!(i.lock(), "{}", json!({"id": o["id"], "error": {"code": -1, "message": "no"}}));
                } else if let Some(id) = o["id"].as_u64() {
                    if let Some(tx) = w.lock().remove(&id) {
                        let _ = tx.send(if o.get("error").is_some() {
                            Err(o["error"]["message"].to_string())
                        } else {
                            Ok(o["result"].clone())
                        });
                    }
                } else if o["method"] == "turn/completed"
                    && let Some(tx) = t.lock().remove(o["params"]["threadId"].as_str().unwrap_or(""))
                {
                    let _ = tx.send(Ok(o["params"]["turn"].clone()));
                }
            }
            w.lock().clear();
            t.lock().clear();
        });
        let mut s = Codex { child, stdin, wait, turns, next: 0 };
        s.ask(
            "initialize",
            json!({"clientInfo": {"name": "soapera", "title": null, "version": "1"}, "capabilities": null}),
        )?;
        s.send(json!({"method": "initialized"}))?;
        Ok(s)
    }
    fn send(&self, v: Value) -> Result<(), String> {
        writeln!(self.stdin.lock(), "{v}").map_err(|_| "codex 断了".into())
    }
    fn ask(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next += 1;
        let (tx, rx) = mpsc::channel();
        self.wait.lock().insert(self.next, tx);
        self.send(json!({"id": self.next, "method": method, "params": params}))?;
        rx.recv_timeout(Duration::from_secs(40)).map_err(|_| "codex 没回话".to_string())?
    }
    pub fn open(&mut self, model: &str, system: &str, url: &str) -> Result<String, String> {
        let mut mcp: serde_json::Map<String, Value> =
            foreign().into_iter().map(|n| (n, json!({"enabled": false}))).collect();
        mcp.insert("game".into(), json!({"url": url, "default_tools_approval_mode": "approve"}));
        let r = self.ask("thread/start", json!({"model": model, "serviceTier": "ultrafast", "approvalPolicy": "never", "sandbox": "read-only", "baseInstructions": system, "ephemeral": true,
            "config": {"mcp_servers": mcp}}))?;
        r["thread"]["id"].as_str().map(Into::into).ok_or_else(|| "codex 没开成对话".into())
    }
    pub fn turn(&mut self, thread: &str, msg: &str, limit: Duration, halt: &Halt) -> Result<Done, String> {
        let t = Instant::now();
        let (tx, rx) = mpsc::channel();
        self.turns.lock().insert(thread.into(), tx);
        let r = self.ask(
            "turn/start",
            json!({"threadId": thread, "effort": "low", "input": [{"type": "text", "text": msg, "text_elements": []}]}),
        )?;
        let got = loop {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Err(mpsc::RecvTimeoutError::Timeout) if cut(halt) => {
                    let _ = self.ask("turn/interrupt", json!({"threadId": thread, "turnId": r["turn"]["id"]}));
                    let _ = rx.recv_timeout(Duration::from_secs(3)); // 等它真停下，免得跟下一回混了
                    self.turns.lock().remove(thread);
                    return Err(CUT.into());
                }
                Err(mpsc::RecvTimeoutError::Timeout) if t.elapsed() < limit => {}
                x => break x,
            }
        };
        match got {
            Ok(Ok(v)) if v["status"] == "completed" => Ok(Done {
                text: v["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|i| i["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n"),
                secs: t.elapsed().as_secs_f32(),
                usd: 0.0,
            }),
            Ok(Ok(v)) => Err(format!("codex 出错：{}", v["error"])),
            Ok(Err(e)) => Err(e),
            Err(_) => {
                self.turns.lock().remove(thread);
                let _ = self.ask("turn/interrupt", json!({"threadId": thread, "turnId": r["turn"]["id"]}));
                Err("想得太久了".into())
            }
        }
    }
}
impl Drop for Codex {
    fn drop(&mut self) {
        gone(&self.child);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

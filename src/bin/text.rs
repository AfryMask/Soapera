//! 只用文字跑一出戏：text "点的戏" "说:……" "做:……" "导:……"
use soapera::{saves, stage::Core, tools, world::World};
use std::time::{Duration, Instant};

fn main() {
    let mut a: std::collections::VecDeque<String> = std::env::args().skip(1).collect();
    let limit: u64 = std::env::var("SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(600);
    // LOAD 接着演存下的戏，不写就从点戏开始
    let old: Option<World> = std::env::var("LOAD").ok().map(|f| saves::read(f).unwrap_or_else(|e| panic!("{e}")));
    let go = old.is_some();
    let core = Core::start(old.unwrap_or_default(), true, None).expect("起不来");
    let t = Instant::now();
    if !go {
        core.player("导演", &a.pop_front().expect("要写点什么戏"));
    }
    let (mut seen, mut calm, all) =
        (if go { core.w.lock().log.len() } else { 0 }, Instant::now(), std::env::var("ALL").is_ok());
    while t.elapsed() < Duration::from_secs(limit) {
        std::thread::sleep(Duration::from_millis(200));
        let w = core.w.lock();
        for l in &w.log[seen.min(w.log.len())..] {
            if all || !l.secret {
                println!("{:>4}秒 {}{}", t.elapsed().as_secs(), if l.secret { "　　" } else { "" }, tools::line(l));
            }
            calm = Instant::now();
        }
        seen = w.log.len();
        let (stop, open, ended) = (w.stopped.is_some(), !w.curtain, w.ended);
        drop(w);
        if ended && core.idle() && a.is_empty() && calm.elapsed() > Duration::from_secs(3) {
            break;
        }
        // 停下来等玩家，或者静了一阵，就喂下一句
        if core.idle() && (open || ended) && (stop || calm.elapsed() > Duration::from_secs(4)) {
            let Some(s) = a.pop_front() else { break };
            let (k, x) = s.split_once(':').unwrap_or(("说", &s));
            println!("{:>4}秒 >>> 玩家{k}：{x}", t.elapsed().as_secs());
            core.player(k, x);
            calm = Instant::now();
        }
    }
    let out = std::env::var("OUT").unwrap_or_else(|_| std::env::temp_dir().join("soapera-text").display().to_string());
    let _ = std::fs::create_dir_all(&out);
    let w = core.w.lock();
    for (n, art) in &w.art {
        let (pw, ph, px) = tools::paint(&w, art, 0);
        let _ =
            std::fs::write(format!("{out}/{n}.png"), tools::png(pw, ph, &px, if art.layout.is_some() { 2 } else { 6 }));
    }
    let _ = std::fs::write(format!("{out}/world.json"), serde_json::to_string_pretty(&*w).unwrap());
    let mut sum = std::collections::BTreeMap::<String, (u32, f32, f64)>::new();
    for (k, s, u) in core.spent.lock().iter() {
        let e = sum
            .entry(if ["导演", "编剧", "道具组", "配音组", "特效组"].contains(&k.as_str()) {
                k.clone()
            } else {
                "演员".into()
            })
            .or_default();
        *e = (e.0 + 1, e.1 + s, e.2 + u);
    }
    println!("—— 用了 {} 秒，幕{}", t.elapsed().as_secs(), if w.curtain { "合着" } else { "开着" });
    for (k, (n, s, u)) in sum {
        println!("{k}：{n} 次，平均 {:.1} 秒，折合 ${u:.2}", s / n as f32);
    }
    drop(w);
    core.quit();
    soapera::agents::close_all(true);
    std::process::exit(0);
}

//! 单独试特效组，要用到 claude：cargo run --example magic -- 目录 "剑气|一道青色剑气横着飞出去" "场景里一直下的雪"
//! “名字|样子”是演着的时候当场要，光写一句是开演前先备。每个特效存成一张图，八个时刻排在一起。
use soapera::{agents, magic, saves, stage::Core, tools, world::*};
use std::time::{Duration, Instant};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (dir, asks) = a.split_first().expect("写上存到哪个目录、要什么特效");
    let old = saves::sample();
    let w = World { palette: old.palette, art: old.art, things: old.things, ..Default::default() };
    let me = w.player().expect("存档里没有玩家扮的人");
    let core = Core::start(w, true, None).expect("起不来");
    core.warm();
    std::thread::sleep(Duration::from_secs(4)); // 等特效组站好，量出来的才是真用时
    let t = Instant::now();
    for x in asks {
        match x.split_once('|') {
            Some((n, look)) => core.conjure(n, &format!("【当场要】名字：{n}。样子：{look}。谁放的：{me}")),
            None => core.ask("特效组", x),
        }
    }
    let mut seen = 0;
    while core.busy("特效组") && t.elapsed() < Duration::from_secs(120) {
        std::thread::sleep(Duration::from_millis(100));
        let w = core.w.lock();
        if w.magic.len() > seen {
            seen = w.magic.len();
            println!(
                "{:.1} 秒，做好了 {}",
                t.elapsed().as_secs_f32(),
                w.magic.keys().cloned().collect::<Vec<_>>().join("、")
            );
        }
    }
    let w = core.w.lock();
    let art = |n: &str| w.art.get(n).filter(|a| a.layout.is_none()).map(|a| tools::paint(&w, a, 0));
    let body = art(&me).expect("玩家扮的人还没画");
    for (n, (layers, around)) in &w.magic {
        let (x, y, px) = magic::sheet(layers, *around, body.clone(), &art);
        std::fs::write(format!("{dir}/{n}.png"), tools::png(x, y, &px, 3)).unwrap();
    }
    agents::close_all(true);
}

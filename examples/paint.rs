//! 单独试道具组，要用到 claude：cargo run --example paint -- 目录 "画什么" "还画什么"
//! 写成“名字|要求”就是重画存档里的这个人或这样东西；写成“地图:名字|要求”就是画一张新地图。
use soapera::{agents, saves, stage::Core, tools, world::*};
use std::time::{Duration, Instant};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (dir, asks) = a.split_first().expect("写上存到哪个目录、画什么");
    let old = saves::sample();
    let mut w = World { palette: old.palette, art: old.art, things: old.things, ..Default::default() };
    for (n, _) in asks.iter().filter_map(|x| x.strip_prefix("地图:")?.split_once('|')) {
        w.things.insert(n.into(), Thing::default());
    }
    let core = Core::start(w, true, None).expect("起不来");
    let (t, mut seen) = (Instant::now(), core.w.lock().rev);
    for x in asks {
        match (x.strip_prefix("地图:"), x.split_once('|')) {
            (Some(m), _) => {
                let (n, d) = m.split_once('|').expect("地图要写成“地图:名字|要求”");
                core.paint("", &format!("画一张地图，名字叫“{n}”：{d}"))
            }
            (_, Some((n, d))) => core.paint(n, d),
            _ => core.paint("", x),
        }
    }
    while !core.q.lock().painted_all() && t.elapsed() < Duration::from_secs(200) {
        std::thread::sleep(Duration::from_millis(100));
        let rev = core.w.lock().rev;
        if rev != seen {
            seen = rev;
            println!("{:.1} 秒，交了一张", t.elapsed().as_secs_f32());
        }
    }
    let w = core.w.lock();
    for (n, x) in &w.art {
        let (pw, ph, px) = tools::paint(&w, x, 0);
        let k = if x.layout.is_some() { 2 } else { 8 };
        std::fs::write(format!("{dir}/{n}.png"), tools::png(pw, ph, &px, k)).unwrap();
    }
    std::fs::write(format!("{dir}/world.json"), serde_json::to_string(&*w).unwrap()).unwrap();
    agents::close_all(true);
}

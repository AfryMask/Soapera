//! 特效：特效组把几层东西叠起来，引擎照着一帧帧画。同一个时刻画出来永远一样，所以能先预览。
use crate::art::{C, Canvas};
use serde_json::Value;
use std::f32::consts::TAU;

/// 每层的种类，和这一种认得的项
const KINDS: &[(&str, &[&str])] = &[
    (
        "粒子",
        &[
            "at", "shape", "count", "burst", "life", "speed", "angle", "spread", "gravity", "drag", "radius", "orbit",
            "size",
        ],
    ),
    ("飞弹", &["size", "arc"]),
    ("图", &["of", "at", "arc", "spin", "aim"]),
    ("光晕", &["at", "size", "pulse", "alpha"]),
    ("描边", &["pulse", "alpha"]),
    ("染色", &["pulse", "alpha"]),
    ("圈", &["at", "size", "width", "flat"]),
    ("闪电", &["width"]),
    ("光柱", &["at", "size", "alpha"]),
    ("震", &[]),
    ("闪", &[]),
    ("音效", &["sound", "secs"]),
];
const PLACES: [&str; 6] = ["身上", "脚下", "头顶", "目标", "路上", "满场"];
const SHAPES: [&str; 6] = ["点", "圆", "星", "烟", "火", "线"];

/// 现成的几套颜色，从亮到暗，写个名字就行
const DYES: &[(&str, &[u32])] = &[
    ("火", &[0xfff2b0, 0xffb63e, 0xf0641e, 0x8a2414]),
    ("雷", &[0xffffff, 0xc8f0ff, 0x6aa8ff, 0x3a3fb8]),
    ("冰", &[0xffffff, 0xd4f6ff, 0x86d2f0, 0x3c78b4]),
    ("水", &[0xe0f8ff, 0x7cc8f0, 0x3684cc, 0x1e4a8c]),
    ("木", &[0xf0ffc0, 0xa8e060, 0x4ea83c, 0x1e5c32]),
    ("毒", &[0xe8ff9a, 0xa0d83c, 0x5a8c28, 0x4a2a6a]),
    ("金", &[0xfffbe0, 0xffe27a, 0xe8a830, 0x8c5414]),
    ("剑", &[0xffffff, 0xe4f4f4, 0xa8ccd4, 0x587c94]),
    ("血", &[0xff9a8a, 0xe03a34, 0x9c1a24, 0x4c0c18]),
    ("暗", &[0xd0a0f0, 0x8444b8, 0x482070, 0x1c0c30]),
    ("烟", &[0xe8e4dc, 0xb4aca4, 0x7c7470, 0x4a4446]),
    ("土", &[0xf0dcac, 0xc09a5c, 0x86602e, 0x4c3418]),
];
/// 招还在做，放招的人先聚着气
pub fn gather() -> &'static Value {
    static G: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    G.get_or_init(|| serde_json::json!([
        {"type": "圈", "at": "脚下", "secs": 0.9, "size": [18, 4], "width": 1.5, "colors": "金"},
        {"type": "粒子", "at": "脚下", "shape": "点", "secs": 0.9, "count": 16, "life": 0.8, "speed": 24, "angle": 90, "spread": 14, "radius": 12, "size": [1, 1], "colors": "金"},
        {"type": "光晕", "at": "身上", "size": 19, "pulse": 1.1, "alpha": 0.3, "colors": "金"},
    ]))
}
/// 交上来的先理一遍：写错的项去掉，漏了颜色补上，能放就放，别为小错返工
pub fn mend(layers: &Value) -> Result<Value, String> {
    let mut v = layers.as_array().cloned().unwrap_or_default();
    v.truncate(16);
    let dye = v.iter().find(|l| !colours(l).is_empty()).map_or("金".into(), |l| l["colors"].clone());
    v.retain_mut(|l| {
        let kind = l["type"].as_str().unwrap_or("").to_string();
        let Some((_, keys)) = KINDS.iter().find(|k| k.0 == kind) else { return false };
        let bare = !["震", "闪", "音效", "图"].contains(&kind.as_str()) && colours(l).is_empty();
        let Some(o) = l.as_object_mut() else { return false };
        o.retain(|k, x| {
            let fit = |ok: &[&str]| x.as_str().is_some_and(|x| ok.contains(&x));
            (["type", "from", "secs", "colors"].contains(&k.as_str()) || keys.contains(&k.as_str()))
                && (k != "at" || fit(&PLACES))
                && (k != "shape" || fit(&SHAPES))
        });
        if bare {
            o.insert("colors".into(), dye.clone());
        }
        true
    });
    if v.is_empty() {
        Err(format!(
            "layers 里一层能用的都没有。type 只有：{}",
            KINDS.iter().map(|k| k.0).collect::<Vec<_>>().join("、")
        ))
    } else {
        Ok(Value::Array(v))
    }
}
fn colours(l: &Value) -> Vec<C> {
    let split = |v: u32| [(v >> 16) as u8, (v >> 8) as u8, v as u8];
    if let Some(n) = l["colors"].as_str() {
        return DYES.iter().find(|d| d.0 == n).map_or(vec![], |d| d.1.iter().map(|v| split(*v)).collect());
    }
    l["colors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| u32::from_str_radix(c.as_str()?.strip_prefix('#')?, 16).ok())
        .map(split)
        .collect()
}
fn num(l: &Value, k: &str, d: f32) -> f32 {
    l[k].as_f64().map_or(d, |v| v as f32)
}
/// 写一个数就是前后一样，写两个就是从头到尾
fn pair(l: &Value, k: &str, d: (f32, f32)) -> (f32, f32) {
    match &l[k] {
        Value::Array(a) if !a.is_empty() => {
            let f = |i: usize| a.get(i).and_then(Value::as_f64).map(|v| v as f32);
            (f(0).unwrap_or(d.0), f(1).or(f(0)).unwrap_or(d.1))
        }
        v => v.as_f64().map_or(d, |v| (v as f32, v as f32)),
    }
}
fn rnd(a: u32, b: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B9) ^ b.wrapping_mul(0x85EB_CA6B) ^ 0x1234_5677;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    (x ^ (x >> 15)) as f32 / u32::MAX as f32
}
fn pick(c: &[C], u: f32) -> C {
    c[((u.clamp(0.0, 0.999)) * c.len() as f32) as usize]
}

/// 画特效要知道的：从谁身上、冲着谁，谁长什么样
pub struct Scene<'a> {
    /// 脚底正中
    pub from: (f32, f32),
    pub to: (f32, f32),
    pub tall: f32,
    pub to_tall: f32,
    /// 他的画：左上角、宽、一行行的像素（透明的 a 是 0）、翻没翻
    pub body: Option<(f32, f32, usize, &'a [u8], bool)>,
    pub art: &'a dyn Fn(&str) -> Option<(usize, usize, Vec<u8>)>,
    /// 他脸朝左
    pub left: bool,
    /// 脸朝上 -1，朝下 1，侧着 0
    pub up: i32,
    /// 整个画面多宽多高，左上角在地图的哪儿：下雨起雾用
    pub view: [f32; 4],
}
impl Scene<'_> {
    fn spot(&self, at: &str, u: f32, arc: f32) -> (f32, f32) {
        let me = (self.from.0, self.from.1 - self.tall * 0.5);
        let it = (self.to.0, self.to.1 - self.to_tall * 0.5);
        match at {
            "脚下" => self.from,
            "头顶" => (self.from.0, self.from.1 - self.tall - 3.0),
            "目标" => it,
            "路上" => (me.0 + (it.0 - me.0) * u, me.1 + (it.1 - me.1) * u - (u * (1.0 - u)) * 4.0 * arc),
            _ => me,
        }
    }
}
fn disc(c: &mut Canvas, x: f32, y: f32, r: f32, col: C, a: f32) {
    let n = r.ceil() as i32;
    for dy in -n..=n {
        for dx in -n..=n {
            if (dx * dx + dy * dy) as f32 <= r * r + 0.3 {
                c.blend(x.round() as i32 + dx, y.round() as i32 + dy, col, a);
            }
        }
    }
}
/// 一粒。size 是半径上下的点数
fn mote(c: &mut Canvas, shape: &str, x: f32, y: f32, s: f32, dir: (f32, f32), col: C, a: f32) {
    let (ix, iy) = (x.round() as i32, y.round() as i32);
    match shape {
        "圆" => disc(c, x, y, s, col, a),
        "烟" => disc(c, x, y, s, col, a * 0.45),
        "火" => {
            disc(c, x, y, s, col, a);
            for i in 1..=(s * 1.4) as i32 {
                c.blend(ix, iy - s as i32 - i, col, a * 0.7);
            }
        }
        "星" => {
            for d in -(s as i32)..=s as i32 {
                let f = a * (1.0 - d.abs() as f32 / (s + 1.0) * 0.6);
                c.blend(ix + d, iy, col, f);
                c.blend(ix, iy + d, col, f);
            }
        }
        "线" => {
            let n = (dir.0 * dir.0 + dir.1 * dir.1).sqrt().max(0.01);
            for i in 0..=(s * 2.0) as i32 {
                c.blend(
                    (x - dir.0 / n * i as f32).round() as i32,
                    (y - dir.1 / n * i as f32).round() as i32,
                    col,
                    a * (1.0 - i as f32 / (s * 2.0 + 1.0)),
                );
            }
        }
        _ => {
            let n = s.round().max(1.0) as i32;
            for dy in 0..n {
                for dx in 0..n {
                    c.blend(ix + dx - n / 2, iy + dy - n / 2, col, a);
                }
            }
        }
    }
}

/// 第 t 秒什么样。around 有值就是一直循环的，写的是一圈几秒
pub fn draw(layers: &Value, t: f32, around: Option<f32>, sc: &Scene, c: &mut Canvas) {
    for (li, l) in layers.as_array().into_iter().flatten().enumerate() {
        let li = li as u32;
        let kind = l["type"].as_str().unwrap_or("");
        let start = num(l, "from", 0.0);
        let span = num(l, "secs", around.unwrap_or(0.6)).max(0.05);
        let cols = colours(l);
        let at = l["at"].as_str().unwrap_or("身上");
        let arc = num(l, "arc", 0.0);
        // 粒子放出去以后还要飞一阵，单算
        if kind == "粒子" {
            let count = num(l, "count", 24.0).clamp(1.0, 220.0) as u32;
            let life = num(l, "life", 0.6).clamp(0.05, 6.0);
            let burst = l["burst"] == true;
            let (speed, spread, gravity, drag) =
                (num(l, "speed", 20.0), num(l, "spread", 360.0), num(l, "gravity", 0.0), num(l, "drag", 0.0).max(0.0));
            let (radius, orbit, size) = (num(l, "radius", 2.0), num(l, "orbit", 0.0), pair(l, "size", (1.0, 1.0)));
            // 不写角度就朝上；写了 360 度散开就无所谓朝哪儿
            let angle = num(l, "angle", 90.0);
            let shape = l["shape"].as_str().unwrap_or("点");
            for i in 0..count {
                let born = start + if burst { 0.0 } else { span * i as f32 / count as f32 };
                let mut age = t - born;
                let mut round = 0;
                if around.is_some() {
                    // 循环的：一直有新的接上来
                    let turn = span.max(life);
                    if age < 0.0 {
                        age += turn;
                    }
                    round = (age / turn) as u32;
                    age %= turn;
                }
                let mine = life * (0.7 + 0.6 * rnd(li * 977 + i, round * 7 + 1));
                if age < 0.0 || age > mine {
                    continue;
                }
                let id = li * 7919 + i + round * 131;
                let u = age / mine;
                let p = if at == "满场" {
                    // 钉在地图上，不跟着镜头跑
                    let [w, h, ox, oy] = sc.view;
                    ((rnd(id, 8) * w - ox).rem_euclid(w), (rnd(id, 9) * h - oy).rem_euclid(h))
                } else {
                    sc.spot(at, ((born - start) / span).clamp(0.0, 1.0), arc)
                };
                let th = (angle + (rnd(id, 2) - 0.5) * spread).to_radians();
                // 0 度是朝着目标那边，没有目标就是他脸朝的那边
                let (dx, dy) = (sc.to.0 - sc.from.0, sc.to.1 - sc.from.1);
                let far = dx.abs() + dy.abs() > 1.0;
                let up = if far { if dy.abs() > dx.abs() * 2.0 { dy.signum() as i32 } else { 0 } } else { sc.up };
                let back = if far { dx < 0.0 } else { sc.left };
                let th = match (at, up) {
                    ("满场", _) => th,
                    (_, 0) => {
                        if back {
                            std::f32::consts::PI - th
                        } else {
                            th
                        }
                    }
                    // 往前、往后喷的跟着转；写明往上、往下的还是往上、往下
                    (_, v) if angle.to_radians().cos().abs() > 0.5 => th - v as f32 * std::f32::consts::FRAC_PI_2,
                    _ => th,
                };
                let v = speed * (0.6 + 0.8 * rnd(id, 3));
                let go = if drag > 0.0 { (1.0 - (-drag * age).exp()) / drag } else { age };
                let (ra, rr) =
                    (rnd(id, 4) * TAU, radius * if orbit != 0.0 { 0.85 + 0.3 * rnd(id, 5) } else { rnd(id, 5).sqrt() });
                let ra = ra + orbit.to_radians() * age;
                let (vx, vy) = (th.cos() * v, -th.sin() * v);
                let flat = if at == "脚下" { 0.45 } else { 1.0 };
                let x = p.0 + ra.cos() * rr + vx * go;
                let y = p.1 + ra.sin() * rr * flat + vy * go + 0.5 * gravity * age * age;
                let s = size.0 + (size.1 - size.0) * u;
                mote(c, shape, x, y, s, (vx, vy + gravity * age), pick(&cols, u), 1.0 - u * u * 0.8);
            }
            continue;
        }
        let mut a = t - start;
        if around.is_some() && a >= 0.0 {
            a %= span;
        }
        if a < 0.0 || a > span {
            continue;
        }
        let u = a / span;
        // 一呼一吸
        let beat = num(l, "pulse", 0.0);
        let breath = if beat > 0.0 { 0.7 + 0.3 * (t * TAU * beat).sin() } else { 1.0 };
        // 不循环的，头尾淡一淡
        let fade = if around.is_some() { 1.0 } else { (u * 8.0).min((1.0 - u) * 4.0).clamp(0.0, 1.0) };
        match kind {
            "飞弹" => {
                let r = pair(l, "size", (4.0, 4.0));
                let r = (r.0 + (r.1 - r.0) * u) * (0.9 + 0.15 * (t * 40.0).sin());
                let (x, y) = sc.spot("路上", u, arc);
                for (i, col) in cols.iter().enumerate().rev() {
                    // 头一个颜色是芯子，往外一圈圈
                    disc(
                        c,
                        x,
                        y,
                        r * (i + 1) as f32 / cols.len() as f32,
                        *col,
                        if i + 1 == cols.len() && cols.len() > 1 { 0.6 } else { 1.0 },
                    );
                }
            }
            "图" => {
                let Some((w, h, px)) = l["of"].as_str().and_then(|n| (sc.art)(n)) else { continue };
                let (x, y) = sc.spot(at, u, arc);
                let next = sc.spot(at, u + 0.02, arc);
                let aim = if l["aim"] == true { (next.1 - y).atan2(next.0 - x) } else { 0.0 };
                let (sn, cs) = (aim + num(l, "spin", 0.0).to_radians() * a).sin_cos();
                let n = (w.max(h) as f32 * 0.75) as i32;
                for dy in -n..=n {
                    for dx in -n..=n {
                        let (fx, fy) = (
                            dx as f32 * cs + dy as f32 * sn + w as f32 / 2.0,
                            -dx as f32 * sn + dy as f32 * cs + h as f32 / 2.0,
                        );
                        if fx >= 0.0 && fy >= 0.0 && (fx as usize) < w && (fy as usize) < h {
                            let i = (fy as usize * w + fx as usize) * 4;
                            if px[i + 3] > 0 {
                                c.blend(
                                    x.round() as i32 + dx,
                                    y.round() as i32 + dy,
                                    [px[i], px[i + 1], px[i + 2]],
                                    1.0,
                                );
                            }
                        }
                    }
                }
            }
            "光晕" => {
                let (x, y) = sc.spot(at, u, arc);
                let r = pair(l, "size", (16.0, 16.0));
                let r = ((r.0 + (r.1 - r.0) * u) * (0.85 + 0.15 * breath)).max(1.0);
                let n = r.ceil() as i32;
                let top = num(l, "alpha", 0.45) * breath * fade;
                for dy in -n..=n {
                    for dx in -n..=n {
                        let d = ((dx * dx + dy * dy) as f32).sqrt() / r;
                        if d < 1.0 {
                            // 分几档暗下去，像素味
                            let k = ((1.0 - d) * 5.0).ceil() / 5.0;
                            c.blend(x.round() as i32 + dx, y.round() as i32 + dy, pick(&cols, d), top * k);
                        }
                    }
                }
            }
            "描边" | "染色" => {
                let Some((bx, by, w, px, flip)) = sc.body else { continue };
                let (w, h) = (w as i32, (px.len() / 4 / w) as i32);
                let on = |x: i32, y: i32| {
                    x >= 0
                        && y >= 0
                        && x < w
                        && y < h
                        && px[((y * w + if flip { w - 1 - x } else { x }) * 4 + 3) as usize] > 0
                };
                let top = num(l, "alpha", if kind == "描边" { 0.9 } else { 0.4 }) * breath * fade;
                let far = cols.len() as i32;
                for y in -far..h + far {
                    for x in -far..w + far {
                        let (px, py) = (bx.round() as i32 + x, by.round() as i32 + y);
                        if on(x, y) {
                            if kind == "染色" {
                                c.blend(px, py, pick(&cols, (t * 0.8 + y as f32 / h as f32).fract()), top);
                            }
                        } else if kind == "描边" {
                            // 几个颜色就描几圈，越外越淡
                            if let Some(d) = (1..=far)
                                .find(|d| (-d..=*d).any(|k| on(x + k, y + d - k.abs()) || on(x + k, y - d + k.abs())))
                            {
                                c.blend(px, py, cols[d as usize - 1], top * (1.0 - (d - 1) as f32 / far as f32 * 0.7));
                            }
                        }
                    }
                }
            }
            "圈" => {
                let (x, y) = sc.spot(at, u, arc);
                let r = pair(l, "size", (2.0, 24.0));
                let r = r.0 + (r.1 - r.0) * (1.0 - (1.0 - u) * (1.0 - u));
                let wide = num(l, "width", 2.0);
                let flat = if l["flat"] == true || (l["flat"].is_null() && at == "脚下") { 0.45 } else { 1.0 };
                let n = (r + wide).ceil() as i32;
                for dy in -n..=n {
                    for dx in -n..=n {
                        let d = ((dx as f32).powi(2) + (dy as f32 / flat).powi(2)).sqrt();
                        if (d - r).abs() < wide * 0.5 + 0.25 {
                            c.blend(
                                x.round() as i32 + dx,
                                y.round() as i32 + dy,
                                pick(&cols, u),
                                if around.is_some() { 0.9 } else { 1.0 - u * 0.8 },
                            );
                        }
                    }
                }
            }
            "闪电" => {
                let (p, q) = (sc.spot("身上", 0.0, 0.0), sc.spot("目标", 0.0, 0.0));
                let step = (t * 18.0) as u32;
                let far = ((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).sqrt().max(1.0);
                let n = (far / 7.0).ceil().max(2.0) as u32;
                let side = (-(q.1 - p.1) / far, (q.0 - p.0) / far);
                for (b, col) in cols.iter().enumerate().rev() {
                    let mut last = p;
                    for i in 1..=n {
                        let f = i as f32 / n as f32;
                        let k = if i == n { 0.0 } else { (rnd(step * 31 + i, li + 9) - 0.5) * 13.0 };
                        let at = (p.0 + (q.0 - p.0) * f + side.0 * k, p.1 + (q.1 - p.1) * f + side.1 * k);
                        let m = (at.0 - last.0).abs().max((at.1 - last.1).abs()).ceil().max(1.0) as i32;
                        for j in 0..=m {
                            let g = j as f32 / m as f32;
                            disc(
                                c,
                                last.0 + (at.0 - last.0) * g,
                                last.1 + (at.1 - last.1) * g,
                                b as f32 * 0.8 + num(l, "width", 1.0) * 0.4,
                                *col,
                                if b == 0 { 1.0 } else { 0.4 } * fade,
                            );
                        }
                        last = at;
                    }
                }
            }
            "光柱" => {
                let (x, y) = sc.spot(if at == "身上" { "脚下" } else { at }, u, arc);
                let r = pair(l, "size", (6.0, 10.0));
                let r = r.0 + (r.1 - r.0) * u;
                for dx in -(r as i32)..=r as i32 {
                    let d = dx.abs() as f32 / r.max(1.0);
                    for yy in 0..=(y as i32 + if at == "目标" { (sc.to_tall * 0.5) as i32 } else { 0 }) {
                        c.blend(
                            x.round() as i32 + dx,
                            yy,
                            pick(&cols, d),
                            num(l, "alpha", 0.6)
                                * (1.0 - d * 0.7)
                                * fade
                                * (0.85 + 0.15 * rnd(yy as u32 / 3, (t * 14.0) as u32)),
                        );
                    }
                }
            }
            _ => {}
        }
    }
}
/// 从头到尾要几秒
pub fn length(layers: &Value) -> f32 {
    layers
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| {
            num(l, "from", 0.0)
                + num(l, "secs", 0.6)
                + if l["type"] == "粒子" { num(l, "life", 0.6) * 1.3 } else { 0.0 }
        })
        .fold(0.2, f32::max)
}
/// 什么时候打中：震的那一下；没有就看飞弹什么时候到，再没有就看闪和响
pub fn lands(layers: &Value) -> f32 {
    let of = |k: &'static str| layers.as_array().into_iter().flatten().filter(move |l| l["type"] == k);
    let from = |l: &Value| num(l, "from", 0.0);
    let first = |k| of(k).map(from).reduce(f32::min);
    first("震")
        .or(of("飞弹").map(|l| from(l) + num(l, "secs", 0.6)).reduce(f32::max))
        .or(first("闪"))
        .or(first("音效"))
        .unwrap_or(length(layers) * 0.35)
        .min(length(layers))
}
/// 到了点要响、要震、要闪的
pub fn beats(layers: &Value, was: f32, now: f32) -> Vec<&Value> {
    layers
        .as_array()
        .into_iter()
        .flatten()
        .filter(|l| ["震", "闪", "音效"].contains(&l["type"].as_str().unwrap_or("")))
        .filter(|l| (was..now).contains(&num(l, "from", 0.0)))
        .collect()
}
/// 给特效组自己看的：八个时刻排成一张
pub fn sheet(
    layers: &Value,
    around: Option<f32>,
    body: (usize, usize, Vec<u8>),
    art: &dyn Fn(&str) -> Option<(usize, usize, Vec<u8>)>,
) -> (usize, usize, Vec<u8>) {
    let (w, h) = (112, 72);
    let long = around.unwrap_or_else(|| length(layers));
    let mut out = Canvas::new(w * 4 + 3, h * 2 + 1);
    for i in 0..8 {
        let mut c = Canvas::new(w, h);
        c.rect(0, 0, w, h, [58, 62, 70]);
        c.rect(0, 44, w, h - 44, [84, 78, 72]);
        let (from, to) = ((24.0, 60.0), (88.0, 60.0));
        for (x, flip) in [(from.0, false), (to.0, true)] {
            let s = crate::art::Sprite { w: body.0 as i32, h: body.1 as i32, px: body.2.clone() };
            c.stand(&s, x as i32, 60, flip);
        }
        let tall = body.1 as f32;
        let sc = Scene {
            from,
            to,
            tall,
            to_tall: tall,
            body: Some((from.0 - body.0 as f32 / 2.0, from.1 - tall, body.0, &body.2, false)),
            art,
            left: false,
            up: 0,
            view: [w as f32, h as f32, 0.0, 0.0],
        };
        draw(layers, long * (i as f32 + 0.35) / 8.0, around, &sc, &mut c);
        out.blit(&crate::art::Sprite { w, h, px: c.px }, i % 4 * (w + 1), i / 4 * (h + 1), false);
    }
    (out.w as usize, out.h as usize, out.px)
}

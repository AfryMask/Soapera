//! 把平着画的地图立起来：墙往上竖，台子垫高，沟往下沉，树和柱子单独站着。
//! 画的人不用管这些：图上往上一行，本来就既可能是“更远”，也可能是“更高”，这里只是把两样分开。
//! 正对着看还是原来那张图，镜头一斜才看得出高低。
use super::draw::colour;
use crate::world::*;

/// 台子高出地面、沟低下去几个点，跟 `rims` 画的那道边一样宽
const STEP: f32 = 6.0;
/// 墙顶底下没有墙面的，只垫这么高，免得挡住屋里
const LOW: f32 = 5.0;

/// 竖着的一溜：图上从 top 行到 foot 行，两头各多高
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip {
    pub top: f32,
    pub foot: f32,
    pub high: [f32; 2],
}
impl Strip {
    /// 立着的面
    pub fn sheer(&self) -> bool {
        self.high[0] != self.high[1]
    }
}
/// 单独站着的一件：树、柱子、房子。x 是左边，base 是脚底在图上哪一行
pub struct Card {
    pub x: f32,
    pub base: f32,
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}
/// 会发光的一处
pub struct Lamp {
    pub x: f32,
    pub base: f32,
    pub up: f32,
    pub color: [u8; 3],
}
pub struct Relief {
    /// 几个点宽、几个点高
    pub size: (usize, usize),
    /// 一列一列的，从上往下
    pub cols: Vec<Vec<Strip>>,
    /// 去掉单独站着的那些以后，地图的画
    pub px: Vec<u8>,
    /// 自己发光的地方：岩浆、火。没有就空着
    pub glow: Vec<u8>,
    pub cards: Vec<Card>,
    pub lamps: Vec<Lamp>,
    /// 顶上一行是天，画面外头接着往上铺
    pub sky: bool,
    /// 整张图有多亮，0 到 1
    pub light: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Flat,
    /// 立着的面
    Face,
    /// 垫在高处的顶
    Top,
    High,
    Deep,
}
fn has(name: &str, v: &[&str]) -> bool {
    v.iter().any(|c| name.contains(c))
}
const ROOF: [&str; 7] = ["顶", "檐", "脊", "垛", "城头", "竹林", "密林"];
const FACE: [&str; 6] = ["墙", "壁", "崖", "窗", "匾", "瀑"];
const SKY: [&str; 9] = ["天", "霞", "月", "星", "云", "远", "峰", "夜空", "山影"];
const FIRE: [&str; 6] = ["岩浆", "熔岩", "火", "灯", "焰", "烛"];
/// 挡路，但是平的
const FLAT: [&str; 9] = ["坑", "池", "潭", "湖", "阵", "水", "河", "毯", "渊"];

fn kinds(l: &Layout, thing: &dyn Fn(char) -> bool) -> Vec<Vec<Kind>> {
    let cells: Vec<Vec<char>> = l.rows.iter().map(|r| r.chars().collect()).collect();
    let (h, w) = (cells.len(), cells[0].len());
    let mut out = vec![vec![Kind::Flat; w]; h];
    for y in 0..h {
        for x in 0..w {
            let c = cells[y][x];
            let t = &l.tiles[&c.to_string()];
            let back = t.solid && t.edge.is_empty() && has(&t.name, &SKY) && (y == 0 || out[y - 1][x] == Kind::Face);
            out[y][x] = if thing(c) {
                Kind::Flat
            } else if t.edge.ends_with('墙') || back {
                Kind::Face
            } else if t.edge == "高" {
                Kind::High
            } else if t.edge == "沉" {
                Kind::Deep
            } else if has(&t.name, &ROOF)
                && !has(&t.name, &["台", "坡"])
                && (t.solid || has(&t.name, &["城", "墙", "垛"]))
            {
                Kind::Top
            } else if t.solid && has(&t.name, &FACE) {
                Kind::Face
            } else {
                Kind::Flat
            };
        }
        // 墙面中间留的门洞、云梯，跟着墙走
        let mut x = 0;
        while x < w {
            let n = (x..w).take_while(|&i| out[y][i] != Kind::Face).count();
            let walled = y > 0 && x > 0 && x + n < w && (1..=12).contains(&n);
            if walled && (x..x + n).all(|i| matches!(out[y - 1][i], Kind::Face | Kind::Top)) {
                out[y][x..x + n].fill(Kind::Face);
            }
            x += n.max(1);
        }
    }
    out
}
/// 一列从下往上数：碰上墙面就升一格，上头挡路的跟着垫高，碰上平地回到地面
fn column(l: &Layout, kinds: &[Vec<Kind>], x: usize, thing: &dyn Fn(char) -> bool) -> Vec<Strip> {
    let (mut v, mut now) = (vec![], 0.0f32);
    let mut add = |top: f32, foot: f32, high: [f32; 2]| v.push(Strip { top, foot, high });
    for y in (0..kinds.len()).rev() {
        let (top, foot) = (y as f32 * 16.0, y as f32 * 16.0 + 16.0);
        let same = |d: i32| kinds.get((y as i32 + d) as usize).is_none_or(|r| r[x] == kinds[y][x]);
        let (c, t) = l.tile([x as i32, y as i32]).unwrap();
        match kinds[y][x] {
            Kind::Face => {
                add(top, foot, [now + 16.0, now]);
                now += 16.0;
            }
            Kind::Top => {
                now = now.max(LOW);
                add(top, foot, [now; 2]);
            }
            Kind::Flat if now > LOW && t.solid && !thing(c) && !has(&t.name, &FLAT) => add(top, foot, [now; 2]),
            Kind::High => {
                now = 0.0;
                if !same(1) {
                    add(foot - STEP, foot, [STEP, 0.0]);
                    add(top, foot - STEP, [STEP; 2]);
                } else {
                    add(top, foot, [STEP; 2]);
                }
            }
            Kind::Deep => {
                now = 0.0;
                if !same(-1) {
                    add(top + STEP, foot, [-STEP; 2]);
                    add(top, top + STEP, [0.0, -STEP]);
                } else {
                    add(top, foot, [-STEP; 2]);
                }
            }
            Kind::Flat => {
                now = 0.0;
                add(top, foot, [0.0; 2]);
            }
        }
    }
    v.reverse();
    v
}

impl Relief {
    pub fn new(w: &World, art: &Art) -> Option<Relief> {
        let l = art.layout.as_ref().filter(|l| !l.rows.is_empty())?;
        let get =
            |c: char| art.palette.get(&c.to_string()).or_else(|| w.palette.get(&c.to_string())).and_then(|s| colour(s));
        // 挡路又透着底的图块，是站在地上的东西
        let loose: Vec<char> = l
            .tiles
            .iter()
            .filter(|(_, t)| t.solid && t.edge.is_empty())
            .filter(|(_, t)| t.px.iter().flat_map(|r| r.chars()).filter(|c| get(*c).is_none()).count() > 16)
            .filter_map(|(k, _)| k.chars().next())
            .collect();
        let thing = |c: char| loose.contains(&c);
        let kinds = kinds(l, &thing);
        let (cols, rows) = (kinds[0].len(), kinds.len());
        let strips: Vec<Vec<Strip>> = (0..cols).map(|x| column(l, &kinds, x, &thing)).collect();
        let mut bare = l.clone();
        for c in &loose {
            let ground = bare.tiles[&l.ground].px.clone();
            bare.tiles.get_mut(&c.to_string()).unwrap().px = ground;
        }
        let draw = |sheets: &[&[String]]| {
            let h: usize = sheets.iter().map(|s| s.len()).sum();
            let w = sheets.iter().flat_map(|s| s.iter()).map(|r| r.chars().count()).max().unwrap_or(0);
            let mut px = vec![0u8; w * h * 4];
            for (y, r) in sheets.iter().flat_map(|s| s.iter()).enumerate() {
                for (x, c) in r.chars().enumerate() {
                    if let Some(c) = get(c) {
                        px[(y * w + x) * 4..][..4].copy_from_slice(&c);
                    }
                }
            }
            (w, h, px)
        };
        let mut cards = vec![];
        let mut lamps: Vec<Lamp> = vec![];
        // 上下两块不一样的图块拼成一件，最多三块
        for x in 0..cols {
            let at = |y: usize| l.tile([x as i32, y as i32]).map(|t| t.0).filter(|c| thing(*c));
            let mut y = 0;
            while y < rows {
                let Some(first) = at(y) else {
                    y += 1;
                    continue;
                };
                let mut run = vec![first];
                while let Some(c) = at(y + run.len()).filter(|c| run.len() < 3 && !run.contains(c)) {
                    run.push(c);
                }
                let sheets: Vec<&[String]> = run.iter().map(|c| l.tiles[&c.to_string()].px.as_slice()).collect();
                let (w, h, px) = draw(&sheets);
                y += run.len();
                cards.push(Card { x: x as f32 * 16.0, base: y as f32 * 16.0, w, h, px });
            }
        }
        for (k, b) in &l.big {
            let bright = has(k, &FIRE) && !b.px.is_empty();
            // 平铺在地上的、画在墙上的，还留在地图里
            let stands = |a: &[i32; 2]| {
                let foot = a[1] + b.size[1] - 1;
                let on = |x: i32| kinds.get(foot as usize).and_then(|r| r.get(x as usize)).copied();
                b.solid && !has(k, &FLAT) && (a[0]..a[0] + b.size[0]).all(|x| on(x).is_none_or(|k| k != Kind::Face))
            };
            for a in &b.at {
                let (x, base) = (a[0] as f32 * 16.0, (a[1] + b.size[1]) as f32 * 16.0);
                let (w, h, px) = draw(&[&b.px]);
                if bright && let Some((mid, color)) = shine(&px, w) {
                    lamps.push(Lamp { x: x + mid.0, base: base + 2.0, up: h as f32 - mid.1, color });
                }
                if stands(a) && w > 0 {
                    cards.push(Card { x, base, w, h, px });
                }
            }
            bare.big.get_mut(k).unwrap().at.retain(|a| !stands(a));
        }
        let (pw, ph, px) = super::paint(w, &Art { layout: Some(bare), ..art.clone() }, 0);
        // 自己发光的图块：只有亮的、暖的那些点算
        let mut glow = vec![];
        for y in 0..rows {
            for x in 0..cols {
                let t = l.tile([x as i32, y as i32]).unwrap().1;
                if !has(&t.name, &FIRE) || has(&t.name, &["灭", "熄"]) {
                    continue;
                }
                glow.resize(pw * ph * 4, 0);
                for i in (0..256).map(|i| ((y * 16 + i / 16) * pw + x * 16 + i % 16) * 4) {
                    if hot(&px[i..]) {
                        glow[i..i + 4].copy_from_slice(&px[i..i + 4]);
                    }
                }
            }
        }
        // 成片的岩浆，每隔几格放一盏灯
        let every = (((cols * rows) as f32 / 40.0).sqrt().ceil() as usize).max(3);
        for y in (0..rows).step_by(every).filter(|_| !glow.is_empty()) {
            for x in (0..cols).step_by(every) {
                let mut sum = ([0u32; 3], (0, 0), 0);
                for py in y * 16..((y + every) * 16).min(ph) {
                    for px in x * 16..((x + every) * 16).min(pw) {
                        let c = &glow[(py * pw + px) * 4..][..4];
                        if c[3] > 0 {
                            (0..3).for_each(|i| sum.0[i] += c[i] as u32);
                            sum.1 = (sum.1.0 + px, sum.1.1 + py);
                            sum.2 += 1;
                        }
                    }
                }
                if sum.2 > 60 {
                    lamps.push(Lamp {
                        x: sum.1.0 as f32 / sum.2 as f32,
                        base: sum.1.1 as f32 / sum.2 as f32,
                        up: 14.0,
                        color: sum.0.map(|v| (v / sum.2 as u32) as u8),
                    });
                }
            }
        }
        lamps.truncate(24);
        let sum: u64 = px.as_chunks::<4>().0.iter().map(|c| c[..3].iter().map(|v| *v as u64).sum::<u64>()).sum();
        Some(Relief {
            size: (pw, ph),
            cols: strips,
            light: sum as f32 / (pw * ph * 3) as f32 / 255.0,
            px,
            glow,
            cards,
            lamps,
            sky: (0..cols).filter(|x| kinds[0][*x] == Kind::Face).count() * 2 > cols,
        })
    }
    /// 最上头那一行垫了多高；是天就不算
    pub fn brow(&self) -> f32 {
        if self.sky { 0.0 } else { self.cols.iter().map(|c| c[0].high[0]).fold(0.0, f32::max) }
    }
    /// 图上这一点，地面有多高
    pub fn lift(&self, x: f32, y: f32) -> f32 {
        let Some(c) = self.cols.get((x / 16.0).floor().clamp(0.0, self.cols.len() as f32 - 1.0) as usize) else {
            return 0.0;
        };
        let y = y.clamp(0.0, self.size.1 as f32 - 0.01);
        c.iter().find(|s| y < s.foot).map_or(0.0, |s| {
            let u = ((y - s.top) / (s.foot - s.top)).clamp(0.0, 1.0);
            s.high[0] + (s.high[1] - s.high[0]) * u
        })
    }
}
/// 亮的、偏暖的点
fn hot(c: &[u8]) -> bool {
    c[3] > 0 && c[0] > 190 && c[0] as i32 > c[2] as i32 + 60
}
/// 一件东西上发亮的那些点：中心在哪儿，什么颜色
fn shine(px: &[u8], w: usize) -> Option<((f32, f32), [u8; 3])> {
    let on: Vec<usize> = (0..px.len() / 4).filter(|i| hot(&px[i * 4..])).collect();
    let n = on.len();
    (n > 3).then(|| {
        let mid = |f: &dyn Fn(usize) -> usize| on.iter().map(|i| f(*i)).sum::<usize>() as f32 / n as f32;
        (
            (mid(&|i| i % w), mid(&|i| i / w)),
            [0, 1, 2].map(|k| (on.iter().map(|i| px[i * 4 + k] as usize).sum::<usize>() / n) as u8),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(rows: &[&str], tiles: &[(&str, &str, bool, &str, &str)]) -> (World, Art) {
        let tile = |name: &str, solid, edge: &str, c: &str| Tile {
            name: name.into(),
            solid,
            px: vec![c.repeat(16); 16],
            edge: edge.into(),
            ..Default::default()
        };
        let l = Layout {
            tiles: tiles.iter().map(|t| (t.0.to_string(), tile(t.1, t.2, t.3, t.4))).collect(),
            ground: ".".into(),
            rows: rows.iter().map(|r| r.to_string()).collect(),
            ..Default::default()
        };
        let art = Art {
            palette: [("a", "#808080"), ("b", "#ffc040")].map(|(k, v)| (k.into(), v.into())).into(),
            layout: Some(l),
            ..Default::default()
        };
        (World::default(), art)
    }
    const TILES: [(&str, &str, bool, &str, &str); 7] = [
        (".", "地", false, "", "a"),
        ("T", "墙顶", true, "", "a"),
        ("W", "墙面", true, "墙", "a"),
        ("w", "沟", false, "沉", "a"),
        ("h", "台子", false, "高", "a"),
        ("t", "柱子", true, "", "."),
        ("f", "岩浆", true, "", "b"),
    ];

    #[test]
    fn walls_stand_and_floors_stay() {
        let (w, a) = world(&["TTTTT", "WWWWW", "WW.WW", ".....", ".....", "TTTTT"], &TILES);
        let r = Relief::new(&w, &a).unwrap();
        // 墙有两格高，墙顶垫在上头；门洞跟着墙走
        assert_eq!(r.lift(8.0, 4.0), 32.0);
        assert_eq!(r.lift(8.0, 32.0), 16.0);
        assert_eq!(r.lift(40.0, 32.0), 16.0);
        assert_eq!(r.lift(8.0, 50.0), 0.0);
        // 南墙没有墙面，不许挡住屋里
        assert_eq!(r.lift(8.0, 90.0), LOW);
        // 每一列从头到尾接得上，不漏不叠
        for c in &r.cols {
            assert_eq!((c[0].top, c.last().unwrap().foot), (0.0, 96.0));
            assert!(c.windows(2).all(|p| p[0].foot == p[1].top), "{c:?}");
        }
    }
    #[test]
    fn ditches_sink_and_stages_rise() {
        let (w, a) = world(&["...", "wh.", "wh.", "..."], &TILES);
        let r = Relief::new(&w, &a).unwrap();
        assert_eq!((r.lift(8.0, 40.0), r.lift(24.0, 20.0)), (-STEP, STEP));
        // 沟壁在北边，台子的正面在南边
        assert!(r.cols[0][1].sheer() && !r.cols[0].last().unwrap().sheer());
        assert!(r.cols[1].iter().any(|s| s.sheer() && s.foot == 48.0));
    }
    #[test]
    fn see_through_things_stand_alone_and_lava_glows() {
        let (w, mut a) = world(&["....", ".t..", "..ff", "..ff"], &TILES);
        let r = Relief::new(&w, &a).unwrap();
        assert_eq!((r.cards.len(), r.cards[0].base), (1, 32.0));
        assert!(!r.glow.is_empty() && !r.lamps.is_empty());
        // 平铺的大件留在地上，挡路的单独站着
        let big =
            |solid| Big { size: [1, 1], at: vec![[0, 0]], solid, px: vec!["a".repeat(16); 16], ..Default::default() };
        a.layout.as_mut().unwrap().big = [("弹坑".into(), big(false)), ("老树".into(), big(true))].into();
        assert_eq!(Relief::new(&w, &a).unwrap().cards.len(), 2);
    }
}

//! 引擎自带的画：导演小人、台子、幕布。每出戏都一样。
pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>,
}
pub type C = [u8; 3];
pub struct Sprite {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>,
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Self {
        Canvas { w, h, px: vec![0; (w * h * 4) as usize] }
    }
    pub fn dot(&mut self, x: i32, y: i32, c: C) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            let i = ((y * self.w + x) * 4) as usize;
            self.px[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    /// 半透明地叠上去；底下本来是空的也行
    pub fn blend(&mut self, x: i32, y: i32, c: C, a: f32) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            let i = ((y * self.w + x) * 4) as usize;
            let (a, b) = (a.clamp(0.0, 1.0), self.px[i + 3] as f32 / 255.0);
            let o = a + b * (1.0 - a);
            if o > 0.0 {
                for k in 0..3 {
                    self.px[i + k] = ((c[k] as f32 * a + self.px[i + k] as f32 * b * (1.0 - a)) / o) as u8;
                }
                self.px[i + 3] = (o * 255.0) as u8;
            }
        }
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: C) {
        for yy in y.max(0)..(y + h).min(self.h) {
            for xx in x.max(0)..(x + w).min(self.w) {
                self.dot(xx, yy, c);
            }
        }
    }
    /// 底边中点落在 x、y
    pub fn stand(&mut self, s: &Sprite, x: i32, y: i32, flip: bool) {
        self.blit(s, x - s.w / 2, y - s.h, flip);
    }
    pub fn blit(&mut self, s: &Sprite, x: i32, y: i32, flip: bool) {
        for yy in 0..s.h {
            if y + yy < 0 || y + yy >= self.h {
                continue;
            }
            for xx in 0..s.w {
                let sx = if flip { s.w - 1 - xx } else { xx };
                let i = ((yy * s.w + sx) * 4) as usize;
                if s.px[i + 3] > 0 {
                    self.dot(x + xx, y + yy, [s.px[i], s.px[i + 1], s.px[i + 2]]);
                }
            }
        }
    }
    /// 脚下的影子：隔一个点画一个
    pub fn shadow(&mut self, x: i32, y: i32, r: i32) {
        for yy in -2..=2i32 {
            for xx in -r..=r {
                if xx * xx * 4 + yy * yy * r * r <= r * r * 4 && (x + xx + y + yy) % 2 == 0 {
                    self.dot(x + xx, y + yy, [16, 10, 14]);
                }
            }
        }
    }
    /// 罩一层半透明的颜色，底下的戏变暗、闪一下都靠它
    pub fn veil(&mut self, c: C, a: f32) {
        let v = [c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0) as u8];
        for p in self.px.as_chunks_mut::<4>().0 {
            p.copy_from_slice(&v);
        }
    }
}

const PAL: &[(char, C)] = &[
    ('k', [30, 18, 26]),
    ('r', [186, 58, 52]),
    ('R', [130, 34, 42]),
    ('o', [224, 104, 80]),
    ('s', [240, 196, 152]),
    ('d', [206, 146, 108]),
    ('h', [74, 46, 40]),
    ('H', [112, 74, 56]),
    ('g', [44, 40, 58]),
    ('w', [214, 238, 242]),
    ('y', [236, 188, 92]),
    ('Y', [186, 130, 56]),
    ('c', [66, 84, 122]),
    ('C', [44, 54, 84]),
    ('l', [98, 122, 162]),
    ('p', [92, 72, 60]),
    ('P', [66, 50, 46]),
    ('b', [58, 34, 30]),
    ('W', [246, 236, 214]),
    ('v', [206, 190, 160]),
];
fn sprite(rows: &[&str]) -> Sprite {
    dyed(rows, &[[0; 3]; 3])
}
/// 1、2、3 是另给的三种颜色
fn dyed(rows: &[&str], dye: &[C; 3]) -> Sprite {
    let w = rows[0].len();
    let mut px = vec![];
    for r in rows {
        assert_eq!(r.len(), w, "{r}");
        for c in r.chars() {
            let own = c.to_digit(10).map(|n| dye[n as usize - 1]);
            match own.or(PAL.iter().find(|p| p.0 == c).map(|p| p.1)) {
                Some(c) => px.extend([c[0], c[1], c[2], 255]),
                None => px.extend([0; 4]),
            }
        }
    }
    Sprite { w: w as i32, h: rows.len() as i32, px }
}
const HEAD: [&str; 12] = [
    "......kkkk......",
    "....kkrrrrkkk...",
    "...krrooorrrrk..",
    "..kroorrrrrrrRk.",
    "..krrrrrrrrRRRk.",
    "...kRRRRRRRRkk..",
    "...khhssssshk...",
    "...kgggsgggsk...",
    "..ksgwgggwgsdk..",
    "...kgggsgggdk...",
    "...ksshhhsddk...",
    "....kddddddk....",
];
const BODY: [&str; 7] = [
    "...kyyyyyyYYk...",
    "..kccyyYYyccCk..",
    ".kccckyYkccccCk.",
    ".kclccyYccccCCk.",
    ".kcckccccccCkCk.",
    ".kcckcccccCCkCk.",
    ".kssklcccCCCkdk.",
];
const LEGS: [[&str; 5]; 3] = [
    ["..kkCcccCCCCk...", "...kppppPPPk....", "...kppkkPPPk....", "...kppk.kPPk....", "..kbbbk.kbbbk..."],
    ["..kkCcccCCCCk...", "...kppppPPPk....", "..kppkkkPPPk....", "..kppk..kPPk....", ".kbbk...kbbbk..."],
    ["..kkCcccCCCCk...", "...kppppPPPk....", "...kppkkkPPPk...", "...kppk..kPPk...", "..kbbbk...kbbk.."],
];
/// 剧组的小矮人，站在导演旁边：叫什么，帽子的亮、中、暗
pub const CREW: [(&str, [C; 3]); 4] = [
    ("编剧", [[150, 206, 120], [84, 148, 84], [48, 96, 66]]),
    ("道具", [[250, 186, 104], [216, 124, 52], [150, 72, 38]]),
    ("配音", [[140, 196, 244], [72, 128, 200], [44, 78, 142]]),
    ("特效", [[206, 154, 244], [142, 84, 192], [88, 48, 134]]),
];
/// 头一个站几格远：导演捧着书也碰不着
pub const DWARF: i32 = 43;
const GNOME: [&str; 13] = [
    "....kk....",
    "...k1kk...",
    "...k12k...",
    "..k1223k..",
    ".k112233k.",
    ".k233333k.",
    ".ksgssgdk.",
    ".kWsddsvk.",
    "..kWWWvk..",
    ".k1kWvk3k.",
    ".k22kk23k.",
    ".ks2223dk.",
    "..kbkkbk..",
];
/// 脚下的影子、东西上的闪光、气泡的小尖、火花
pub fn bits() -> Vec<(&'static str, Sprite)> {
    let mut shadow = Canvas::new(14, 5);
    shadow.shadow(7, 2, 6);
    let glint = |r: i32| {
        let mut c = Canvas::new(5, 5);
        for d in -r..=r {
            c.dot(2 + d, 2, [255, 244, 190]);
            c.dot(2, 2 + d, [255, 244, 190]);
        }
        c
    };
    let mut tail = Canvas::new(9, 4);
    for (y, r) in [2, 1, 0].into_iter().enumerate() {
        for d in -r - 1..=r + 1i32 {
            tail.dot(4 + d, y as i32, if d.abs() > r { [24, 16, 20] } else { [248, 238, 214] });
        }
    }
    tail.dot(4, 3, [24, 16, 20]);
    let mut enter = Canvas::new(9, 7);
    let ink = [24, 16, 20];
    enter.rect(7, 0, 2, 5, ink);
    enter.rect(1, 3, 7, 2, ink);
    enter.rect(2, 2, 1, 4, ink);
    enter.rect(3, 1, 1, 6, ink);
    let mut spark = Canvas::new(2, 2);
    spark.rect(0, 0, 2, 2, [255, 255, 255]);
    [("·影", shadow), ("·闪1", glint(1)), ("·闪2", glint(2)), ("·尖", tail), ("·花", spark), ("·回车", enter)]
        .map(|(n, c)| (n, Sprite { w: c.w, h: c.h, px: c.px }))
        .into()
}
pub struct Kit {
    idle: Sprite,
    walk: [Sprite; 2],
    crew: [Sprite; 4],
}
impl Default for Kit {
    fn default() -> Self {
        let make =
            |b: &[&str], l: usize| sprite(&HEAD.iter().chain(b).chain(LEGS[l].iter()).copied().collect::<Vec<_>>());
        let crew = CREW.map(|(_, dye)| dyed(&GNOME, &dye));
        Kit { idle: make(&BODY, 0), walk: [make(&BODY, 1), make(&BODY, 2)], crew }
    }
}
impl Kit {
    /// 在想事：捧着一本摊开的大书，一页一页翻过去
    fn read(&self, c: &mut Canvas, x: i32, y: i32, t: f32) {
        const TURN: f32 = 1.15;
        let (n, p) = ((t / TURN) as i32, (t / TURN).fract());
        // 前一多半在翻，后一小半低头看
        let p = (p / 0.62).min(1.0);
        let a = p * p * (3.0 - 2.0 * p) * std::f32::consts::PI;
        let s = &self.idle;
        let top = 12 * s.w as usize * 4;
        let head = Sprite { w: s.w, h: 12, px: s.px[..top].to_vec() };
        let body = Sprite { w: s.w, h: s.h - 12, px: s.px[top..].to_vec() };
        c.stand(&body, x, y, false);
        // 头跟着书页从右看到左，看的时候低一点
        c.stand(
            &head,
            x + if p >= 1.0 {
                0
            } else if a < 1.2 {
                1
            } else if a > 1.9 {
                -1
            } else {
                0
            },
            y - s.h + 12 + (p >= 1.0) as i32,
            false,
        );
        let (ink, cover, paper, line, skin) =
            ([24, 16, 20], [130, 34, 42], [246, 236, 214], [150, 128, 108], [240, 196, 152]);
        let (cx, y0) = (x, y - 12);
        c.rect(cx - 12, y0 - 1, 25, 11, ink);
        c.rect(cx - 11, y0, 23, 9, cover);
        for side in [-1, 1] {
            for u in 1..=10 {
                // 靠书脊的地方凹下去一点
                let dip = (u < 3) as i32;
                c.rect(cx + side * u, y0 + dip, 1, 8, if u == 1 { [206, 190, 160] } else { paper });
                for r in 0..3 {
                    // 翻过一页，字就换一批
                    let end = 4 + (n * 7 + r * 5 + side * 3 + 40) % 5;
                    if u > 2 && u <= end + 1 {
                        c.dot(cx + side * u, y0 + 1 + r * 2 + dip, line);
                    }
                }
            }
        }
        c.rect(cx, y0 + 1, 1, 8, [186, 160, 130]);
        // 正翻着的那一页，从右边掀起来，落到左边
        if p < 1.0 {
            for i in 0..=22 {
                let u = i as f32 / 2.0;
                let (px, up) = ((cx as f32 + a.cos() * u).round() as i32, (a.sin() * u * 0.8).round() as i32);
                let edge = i >= 21;
                let shade = 255 - (a.sin() * 34.0) as u8;
                c.rect(px, y0 - up, 1, 8, if edge { ink } else { [shade, shade - 6, shade - 24] });
                c.dot(px, y0 - up - 1, ink);
                c.dot(px, y0 - up + 8, ink);
            }
        }
        for side in [-1, 1] {
            c.rect(cx + side * 11 - 1, y0 + 5, 3, 4, ink);
            c.rect(cx + side * 11 - (side < 0) as i32, y0 + 6, 2, 2, skin);
        }
    }
    /// 剧组的第 i 个小矮人。有活就趴在小桌上埋头写，没活就站着
    pub fn dwarf(&self, c: &mut Canvas, i: usize, x: i32, y: i32, t: f32, busy: bool) {
        const INK: C = [30, 18, 26];
        let s = &self.crew[i];
        // 各有各的节奏，别齐刷刷的
        let t = t + i as f32 * 0.77;
        // 每人帽子上一样东西：羽毛、颜料、耳机、星星
        let badge = |c: &mut Canvas, x: i32, y: i32| match i {
            0 => [(2, -12), (3, -13), (3, -12), (4, -14)].iter().for_each(|d| c.dot(x + d.0, y + d.1, [250, 244, 228])),
            1 => [(-2, -9, [226, 64, 56]), (0, -10, [250, 236, 120]), (1, -9, [90, 190, 210])]
                .iter()
                .for_each(|d| c.dot(x + d.0, y + d.1, d.2)),
            2 => {
                for side in [-5, 3] {
                    c.rect(x + side, y - 8, 2, 3, INK);
                    c.dot(x + side + (side < 0) as i32, y - 7, [236, 188, 92]);
                }
            }
            _ => [(0, -10), (-1, -9), (0, -9), (1, -9), (0, -8)]
                .iter()
                .for_each(|d| c.dot(x + d.0 - 1, y + d.1, [255, 230, 120])),
        };
        c.shadow(x, y - 1, 5);
        if !busy {
            // 隔一阵踮一下脚、眨一下眼
            let up = (t % 3.1 > 2.9) as i32;
            c.stand(s, x, y - up, false);
            badge(c, x, y - up);
            if t % 4.3 > 4.15 {
                c.dot(x - 2, y - 7 - up, [206, 146, 108]);
                c.dot(x + 1, y - 7 - up, [206, 146, 108]);
            }
            return;
        }
        // 写一行 0.7 秒，写满两行换一张纸；换行的时候脑袋抬一抬
        let line = t / 0.7;
        let (row, along) = (line as i32 % 2, line.fract());
        let head = Sprite { w: s.w, h: 9, px: s.px[..9 * s.w as usize * 4].to_vec() };
        let top = y - 3 - (along < 0.2) as i32;
        // 两只胳膊撑在桌上
        let [_, cloth, dark] = CREW[i].1;
        c.rect(x - 6, y - 6, 12, 3, INK);
        c.rect(x - 5, y - 6, 2, 2, cloth);
        c.rect(x + 3, y - 6, 2, 2, dark);
        c.stand(&head, x, top, false);
        // 低着头，只看得见眼皮
        for e in [-2, 1] {
            c.dot(x + e, top - 3, [176, 118, 90]);
        }
        badge(c, x, top + 4);
        // 小桌，上头铺着纸
        c.rect(x - 6, y - 4, 12, 4, INK);
        c.rect(x - 5, y - 2, 10, 1, [142, 92, 58]);
        c.rect(x - 5, y - 1, 1, 1, [112, 66, 42]);
        c.rect(x + 4, y - 1, 1, 1, [112, 66, 42]);
        c.rect(x - 4, y - 4, 8, 2, [246, 236, 214]);
        let at = (along * 6.0) as i32;
        for r in 0..=row {
            for d in (0..if r == row { at + 1 } else { 6 }).filter(|d| (d + r) % 3 != 2) {
                c.dot(x - 3 + d, y - 4 + r, [150, 130, 120]);
            }
        }
        // 手和羽毛笔，一抖一抖地往右写
        let (px, py) = (x - 3 + at, y - 4 + row - (line * 8.0) as i32 % 2);
        c.dot(px, py, INK);
        c.rect(px + 1, py - 1, 2, 2, [240, 196, 152]);
        for (d, v) in [(1, 255), (2, 240), (3, 214)] {
            c.dot(px + d, py - 1 - d, [v, v, v]);
        }
    }
    /// 还没有演员的时候，拿他站个位置
    pub fn stand_in() -> (usize, usize, Vec<u8>) {
        let s = Kit::default().idle;
        (s.w as usize, s.h as usize, s.px)
    }
    pub fn director(&self, c: &mut Canvas, x: i32, y: i32, t: f32, busy: bool, moving: bool) {
        c.shadow(x, y - 1, 7);
        if moving {
            let n = (t * 7.0) as usize % 2;
            c.stand(&self.walk[n], x, y - n as i32, false);
        } else if busy {
            self.read(c, x, y, t);
        } else {
            // 站着也有口气：每两秒身子沉一下
            let s = &self.idle;
            if t % 2.4 > 1.7 {
                let top = 19 * s.w as usize * 4;
                let up = Sprite { w: s.w, h: 19, px: s.px[..top].to_vec() };
                let low = Sprite { w: s.w, h: 5, px: s.px[top..].to_vec() };
                c.stand(&low, x, y, false);
                c.stand(&up, x, y - 4, false);
            } else {
                c.stand(s, x, y, false);
            }
        }
    }
}

/// 台口多高，一直留在屏幕底下。幕合着时站得高、看见整个台面；开演时眼睛放低，台面就压扁了
pub const FLOOR: i32 = 24;
pub const TALL: i32 = 66;
const VELVET: [C; 7] =
    [[48, 8, 18], [74, 12, 24], [104, 18, 30], [134, 26, 36], [164, 38, 42], [192, 58, 52], [214, 88, 68]];
const GOLD: [C; 4] = [[104, 66, 28], [164, 112, 44], [218, 166, 70], [252, 222, 130]];
fn bayer(x: i32, y: i32) -> f32 {
    [0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0]
        [((y & 3) * 4 + (x & 3)) as usize]
        / 16.0
        - 0.47
}
/// 幕布。open 0 合着、1 全拉开；swing 是拉的时候布在晃
pub fn curtain(c: &mut Canvas, wide: i32, open: f32, swing: f32, t: f32, stage: i32) {
    if open >= 1.0 {
        return;
    }
    let (h, half) = (c.h, wide as f32 / 2.0);
    let e = open * open * (3.0 - 2.0 * open);
    let hem = h - stage;
    for y in 0..hem + 4 {
        // 下摆比上头慢半拍，拉起来有布的分量
        let v = y as f32 / h as f32;
        let lag = (e - swing * 0.10 * v * (1.0 - e)).clamp(0.0, 1.0);
        let w = half * (1.0 - lag) + swing * 2.0 * (v * 7.0 + t * 5.0).sin() * v;
        if w < 1.0 {
            continue;
        }
        for x in 0..(w.ceil() as i32).min(half.ceil() as i32 + 1) {
            let u = x as f32 / w * half;
            let fold = (u * 0.34 + 0.5 * (u * 0.061).sin() * 3.0 + 0.15 * (t * 0.9 + v * 3.0).sin()).sin();
            let fine = (u * 0.95 + v * 1.2).sin() * 0.25;
            let shade = 2.9 + fold * 2.1 + fine - v * 0.7 - (if y < 40 { (40 - y) as f32 * 0.05 } else { 0.0 })
                + bayer(x, y) * 0.9;
            let bottom = hem + (fold * 1.6) as i32;
            if y > bottom {
                continue;
            }
            let col = if y > bottom - 2 || (y > bottom - 9 && y <= bottom - 7) {
                GOLD[((fold + 1.0) * 1.7) as usize % 4]
            } else if y > bottom - 7 {
                if (u as i32) % 3 == 0 { GOLD[0] } else { GOLD[(1.0 + (fold + 1.0) * 0.9) as usize] }
            } else {
                VELVET[shade.clamp(0.0, 6.0) as usize]
            };
            let edge = x as f32 > w - 2.0 && e > 0.0;
            let col = if edge { GOLD[2] } else { col };
            c.dot(x, y, col);
            c.dot(wide - 1 - x, y, col);
        }
    }
    // 顶上的横幔：一兜一兜的，拉开以后往上收
    let up = (e * 46.0) as i32;
    let n = (wide / 46).max(3);
    let step = wide as f32 / n as f32;
    for x in 0..wide {
        let k = (x as f32 % step) / step * 2.0 - 1.0;
        let drop = 20.0 + 13.0 * (1.0 - k * k).sqrt();
        for y in 0..drop as i32 {
            let r = (k * k + (y as f32 / 33.0).powi(2)).sqrt();
            let s = 3.6 + (r * 13.0).sin() * 1.5 - (k.abs() * 1.8) + bayer(x, y) * 0.8;
            let left = drop as i32 - y;
            let col = if left <= 1 || left == 5 {
                GOLD[2]
            } else if left < 5 {
                if x % 2 == 0 { GOLD[1] } else { GOLD[3] }
            } else {
                VELVET[s.clamp(0.0, 6.0) as usize]
            };
            c.dot(x, y - up, col);
        }
        for y in 0..5 {
            c.dot(x, y - up, GOLD[[3, 2, 2, 1, 0][y as usize]]);
        }
    }
    for i in 0..=n {
        // 每一兜之间垂一个金穗子
        let x = (i as f32 * step) as i32;
        for y in 14..30 {
            let w: i32 = if y < 18 {
                2
            } else if y < 20 {
                1
            } else {
                1 + (y - 20) / 4
            };
            for d in -w..=w {
                c.dot(
                    x + d,
                    y - up,
                    GOLD[if d == -w {
                        3
                    } else if (d + y) % 2 == 0 {
                        2
                    } else {
                        1
                    }],
                );
            }
        }
    }
}
/// 台口的木地板，按真的远近来画：板子往远处收拢，眼睛放低时台面压扁、台沿的正面露得更多。spot 是灯照着哪儿，high 是现在多高
pub fn floor(c: &mut Canvas, wide: i32, spot: i32, high: i32) {
    let low = ((TALL - high) as f32 / (TALL - FLOOR) as f32).clamp(0.0, 1.0);
    let lip = 3 + (low * 2.0).round() as i32;
    let (top, deep) = (c.h - high, high - lip);
    const WOOD: [C; 5] = [[62, 36, 30], [92, 54, 38], [118, 72, 46], [142, 92, 58], [170, 116, 72]];
    // 屏幕上一行有多近：最里头 0.62，台沿 1
    let near = |d: i32| 0.62 + 0.38 * d as f32 / deep as f32;
    for d in 0..deep {
        let (s, next) = (near(d), near(d + 1));
        let thin = 0.6 / s;
        for x in 0..wide {
            let across = (x as f32 + 0.5 - wide as f32 / 2.0) / s;
            let u = across / 27.0;
            let plank = u.floor() as i32;
            let seam = u.rem_euclid(1.0) * 27.0 < thin * 1.6;
            // 一块板子到头，接下一块
            let off = (plank * 7).rem_euclid(5) as f32 * 0.2;
            let end = (3.2 / s + off).floor() != (3.2 / next + off).floor();
            let piece = plank * 5 + (3.2 / s + off).floor() as i32 * 3;
            let grain = ((across / 2.4).floor() as i32 * 31 + (14.0 / s) as i32 * 17).rem_euclid(7) as f32 * 0.07;
            let (lx, ly) = ((x - spot) as f32 / (52.0 * s), (s - 0.93) / 0.24);
            let lit = (1.15 - (lx * lx + ly * ly).sqrt()).clamp(-0.1, 1.0) * 2.2;
            let v = 0.9 + piece.rem_euclid(4) as f32 * 0.28 + grain + lit + (s - 0.8) * 1.6 + bayer(x, top + d) * 0.8
                - if seam {
                    1.3
                } else if end {
                    0.9
                } else {
                    0.0
                };
            c.dot(x, top + d, WOOD[v.clamp(0.0, 4.0) as usize]);
        }
    }
    // 幕布根上压着一道影子
    for (i, k) in [(0, 1), (1, 2), (2, 2)] {
        for x in (0..wide).filter(|x| k == 1 || (x + i) % k == 0) {
            c.dot(x, top + i, [40, 20, 22]);
        }
    }
    // 台沿
    c.rect(0, c.h - lip, wide, 1, [186, 130, 80]);
    c.rect(0, c.h - lip + 1, wide, lip, [58, 30, 28]);
    if lip > 3 {
        for x in (0..wide).filter(|x| x % 8 < 5) {
            c.dot(x, c.h - lip + 2, GOLD[1]);
        }
    }
    c.rect(0, c.h - 1, wide, 1, [30, 16, 20]);
}

/// 画的名字后头跟着它，再写“上”“下”，就是背影、正面
pub const WAY: char = '\u{1}';

//! 画程序的图标：cargo run --example icon -- assets/icon.png
//! 幕布拉开，导演在光底下露个半身。改了这里，重跑一遍，再打包。
use soapera::art::{Canvas, Kit};

const N: i32 = 26;
const RED: [[u8; 3]; 5] = [[74, 12, 24], [104, 18, 30], [140, 26, 36], [176, 42, 44], [206, 66, 56]];
const GOLD: [[u8; 3]; 4] = [[104, 66, 28], [164, 112, 44], [226, 174, 74], [255, 230, 144]];

fn main() {
    let out = std::env::args().nth(1).expect("写上存成哪个文件");
    let mut c = Canvas::new(N, N);
    // 导演背后一团暖光，外圈暗一点
    for y in 0..N {
        for x in 0..N {
            let d = (x as f32 - 12.5).hypot((y as f32 - 14.0) * 0.9);
            let col = [[255, 226, 150], [246, 190, 104]][(d / 3.6 - 0.9).clamp(0.0, 1.0) as usize];
            c.dot(x, y, col);
        }
    }
    // 只露半身，小图标上也认得出脸
    Kit::default().director(&mut c, 13, 31, 0.0, false, false);
    // 两边的幕布，腰上束着，往下又散开
    let fold = [3, 4, 2, 1, 3, 2];
    for y in 0..N {
        let wide = match y {
            0..=9 => 6 - y / 6,
            10..=17 => 4,
            y => 4 + (y - 16) / 4,
        };
        for x in 0..wide {
            let col = if (15..=16).contains(&y) {
                GOLD[if y == 15 { 3 } else { 1 }]
            } else if x == wide - 1 {
                GOLD[2]
            } else {
                RED[fold[x as usize]]
            };
            c.dot(x, y, col);
            c.dot(N - 1 - x, y, col);
        }
    }
    // 顶上三兜横幔，镶着金边
    for x in 0..N {
        let k = (x as f32 + 0.5) % (N as f32 / 3.0) / (N as f32 / 6.0) - 1.0;
        let deep = (1.8 + 2.6 * (1.0 - k * k).sqrt()) as i32;
        for y in 0..=deep {
            let r = ((k * 2.2).powi(2) + (y as f32 * 0.6).powi(2)).sqrt();
            c.dot(x, y, if y == deep { GOLD[2] } else { RED[[4, 3, 2, 3, 2, 1][(r * 1.5) as usize % 6]] });
        }
    }
    // 一个点放大成 32 个，四角磨圆，四周照苹果的规矩留边
    let (k, side) = (32, 1024);
    let (edge, round) = ((side - N * k) / 2, 184.0);
    let half = (N * k) as f32 / 2.0;
    let mut px = vec![0u8; (side * side * 4) as usize];
    for y in 0..side {
        for x in 0..side {
            let (dx, dy) = ((x as f32 - 511.5).abs() - half + round, (y as f32 - 511.5).abs() - half + round);
            let far = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - round;
            let a = (0.5 - far).clamp(0.0, 1.0);
            let at = |v: i32| ((v - edge) / k).clamp(0, N - 1);
            let (i, j) = (((y * side + x) * 4) as usize, ((at(y) * N + at(x)) * 4) as usize);
            px[i..i + 3].copy_from_slice(&c.px[j..j + 3]);
            px[i + 3] = (a * 255.0) as u8;
        }
    }
    let file = std::io::BufWriter::new(std::fs::File::create(out).unwrap());
    let mut e = png::Encoder::new(file, side as u32, side as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::High);
    e.write_header().unwrap().write_image_data(&px).unwrap();
}

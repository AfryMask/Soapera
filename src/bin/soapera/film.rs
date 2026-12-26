//! 录像：点右下角的“录制”，再点一下存好。REC=目录 是一打开就录，配着 HIDE=1 就在后台录。要装 ffmpeg。
//! mute.mkv 是一个点都不丢的底片，film.mp4 是能放能传的，苹果电脑上边录边压，停了只要拼上声音，别的电脑录完再压；另存一份只有人声音效的 voice.flac、只有曲子的 music.flac，好剪。
use super::*;
use bevy::render::view::screenshot::ScreenshotCaptured;
use std::{
    collections::HashSet,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{OnceLock, mpsc},
    thread::JoinHandle,
};

const FPS: f32 = 30.0;
const RATE: usize = 48000;
/// 小窗口也放到 4K 那么大再压，像素的边才利索
const FOUR_K: &str = "scale=3840:2160:force_original_aspect_ratio=decrease:force_divisible_by=2:flags=area";
/// 存好以后按钮上写的，点了就去看
const SEE: &str = "▶ 看片子";

/// 一段声音：哪个文件，从什么时候到什么时候，中间多响
struct Cue {
    file: PathBuf,
    from: f32,
    to: f32,
    loud: Vec<(f32, f32)>,
    round: bool,
}
/// 成片存到哪一步了
enum Press {
    Done,
    /// 还在后头压
    Busy(Child),
}
#[derive(Resource)]
pub(super) struct Reel {
    dir: PathBuf,
    pipe: mpsc::SyncSender<Option<(usize, Image)>>,
    hand: Option<JoinHandle<(usize, usize)>>,
    from: f32,
    asked: usize,
    cues: Vec<Cue>,
    /// 刚开录，正放着的曲子还没记上
    pub fresh: bool,
}
/// 右下角的录制按钮
#[derive(Resource, Default)]
pub(super) struct Booth {
    /// 点了一下
    pub hit: bool,
    /// 一打开就录，录到这儿
    auto: Option<PathBuf>,
    mixing: Option<JoinHandle<Option<Press>>>,
    pressing: Option<Child>,
    /// 说一句话，说到什么时候
    note: Option<(&'static str, f32)>,
    /// 刚录的那份放在哪儿
    last: PathBuf,
    /// 鼠标在哪儿，刚才什么时候在右下角动过
    mouse: Vec2,
    moved: f32,
    shown: String,
}
impl Booth {
    pub fn new() -> Self {
        // 开场就先试好，按下录像时不用等
        std::thread::spawn(chip);
        let mut b = Booth::default();
        b.auto = std::env::var("REC").ok().map(PathBuf::from);
        b
    }
}
impl Drop for Booth {
    fn drop(&mut self) {
        if let Some(h) = self.mixing.take() {
            let _ = h.join();
        }
    }
}

fn ffmpeg() -> Command {
    let mut c = Command::new("ffmpeg");
    c.env("PATH", agents::path());
    c.args(["-v", "error", "-y"]);
    c
}
/// 边录边压好的画面，拼上声音就是成片
const LIVE: &str = "live.mkv";
/// 这台电脑有没有专管压片的芯片。真压一帧试试，光看名单不算数，录到一半才发现不行就晚了
fn chip() -> bool {
    static CAN: OnceLock<bool> = OnceLock::new();
    *CAN.get_or_init(|| {
        cfg!(target_os = "macos")
            && ffmpeg()
                .args(["-f", "lavfi", "-i", "color=s=3840x2160", "-frames:v", "1"])
                .args(["-c:v", "h264_videotoolbox", "-q:v", "75", "-f", "null", "-"])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
    })
}
fn open(to: &Path, w: u32, h: u32, kind: TextureFormat) -> Child {
    let order = if matches!(kind, TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb) { "bgra" } else { "rgba" };
    let mut c = ffmpeg();
    c.args(["-f", "rawvideo", "-pix_fmt", order, "-s", &format!("{w}x{h}"), "-r", &FPS.to_string(), "-i", "-"]);
    // 底片一个点都不丢。像素画好压，4K 也只占一个多核
    c.args(["-c:v", "libx264rgb", "-preset", "ultrafast", "-qp", "0", "-threads", "4"]);
    c.arg(to);
    // 另一份交给芯片里专管压片的那块，几乎不占处理器
    if chip() {
        c.args(["-vf", &format!("{FOUR_K}:out_color_matrix=bt709:out_range=tv,format=nv12")])
            // 五秒才存一张整图。它自己是半秒不到就存一张，片子大四倍
            .args(["-c:v", "h264_videotoolbox", "-q:v", "75", "-g", "150"])
            .args(["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709"])
            .arg(to.with_file_name(LIVE));
    }
    c.stdin(Stdio::piped()).spawn().expect("录像要装 ffmpeg")
}
/// 把一段声音解成一个个数
fn sound(f: &Path) -> Option<Vec<f32>> {
    let mut c = ffmpeg();
    c.arg("-i").arg(f).args(["-ac", "2", "-ar", &RATE.to_string(), "-f", "f32le", "-"]);
    let o = c.stdin(Stdio::null()).output().ok()?;
    Some(o.stdout.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect())
}
fn zoom(px: &[u8], from: (u32, u32), to: (u32, u32)) -> Vec<u8> {
    let mut out = Vec::with_capacity((to.0 * to.1 * 4) as usize);
    for y in 0..to.1 {
        for x in 0..to.0 {
            let i = ((y * from.1 / to.1 * from.0 + x * from.0 / to.0) * 4) as usize;
            out.extend_from_slice(&px[i..i + 4]);
        }
    }
    out
}
impl Reel {
    fn new(dir: PathBuf, now: f32) -> Option<Reel> {
        std::fs::create_dir_all(&dir).ok()?;
        ffmpeg().arg("-version").stdout(Stdio::null()).status().ok()?;
        let (pipe, frames) = mpsc::sync_channel::<Option<(usize, Image)>>(8);
        let to = dir.join("mute.mkv");
        let hand = std::thread::spawn(move || {
            let (mut n, mut got, mut cam) = (0, 0, None);
            while let Ok(Some((i, img))) = frames.recv() {
                let (w, h) = (img.width(), img.height());
                let Some(px) = img.data else { continue };
                // 头一张多大就录多大，半道拉了窗口，后面的照着缩放
                let (_, out, size) = cam.get_or_insert_with(|| {
                    let mut c = open(&to, w, h, img.texture_descriptor.format);
                    let out = c.stdin.take().unwrap();
                    (c, out, (w, h))
                });
                let px = if (w, h) == *size { px } else { zoom(&px, (w, h), *size) };
                got += 1;
                // 画慢了漏掉的几帧，拿这一帧补上，免得声音对不上
                while n <= i && out.write_all(&px).is_ok() {
                    n += 1;
                }
            }
            if let Some((mut c, out, _)) = cam {
                drop(out);
                let _ = c.wait();
            }
            (n, got)
        });
        Some(Reel { dir, pipe, hand: Some(hand), from: now, asked: 0, cues: vec![], fresh: true })
    }
    pub fn play(&mut self, file: &Path, now: f32, loud: f32, round: bool) {
        let (file, from) = (file.to_path_buf(), now - self.from);
        self.cues.push(Cue { file, from, to: f32::MAX, loud: vec![(from, loud)], round });
    }
    /// 台词半道掐了
    pub fn hush(&mut self, now: f32) {
        let now = now - self.from;
        self.cues.iter_mut().filter(|c| !c.round).for_each(|c| c.to = c.to.min(now));
    }
    /// 曲子响一点、轻一点
    pub fn turn(&mut self, file: &Path, now: f32, loud: f32) {
        let now = now - self.from;
        if let Some(c) = self.cues.iter_mut().rfind(|c| c.round && c.file == file) {
            c.loud.push((now, loud));
            c.to = if loud > 0.0 { f32::MAX } else { now };
        }
    }
    /// 收工：把声音混好，再叫 ffmpeg 去压成片
    fn wrap(&mut self) -> Option<Press> {
        let hand = self.hand.take()?;
        let _ = self.pipe.send(None);
        let (n, got) = hand.join().ok()?;
        let secs = n as f32 / FPS;
        let len = (secs * RATE as f32) as usize;
        let mut tracks = [vec![0f32; len * 2], vec![0f32; len * 2]];
        // 一场戏几百段声音，几个人一起解，每段只解一回
        let files: Vec<&PathBuf> = self.cues.iter().map(|c| &c.file).collect::<HashSet<_>>().into_iter().collect();
        let heard: HashMap<&PathBuf, Vec<f32>> = std::thread::scope(|s| {
            let hands: Vec<_> = files
                .chunks(files.len().div_ceil(8).max(1))
                .map(|v| s.spawn(move || v.iter().filter_map(|f| Some((*f, sound(f)?))).collect::<Vec<_>>()))
                .collect();
            hands.into_iter().filter_map(|h| h.join().ok()).flatten().collect()
        });
        for c in &self.cues {
            let Some(x) = heard.get(&c.file) else { continue };
            let (own, from) = (x.len() / 2, (c.from.max(0.0) * RATE as f32) as usize);
            if own == 0 {
                continue;
            }
            let end = len.min((c.to * RATE as f32) as usize).min(if c.round { len } else { from + own });
            let mix = &mut tracks[c.round as usize];
            let mut k = 0;
            for i in from..end {
                while c.loud.get(k + 1).is_some_and(|l| l.0 * RATE as f32 <= i as f32) {
                    k += 1;
                }
                let j = (i - from) % own;
                mix[i * 2] += x[j * 2] * c.loud[k].1;
                mix[i * 2 + 1] += x[j * 2 + 1] * c.loud[k].1;
            }
        }
        std::thread::scope(|s| {
            for (name, x) in ["voice", "music"].iter().zip(&tracks) {
                let dir = &self.dir;
                s.spawn(move || {
                    let raw: Vec<u8> = x.iter().flat_map(|v| v.to_le_bytes()).collect();
                    std::fs::write(dir.join(format!("{name}.raw")), raw).expect("声音写不下来");
                    let _ = ffmpeg()
                        .current_dir(dir)
                        .args(["-f", "f32le", "-ar", &RATE.to_string(), "-ac", "2"])
                        .args(["-i", &format!("{name}.raw"), &format!("{name}.flac")])
                        .status();
                    let _ = std::fs::remove_file(dir.join(format!("{name}.raw")));
                });
            }
        });
        let to = self.dir.join("film.mp4");
        println!("录了 {secs:.0} 秒，漏了 {} 帧，存到 {}", n - got, to.display());
        let amix = "amix=2:normalize=0,alimiter=limit=0.95[a]";
        // 画面早压好了，拼上声音就行
        let live = self.dir.join(LIVE);
        if live.exists() {
            let ok = ffmpeg()
                .current_dir(&self.dir)
                .args(["-i", LIVE, "-i", "voice.flac", "-i", "music.flac"])
                .args(["-filter_complex", &format!("[1:a][2:a]{amix}"), "-map", "0:v", "-map", "[a]"])
                .args(["-c:v", "copy", "-c:a", "aac_at", "-b:a", "256k", "-movflags", "+faststart", "film.mp4"])
                .stdin(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            let _ = std::fs::remove_file(live);
            if ok {
                return Some(Press::Done);
            }
        }
        // 底片一般的播放器放不了，另压一份能放能传的。压得慢，让它自己在后头压，不拦着人退出
        let look = format!("[0:v]{FOUR_K}:out_color_matrix=bt709:out_range=tv,format=yuv420p[v];[1:a][2:a]{amix}");
        let mut c = ffmpeg();
        c.current_dir(&self.dir)
            .args(["-i", "mute.mkv", "-i", "voice.flac", "-i", "music.flac", "-filter_complex", &look])
            .args(["-map", "[v]", "-map", "[a]", "-c:v", "libx264", "-preset", "veryfast", "-crf", "14"])
            .args(["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709"])
            .args(["-c:a", "aac", "-b:a", "256k", "-movflags", "+faststart", "film.mp4"]);
        c.stdin(Stdio::null()).spawn().ok().map(Press::Busy)
    }
}

impl Drop for Reel {
    fn drop(&mut self) {
        self.wrap();
    }
}

/// 右下角的按钮。录着的时候藏起来，免得拍进片子；鼠标到右下角动一动才露出来
pub(super) fn button(
    mut booth: ResMut<Booth>,
    reel: Option<Res<Reel>>,
    mut commands: Commands,
    time: Res<Time<Real>>,
    g: Res<Game>,
    mut win: Single<&mut Window>,
    mut q: Query<(&Part, &mut Visibility, &mut Node, &mut Text, &mut TextColor)>,
) {
    let (b, now) = (&mut *booth, time.elapsed_secs());
    let auto = b.auto.take();
    let on = reel.is_some();
    if b.hit && b.note.is_some_and(|n| n.0 == SEE) {
        // 在文件夹里点出来，没有访达的就打开文件夹
        let mut c = Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" });
        if cfg!(target_os = "macos") {
            c.arg("-R").arg(b.last.join("film.mp4"));
        } else {
            c.arg(&b.last);
        }
        let _ = c.spawn();
        (b.hit, b.note) = (false, None);
    }
    if (std::mem::take(&mut b.hit) || auto.is_some()) && b.mixing.is_none() && b.pressing.is_none() {
        if on {
            commands.queue(|w: &mut World| {
                let Some(mut r) = w.remove_resource::<Reel>() else { return };
                w.resource_mut::<Booth>().mixing = Some(std::thread::spawn(move || r.wrap()));
            });
        } else {
            let dir = auto.unwrap_or_else(|| {
                let t = Command::new("date").arg("+%Y-%m-%d %H.%M.%S").output().map(|o| o.stdout).unwrap_or_default();
                soapera::paths::films().join(String::from_utf8_lossy(&t).trim())
            });
            b.last = dir.clone();
            match Reel::new(dir, now) {
                Some(r) => commands.insert_resource(r),
                None => b.note = Some(("要装 ffmpeg", now + 6.0)),
            }
            b.moved = f32::MIN;
        }
    }
    if b.mixing.as_ref().is_some_and(|h| h.is_finished()) {
        match b.mixing.take().and_then(|h| h.join().ok()).flatten() {
            Some(Press::Busy(c)) => b.pressing = Some(c),
            Some(Press::Done) => b.note = Some((SEE, now + 20.0)),
            None => b.note = Some(("没存成", now + 6.0)),
        }
    }
    if let Some(r) = b.pressing.as_mut().and_then(|c| c.try_wait().transpose()) {
        b.pressing = None;
        let ok = r.is_ok_and(|s| s.success());
        b.note = Some(if ok { (SEE, now + 20.0) } else { ("没存成", now + 6.0) });
    }
    if let Some(p) = win.cursor_position()
        && p.distance(b.mouse) > 2.0
    {
        b.mouse = p;
        if p.x > win.width() - 260.0 && p.y > win.height() - 140.0 {
            b.moved = now;
        }
    }
    let secs = reel.as_ref().map_or(0, |r| (now - r.from) as u32);
    let clock = format!("{}:{:02}", secs / 60, secs % 60);
    let title = if on { format!("草台班子 · 录制中 {clock}") } else { "草台班子".into() };
    if win.title != title {
        win.title = title;
    }
    b.note.take_if(|n| now > n.1);
    let busy = b.mixing.is_some() || b.pressing.is_some();
    let text = match &b.note {
        _ if on => format!("■ 停止 {clock}"),
        _ if busy => "正在存…".into(),
        Some(n) => n.0.into(),
        None => "● 录制".into(),
    };
    let Some((_, mut v, mut n, mut t, mut c)) = q.iter_mut().find(|q| *q.0 == Part::Rec) else { return };
    see(&mut v, !on || now - b.moved < 2.0);
    let low = px(((g.show.stage as f32 * g.show.k - FONT) / 2.0).clamp(4.0, 24.0));
    if n.bottom != low {
        n.bottom = low;
    }
    if b.shown != text {
        screen::put(&mut t, &text);
        c.0 = rgb(if on || text.starts_with('●') { [240, 110, 90] } else { PAPER });
        b.shown = text;
    }
}

/// 一秒拍三十张
pub(super) fn shoot(
    mut commands: Commands,
    reel: Option<ResMut<Reel>>,
    film: Option<Res<Film>>,
    time: Res<Time<Real>>,
) {
    let Some(mut r) = reel else { return };
    let i = ((time.elapsed_secs() - r.from) * FPS) as usize;
    if r.asked > i {
        return;
    }
    r.asked = i + 1;
    let pipe = r.pipe.clone();
    let what = film.map_or(Screenshot::primary_window(), |f| Screenshot(f.0.clone()));
    commands.spawn(what).observe(move |mut shot: On<ScreenshotCaptured>| {
        // 压不过来就漏一帧，不让游戏等
        let _ = pipe.try_send(Some((i, std::mem::take(&mut shot.image))));
    });
}

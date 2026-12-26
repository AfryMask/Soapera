//! 自测：到点拍照，到点替玩家动一下。没写 SHOTS 就不起作用。能写哪些见 docs/development.md。
use super::*;
use bevy::input::keyboard::NativeKeyCode;
use soapera::tools::{self, Who};

/// 照着单子替玩家动手的那只手
#[derive(Default)]
pub(super) struct Hand {
    /// 拍了几张，做到单子第几条
    shot: usize,
    done: usize,
    /// 还没打完的字，上一个字什么时候打的
    left: std::collections::VecDeque<char>,
    last: f32,
}

/// SHOTS="目录:2,5,9"：到第几秒拍一张，拍完就退。KEYS="3:说:你好;5:走:左"：到时候替玩家动一下。
/// KEYS=@文件：边演边往文件里添，一行一条，不写秒数，添上就做
pub(super) fn shots(
    mut commands: Commands,
    mut board: ResMut<ButtonInput<KeyCode>>,
    mut g: ResMut<Game>,
    time: Res<Time<Real>>,
    mut hand: Local<Hand>,
    mut taps: MessageWriter<KeyboardInput>,
    mut roll: MessageWriter<bevy::input::mouse::MouseWheel>,
    win: Single<Entity, With<Window>>,
    film: Option<Res<Film>>,
    mut booth: ResMut<film::Booth>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = time.elapsed_secs();
    if let Ok(s) = std::env::var("SHOTS") {
        let (dir, at) = s.split_once(':').expect("SHOTS 要写成 目录:秒,秒");
        let at: Vec<f32> = at.split(',').filter_map(|x| x.parse().ok()).collect();
        if let Some(t) = at.get(hand.shot) {
            if now > *t {
                commands
                    .spawn(film.as_ref().map_or(Screenshot::primary_window(), |f| Screenshot(f.0.clone())))
                    .observe(save_to_disk(format!("{dir}/shot{}.png", hand.shot)));
                hand.shot += 1;
            }
        } else if now > at.last().unwrap_or(&0.0) + 1.5 {
            exit.write(AppExit::Success);
        }
    }
    // FRAMES=1 把走路时每一帧花了多久、主角落在屏幕哪儿记下来
    if g.held.0 != [0, 0]
        && std::env::var("FRAMES").is_ok()
        && let Some(l) = g.show.labels.iter().find(|l| l.color == Some(HUES[0].0))
    {
        println!(
            "帧 {:.1} {:.3} {:.3} {:.3} {:.3}",
            time.delta_secs() * 1000.0,
            l.x,
            l.y,
            g.show.lens.mid.0,
            g.show.lens.mid.1
        );
    }
    let mut tap = |code, key| {
        let text = if let Key::Character(c) = &key { Some(c.clone()) } else { None };
        taps.write(KeyboardInput {
            key_code: code,
            logical_key: key,
            state: ButtonState::Pressed,
            text,
            repeat: false,
            window: *win,
        });
    };
    // 字一个一个打，打完了才做下一条
    if !hand.left.is_empty() {
        if now - hand.last > 0.09
            && let Some(c) = hand.left.pop_front()
        {
            tap(KeyCode::Unidentified(NativeKeyCode::Unidentified), Key::Character(c.to_string().into()));
            hand.last = now;
        }
        return;
    }
    let Ok(k) = std::env::var("KEYS") else { return };
    let line = if let Some(f) = k.strip_prefix('@') {
        let t = std::fs::read_to_string(f).unwrap_or_default();
        // 没换行的那条还没写完
        let whole = t.rfind('\n').map_or("", |i| &t[..i]);
        let Some(x) = whole.lines().nth(hand.done) else { return };
        x.to_string()
    } else {
        let Some((t, x)) = k.split(';').nth(hand.done).and_then(|x| x.split_once(':')) else { return };
        // “+8”是拉开幕以后 8 秒
        let (clock, t) = t.strip_prefix('+').map_or((now, t), |t| (g.since, t));
        if clock <= t.parse().unwrap_or(0.0) {
            return;
        }
        x.to_string()
    };
    hand.done += 1;
    let (what, arg) = line.split_once(':').unwrap_or((&line, ""));
    match what {
        "敲" => {
            let (code, key) = match arg {
                "回车" => (KeyCode::Enter, Key::Enter),
                "右" => (KeyCode::ArrowRight, Key::ArrowRight),
                _ => (KeyCode::Tab, Key::Tab),
            };
            tap(code, key);
        }
        "录" => booth.hit = true,
        "打" => hand.left = arg.chars().collect(),
        "收工" => {
            exit.write(AppExit::Success);
        }
        "按" => {
            board.release_all();
            if let Some((_, d)) =
                [("左", KeyCode::KeyA), ("右", KeyCode::KeyD), ("上", KeyCode::KeyW), ("下", KeyCode::KeyS)]
                    .into_iter()
                    .find(|k| k.0 == arg)
            {
                board.press(d);
            }
        }
        "滚" => {
            roll.write(bevy::input::mouse::MouseWheel {
                unit: bevy::input::mouse::MouseScrollUnit::Line,
                x: 0.0,
                y: if arg == "上" { 1.0 } else { -1.0 },
                window: *win,
                phase: bevy::input::touch::TouchPhase::Moved,
            });
        }
        _ => act(&mut g, what, arg),
    }
}

/// 不用经过键盘鼠标的那些
fn act(g: &mut Game, what: &str, arg: &str) {
    match what {
        "框" => g.mode(match arg {
            "说" => Mode::Say,
            "做" => Mode::Do,
            _ => Mode::Talk,
        }),
        "走" => {
            let d = soapera::world::WAYS.iter().find(|w| w.0 == arg).map_or([0, 1], |w| w.1);
            input::walk(g, d);
        }
        // 改:{"name":"阿满","at":[3,4]}，替导演用一个 tool；"_" 写 tool 的名字，不写就是 set。里头别用分号
        "改" => {
            let a: serde_json::Value = serde_json::from_str(arg).expect("“改”后面要写 json");
            let tool = a["_"].as_str().unwrap_or("set");
            let who = if tool == "magic" { Who::Magic } else { Who::Director };
            let said = tools::call(&g.core, &who, tool, &a).map_or_else(|e| e, |v| format!("{v:?}"));
            println!("改 {arg}：{}", said.chars().take(200).collect::<String>());
        }
        // 放:谁>打谁>特效名
        "放" => {
            let v: Vec<&str> = arg.splitn(3, '>').collect();
            let [who, to, name] = v[..] else { panic!("“放”要写成 谁>打谁>特效名") };
            g.core.w.lock().note("特效", who, to, "", name, true);
        }
        // 让剧组的一个人埋头干活：编剧、道具组、配音组、特效组
        "活" => drop(g.core.begin(arg, "自测", false)),
        "忙" => g.core.w.lock().jobs.push((arg.into(), false)),
        "停" => g.core.w.lock().stopped = Some(arg.into()),
        "幕" => g.core.w.lock().curtain = arg == "合",
        "旁白" | "导演" if !g.live => g.core.w.lock().note(what, "", "", "", arg, false),
        _ if g.live => g.core.player(what, arg),
        _ => tools::speak(&mut g.core.w.lock(), what, "", arg),
    }
}

//! 键盘、鼠标、输入框。
use super::*;
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};

/// 键盘：输入框开着就归输入框，关着才走路
pub(super) fn keys(
    mut g: ResMut<Game>,
    time: Res<Time<Real>>,
    held: Res<ButtonInput<KeyCode>>,
    mut ev: MessageReader<KeyboardInput>,
    mut focus: ResMut<InputFocus>,
    input: Single<(Entity, &mut EditableText), With<Typing>>,
) {
    let g = &mut *g;
    let now = time.elapsed_secs_f64();
    let (me, mut input) = input.into_inner();
    if input.is_composing() {
        g.pinyin = now;
    }
    let down: Vec<KeyboardInput> =
        ev.read().filter(|k| k.state == ButtonState::Pressed && !k.repeat).cloned().collect();
    let hit = |c: &[KeyCode]| down.iter().any(|k| c.contains(&k.key_code));
    // Tab 换成说话还是行动，打了一半的字留着
    if hit(&[KeyCode::Tab]) && !input.is_composing() && matches!(g.mode, Mode::Say | Mode::Do) {
        g.mode = if g.mode == Mode::Say { Mode::Do } else { Mode::Say };
        g.last = g.mode;
    }
    // 灰字亮着的时候，按右把它填进框里，接着改
    let gray = if g.mode == Mode::Do && input.value().to_string().is_empty() {
        g.core.w.lock().hint.clone()
    } else {
        String::new()
    };
    if hit(&[KeyCode::ArrowRight]) && !input.is_composing() && !gray.is_empty() {
        input.queue_edit(TextEdit::Insert(gray.into()));
    }
    // 幕一合，戏里的话就不收了，框里没打完的也清掉
    if matches!(g.mode, Mode::Say | Mode::Do) && g.core.w.lock().curtain {
        input.clear();
        return g.mode(Mode::Off);
    }
    if g.mode != Mode::Off {
        if g.wait > 0 {
            g.wait -= 1;
            if g.wait == 0 {
                focus.set(me, FocusCause::Navigated);
            }
            return;
        }
        // 点了别处，光标也还回来
        if focus.get() != Some(me) {
            focus.set(me, FocusCause::Navigated);
        }
        if input.is_composing() || now - g.pinyin < 0.08 {
            return;
        }
        if hit(&[KeyCode::Escape]) && g.mode != Mode::Play {
            input.clear();
            g.mode(Mode::Off);
        } else if hit(&[KeyCode::Enter, KeyCode::NumpadEnter]) {
            // 灰字只是提示，空着按回车什么都不发
            let t = input.value().to_string().trim().to_string();
            if t.is_empty() {
                if g.mode != Mode::Play {
                    input.clear();
                    g.mode(Mode::Off);
                }
                return;
            }
            g.send(&t);
            input.clear();
            g.mode(Mode::Off);
        }
        return;
    }
    if focus.get().is_some() {
        focus.clear();
    }
    let (open, stopped) = {
        let w = g.core.w.lock();
        (!w.curtain, w.stopped.is_some())
    };
    if !open || g.show.open < 0.95 {
        return;
    }
    if hit(&[KeyCode::Enter, KeyCode::NumpadEnter]) {
        return g.mode(g.last);
    }
    if stopped && hit(&[KeyCode::Space]) {
        return g.core.player("跳过", "");
    }
    let dirs = [
        (KeyCode::KeyA, [-1, 0]),
        (KeyCode::KeyD, [1, 0]),
        (KeyCode::KeyW, [0, -1]),
        (KeyCode::KeyS, [0, 1]),
        (KeyCode::ArrowLeft, [-1, 0]),
        (KeyCode::ArrowRight, [1, 0]),
        (KeyCode::ArrowUp, [0, -1]),
        (KeyCode::ArrowDown, [0, 1]),
    ];
    // 后按的那个算数，松开了再看还按着哪个
    let new = dirs
        .iter()
        .find(|d| held.just_pressed(d.0))
        .or_else(|| dirs.iter().find(|d| d.1 == g.held.0 && held.pressed(d.0)))
        .or_else(|| dirs.iter().find(|d| held.pressed(d.0)));
    match new {
        Some((_, d)) => {
            if g.held.0 != *d {
                g.held = (*d, now);
            }
            if walk(g, *d) {
                g.held.1 = now;
            }
        }
        None => g.held = ([0, 0], now),
    }
}
pub(super) fn clicks(
    mut g: ResMut<Game>,
    mouse: Res<ButtonInput<MouseButton>>,
    q: Query<(&Hit, &RelativeCursorPosition, &InheritedVisibility)>,
    mut booth: ResMut<film::Booth>,
) {
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    let g = &mut *g;
    match q.iter().find(|(_, r, v)| r.cursor_over && v.get()).map(|(h, ..)| h.0.clone()) {
        Some(Act::Director) => {
            let on = g.mode == Mode::Talk;
            if g.mode != Mode::Play {
                g.mode(if on { Mode::Off } else { Mode::Talk });
            }
        }
        Some(Act::Film) => booth.hit = true,
        Some(Act::Link(url)) => {
            let open = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
            _ = std::process::Command::new(open).arg(url).spawn();
        }
        Some(Act::Does(t)) => g.core.player("做", &t),
        None => {}
    }
}
/// 滚轮：往上放大，往下拉远
pub(super) fn zoom(mut g: ResMut<Game>, mut wheel: MessageReader<MouseWheel>) {
    // 鼠标一格算一步；触控板给的是点数，攒够了算一步
    let by = |w: &MouseWheel| if w.unit == MouseScrollUnit::Line { w.y } else { w.y / 24.0 };
    let up: f32 = wheel.read().map(by).sum();
    if up != 0.0 && g.show.open > 0.95 {
        g.show.roll += up.clamp(-3.0, 3.0);
    }
}
/// 该不该露出输入框
pub(super) fn logic(mut g: ResMut<Game>, time: Res<Time<Real>>) {
    let g = &mut *g;
    let (shut, ended, empty) = {
        let w = g.core.w.lock();
        (w.curtain, w.ended, w.log.is_empty())
    };
    let ask = shut && !g.show.leaving() && (empty || (g.core.idle() && (ended || !g.show.seen)));
    if ask && g.mode == Mode::Off {
        g.mode(Mode::Play);
    } else if !ask && g.mode == Mode::Play {
        g.mode(Mode::Off);
    }
    g.since = if shut { 0.0 } else { g.since + time.delta_secs() };
}
/// 转过去，能迈就迈一步。照画面上这会儿的样子走，还没演到的不算
pub(super) fn walk(g: &mut Game, d: [i32; 2]) -> bool {
    let mut w = g.core.w.lock();
    let Some(me) = w.player() else { return false };
    g.core.turn(&mut w, d);
    g.show.flip(&mut w);
    let ok = w.things.contains_key(&me) && {
        g.core.turn(&mut w, d);
        // 骑着马的，挪的是马
        let who = w.steed(&me).unwrap_or(me);
        let at = |w: &soapera::world::World| (w.things[&who].place.clone(), w.things[&who].pos);
        let from = at(&w);
        let ok = g.show.arrived() && g.core.step(&mut w, d, |q| g.show.taken(q));
        g.show.follow(&who, &from, &at(&w));
        ok
    };
    g.show.flip(&mut w);
    ok
}

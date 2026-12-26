//! 把这一帧搬上屏幕：图、字、气泡。
use super::*;

pub(super) fn picture(
    mut g: ResMut<Game>,
    time: Res<Time<Real>>,
    win: Single<&Window>,
    mut images: ResMut<Assets<Image>>,
    mut pace: ResMut<WinitSettings>,
    mut screen: Single<&mut Node, (With<Screen>, Without<Pict>, Without<Ground>, Without<Glow>)>,
    mut ground: Single<&mut Node, (With<Ground>, Without<Pict>, Without<Glow>)>,
    mut glow: Single<(&mut Node, &mut Visibility), (With<Glow>, Without<Pict>)>,
    mut pics: Query<(&Pict, &mut Node, &mut ImageNode, &mut Visibility, &mut UiTransform)>,
) {
    let g = &mut *g;
    let (w, h) = (win.width().max(320.0), win.height().max(240.0));
    let k = (h / 200.0).round().max(2.0);
    let (cw, ch) = ((w / k).ceil() as i32, (h / k).ceil() as i32);
    (g.show.k, g.show.sf) = (k, win.scale_factor());
    let mut c = Canvas::new(cw, ch);
    let busy = g.core.thinking();
    g.show.crew = g.core.crew();
    g.show.still = g.still();
    {
        let mut book = g.core.w.lock();
        g.show.frame(&mut book, &mut c, time.delta_secs().min(0.1), busy);
        for (n, f) in std::mem::take(&mut g.show.turned) {
            if let Some(t) = book.things.get_mut(&n) {
                (t.face, t.turn) = (f, None);
            }
        }
        for (n, at) in std::mem::take(&mut g.show.fell) {
            if let Some(t) = book.things.get_mut(&n) {
                t.pos = Some(at);
            }
        }
        for (n, at, by) in std::mem::take(&mut g.show.stuck) {
            if let Some(t) = book.things.get_mut(&n) {
                t.pos = Some(at);
            }
            let t = format!("{n}走到半道被{by}堵住了，停在{at:?}");
            book.note("账本", &n, "", "", &t, true);
            if !g.live {
                println!("去 {t}");
            }
            g.core.later(t);
        }
        if g.rev != Some(book.rev) {
            g.art.retain(|k, _| k.starts_with('·'));
            g.rev = Some(book.rev);
        }
        if g.art.is_empty() {
            for (n, s) in soapera::art::bits() {
                g.art.insert(
                    n.into(),
                    vec![(images.add(picture_of(s.w as usize, s.h as usize, s.px)), s.w as f32, s.h as f32)],
                );
            }
        }
        for p in g.show.pics.iter().chain(&g.show.cast) {
            let (name, way) = p.key.split_once(soapera::art::WAY).unwrap_or((&p.key, ""));
            if let (false, Some(a)) = (g.art.contains_key(&p.key), book.art.get(name)) {
                let man = book.actor(name).is_some();
                let v = (0..a.frames.len().max(1))
                    .map(|i| {
                        if man { soapera::tools::person(&book, a, i, way) } else { soapera::tools::paint(&book, a, i) }
                    })
                    .map(|(w, h, px)| (images.add(picture_of(w, h, px)), w as f32, h as f32))
                    .collect();
                g.art.insert(p.key.clone(), v);
            }
        }
    }
    // 有东西在动就跟着屏幕刷，不动就歇着
    let pause = if g.show.lively { UpdateMode::Continuous } else { UpdateMode::reactive(Duration::from_millis(24)) };
    if pace.focused_mode != pause {
        pace.focused_mode = pause;
    }
    // 落在屏幕真实的点上，边才不糊
    let sf = win.scale_factor();
    let z = g.show.z;
    let snap = |v: f32, k: f32| px((v * k * sf).round() / sf);
    let (l, t) = (snap(-g.show.cam.0, z), snap(-g.show.cam.1, z));
    if ground.left != l || ground.top != t {
        (ground.left, ground.top) = (l, t);
    }
    for (p, mut n, mut i, mut v, mut r) in &mut pics {
        let list = if p.0 { &g.show.cast } else { &g.show.pics };
        let Some((a, art)) = list.get(p.1).and_then(|a| Some((a, g.art.get(&a.key)?))) else {
            see(&mut v, false);
            continue;
        };
        see(&mut v, true);
        let (img, w, h) = &art[a.frame % art.len()];
        let k = if p.0 { k } else { z };
        let want = Node {
            position_type: PositionType::Absolute,
            left: snap(a.x, k),
            top: snap(a.y, k),
            width: px(w * k),
            height: px(h * k),
            ..default()
        };
        if *n != want {
            *n = want;
        }
        let spin = Rot2::degrees(a.spin);
        if r.rotation != spin {
            r.rotation = spin;
        }
        if i.image != *img || i.flip_x != a.flip || i.color != rgb(a.tint) {
            (i.image, i.flip_x, i.color) = (img.clone(), a.flip, rgb(a.tint));
        }
    }
    see(&mut glow.1, g.show.glow.is_some());
    if let Some((c, x, y)) = g.show.glow.take() {
        let want = Node {
            position_type: PositionType::Absolute,
            left: snap(x as f32, z),
            top: snap(y as f32, z),
            width: px(c.w as f32 * z),
            height: px(c.h as f32 * z),
            ..default()
        };
        if *glow.0 != want {
            *glow.0 = want;
        }
        if let Some(mut img) = images.get_mut(&g.glow) {
            if img.width() != c.w as u32 || img.height() != c.h as u32 {
                *img = blank(c.w as u32, c.h as u32);
            }
            img.data = Some(c.px);
        }
    }
    let Some(mut img) = images.get_mut(&g.picture) else { return };
    if img.width() != cw as u32 || img.height() != ch as u32 {
        *img = blank(cw as u32, ch as u32);
    }
    img.data = Some(c.px);
    let (nw, nh) = (px(cw as f32 * k), px(ch as f32 * k));
    if screen.width != nw || screen.height != nh {
        (screen.width, screen.height) = (nw, nh);
    }
}
pub(super) fn picture_of(w: usize, h: usize, px: Vec<u8>) -> Image {
    let mut m = blank(w as u32, h as u32);
    m.data = Some(px);
    m
}
pub(super) fn put(t: &mut Mut<Text>, s: &str) {
    if t.0 != s {
        t.0 = s.into();
    }
}
pub(super) fn see(v: &mut Mut<Visibility>, on: bool) {
    let x = if on { Visibility::Inherited } else { Visibility::Hidden };
    if **v != x {
        **v = x;
    }
}
pub(super) fn words(
    g: Res<Game>,
    win: Single<&Window>,
    mut slots: Query<
        (&Slot, &mut Node, &mut Visibility, &mut GlobalZIndex, &Children),
        (Without<Part>, Without<Screen>, Without<Pict>, Without<Ground>, Without<Glow>),
    >,
    mut boxes: Query<
        (&mut BackgroundColor, &mut BorderColor, &mut Node),
        (
            Without<Part>,
            Without<Slot>,
            Without<SlotText>,
            Without<Pict>,
            Without<Ground>,
            Without<Screen>,
            Without<Glow>,
        ),
    >,
    mut texts: Query<
        (&SlotText, &mut Text, &mut TextColor, &mut Node),
        (Without<Part>, Without<Slot>, Without<Pict>, Without<Ground>, Without<Screen>, Without<Glow>),
    >,
    mut parts: Query<
        (
            &Part,
            &mut Node,
            &mut Visibility,
            Option<&Children>,
            Option<&mut Text>,
            Option<&mut TextColor>,
            Option<&mut BackgroundColor>,
        ),
        (Without<Slot>, Without<Pict>, Without<Ground>, Without<Screen>, Without<Glow>),
    >,
    mut plain: Query<&mut Text, (Without<Part>, Without<SlotText>)>,
    mut input: Single<&mut EditableText, With<Typing>>,
) {
    let s = &g.show;
    let (vw, h, k, sf) = (s.vw as f32 * s.k, win.height(), s.k, win.scale_factor());
    for (slot, mut n, mut v, mut z, kids) in &mut slots {
        let Some(l) = s.labels.get(slot.0) else {
            see(&mut v, false);
            continue;
        };
        see(&mut v, true);
        // 幕布画在第 5 层
        let deep = if slot.0 < s.behind { 3 } else { 19 };
        if z.0 != deep {
            z.0 = deep;
        }
        let (x, y) = ((l.x * k * sf).round() / sf, (l.y * k * sf).round() / sf);
        let want = match l.side {
            // 以这一点为正中往上摆，不出边、不相压都算好了
            Side::Up => {
                let half = WIDE / 2.0 + 10.0;
                Node {
                    position_type: PositionType::Absolute,
                    left: px(x - half),
                    width: px(half * 2.0),
                    bottom: px(h - y),
                    justify_content: JustifyContent::Center,
                    ..default()
                }
            }
            Side::Left => Node { position_type: PositionType::Absolute, left: px(x), bottom: px(h - y), ..default() },
        };
        if *n != want {
            *n = want;
        }
        if let Ok((mut bg, mut bd, mut n)) = boxes.get_mut(kids[0]) {
            // 名字垫一小条深色，地板再浅也看得清
            let (b, d, pad) = match l.kind {
                Kind::Name => (rgb(INK).with_alpha(0.8), Color::NONE, UiRect::axes(px(5), px(0))),
                Kind::Float => (Color::NONE, Color::NONE, UiRect::axes(px(5), px(0))),
                _ => (rgb(PAPER), rgb(INK), UiRect::axes(px(PAD.0), px(PAD.1))),
            };
            if n.padding != pad {
                n.padding = pad;
                n.border = px(if d == Color::NONE { 0 } else { 3 }).all();
            }
            if bg.0 != b {
                bg.0 = b;
                *bd = BorderColor::from(d);
            }
        }
    }
    for (slot, mut t, mut c, mut n) in &mut texts {
        if let Some(l) = s.labels.get(slot.0) {
            put(&mut t, if slot.1 { &l.name } else { &l.text });
            let d = if slot.1 && l.name.is_empty() { Display::None } else { Display::Flex };
            if n.display != d {
                n.display = d;
            }
            let want = rgb(match l.kind {
                Kind::Name => l.color.unwrap_or(TEXT),
                Kind::Float => l.color.unwrap_or(GOLD),
                _ if slot.1 => l.color.unwrap_or(INK),
                _ => INK,
            });
            if c.0 != want {
                c.0 = want;
            }
        }
    }
    let hint = {
        let w = g.core.w.lock();
        w.hint.clone()
    };
    let gray = format!("{hint}（按 → 填进去）");
    let ours = matches!(g.mode, Mode::Say | Mode::Do);
    for (p, mut n, mut v, kids, t, c, bg) in &mut parts {
        // 说话、行动两个标签并排摆着，正用着的那个是金底黑字
        if let (Part::BarSay | Part::BarDo, Some(mut c), Some(mut b)) = (p, c, bg) {
            let on = (*p == Part::BarDo) == (g.mode == Mode::Do);
            let (ink, back) = if on { (rgb(INK), rgb(GOLD)) } else { (rgb(DIM), rgb(PANEL)) };
            if c.0 != ink || b.0 != back {
                (c.0, b.0) = (ink, back);
            }
        }
        match p {
            Part::Jobs => {
                see(&mut v, !s.jobs.is_empty());
                let (l, b) =
                    (px((vw * 0.4).max(400.0)), px((s.stage as f32 + if s.rows > 1 { 27.0 } else { 6.0 }) * k));
                if n.left != l || n.bottom != b {
                    (n.left, n.bottom) = (l, b);
                }
            }
            Part::JobsText => {
                if let Some(mut t) = t {
                    put(&mut t, &s.jobs);
                }
            }
            Part::Card => {
                see(&mut v, s.card.is_some());
                if n.width != px(vw) {
                    n.width = px(vw);
                }
                if let (Some((c, _)), Some(k)) = (&s.card, kids)
                    && let Ok(mut t) = plain.get_mut(k[0])
                {
                    put(&mut t, c);
                }
            }
            Part::Credit => {
                let d = if s.credit.is_empty() { Display::None } else { Display::Flex };
                if n.display != d {
                    n.display = d;
                }
                if let Some(mut t) = t {
                    put(&mut t, &s.credit);
                }
            }
            Part::Director => {
                see(&mut v, g.mode != Mode::Play);
                let (l, t) = (px((s.dir.0 - 10) as f32 * k), px((s.dir.1 - 26) as f32 * k));
                if n.left != l || n.top != t {
                    (n.left, n.top, n.width, n.height) = (l, t, px(20.0 * k), px(28.0 * k));
                }
            }
            Part::Bar => {
                see(&mut v, g.mode != Mode::Off);
                // 左边让出导演和小矮人，右边让出录制按钮
                let from = s.crowd() as f32 * k;
                let w = (vw - from - 92.0).min(760.0);
                let l = px(((vw - w) / 2.0).max(from));
                if n.left != l || n.width != px(w) {
                    (n.left, n.width) = (l, px(w));
                }
                let b = px(((s.stage as f32 * k - 52.0) * 0.4).max(6.0));
                if n.bottom != b {
                    n.bottom = b;
                }
                // 一行写不下就往上长，打的字全看得见
                let rows = input.editor().try_layout().map_or(1, |l| l.len()).clamp(1, 6) as f32;
                if input.visible_lines != Some(rows) {
                    input.visible_lines = Some(rows);
                }
            }
            Part::BarName => {
                let d = if ours { Display::None } else { Display::Flex };
                if n.display != d {
                    n.display = d;
                }
                if let Some(mut t) = t {
                    put(
                        &mut t,
                        match g.mode {
                            Mode::Talk => "跟导演说",
                            _ => "▶",
                        },
                    );
                }
            }
            Part::BarSwap => {
                let d = if ours { Display::Flex } else { Display::None };
                if n.display != d {
                    n.display = d;
                }
            }
            Part::Ghost => {
                if let Some(mut t) = t {
                    let on = input.value().to_string().is_empty() && !input.is_composing();
                    put(
                        &mut t,
                        if !on {
                            ""
                        } else if g.mode == Mode::Do && !hint.is_empty() {
                            &gray
                        } else {
                            match g.mode {
                                Mode::Say => "说点什么，回车说出口",
                                Mode::Do => "想做什么，回车就动手",
                                Mode::Talk => "戏外的话，戏里的人听不见",
                                _ => "想看什么、想演谁，随便说",
                            }
                        },
                    );
                }
            }
            _ => {}
        }
    }
}

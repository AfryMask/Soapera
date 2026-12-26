//! 戏外的界面：导演要摆的面板、对话记录、右下角的按键图。
use super::*;

#[derive(Clone, PartialEq)]
pub(super) enum Row_ {
    Head(String),
    /// 字、颜色、大不大
    Text(String, [u8; 3], bool),
    Bar(String, f32, f32),
    Btn(String, Act),
    /// 一排画：画的是谁、底下写什么
    Icons(Vec<(String, String)>),
}
pub(super) fn spawn_rows(
    c: &mut Commands,
    at: Entity,
    rows: &[Row_],
    face: &Handle<Font>,
    icons: &dyn Fn(&str) -> Option<Handle<Image>>,
) {
    let font = |s: f32| TextFont { font: face.clone().into(), font_size: FontSize::Px(s), ..default() };
    c.entity(at).despawn_related::<Children>().with_children(|p| {
        for r in rows {
            match r {
                Row_::Head(t) => {
                    _ = p.spawn((
                        Text::new(t),
                        font(FONT),
                        TextColor(rgb(GOLD)),
                        Node { flex_shrink: 0.0, ..default() },
                    ))
                }
                Row_::Text(t, c, big) => {
                    _ = p.spawn((
                        Text::new(t),
                        font(if *big { FONT * 2.0 } else { FONT }),
                        TextColor(rgb(*c)),
                        Node { flex_shrink: 0.0, ..default() },
                    ))
                }
                Row_::Bar(l, v, m) => {
                    p.spawn(Node { flex_shrink: 0.0, align_items: AlignItems::Center, column_gap: px(8), ..default() })
                        .with_children(|p| {
                            p.spawn((Text::new(l), font(FONT), TextColor(rgb(TEXT))));
                            p.spawn((
                                Node { flex_grow: 1.0, height: px(16), border: px(2).all(), ..default() },
                                BorderColor::from(rgb(LINE)),
                                BackgroundColor(rgb(INK)),
                            ))
                            .with_children(|p| {
                                p.spawn((
                                    Node {
                                        width: percent((v / m.max(0.001) * 100.0).clamp(0.0, 100.0)),
                                        height: percent(100),
                                        ..default()
                                    },
                                    BackgroundColor(rgb(RED)),
                                ));
                            });
                            p.spawn((Text::new(format!("{v:.0}/{m:.0}")), font(FONT), TextColor(rgb(DIM))));
                        });
                }
                Row_::Icons(v) => {
                    p.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: px(8), row_gap: px(8), ..default() })
                        .with_children(|p| {
                            for (n, l) in v {
                                p.spawn(Node {
                                    flex_direction: FlexDirection::Column,
                                    align_items: AlignItems::Center,
                                    row_gap: px(3),
                                    ..default()
                                })
                                .with_children(|p| {
                                    p.spawn((
                                        Node {
                                            width: px(56),
                                            height: px(56),
                                            border: px(2).all(),
                                            justify_content: JustifyContent::Center,
                                            align_items: AlignItems::Center,
                                            overflow: Overflow::clip(),
                                            ..default()
                                        },
                                        BackgroundColor(rgb(PANEL)),
                                        BorderColor::from(rgb(LINE)),
                                    ))
                                    .with_children(|p| {
                                        if let Some(h) = icons(n) {
                                            p.spawn((
                                                Node { max_width: px(48), max_height: px(48), ..default() },
                                                ImageNode::new(h),
                                            ));
                                        }
                                    });
                                    if !l.is_empty() {
                                        p.spawn((Text::new(l), font(FONT), TextColor(rgb(DIM))));
                                    }
                                });
                            }
                        });
                }
                Row_::Btn(t, a) => {
                    p.spawn((
                        Node {
                            flex_shrink: 0.0,
                            padding: UiRect::axes(px(12), px(8)),
                            border: px(2).all(),
                            ..default()
                        },
                        BackgroundColor(rgb(PANEL)),
                        BorderColor::from(rgb(LINE)),
                        RelativeCursorPosition::default(),
                        Hit(a.clone()),
                    ))
                    .with_children(|p| {
                        p.spawn((Text::new(t), font(FONT), TextColor(rgb(TEXT))));
                    });
                }
            }
        }
    });
}
pub(super) fn panels(
    mut g: ResMut<Game>,
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut q: Query<(Entity, &Part, &mut Visibility)>,
) {
    let g = &mut *g;
    let (rows, rev) = {
        let w = g.core.w.lock();
        // 用得上的画先备好
        for n in w
            .panels
            .values()
            .flat_map(|p| p["items"].as_array().into_iter().flatten())
            .filter(|i| i["type"] == "图")
            .filter_map(|i| i["of"].as_str())
        {
            if let Some(a) = w.art.get(n).filter(|a| a.layout.is_none()) {
                g.icons.entry((n.into(), w.rev)).or_insert_with(|| {
                    let (pw, ph, px) = soapera::tools::paint(&w, a, 0);
                    // 放大三倍，进小格子也是整整齐齐的点
                    let mut m = blank(pw as u32 * 3, ph as u32 * 3);
                    m.data = Some(
                        (0..ph * 3)
                            .flat_map(|y| (0..pw * 3).map(move |x| (y / 3 * pw + x / 3) * 4))
                            .flat_map(|i| px[i..i + 4].to_vec())
                            .collect(),
                    );
                    images.add(m)
                });
            }
        }
        ([side(&w, false), side(&w, true)], w.rev)
    };
    let open = g.show.open > 0.95;
    for (e, p, mut v) in &mut q {
        let i = match p {
            Part::Left => 0,
            Part::Right => 1,
            _ => continue,
        };
        see(&mut v, open && !rows[i].is_empty());
        if g.rows[i] != rows[i] {
            spawn_rows(&mut commands, e, &rows[i], &g.face, &|n| g.icons.get(&(n.to_string(), rev)).cloned());
            g.rows[i] = rows[i].clone();
        }
    }
}
/// 对话记录：最新的在最下面，每个人的名字一种颜色
pub(super) fn history(
    mut g: ResMut<Game>,
    mut commands: Commands,
    mut wheel: MessageReader<bevy::input::mouse::MouseWheel>,
    q: Query<(Entity, &Part)>,
) {
    let g = &mut *g;
    let up: f32 = wheel.read().map(|w| w.y).sum();
    // 滚轮往上翻，记录就出来；翻回最底下再往下，就收起来
    if !g.show.drawer {
        if up > 0.0 && g.show.open > 0.95 && !g.show.past.is_empty() {
            (g.show.drawer, g.back) = (true, 0);
        }
        return;
    }
    if up < 0.0 && g.back == 0 {
        g.show.drawer = false;
        return;
    }
    if up != 0.0 {
        g.back =
            if up > 0.0 { (g.back + 1).min(g.show.past.len().saturating_sub(4)) } else { g.back.saturating_sub(1) };
    }
    if g.shown == (g.show.past.len(), g.back) && g.back + g.shown.0 > 0 {
        return;
    }
    // 正往回翻着，来了新的也别把他拽回来
    if g.back > 0 && up == 0.0 {
        g.back += g.show.past.len().saturating_sub(g.shown.0);
    }
    g.shown = (g.show.past.len(), g.back);
    let Some((e, _)) = q.iter().find(|q| *q.1 == Part::PastRows) else { return };
    let end = g.show.past.len().saturating_sub(g.back);
    let list = g.show.past[end.saturating_sub(24)..end].to_vec();
    let font = TextFont { font: g.face.clone().into(), font_size: FontSize::Px(FONT), ..default() };
    let one = |p: &mut ChildSpawnerCommands, t: String, c: [u8; 3]| {
        _ = p.spawn((Text::new(t), font.clone(), TextColor(rgb(c))))
    };
    commands.entity(e).despawn_related::<Children>().with_children(|p| {
        for l in list {
            let c = match l.who.as_str() {
                "导演" => DIM,
                "你" => HUES[0].0,
                n => HUES[g.show.hue(n)].0,
            };
            p.spawn(Node { flex_direction: FlexDirection::Column, flex_shrink: 0.0, ..default() }).with_children(|p| {
                match l.kind {
                    "幕" => one(p, format!("—— {} ——", l.text), GOLD),
                    "导演" => one(p, format!("导演：{}", l.text), DIM),
                    "做" => one(p, format!("{}（{}）", l.who, l.text), c),
                    _ => {
                        one(p, if l.to.is_empty() { l.who } else { format!("{} → {}", l.who, l.to) }, c);
                        one(p, l.text, TEXT);
                    }
                }
            });
        }
    });
}
/// 右下角的按键图：WASD 走路，E 做事，回车说话；停下来等他的时候多一个空格
pub(super) fn guide(
    mut g: ResMut<Game>,
    mut commands: Commands,
    mut q: Query<(Entity, &Part, &mut Visibility, &mut Node)>,
) {
    let g = &mut *g;
    let (caps, shut) = {
        let w = g.core.w.lock();
        let mut v: Vec<(String, String)> = vec![];
        if w.stopped.is_some() {
            v.push(("空格".into(), "跳过".into()));
        }
        v.extend([("E".into(), "做出行为".into()), ("回车".into(), "说话".into())]);
        (v, w.curtain)
    };
    let Some((e, _, mut v, mut n)) = q.iter_mut().find(|q| *q.1 == Part::Keys) else { return };
    see(&mut v, !shut && g.show.open > 0.95 && g.mode == Mode::Off);
    let b = px(((g.show.stage as f32 * g.show.k - 58.0) / 2.0).max(4.0));
    if n.bottom != b {
        n.bottom = b;
    }
    let Some(enter) = g.art.get("·回车").map(|a| a[0].0.clone()) else { return };
    if g.caps == caps {
        return;
    }
    let font = |s: f32| TextFont { font: g.face.clone().into(), font_size: FontSize::Px(s), ..default() };
    let cap = |p: &mut ChildSpawnerCommands, t: &str| {
        let wide = if t.chars().count() > 1 { 44 } else { 27 };
        p.spawn((
            Node {
                width: px(wide),
                height: px(27),
                flex_shrink: 0.0,
                border: UiRect { left: px(2), right: px(2), top: px(2), bottom: px(5) },
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(rgb(PAPER)),
            BorderColor { top: rgb(INK), left: rgb(INK), right: rgb(INK), bottom: rgb([120, 92, 70]) },
        ))
        .with_children(|p| {
            if t == "回车" {
                p.spawn((Node { width: px(18), height: px(14), ..default() }, ImageNode::new(enter.clone())));
            } else {
                p.spawn((Text::new(t), font(12.0), TextColor(rgb(INK))));
            }
        });
    };
    let word = |p: &mut ChildSpawnerCommands, t: &str| {
        p.spawn((
            Text::new(t),
            font(FONT),
            TextColor(rgb(PAPER)),
            TextShadow { offset: Vec2::splat(2.0), color: rgb(INK) },
        ));
    };
    let row = || Node { align_items: AlignItems::Center, column_gap: px(8), ..default() };
    let (extra, main) = caps.split_at(caps.len() - 2);
    let column = |p: &mut ChildSpawnerCommands, list: &[(String, String)]| {
        p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(4), ..default() }).with_children(|p| {
            for (k, l) in list {
                p.spawn(row()).with_children(|p| {
                    cap(p, k);
                    word(p, l);
                });
            }
        });
    };
    commands.entity(e).despawn_related::<Children>().with_children(|p| {
        extra.chunks(2).for_each(|x| column(p, x));
        p.spawn(row()).with_children(|p| {
            p.spawn(Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(4),
                ..default()
            })
            .with_children(|p| {
                for line in [&["W"][..], &["A", "S", "D"]] {
                    p.spawn(Node { column_gap: px(4), ..default() })
                        .with_children(|p| line.iter().for_each(|k| cap(p, k)));
                }
            });
            word(p, "移动");
        });
        column(p, main);
    });
    g.caps = caps;
}
/// 导演摆在这一边的面板
pub(super) fn side(w: &Book, right: bool) -> Vec<Row_> {
    let mut r = vec![];
    for p in w.panels.values().filter(|p| (p["side"] != "左") == right) {
        if let Some(t) = p["title"].as_str().filter(|t| !t.is_empty()) {
            r.push(Row_::Head(t.into()));
        }
        for i in p["items"].as_array().into_iter().flatten() {
            let (l, of) = (i["label"].as_str().unwrap_or(""), i["of"].as_str().unwrap_or(""));
            let v = of.rsplit_once('.').and_then(|(n, k)| w.things.get(n)?.props.get(k));
            let c = i["color"]
                .as_str()
                .and_then(|c| u32::from_str_radix(c.strip_prefix('#')?, 16).ok())
                .map_or(TEXT, |v| [(v >> 16) as u8, (v >> 8) as u8, v as u8]);
            let big = i["size"] == "大";
            let head = if l.is_empty() { String::new() } else { format!("{l}：") };
            match i["type"].as_str().unwrap_or("") {
                "条" => r.push(Row_::Bar(
                    l.into(),
                    v.and_then(|v| v.as_f64()).unwrap_or(0.0).round() as f32,
                    i["max"].as_f64().unwrap_or(100.0) as f32,
                )),
                "数" => r.push(Row_::Text(
                    format!(
                        "{head}{}{}",
                        v.map(soapera::world::show).unwrap_or_default(),
                        i["unit"].as_str().unwrap_or("")
                    ),
                    c,
                    big,
                )),
                "字" => r.push(Row_::Text(i["text"].as_str().unwrap_or("").into(), c, big)),
                "按钮" => r.push(Row_::Btn(l.into(), Act::Does(i["does"].as_str().unwrap_or(l).into()))),
                "图" => match r.last_mut() {
                    Some(Row_::Icons(v)) => v.push((of.into(), l.into())),
                    _ => r.push(Row_::Icons(vec![(of.into(), l.into())])),
                },
                "列表" => {
                    let has: Vec<_> = w
                        .things
                        .iter()
                        .filter(|(_, t)| (t.holder == of || t.place == of) && !t.hidden)
                        .map(|(n, _)| n.clone())
                        .collect();
                    r.push(Row_::Text(
                        format!("{head}{}", if has.is_empty() { "没有".into() } else { has.join("、") }),
                        c,
                        big,
                    ));
                }
                _ => {}
            }
        }
    }
    r
}

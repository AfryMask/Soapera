//! 站位、堵路、拿东西的规矩。
use super::*;
fn hall() -> World {
    let mut w = World::default();
    let tile = |solid| Tile { solid, ..Default::default() };
    let rows = ["#########", "#.......#", "#.......#", "#.......#", "####.####", "#.......#", "#########"]
        .map(String::from)
        .to_vec();
    w.art.insert(
        "厅".into(),
        Art {
            layout: Some(Layout {
                tiles: BTreeMap::from([("#".into(), tile(true)), (".".into(), tile(false))]),
                ground: ".".into(),
                rows,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    w.things.insert("厅".into(), Thing::default());
    w
}
fn put(w: &mut World, n: &str, man: bool, at: Value) -> [i32; 2] {
    w.things.insert(n.into(), Thing { place: "厅".into(), actor: man.then(Actor::default), ..Default::default() });
    let p = w.locate(n, "厅", &at).unwrap().unwrap();
    w.things.get_mut(n).unwrap().pos = Some(p);
    p
}
#[test]
fn apart() {
    let mut w = hall();
    let a = put(&mut w, "甲", true, serde_json::json!([4, 2]));
    // 点名要摆在人脚下、摆在人跟前，都得让开，画出来也不叠
    for (n, at) in [("灯", serde_json::json!([4, 2])), ("箱", serde_json::json!("甲"))] {
        let p = put(&mut w, n, false, at);
        assert!(p != a && !w.crowd("厅", p, n), "{n} {p:?}");
    }
    // 人踩不上东西，也不会被摆到东西上
    let p = w.things["灯"].pos.unwrap();
    assert!(!w.free("厅", p, "甲"));
    assert!(put(&mut w, "乙", true, serde_json::json!("灯")) != p);
    // 大件占左右，走路绕开
    w.art.insert("缸".into(), Art { frames: vec![vec![".".repeat(32); 32]], ..Default::default() });
    for n in ["箱", "乙"] {
        w.things.remove(n);
    }
    w.things.get_mut("甲").unwrap().pos = Some([7, 1]);
    let p = put(&mut w, "缸", false, serde_json::json!([3, 2]));
    assert!(!w.free("厅", [p[0] + 1, p[1]], "甲"));
    // 过道口的东西不把路堵死
    w.things.insert("信".into(), Thing { place: "厅".into(), pos: Some([4, 4]), ..Default::default() });
    assert!(w.free("厅", [4, 4], "甲"));
    assert!(!w.path("厅", [4, 3], [6, 5], &[], "").is_empty());
    // 人站在过道口就真堵住了，还说得出是谁
    assert!(w.blocked("厅", [4, 3], [6, 5], "甲").is_empty());
    w.things.insert(
        "丙".into(),
        Thing { place: "厅".into(), pos: Some([4, 4]), actor: Some(Actor::default()), ..Default::default() },
    );
    assert!(!w.free("厅", [4, 4], "甲"));
    assert_eq!(w.blocked("厅", [4, 3], [6, 5], "甲"), ["丙"]);
    w.things.insert(
        "丁".into(),
        Thing { place: "厅".into(), pos: Some([5, 5]), actor: Some(Actor::default()), ..Default::default() },
    );
    w.things.insert(
        "戊".into(),
        Thing { place: "厅".into(), pos: Some([4, 2]), actor: Some(Actor::default()), ..Default::default() },
    );
    assert_eq!(w.blocked("厅", [4, 1], [4, 5], "甲"), ["丙"]);
    // 在人身上的不占地方
    w.things.get_mut("灯").unwrap().holder = "甲".into();
    assert!(!w.inside("厅").contains(&"灯".to_string()));
}
#[test]
fn door() {
    let mut w = hall();
    let l = w.art.get_mut("厅").unwrap().layout.as_mut().unwrap();
    l.tiles.insert("G".into(), Tile { name: "洞".into(), ..Default::default() });
    (l.rows[0], l.rows[1]) = ("###GG####".into(), "#..GG...#".into());
    l.big.insert("坑".into(), Big { size: [2, 2], at: vec![[6, 2]], solid: true, ..Default::default() });
    assert!(l.solid([7, 3]) && !l.solid([5, 3]));
    // 两格宽的门，摆歪了也嵌进洞口，正好盖住那两格
    let l = w.art.get_mut("厅").unwrap().layout.as_mut().unwrap();
    l.big.insert("门洞".into(), Big { size: [1, 1], at: vec![[7, 0]], ..Default::default() });
    assert!(!l.solid([7, 0]) && l.solid([6, 0]));
    l.big.remove("门洞");
    w.art.insert("门".into(), Art { frames: vec![vec!["a".repeat(32); 32]], ..Default::default() });
    w.things.insert("门".into(), Thing { place: "厅".into(), pos: Some([4, 0]), ..Default::default() });
    w.snug("门");
    let p = w.things["门"].pos.unwrap();
    assert_eq!((p, w.frame("门", p)), ([3, 1], [48, 0, 80, 32]));
    // 没另起图块、只是墙上留了空当的，也认得出来
    let l = w.art.get_mut("厅").unwrap().layout.as_mut().unwrap();
    (l.rows[0], l.rows[1]) = ("#########".into(), "###..####".into());
    l.rows[2] = "#.......#".into();
    assert_eq!((l.hole([4, 1]), l.hole([4, 5])), (Some([3, 1, 2, 1]), None));
    (l.rows[0], l.rows[1]) = ("###GG####".into(), "#..GG...#".into());
    assert!(!w.free("厅", [3, 1], "甲") && !w.free("厅", [4, 1], "甲") && w.free("厅", [5, 1], "甲"));
}
#[test]
fn step_over() {
    let mut w = hall();
    for (n, x) in [("昏", 2), ("死", 4), ("箱", 6)] {
        w.things.insert(
            n.into(),
            Thing {
                place: "厅".into(),
                pos: Some([x, 2]),
                actor: (n == "昏").then(Actor::default),
                down: n != "箱",
                body: n == "死",
                ..Default::default()
            },
        );
    }
    assert!(w.free("厅", [2, 2], "甲") && w.free("厅", [4, 2], "甲") && !w.free("厅", [6, 2], "甲"));
    assert_eq!(w.path("厅", [1, 2], [5, 2], &[], "").len(), 4);
    // 人站上去，尸体也不会被挤走
    put(&mut w, "甲", true, serde_json::json!([4, 2]));
    w.settle("厅");
    assert_eq!((w.things["甲"].pos, w.things["死"].pos), (Some([4, 2]), Some([4, 2])));
}
#[test]
fn giant() {
    let mut w = hall();
    put(&mut w, "甲", true, serde_json::json!([1, 1]));
    put(&mut w, "巨人", true, serde_json::json!([4, 3]));
    w.things.get_mut("巨人").unwrap().actor.as_mut().unwrap().size = 2;
    // 占两格，两格都过不去，紧挨着的两边能站
    assert_eq!(w.cells_of("巨人"), [[4, 3], [5, 3]]);
    assert!(!w.free("厅", [4, 3], "甲") && !w.free("厅", [5, 3], "甲"));
    w.things.get_mut("甲").unwrap().pos = Some([6, 3]);
    // 甲在他右边，他往右一步就撞上；往左能走
    assert!(!w.free("厅", [5, 3], "巨人") && w.free("厅", [3, 3], "巨人"));
    assert_eq!(w.beside("甲"), ["巨人"]);
    w.things.get_mut("甲").unwrap().face = [-1, 0];
    assert!(w.facing("甲").contains("正前方是巨人"));
}
#[test]
fn hilt() {
    let mut w = hall();
    // 同一把剑，柄在右下的和画反了的，拿起来都是柄在手心、尖朝前
    let sword: Vec<String> = [
        "a.........",
        ".a........",
        "..a.......",
        "...a......",
        "....a..a..",
        ".....aaa..",
        ".....aa...",
        "....a..a..",
        "........a.",
        ".........a",
    ]
    .map(String::from)
    .to_vec();
    let back: Vec<String> = sword.iter().map(|r| r.chars().rev().collect()).collect();
    put(&mut w, "甲", true, serde_json::json!([4, 2]));
    for (n, f) in [("剑", sword), ("反剑", back)] {
        w.art.insert(n.into(), Art { frames: vec![f], ..Default::default() });
        w.things.insert(n.into(), Thing { holder: "甲".into(), hand: true, ..Default::default() });
        assert_eq!(w.mirror(n), n == "反剑");
        let ([dx, dy], front) = w.lean_of(n);
        // 柄头在身子前头一点，剑尖在更前头、更高
        assert!(front && (4..=8).contains(&dx) && (4..=8).contains(&dy), "{n} {dx} {dy}");
        w.things.remove(n);
    }
}
#[test]
fn carry() {
    let mut w = hall();
    let a = put(&mut w, "大哥", true, serde_json::json!([4, 2]));
    put(&mut w, "小妹", true, serde_json::json!([6, 2]));
    put(&mut w, "猫", true, serde_json::json!([1, 1]));
    for (n, h) in [("小妹", "大哥"), ("猫", "小妹")] {
        let t = w.things.get_mut(n).unwrap();
        (t.holder, t.place, t.pos) = (h.into(), String::new(), None);
    }
    // 跟着背他的人算，听得见，不占格子
    assert_eq!(w.under("猫"), ["小妹", "大哥"]);
    assert_eq!((w.pos_of("猫"), w.place_of("猫")), (Some(a), "厅".to_string()));
    assert_eq!(w.present("厅").len(), 3);
    assert_eq!(w.beside("猫").len(), 2);
    w.witness("厅", "大哥", |_| "喊了一声".into());
    assert_eq!(w.actor("小妹").unwrap().memory.len(), 1);
    assert!(w.free("厅", [6, 2], "大哥"));
    // 放下来，落在他旁边
    w.things.get_mut("小妹").unwrap().holder.clear();
    let p = put(&mut w, "小妹", true, serde_json::json!("大哥"));
    assert!(p != a && (p[0] - a[0]).abs().max((p[1] - a[1]).abs()) <= 2, "{p:?}");
}
/// 墙上的门洞认得准；画成大件的门洞换成真洞，边上的豁口补上；大小不合的门板拉齐嵌进去
#[test]
fn gate() {
    let mut w = hall();
    let l = w.art.get_mut("厅").unwrap().layout.as_mut().unwrap();
    let wall = |name: &str| Tile { name: name.into(), solid: true, ..Default::default() };
    l.tiles.insert("W".into(), wall("城墙面"));
    l.tiles.insert("T".into(), wall("墙顶"));
    l.rows =
        ["TTTTTTTTTT", "WWWWWWWWWW", "WWW....WWW", "WWW....WWW", "..........", ".........."].map(Into::into).into();
    l.big.insert("城门洞".into(), Big { size: [2, 2], at: vec![[4, 2]], ..Default::default() });
    l.mason();
    assert!(l.big.is_empty() && l.rows[2] == "WWWW..WWWW" && l.rows[3] == "WWWW..WWWW", "{:?}", l.rows);
    assert_eq!((l.holes(), l.hole([5, 3])), (vec![[4, 2, 2, 2]], Some([4, 2, 2, 2])));
    let old = l.rows.clone();
    l.mason();
    assert_eq!(l.rows, old);
    // 开到墙顶的也算；四面是墙的小屋子不算
    l.rows = ["TTTTTTTTTT", "WW..WWWWWW", "WW..WW..WW", "......W..W", "......WWWW"].map(Into::into).into();
    assert_eq!(l.holes(), vec![[2, 1, 2, 2]]);
    l.rows = old;
    w.art.insert("城门".into(), Art { frames: vec![vec!["a".repeat(48); 48]], ..Default::default() });
    w.things.insert("城门".into(), Thing { place: "厅".into(), pos: Some([5, 3]), ..Default::default() });
    w.snug("城门");
    let f = &w.art["城门"].frames[0];
    assert_eq!((f.len(), f[0].len(), &f[0][..1], &f[31][..1], w.things["城门"].pos), (32, 32, ".", "a", Some([4, 3])));
}
/// 城墙砌高了削到三行，东西跟着挪；城楼上挤不下，也不会隔着墙掉进门洞
#[test]
fn tall_wall() {
    let mut w = hall();
    let l = w.art.get_mut("厅").unwrap().layout.as_mut().unwrap();
    l.tiles.insert("W".into(), Tile { name: "城墙".into(), solid: true, edge: "城墙".into(), ..Default::default() });
    let wall = "WWWWWWWWWW";
    let gate = "WWWW...WWW";
    l.rows =
        ["..........", "..........", wall, wall, gate, gate, gate, "..........", ".........."].map(Into::into).into();
    l.spots = BTreeMap::from([("城楼".into(), [5, 1]), ("门外".into(), [5, 7])]);
    l.big.insert("城楼".into(), Big { size: [2, 2], at: vec![[0, 0]], solid: true, ..Default::default() });
    l.big.insert("旗".into(), Big { size: [1, 1], at: vec![[8, 6]], ..Default::default() });
    w.things.insert("兵".into(), Thing { place: "厅".into(), pos: Some([5, 7]), ..Default::default() });
    w.things.insert("楼上".into(), Thing { place: "厅".into(), pos: Some([5, 1]), ..Default::default() });
    w.tidy();
    let l = w.layout("厅").unwrap();
    assert_eq!(l.rows[1..6], ["..........", wall, gate, gate, ".........."], "{:?}", l.rows);
    assert_eq!(
        (l.spots["门外"], l.spots["城楼"], l.big["旗"].at[0], l.big["城楼"].at[0]),
        ([5, 5], [5, 1], [8, 4], [0, 0])
    );
    assert_eq!((w.things["兵"].pos, w.things["楼上"].pos), (Some([5, 5]), Some([5, 1])));
    for i in 0..7 {
        w.things.insert(
            format!("人{i}"),
            Thing { place: "厅".into(), actor: Some(Actor::default()), ..Default::default() },
        );
        let p = w.locate(&format!("人{i}"), "厅", &Value::from("城楼")).unwrap().unwrap();
        assert!(p[1] < 2, "第 {i} 个掉到了 {p:?}");
        w.things.get_mut(&format!("人{i}")).unwrap().pos = Some(p);
    }
}
#[test]
fn ride() {
    let mut w = hall();
    put(&mut w, "甲", true, serde_json::json!([1, 1]));
    put(&mut w, "马", false, serde_json::json!([4, 2]));
    // 马背在离地 12 个点的地方，头高出来一截
    let mut px = vec![format!("{}{}", "k".repeat(8), ".".repeat(24)); 12];
    px.extend(vec!["k".repeat(32); 12]);
    w.art.insert("马".into(), Art { frames: vec![px], ..Default::default() });
    let on = |w: &mut World| {
        let t = w.things.get_mut("甲").unwrap();
        (t.holder, t.pos, t.place) = ("马".into(), None, String::new());
    };
    on(&mut w);
    assert_eq!(w.steed("甲"), None);
    w.things.get_mut("马").unwrap().ride = 2.5;
    assert_eq!(w.steed("甲").as_deref(), Some("马"));
    assert_eq!((w.pos_of("甲"), w.lean_of("甲")), (Some([4, 2]), ([0, 5], true)));
    // 马脚下那格不算被自己堵着；马倒了就骑不成
    assert!(w.free("厅", [5, 2], "马"));
    w.things.get_mut("马").unwrap().down = true;
    assert_eq!(w.steed("甲"), None);
}

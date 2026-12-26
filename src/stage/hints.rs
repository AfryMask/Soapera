//! 派活的时候替导演多交代一句：手里的东西画多大、门窗多宽、人变了样要重画。
use crate::world::World;

/// 这份活里有拿在手里的，说清楚该多大：不说就常画得跟人一样宽
pub(super) fn held(w: &World, name: &str, text: &str) -> String {
    let v: Vec<_> = w
        .things
        .iter()
        .filter(|(n, t)| {
            t.hand && t.actor.is_none() && if name.is_empty() { text.contains(n.as_str()) } else { *n == name }
        })
        .map(|(n, _)| format!("“{n}”"))
        .collect();
    // 大个子手里的东西跟着大
    let k = w
        .things
        .iter()
        .filter(|(n, t)| t.hand && if name.is_empty() { text.contains(n.as_str()) } else { *n == name })
        .map(|(_, t)| w.big(&t.holder))
        .max()
        .unwrap_or(1);
    if v.is_empty() {
        String::new()
    } else {
        format!(
            "\n{}是拿在手里的，人才 {} 宽，头才 {} 宽：帽子、碗、灯、信这些连描边画 {} 到 {} 个点大，刀、枪、棍画 {} 到 {} 个点长，尖冲左上、柄在右下；画布 {c}×{c}，四周空着。手握的那一点写进 hold。",
            v.join("、"),
            16 * k,
            9 * k,
            7 * k,
            9 * k,
            12 * k,
            16 * k,
            c = 16 * k
        )
    }
}
/// 这份活里要画的门窗：点了名的，或者话里提到的
pub(super) fn doors(w: &World, name: &str, text: &str) -> Vec<String> {
    w.things
        .keys()
        .filter(|n| {
            if name.is_empty() {
                text.contains(&format!("“{n}”")) || text.contains(&format!("「{n}」"))
            } else {
                *n == name
            }
        })
        .filter(|n| !matches!(w.opening(n), Some(None)))
        .cloned()
        .collect()
}
/// 脱帽子、换衣裳、剃头这类，做成了人就变样。提醒导演把画也改了，别光用嘴说
pub fn changes(who: &str, text: &str) -> String {
    let hit = [
        "脱",
        "摘",
        "戴",
        "穿",
        "披上",
        "换上",
        "换了",
        "换衣",
        "换装",
        "蒙面",
        "蒙上",
        "易容",
        "乔装",
        "剃",
        "剪头",
        "剪发",
        "散开头发",
        "束发",
        "化妆",
        "变身",
        "变成",
        "撕开衣",
        "撕掉",
    ]
    .iter()
    .any(|k| text.contains(k))
        && ![
            "摆脱", "脱身", "脱险", "脱离", "逃脱", "挣脱", "拆穿", "看穿", "揭穿", "穿过", "穿越", "穿行", "贯穿",
            "刺穿", "射穿", "打穿",
        ]
        .iter()
        .any(|k| text.contains(k));
    if hit {
        format!(
            "\n  （这一下要是成了，{who}的样子就变了：同一批里用 set_actor 改{who}的 appearance，把整个长相写全，只动变了的那处，引擎马上照着改画；脱下来、摘下来的那样东西，用 set 放到他手里，再叫道具组画。光用旁白说，画面上不会变）"
        )
    } else {
        String::new()
    }
}

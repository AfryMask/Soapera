//! 收画：查一遍道具组交的像素，小错就近补上，大错退回去。
use super::*;

pub(super) fn colour(c: &str) -> Option<[u8; 4]> {
    let h = c.strip_prefix('#').filter(|h| h.len() == 6 && h.is_ascii())?;
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8, 255])
}
/// 一格画。错一两个点、多一两个字符，就近补上，不为这点事整份退回去重画
pub(super) fn sheet(
    name: &str,
    v: &Value,
    known: &dyn Fn(&str) -> bool,
    exact: Option<usize>,
) -> Result<Vec<String>, String> {
    let mut r: Vec<Vec<char>> =
        v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(|s| s.chars().collect())).collect();
    let mut many = std::collections::HashMap::<usize, usize>::new();
    r.iter().for_each(|l| *many.entry(l.len()).or_default() += 1);
    let w = exact.unwrap_or_else(|| many.iter().max_by_key(|(w, n)| (**n, **w)).map_or(0, |(w, _)| *w));
    if r.is_empty() || w == 0 || w > 96 || r.len() > 96 {
        return Err(format!("“{name}”是空的，或者超过 96 像素"));
    }
    if let Some(e) = exact {
        if r.len().abs_diff(e) > 1 {
            return Err(format!("“{name}”要 {e} 行，现在是 {} 行", r.len()));
        }
        while r.len() < e {
            r.push(r.last().unwrap().clone());
        }
        r.truncate(e);
    }
    let bad: Vec<_> = r
        .iter()
        .enumerate()
        .filter(|(_, l)| l.len().abs_diff(w) > 2 || l.is_empty())
        .map(|(i, l)| format!("第{}行{}个", i + 1, l.len()))
        .take(8)
        .collect();
    if !bad.is_empty() {
        return Err(format!("“{name}”每行要 {w} 个字符，这几行不对：{}", bad.join("、")));
    }
    for l in &mut r {
        let end = *l.last().unwrap();
        l.resize(w, end);
    }
    let ok = |c: char| c == '.' || known(&c.to_string());
    let odd: Vec<char> = r.iter().flatten().copied().filter(|c| !ok(*c)).collect();
    if odd.len() * 12 > w * r.len() {
        let odd: std::collections::BTreeSet<char> = odd.into_iter().collect();
        return Err(format!("“{name}”里这些字符不在颜色表里：{}", odd.into_iter().collect::<String>()));
    }
    for y in 0..r.len() {
        for x in 0..w {
            if !ok(r[y][x]) {
                // 左边、上边的已经补好了，右边、下边的要是也错就不看
                let by = [
                    (x > 0).then(|| r[y][x.max(1) - 1]),
                    (y > 0).then(|| r[y.max(1) - 1][x]),
                    r[y].get(x + 1).copied(),
                    r.get(y + 1).map(|l| l[x]),
                ];
                r[y][x] = by.into_iter().flatten().find(|c| ok(*c)).unwrap_or('.');
            }
        }
    }
    Ok(r.into_iter().map(|l| l.into_iter().collect()).collect())
}
/// 交上来的大件
pub(super) fn bigs(v: &Value, known: &dyn Fn(&str) -> bool) -> Result<BTreeMap<String, Big>, String> {
    let mut out = BTreeMap::new();
    for (k, b) in v.as_object().into_iter().flatten() {
        let mut px = if b["px"].is_array() { sheet(&format!("大件{k}"), &b["px"], known, None)? } else { vec![] };
        if !px.is_empty() {
            crate::letters::write(&mut px, &b["write"], known)?;
        }
        let two = |v: &Value| [0, 1].map(|i| v[i].as_i64().unwrap_or(-1) as i32);
        out.insert(
            k.clone(),
            Big {
                size: two(&b["size"]),
                at: b["at"].as_array().into_iter().flatten().map(two).collect(),
                solid: b["solid"] == true,
                px,
                desc: b["desc"].as_str().unwrap_or("").into(),
            },
        );
    }
    Ok(out)
}
pub(super) fn room(k: &str, b: &Big, w: i32, h: i32) -> Result<(), String> {
    if !(1..=6).contains(&b.size[0]) || !(1..=6).contains(&b.size[1]) {
        return Err(format!("大件“{k}”的 size 写几格宽、几格高，各 1 到 6"));
    }
    match b.at.iter().find(|p| p[0] < 0 || p[1] < 0 || p[0] + b.size[0] > w || p[1] + b.size[1] > h) {
        Some(p) => Err(format!(
            "大件“{k}”左上角放在 {p:?} 就出了地图，地图 {w} 列 {h} 行，它占 {} 列 {} 行",
            b.size[0], b.size[1]
        )),
        None => Ok(()),
    }
}
/// 弹坑、树、车别压在沟上，也别互相压着：往旁边挪一两格。桥和船本来就该在沟上
pub(super) fn clear_ditch(l: &mut Layout) {
    let names: Vec<String> = l
        .big
        .keys()
        .filter(|k| !["桥", "船", "筏", "板", "梯", "荷", "闸", "码头", "栈"].iter().any(|c| k.contains(c)))
        .cloned()
        .collect();
    for k in names {
        for i in 0..l.big[&k].at.len() {
            let ([w, h], [x, y]) = (l.big[&k].size, l.big[&k].at[i]);
            let cost = |p: [i32; 2]| -> Option<i32> {
                let mut n = 0;
                for q in (0..h).flat_map(|b| (0..w).map(move |a| [p[0] + a, p[1] + b])) {
                    n += (l.tile(q)?.1.edge == "沉") as i32 * 2
                        + (p != [x, y] && l.spots.values().any(|s| *s == q)) as i32 * 4;
                    // 原先在平地上的不挪进墙里，原先贴墙的不挪出来
                    n += (l.tile(q)?.1.solid != l.tile([x + q[0] - p[0], y + q[1] - p[1]])?.1.solid) as i32 * 2;
                }
                for (o, b) in
                    l.big.iter().flat_map(|(o, b)| b.at.iter().enumerate().map(move |(j, a)| ((o, j), (a, b.size))))
                {
                    if (o.0 != &k || o.1 != i)
                        && p != [x, y]
                        && p[0] < b.0[0] + b.1[0]
                        && b.0[0] < p[0] + w
                        && p[1] < b.0[1] + b.1[1]
                        && b.0[1] < p[1] + h
                    {
                        n += 4;
                    }
                }
                Some(n)
            };
            if cost([x, y]).is_none_or(|n| n == 0) {
                continue;
            }
            let mut to: Vec<[i32; 2]> = (-3..=3).flat_map(|b| (-3..=3).map(move |a| [x + a, y + b])).collect();
            to.sort_by_key(|p| (p[0] - x).pow(2) + (p[1] - y).pow(2));
            if let Some(p) = to.into_iter().find(|p| cost(*p) == Some(0)) {
                l.big.get_mut(&k).unwrap().at[i] = p;
            }
        }
    }
}
/// 裁成正好那么大：差几个点的居中靠底补上，差多了退回去
pub(super) fn fit(k: &str, px: &[String], w: usize, h: usize) -> Result<Vec<String>, String> {
    let (pw, ph) = (px[0].chars().count(), px.len());
    if pw.abs_diff(w) > 4 || ph.abs_diff(h) > 4 {
        return Err(format!("“{k}”要画成 {w}×{h}，现在是 {pw}×{ph}"));
    }
    let side = w.saturating_sub(pw) / 2;
    let mut out = vec![".".repeat(w); h.saturating_sub(ph)];
    out.extend(px[ph.saturating_sub(h)..].iter().map(|r| {
        let r: String = ".".repeat(side) + &r.chars().take(w).collect::<String>();
        let n = r.chars().count();
        r + &".".repeat(w - n)
    }));
    Ok(out)
}
/// 两张画一样大
fn same(a: &Art, b: &Art) -> bool {
    let size = |a: &Art| a.frames.first().map(|f| (f[0].chars().count(), f.len()));
    size(a) == size(b)
}
pub(super) fn draw(w: &mut World, a: &Value) -> Out {
    let me = st(a, "name").to_string();
    let mut extra = BTreeMap::new();
    for (k, v) in a["palette"].as_object().unwrap_or(&Map::new()) {
        if k.chars().count() != 1 || k == "." || v.as_str().and_then(colour).is_none() {
            return Err(format!("颜色“{k}”要写成一个字符配 #rrggbb，“.”留给透明"));
        }
        extra.insert(k.clone(), v.as_str().unwrap().to_string());
    }
    if me == "颜色" {
        if extra.len() < 8 {
            return Err("共用的颜色表至少 8 种".into());
        }
        w.palette = extra;
        return text("颜色表定了");
    }
    // 导演常常先叫画、后登记，画就先收着；地图要有地方才摆得进去
    if a["map"].is_object() && !w.drafts.contains_key(&me) {
        has(w, &me)?;
    }
    if me.is_empty() {
        return Err("要写 name".into());
    }
    let shared = w.palette.clone();
    let known = |c: &str| shared.contains_key(c) || extra.contains_key(c);
    let mut art = Art { palette: extra.clone(), ..Default::default() };
    // 人的正面、背影，跟在侧面后头交
    if w.actor(&me).is_some() && ["front", "back"].iter().any(|k| a[*k].is_array()) {
        let old = w.art.get(&me).cloned().unwrap_or_default();
        let side = if a["frames"].is_array() { &a["frames"][0] } else { &Value::Null };
        let (pw, ph) = match (side.as_array(), old.frames.first()) {
            (Some(v), _) if !v.is_empty() => (v[0].as_str().unwrap_or("").chars().count(), v.len()),
            (_, Some(f)) => (f[0].chars().count(), f.len()),
            _ => return Err("先交 frames，再交 front、back".into()),
        };
        // 侧面用的颜色还得留着
        let mut palette = old.palette.clone();
        palette.extend(extra.clone());
        let known = |c: &str| shared.contains_key(c) || palette.contains_key(c);
        let get = |k: &str, n: &str| match a[k].is_array() {
            true => fit(n, &sheet(n, &a[k], &known, None)?, pw, ph).map(Some),
            false => Ok(None),
        };
        let (front, back) = (get("front", &format!("{me}的正面"))?, get("back", &format!("{me}的背影"))?);
        let keep = w.art.entry(me.clone()).or_default();
        keep.palette = palette;
        keep.front = front.unwrap_or(std::mem::take(&mut keep.front));
        keep.back = back.unwrap_or(std::mem::take(&mut keep.back));
        w.rev += 1;
        if !a["frames"].is_array() {
            return text("收下了，不用看样，只回“好”");
        }
    }
    if a["map"].is_object() {
        let m = &a["map"];
        // 只交图块：往打样里填，或者改已经画好的
        if m["rows"].as_array().is_none_or(|r| r.is_empty()) {
            let mut tiles = vec![];
            for (k, t) in m["tiles"].as_object().into_iter().flatten() {
                tiles.push((k.clone(), sheet(&format!("图块{k}"), &t["px"], &known, Some(16))?));
            }
            let mut bigs = bigs(&m["big"], &known)?;
            let draft = w.drafts.contains_key(&me);
            let art = if draft { w.drafts.get_mut(&me).map(|d| &mut d.0) } else { w.art.get_mut(&me) }
                .ok_or("这张地图还没打样，先把 rows、tiles、spots 交上来")?;
            let l = art.layout.as_mut().ok_or("这不是地图")?;
            // 画好的地图上改一处：新图块换到哪几格
            let mut put = vec![];
            for (k, v) in m["put"].as_object().into_iter().flatten().filter(|_| !draft) {
                for p in v.as_array().into_iter().flatten() {
                    let (x, y) = (p[0].as_u64().unwrap_or(999) as usize, p[1].as_u64().unwrap_or(999) as usize);
                    if k.chars().count() != 1
                        || !(l.tiles.contains_key(k) || tiles.iter().any(|t| t.0 == *k))
                        || l.rows.get(y).is_none_or(|r| x >= r.chars().count())
                    {
                        return Err(format!("put 里“{k}”{p} 不对：图块要有，格子要在图里"));
                    }
                    put.push((k.chars().next().unwrap(), x, y));
                }
            }
            for (k, _) in tiles.iter().filter(|(k, _)| put.iter().any(|p| p.0.to_string() == *k)) {
                let t = &m["tiles"][k];
                let e = l.tiles.entry(k.clone()).or_default();
                (e.name, e.solid) = (
                    t["name"].as_str().unwrap_or(if e.name.is_empty() { k } else { &e.name }).to_string(),
                    t["solid"].as_bool().unwrap_or(e.solid),
                );
            }
            if let Some((k, _)) = tiles.iter().find(|(k, _)| !l.tiles.contains_key(k)) {
                return Err(format!(
                    "这张地图里没有图块“{k}”，新加的要用 put 写放在哪几格。有的：{}",
                    l.tiles.iter().map(|(k, t)| format!("{k}={}", t.name)).collect::<Vec<_>>().join("、")
                ));
            }
            let wide = l.rows[0].chars().count() as i32;
            for (k, b) in &mut bigs {
                if let Some(o) = l.big.get(k) {
                    // 没提的照旧
                    let (o, v) = (o.clone(), &m["big"][k]);
                    b.size = if v["size"].is_array() { b.size } else { o.size };
                    b.at = if v["at"].is_array() { b.at.clone() } else { o.at };
                    b.solid = v["solid"].as_bool().unwrap_or(o.solid);
                    b.desc = if b.desc.is_empty() { o.desc } else { b.desc.clone() };
                    if b.px.is_empty() {
                        b.px = o.px;
                    }
                }
                room(k, b, wide, l.rows.len() as i32)?;
                if b.px.is_empty() {
                    return Err(format!("大件“{k}”要写 px"));
                }
                b.px = fit(k, &b.px, b.size[0] as usize * 16, b.size[1] as usize * 16)?;
            }
            let moved = !draft && !bigs.is_empty();
            l.big.extend(bigs);
            for (k, px) in tiles {
                l.tiles.get_mut(&k).unwrap().px = px;
            }
            art.palette.extend(extra.clone());
            for (k, x, y) in &put {
                l.rows[*y] = l.rows[*y].chars().enumerate().map(|(i, c)| if i == *x { *k } else { c }).collect();
            }
            let left = l.blank().len();
            if draft && left == 0 {
                let (art, _) = w.drafts.remove(&me).unwrap();
                w.art.insert(me.clone(), art);
                w.settle(&me);
            }
            if !put.is_empty() || moved {
                w.settle(&me);
            }
            w.rev += 1;
            return text("收下了");
        }
        // 改打样或者改画好的地图：没提的照旧，不用整份重交
        let old = w
            .drafts
            .get(&me)
            .map(|d| &d.0)
            .or(w.art.get(&me))
            .filter(|_| m["tiles"].as_object().is_none_or(|t| t.is_empty()))
            .cloned();
        let mut l = Layout { ground: m["ground"].as_str().unwrap_or("").into(), ..Default::default() };
        if let Some(o) = old {
            let q = o.layout.ok_or("这不是地图")?;
            if l.ground.is_empty() {
                l.ground = q.ground;
            }
            l.tiles = q.tiles;
            l.big = q.big;
            if m["spots"].as_object().is_none_or(|t| t.is_empty()) {
                l.spots = q.spots.clone();
            }
            for (k, c) in o.palette {
                art.palette.entry(k).or_insert(c);
            }
        }
        for (k, t) in m["tiles"].as_object().into_iter().flatten() {
            let name = t["name"].as_str().unwrap_or(k).to_string();
            l.tiles.insert(
                k.clone(),
                Tile {
                    solid: t["solid"] == true,
                    px: if t["px"].is_array() {
                        sheet(&format!("图块{k}（{name}）"), &t["px"], &known, Some(16))?
                    } else {
                        vec![]
                    },
                    desc: t["desc"].as_str().unwrap_or("").into(),
                    edge: t["edge"]
                        .as_str()
                        .filter(|e| ["平", "沉", "高", "墙", "城墙"].contains(e))
                        .unwrap_or("")
                        .into(),
                    name,
                },
            );
        }
        // 大件切成左上、右上几块的，早晚拼岔，退回去改成整张
        let cut: std::collections::BTreeSet<String> = l
            .tiles
            .values()
            .filter_map(|t| ["左上", "右上", "左下", "右下"].iter().find_map(|c| t.name.strip_suffix(c)))
            .map(Into::into)
            .collect();
        if !cut.is_empty() {
            return Err(format!(
                "“{}”别切成几个图块，写进 big，整张画、整张贴。把 tiles、rows 里那几块去掉，整份重交",
                cut.into_iter().collect::<Vec<_>>().join("、")
            ));
        }
        l.big.extend(bigs(&m["big"], &known)?);
        l.rows = m["rows"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(Into::into)).collect();
        let wide = l.rows.first().map_or(0, |r| r.chars().count());
        if !(10..=60).contains(&wide) || !(8..=40).contains(&l.rows.len()) {
            return Err("地图要 10 到 60 列、8 到 40 行".into());
        }
        if let Some((i, r)) = l.rows.iter().enumerate().find(|(_, r)| r.chars().count() != wide) {
            return Err(format!("地图每行要 {wide} 块，第 {} 行是 {} 块", i + 1, r.chars().count()));
        }
        for (k, b) in &mut l.big {
            room(k, b, wide as i32, l.rows.len() as i32)?;
            if !b.px.is_empty() {
                b.px = fit(k, &b.px, b.size[0] as usize * 16, b.size[1] as usize * 16)?;
            }
        }
        l.mason();
        clear_ditch(&mut l);
        let odd: std::collections::BTreeSet<_> = l
            .rows
            .iter()
            .flat_map(|r| r.chars())
            .chain(l.ground.chars())
            .filter(|c| !l.tiles.contains_key(&c.to_string()))
            .collect();
        if !odd.is_empty() || l.ground.chars().count() != 1 {
            return Err(format!("地图里用了没画的图块：{}", odd.into_iter().collect::<String>()));
        }
        for (k, p) in m["spots"].as_object().into_iter().flatten() {
            let q = [p[0].as_i64().unwrap_or(-1) as i32, p[1].as_i64().unwrap_or(-1) as i32];
            match l.tile(q) {
                None => return Err(format!("地名“{k}”{q:?}在地图外面")),
                Some((_, t)) if l.solid(q) => {
                    return Err(format!(
                        "地名“{k}”{q:?}落在挡路的“{}”上，挪到旁边能站人的格子",
                        if t.solid { &t.name } else { "大件" }
                    ));
                }
                _ => drop(l.spots.insert(k.clone(), q)),
            }
        }
        l.trim();
        // 站得住的地方要连成一片，不然走不过去
        let ok = |x: i32, y: i32| !l.solid([x, y]);
        if let Some(&from) = l.spots.values().next() {
            let (mut seen, mut todo) = (std::collections::HashSet::from([from]), vec![from]);
            while let Some([x, y]) = todo.pop() {
                for q in [[x + 1, y], [x - 1, y], [x, y + 1], [x, y - 1]] {
                    if ok(q[0], q[1]) && seen.insert(q) {
                        todo.push(q);
                    }
                }
            }
            // 城楼、屋顶、对岸走不过去是常事；大半都不通，才是画错了
            let cut: Vec<_> = l.spots.iter().filter(|(_, p)| !seen.contains(*p)).map(|(k, _)| k.clone()).collect();
            if cut.len() * 2 > l.spots.len() {
                return Err(format!(
                    "这些地名跟“{}”走不通，中间被挡死了：{}",
                    l.spots.keys().next().unwrap(),
                    cut.join("、")
                ));
            }
        } else {
            return Err("至少给三四个地名，导演要用".into());
        }
        // 有图块没画的，算打样，分成几份
        let blank = l.blank();
        if !blank.is_empty() {
            let mut left = blank;
            let mut parts = vec![];
            for (_, ks) in w.drafts.get(&me).filter(|_| m["parts"].is_null()).map(|d| &d.1).into_iter().flatten() {
                left.retain(|k| !ks.contains(k));
                parts.push((String::new(), ks.clone()));
            }
            for p in m["parts"].as_array().into_iter().flatten() {
                let ks: Vec<String> =
                    p["tiles"].as_str().unwrap_or("").chars().map(String::from).filter(|c| left.contains(c)).collect();
                left.retain(|k| !ks.contains(k));
                if !ks.is_empty() {
                    parts.push((p["what"].as_str().unwrap_or("").to_string(), ks));
                }
            }
            // 大件各画各的，小的两三样凑一份
            let (big, left): (Vec<String>, Vec<String>) = left.into_iter().partition(|k| k.starts_with("大件:"));
            let mut some: (i32, Vec<String>) = (0, vec![]);
            for k in big {
                let b = &l.big[&k["大件:".len()..]];
                let n = b.size[0] * b.size[1];
                if some.0 > 0 && some.0 + n > 4 {
                    parts.push(("大件".to_string(), std::mem::take(&mut some).1));
                }
                some.0 += n;
                some.1.push(k);
            }
            if !some.1.is_empty() {
                parts.push(("大件".to_string(), some.1));
            }
            parts.extend(left.chunks(4).map(|c| ("零散几块".to_string(), c.to_vec())));
            let n = parts.len();
            art.layout = Some(l);
            w.drafts.insert(me, (art, parts));
            return text(format!("打样收下了，分成 {n} 份去画。你先歇着，拼好了叫你看"));
        }
        art.layout = Some(l);
    } else {
        for (i, f) in a["frames"].as_array().into_iter().flatten().enumerate() {
            art.frames.push(sheet(&format!("{me}第{}帧", i + 1), f, &known, None)?);
        }
        art.left = w.actor(&me).is_some();
        let k = w.big(&me) as usize;
        if k > 1 && art.frames.iter().any(|f| f.len() != 24 * k || f[0].chars().count() != 16 * k) {
            return Err(format!("“{me}”是大个子，要画 {} 宽 {} 高，这张不是", 16 * k, 24 * k));
        }
        for f in &mut art.frames {
            crate::letters::write(f, &a["write"], &known)?;
        }
        let size = [art.frames.first().map_or(0, |f| f[0].chars().count()), art.frames.first().map_or(0, |f| f.len())];
        art.hold = a["hold"]
            .as_array()
            .filter(|v| v.len() == 2)
            .map(|v| [0, 1].map(|i| v[i].as_i64().unwrap_or(-1) as i32))
            .filter(|v| (0..2).all(|i| (0..size[i] as i32).contains(&v[i])));
        if art.frames.is_empty() {
            return Err("frames 和 map 总要有一样".into());
        }
    }
    let map = art.layout.is_some();
    // 新的正面、背影还没来，先留着旧的
    if let Some(old) = w.art.get(&me).filter(|o| art.left && same(o, &art)) {
        (art.front, art.back) = (old.front.clone(), old.back.clone());
        old.palette.iter().for_each(|(k, v)| {
            art.palette.entry(k.clone()).or_insert(v.clone());
        });
    }
    let more = art.left && (!a["front"].is_array() || !a["back"].is_array());
    w.art.insert(me.clone(), art);
    w.rev += 1;
    let lost = if map {
        w.settle(&me)
    } else {
        w.tidy();
        vec![]
    };
    if !w.things.contains_key(&me) {
        return text(format!(
            "收下了。不过账本里眼下没有叫“{me}”的，要是名字写岔了就按账本上的名字重交，没写岔就不用管"
        ));
    }
    if more {
        return text(
            "侧面收下了，他已经上台了。接着再用 draw 交他的 front（正面）和 back（背影），name 一样，不用再交 frames",
        );
    }
    text(format!(
        "收下了，不用看样，只回“好”{}",
        if lost.is_empty() {
            String::new()
        } else {
            format!("。导演原先想把{}摆在这张图上没有的地方，已经先随便放了", lost.join("、"))
        }
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mend() {
        let known = |c: &str| "ab".contains(c);
        let mut v = vec!["abababababababab".to_string(); 16];
        v[3] = "ababдbababababab".into(); // 混进一个不认识的
        v[5].push('a'); // 多一个
        v[6].pop(); // 少一个
        let r = sheet("砖", &json!(v), &known, Some(16)).unwrap();
        assert!(r.len() == 16 && r.iter().all(|l| l.chars().count() == 16 && l.chars().all(|c| "ab.".contains(c))));
        // 错得多了还是要退回去
        assert!(sheet("砖", &json!(vec!["дддддддддддддддд"; 16]), &known, Some(16)).is_err());
        assert!(sheet("砖", &json!(vec!["abab"; 16]), &known, Some(16)).is_err());
    }
}

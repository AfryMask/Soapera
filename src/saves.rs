//! 存着的戏。每出一份，自己存，翻旧戏由玩家跟导演说。
use crate::world::World;
use std::path::PathBuf;

pub fn folder() -> PathBuf {
    let d = std::env::var("SAVES").map(PathBuf::from).unwrap_or_else(|_| crate::paths::data());
    let _ = std::fs::create_dir_all(&d);
    d
}
pub fn fresh() -> PathBuf {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    folder().join(format!("{t}.json"))
}
pub fn read(file: impl AsRef<std::path::Path>) -> Result<World, String> {
    let file = file.as_ref();
    let bytes = std::fs::read(file).map_err(|e| format!("读不了 {}：{e}", file.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{} 不是一份存档：{e}", file.display()))
}
/// 试东西用的一份戏：LOAD 写了就用它，没写就用自带的山神庙
pub fn sample() -> World {
    let own = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/data/temple.json");
    read(std::env::var("LOAD").unwrap_or(own.into())).unwrap_or_else(|e| panic!("{e}"))
}
/// 存着的戏，新的在前。没拉开过幕的不算
pub fn list() -> Vec<(PathBuf, World)> {
    let mut v: Vec<_> = std::fs::read_dir(folder())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    v.sort_by_key(|p| std::cmp::Reverse(p.metadata().and_then(|m| m.modified()).ok()));
    v.into_iter()
        .take(20)
        .filter_map(|p| Some((p.clone(), read(&p).ok()?)))
        .filter(|(_, w)| !w.title.is_empty())
        .collect()
}
pub fn write(file: &PathBuf, w: &World) {
    let tmp = file.with_extension("tmp");
    if serde_json::to_vec(w).ok().is_some_and(|b| std::fs::write(&tmp, b).is_ok()) {
        let _ = std::fs::rename(tmp, file);
    }
}

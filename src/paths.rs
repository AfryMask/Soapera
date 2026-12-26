//! 东西存在哪儿：存档、配音都在这一个文件夹里。
use std::path::PathBuf;

const NAME: &str = "草台班子";

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}
/// 这个程序自己的文件夹：苹果电脑在 Application Support，别的系统照 XDG 的规矩
pub fn data() -> PathBuf {
    if cfg!(target_os = "macos") {
        return home().join("Library/Application Support").join(NAME);
    }
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".local/share")).join(NAME)
}
/// 录的片子放哪儿
pub fn films() -> PathBuf {
    home().join(if cfg!(target_os = "macos") { "Movies" } else { "Videos" }).join(NAME).join("录像")
}
/// 给 agent 当工作目录的空文件夹，免得他们看见用户的东西
pub fn scratch() -> PathBuf {
    std::env::temp_dir().join("soapera")
}

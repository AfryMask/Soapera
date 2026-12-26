# 一起改

欢迎提问题、提改动。

**报毛病**：写清楚你点了什么戏、说了或做了什么、本来该怎样。能附上截图或存档最好。存档在 `~/Library/Application Support/草台班子/`，里面有你说过的话，发之前自己看一眼。

**改代码**：

1. 先看 [设计](docs/design.md) 和 [开发说明](docs/development.md)。
2. 戏里的事归导演定。想换演法，先试着改 `prompts/`，别在代码里写死剧情。
3. 别加菜单、按钮这类东西，屏幕要干净。
4. 交之前跑一遍 `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`。
5. 改了画面，附一张截图；改了说明书，说说你演了哪出戏试的。

你交来的代码按 [MIT](LICENSE) 发布。

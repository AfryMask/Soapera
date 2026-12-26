# 开发说明

先看 [设计](design.md)，知道谁管什么。这里只讲代码。

## 代码在哪儿

| 文件 | 管什么 |
|---|---|
| `src/world/` | 账本：东西、演员、地图。`space.rs` 管占地方、走路、对齐，`hands.rs` 管手里拿的 |
| `src/stage/` | 排班：谁什么时候被叫醒。`crew.rs` 是编剧、道具组、配音组、特效组，`hints.rs` 是派活时替导演多交代的话 |
| `src/tools/` | 各个 agent 能用的 tools。`schema.rs` 是给模型看的说明，`direct.rs` 是导演的，`draw.rs` 是道具组的，`paint.rs` 把画拼成图，`relief.rs` 从图里算出哪儿高哪儿低、哪儿有灯 |
| `src/agents.rs` | 起 `claude`、`codex` 命令行，收发消息 |
| `src/mcp.rs` | 本机接口，agent 从这里用 tools。每个 agent 一把钥匙 |
| `src/letters.rs` | 旗号、匾额上的字，用真字体写 |
| `src/art.rs`、`src/magic.rs` | 自带的画（幕布、舞台、导演）；特效怎么动 |
| `src/sound.rs`、`scripts/voice.py` | 配音、曲子、音效。引擎派活，python 干活 |
| `src/saves.rs`、`src/paths.rs` | 存档；东西存在哪儿 |
| `src/bin/soapera/` | 窗口。`look.rs` 算这一帧该摆什么，`lens.rs` 是镜头（地图上一点落在屏幕哪儿），`diorama.rs` 把地图搭成立体的台、打光、摆纸片，`screen.rs` 把舞台和字搬上屏幕，`film.rs` 录像 |
| `src/bin/text.rs` | 不开窗口，用文字跑一出戏 |
| `prompts/` | 各个 agent 的说明书 |

**想让导演换个演法，先改 `prompts/`。** 说明书办不到的，才加 tool。别在代码里替他定剧情。

## 查一遍

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

这三样不叫 AI，不花额度。

## 单独试一组

| 命令 | 干什么 | 花额度 |
|---|---|---|
| `cargo run --example art -- 目录` | 把一份存档里的画都存成图 | 不花 |
| `cargo run --example icon -- assets/icon.png` | 重画程序的图标，再打包就换上了 | 不花 |
| `cargo run --example paint -- 目录 "一口水缸"` | 让道具组画东西 | 花 |
| `cargo run --example magic -- 目录 "剑气\|一道青色剑气横着飞出去"` | 让特效组做特效 | 花 |
| `cargo run --bin text -- "点的戏" "说:你好" "做:推门"` | 用文字跑一出戏，最后报各组用了多久、折合多少钱 | 花 |

目录要先建好。`art`、`paint`、`magic` 默认用自带的山神庙，写 `LOAD=存档` 换别的。

## 环境变量

| 变量 | 干什么 |
|---|---|
| `LOAD=存档` | 直接翻开一出戏。改动不存回去 |
| `OFFLINE=1` | 不叫 AI |
| `HIDE=1` | 不开窗口，在后台画 |
| `SIZE=1280x800` | 窗口多大 |
| `NOSOUND=1`、`QUIET=1`、`SOUND=1` | 不配音；照样配但不出声；`OFFLINE` 时也配音 |
| `SAVES=目录` | 存档放哪儿。**测试时请指到别处，免得混进自己的存档** |
| `SHOTS=目录:2,5` | 第 2、5 秒各拍一张，拍完就退。目录要先建好 |
| `REC=目录` | 一打开就录，录到这个目录，不用点右下角的“录制”。窗口默认开到 1920×1080，高清屏上录出来是 4K。`mute.mkv` 是无损底片，人声、曲子各存一份，剪片子用这几样；`film.mp4` 能直接放，苹果电脑上边录边压，停了几秒就好，别的电脑停了以后还要压一会儿。配着 `HIDE=1` 就在后台录。要装 ffmpeg |
| `KEYS=…` | 替玩家动手，见下面 |
| `TRACE=目录` | 把跟各个 agent 来往的原话记下来。目录要先建好 |
| `CUES=1` | 台词、特效、音效、倒下这些，轮到哪样就报一行：第几秒、是什么。查同不同步用 |
| `FRAMES=1` | 走路时报每一帧花了多久 |
| `DIRECTOR`、`WRITER`、`ACTOR`、`PROPS`、`TILES`、`MAGIC`、`VOICE` | 换某一组的模型。`gpt` 开头的走 `codex` 命令行 |
| `DIRECTOR_EFFORT`、`ACTOR_EFFORT` | 想多少。写“不想”就是不思考 |

`text` 另有三个：`SECS` 最多跑几秒，`ALL=1` 连后台的事也印出来，`OUT=目录` 图和存档放哪儿。

### KEYS：替玩家动手

- `KEYS="4:说:你好;+8:走:左"`：第 4 秒说话，拉幕后 8 秒往左走一步。
- `KEYS=@文件`：边演边往文件里添，一行一条，不写秒数，添上就做。

| 写法 | 干什么 |
|---|---|
| `说:…`、`做:…`、`导演:…` | 直接替玩家说、做、跟导演说 |
| `框:说`、`框:做`、`框:导演` | 打开输入框 |
| `打:…` | 一个字一个字打进输入框 |
| `敲:回车`、`敲:Tab`、`敲:右` | 按一下 |
| `按:左`、`按:停` | 按住方向键；松开 |
| `走:左` | 走一步 |
| `录` | 点一下录制按钮 |
| `滚:上`、`滚:下` | 滚轮滚一格，放大、拉远 |
| `改:{"name":"阿满","at":[3,4]}` | 替导演用一个 tool，默认是 `set`，别的写 `"_":"tool 名"`。不能带分号 |
| `放:谁>打谁>特效名` | 放一个做好了的特效 |
| `停:x`、`幕:合`、`幕:开` | 停下来等玩家；合幕、拉幕 |
| `忙:正在画：地图` | 假装剧组在忙，幕布前会摆出进度单和站台的演员 |
| `活:道具组` | 让这个小矮人一直埋头写。还有编剧、配音组、特效组 |
| `收工` | 退出 |

`OFFLINE` 时，`旁白:…` 是导演念旁白，`某人:…` 是那个人说话。

例子：看一眼山神庙，在后台拍两张：

```sh
mkdir -p /tmp/shots
HIDE=1 OFFLINE=1 SAVES=/tmp/saves LOAD=examples/data/temple.json \
  SHOTS=/tmp/shots:3,6 KEYS="4:罗大川:进来烤烤火吧。" cargo run
```

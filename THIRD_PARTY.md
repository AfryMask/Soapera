# 用到的别人的东西

## 随项目带着的

| 东西 | 在哪儿 | 许可 |
|---|---|---|
| [Fusion Pixel 字体](https://github.com/TakWolf/fusion-pixel-font)，12 像素 | `assets/fusion-pixel-12px.ttf` | SIL OFL 1.1，全文见 [`assets/FONT-LICENSE-OFL.txt`](assets/FONT-LICENSE-OFL.txt) |
| 开场曲 | `assets/opening.ogg` | 用 [ACE Music](https://acemusic.ai) 模型生成 |

Rust 的依赖见 `Cargo.toml`，各自的许可在各自的包里。

## 不带着、由你自己下载的

`scripts/setup-voice.sh` 会从 Hugging Face 下载这三个模型。用之前请自己读一遍它们的许可，下面只是提个醒。

| 模型 | 做什么 | 许可 |
|---|---|---|
| [VoxCPM2](https://huggingface.co/openbmb/VoxCPM2) | 台词 | Apache-2.0 |
| [ACE Music V1 Flash](https://huggingface.co/ACE-Music/ACE-Music-V1-Flash) | 背景音乐 | 它自己的社区许可。公开的程序要在界面上写明 ACE Music 并给出链接；收入高的公司、以生成音乐为主的服务要另行授权 |
| [Stable Audio 3 small sfx](https://huggingface.co/stabilityai/stable-audio-3-small-sfx) | 音效 | Stability AI 社区许可。收入高的公司要另行授权 |

剧组搭台时，进度单里会写“正在用 ACE Music 生成配乐”，点了能打开它的网站。改界面时请留着它。

# Soapera (草台班子)

[中文](README.md)

**Say what you want to play. A troupe of AI agents builds the stage and performs it with you, live.**

▶ **Watch it first**: [a full 7-minute session on Bilibili](https://www.bilibili.com/video/BV1y5SJzMEvY) (in Chinese), improvised live by the AI troupe.

Soap opera, one episode at a time, except you're in it. The Chinese name, 草台班子 (*caotai banzi*), is a makeshift travelling theatre troupe.

![The director in front of a closed curtain](docs/images/opening.png)

Tell the director something like "I'm a swordsman holding the mountain pass". A writer drafts the scene, a props crew draws the pixel-art map and characters, a voice crew casts voices, and an effects crew prepares spells. Then the curtain opens and you are in the play. Nothing is scripted: say or do anything, and the director decides what happens.

The agents never write code. They can only fill in the engine's tools, and a bad call is rejected on the spot.

**The interface, prompts and docs are in Chinese only.**

## Requirements

- macOS (the only system tested so far)
- [Rust](https://rustup.rs) 1.101 or newer
- [Claude Code](https://claude.com/claude-code), installed and signed in. **Playing uses your own Claude quota.**

## Run

```sh
git clone https://github.com/AfryMask/Soapera.git
cd Soapera
cargo run                                                 # play
OFFLINE=1 LOAD=examples/data/temple.json cargo run        # look around a sample scene, no AI calls
scripts/package.sh                                        # build a double-clickable .app
scripts/setup-voice.sh                                    # optional local voices, music and sound effects (Apple silicon, about 20 GB)
```

## Controls

| Key | Action |
|---|---|
| WASD / arrows | Walk |
| Enter | Open the input box; press again to send |
| Tab | In the box, switch between speaking and doing something |
| Right arrow | Accept the grey suggestion |
| Space | Pass when the play is waiting for you |
| Click the director | Talk to him out of character |
| Scroll wheel | Up to zoom in, down to zoom out until the whole map shows |
| Click 录制 (bottom right) | Record; click again to save, then click 看片子 to find the file. The button hides while recording: move the mouse there to see it. Needs [ffmpeg](https://ffmpeg.org) |

## Licence

Code: [MIT](LICENSE). The font and the optional voice models have their own licences: see [THIRD_PARTY.md](THIRD_PARTY.md). Music is generated with [ACE Music](https://acemusic.ai).

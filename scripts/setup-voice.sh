#!/bin/bash
# 装配音、曲子、音效（可以不装，不装就静静地演）。只能用在 M 系列芯片的苹果电脑，要约 20 GB 空间。
# 装过的不会重下，断了重跑就行。
set -euo pipefail
cd "$(dirname "$0")"
home="${VOICE_HOME:-$HOME/Library/Application Support/草台班子/配音}"

[ "$(uname -sm)" = "Darwin arm64" ] || { echo "配音要用 M 系列芯片的苹果电脑"; exit 1; }
command -v uv >/dev/null || { echo "先装 uv：https://docs.astral.sh/uv/"; exit 1; }

mkdir -p "$home/模型"
py="$home/env/bin/python"
[ -x "$py" ] || uv venv --quiet --python 3.12 "$home/env"
uv pip install --quiet --python "$py" "mlx-audio==0.6.13" soundfile

echo "下载模型，头一回要等一阵……"
"$py" -I - "$home/模型" <<'PY'
import sys
from huggingface_hub import snapshot_download
from mlx_audio.music.models.ace_music.config import DOWNLOAD_PATTERNS

for name, only in [
    ("mlx-community/VoxCPM2-bf16", None),
    ("ACE-Music/ACE-Music-V1-Flash", [*DOWNLOAD_PATTERNS, "LICENSE*"]),
    ("mlx-community/stable-audio-3-small-sfx", None),
]:
    print(" ", name, flush=True)
    snapshot_download(name, local_dir=f"{sys.argv[1]}/{name.split('/')[1]}", allow_patterns=only)
PY

# 真说一句试试，说得出来才算装好
cp voice.py "$home/配音.py"
try=$(mktemp -d)
job="{\"key\":\"try\",\"ref\":\"$try/ref.wav\",\"file\":\"$try/say.wav\",\"desc\":\"四十多岁的男人，嗓音温厚\",\"line\":\"好，今晚这出戏交给我。\",\"text\":\"开锣了。\"}"
{ echo "$job"; for _ in $(seq 180); do [ -f "$try/say.wav" ] && break; sleep 1; done; } |
  "$py" "$home/配音.py" 声音 2>"$try/log" || true
if [ ! -f "$try/say.wav" ]; then
  echo "没说出来，毛病在这儿："; tail -20 "$try/log"; exit 1
fi
rm -r "$try"
touch "$home/试过了"
echo "装好了，重开游戏就有声音"

"""配音组的机器：engine 从 stdin 一行一个活递进来，做好写成 wav，再往 stdout 报一声。
声音：先照描述造一段样音，以后每句都照着这段样音说。曲子：照描述写一段，首尾接成循环。音效：照描述来一下。"""
import json, os, queue, sys, threading, time, warnings
warnings.filterwarnings("ignore")
KIND, BASE = sys.argv[1], os.path.dirname(os.path.abspath(__file__))
back, sys.stdout = sys.stdout, sys.stderr
jobs = queue.PriorityQueue()

def read():
    for i, l in enumerate(sys.stdin):
        j = json.loads(l)
        jobs.put((j.get("rank", 0), i, j))
    os._exit(0)  # 引擎关了，跟着走
threading.Thread(target=read, daemon=True).start()

import numpy as np, soundfile as sf, mlx.core as mx

def seed(s):
    mx.random.seed(sum(ord(c) * (i + 1) for i, c in enumerate(s)) % (1 << 31))

def save(path, x, rate):
    tmp = path + ".tmp"
    sf.write(tmp, x, rate, format="WAV", subtype="PCM_16")
    os.replace(tmp, path)

def tidy(x, rate, loud):
    """掐掉头尾的空白，音量调匀"""
    a = np.abs(x if x.ndim == 1 else x.max(axis=1))
    n = max(1, rate // 100)
    e = np.array([a[i:i + n].max() for i in range(0, len(a), n)] or [0.0])
    on = np.nonzero(e > max(0.004, e.max() * 0.02))[0]
    if len(on):
        x = x[max(0, (on[0] - 3) * n):(on[-1] + 12) * n]
    r = float(np.sqrt(np.mean(np.square(x)))) or 1.0
    x = x * min(loud / r, 0.95 / (float(np.abs(x).max()) or 1.0))
    k = min(len(x) // 4, rate // 100)
    if k and x.ndim == 1:
        x[:k] *= np.linspace(0, 1, k)
        x[-k:] *= np.linspace(1, 0, k)
    return x

if KIND == "声音":
    from mlx_audio.tts.utils import load
    model = load(os.path.join(BASE, "模型/VoxCPM2-bf16"))

    def speak(text, **k):
        best = None
        for n in range(2):
            seed(text + str(n))
            r = list(model.generate(text=text, max_tokens=int(40 + len(text) * 3), **k))
            x = np.concatenate([np.array(p.audio, dtype=np.float32).reshape(-1) for p in r])
            x = tidy(x, model.sample_rate, 0.1)
            best = x
            # 一个字超过半秒多，八成是念岔了，换一次
            if 0.08 * len(text) < len(x) / model.sample_rate < 3 + 0.5 * len(text):
                break
        return best

    def work(j):
        if not os.path.exists(j["ref"]):
            save(j["ref"], speak(j["line"], instruct=j["desc"]), model.sample_rate)
        if j.get("text"):
            save(j["file"], speak(j["text"], ref_audio=j["ref"], instruct=j.get("tone") or None), model.sample_rate)
elif KIND == "音效":
    from mlx_audio.music import load
    model = load(os.path.join(BASE, "模型/stable-audio-3-small-sfx"))

    def work(j):
        r = list(model.generate(text=j["desc"], duration=float(j.get("secs", 2)), seed=sum(map(ord, j["desc"])) % 100000))
        # 不调平均音量，只把最响的那一下顶上去，脆的才脆
        save(j["file"], tidy(np.array(r[0].audio, dtype=np.float32), r[0].sample_rate, 9.0), r[0].sample_rate)
else:
    from mlx_audio.music import load
    model = load(os.path.join(BASE, "模型/ACE-Music-V1-Flash"), weight_bits=8, loop_depth=2)

    def work(j):
        n = sum(map(ord, j["desc"])) % 100000
        r = [(np.array(p.audio, dtype=np.float32), p.sample_rate) for p in model.generate(text=j["desc"], lyrics="", duration=j.get("secs", 50), seed=n)]
        rate = r[0][1]
        x = tidy(np.concatenate([a for a, _ in r]), rate, 0.1)
        # 尾巴叠到开头上，绕回来听不出接缝
        f = min(rate * 3, len(x) // 4)
        t = np.linspace(0, np.pi / 2, f)[:, None]
        body = x[f:].copy()
        body[-f:] = x[-f:] * np.cos(t) + x[:f] * np.sin(t)
        save(j["file"], np.clip(body, -1, 1), rate)

while True:
    try:
        _, _, j = jobs.get(timeout=90 if KIND == "曲子" else None)
    except queue.Empty:
        os._exit(0)  # 半天没活，把内存让出来
    t = time.time()
    try:
        work(j)
        m = {"key": j["key"], "ok": True}
    except Exception as e:
        m = {"key": j["key"], "ok": False, "err": repr(e)[:300]}
    m["secs"] = round(time.time() - t, 2)
    back.write(json.dumps(m, ensure_ascii=False) + "\n")
    back.flush()

"""Makes src/mouths.bin: the shapes a mouth makes as it opens and shuts (see src/mumble.rs).

Not part of any build. It has a speech synthesiser (Kokoro-82M, Apache 2.0) say made-up
syllables in a mean of four of its men's voices and of four of its women's, measures how loud
each band of each hundredth of a second is, whatever the pitch (WORLD's CheapTrick), and
keeps that and nothing else, cut where the mouth is most nearly shut.

  pip install kokoro-onnx==0.7.0 onnxruntime==1.29.0 phonemizer==3.6.0 pyworld==0.3.5 \
      numpy==2.5.3 scipy==1.18.1 soundfile==0.14.0 "setuptools<81"
  python mouths.py kokoro-v1.0.int8.onnx voices-v1.0.bin mouths.bin

(pyworld needs the pkg_resources that later setuptools leave out.) The two files are
kokoro-onnx's release "model-files-v1.0". With these versions, on a processor with VNNI,
it makes the shipped file byte for byte (sums below). Elsewhere it may not: the model is
rounded to 8 bits, and onnxruntime multiplies those a little differently without VNNI, so
the cuts fall elsewhere. Another file works as well, but every mumble then changes: so the
shipped one is kept in the repository, and this says how it came about.
"""
import hashlib, random, sys
import numpy as np, pyworld as pw
from scipy.ndimage import gaussian_filter1d
from scipy.signal import argrelmin
from kokoro_onnx import Kokoro

BANDS, KEEP, PHRASES = 40, 60, 26
VOICES = [["am_michael", "bm_george", "am_fenrir", "bm_lewis"], ["af_heart", "bf_emma", "af_bella", "bf_isabella"]]
SHUT = ["m", "n", "w", "l", "m", "n", "d", "b", "j", "ɹ", "ð", "ɡ"]
OPEN = ["ʌ", "ə", "ɑ", "ɛ", "ɪ", "O", "ʊ", "æ", "i", "ɔ"]
mel = lambda f: 2595 * np.log10(1 + f / 700)
HZ = 700 * (10 ** (np.linspace(mel(60), mel(11500), BANDS) / 2595) - 1)  # mumble.rs: PART_HZ

def phrase(n):
    s = ""
    for i in range(n):
        c, v, stressed = SHUT[random.randrange(len(SHUT))], random.choice(OPEN), i % 2 == 0
        s += c + ("ˈ" + v if stressed else "ə" if random.random() < 0.5 else v)
        if not stressed and i < n - 1: s += " "
    return s + "."

def shapes(k, voice):
    """Every shape in this voice, and which followed which."""
    out, where = [], []
    for p in range(PHRASES):
        x, sr = k.create(phrase(12), voice=voice, speed=1.0, is_phonemes=True)
        x = x.astype(np.float64)
        f0, t = pw.harvest(x, sr, f0_floor=60, f0_ceil=400, frame_period=5.0)
        f0 = pw.stonemask(x, f0, t, sr)
        power = pw.cheaptrick(x, f0, t, sr)
        hz = np.linspace(0, sr / 2, power.shape[1])
        rows = np.stack([np.interp(HZ, hz, r) for r in 10 * np.log10(np.maximum(power, 1e-14))])
        loud = gaussian_filter1d(10 * np.log10(power[:, (hz > 250) & (hz < 4000)].sum(1) + 1e-12), 4)
        voiced = f0 > 0
        shut = [i for i in argrelmin(loud, order=14)[0] if voiced[max(0, i - 3):i + 4].all()]
        for a, b in zip(shut, shut[1:]):
            if 18 <= b - a <= 80 and voiced[a:b].mean() > 0.95 and loud[a:b].max() - max(loud[a], loud[b]) > 2.5:
                where.append((p, a, b))
                out.append(rows[a:b + 1:2] - loud[a:b].max())
    after = [next((j for j, o in enumerate(where) if o[0] == q[0] and o[1] == q[2]), -1) for q in where]
    return out, after

def pack(u, after):
    chains, begun = [], set(after)
    for i in range(len(u)):
        if i in begun: continue
        c = [i]
        while after[c[-1]] >= 0: c.append(after[c[-1]])
        chains.append(c)
    keep = []
    for c in sorted(chains, key=lambda c: -len(c)):
        if len(keep) + len(c) <= KEEP: keep += c
    place = {j: k for k, j in enumerate(keep)}
    out = bytes([len(keep)]) + bytes(len(u[j]) for j in keep) + bytes(place.get(after[j], 255) for j in keep)
    return out + b"".join(np.clip(np.round((u[j] + 63.75) * 4), 0, 255).astype(np.uint8).tobytes() for j in keep)

SUMS = {
    "model": "6e742170d309016e5891a994e1ce1559c702a2ccd0075e67ef7157974f6406cb",
    "voices": "bca610b8308e8d99f32e6fe4197e7ec01679264efed0cac9140fe9c29f1fbf7d",
    "shipped": "73d677e631c23ea45824fda613df2bee7855ebc6135490b5fea8aef511d4098f",
}
same = lambda what, data: hashlib.sha256(data).hexdigest() == SUMS[what]

if __name__ == "__main__":
    model, voices, to = sys.argv[1:]
    for what, path in [("model", model), ("voices", voices)]:
        if not same(what, open(path, "rb").read()): sys.exit(f"{path} is not the {what} file this was made with")
    k, v = Kokoro(model, voices), np.load(voices)
    random.seed(5)
    out = b"FVM1" + b"".join(pack(*shapes(k, sum(v[n] for n in names) / len(names))) for names in VOICES)
    open(to, "wb").write(out)
    print(len(out), "bytes,", "the same as the shipped file" if same("shipped", out) else "NOT the same as the shipped file")

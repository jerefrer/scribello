"""Cut each track into ~60 s chunks at the silence nearest each minute mark."""
import glob, json, os, re, subprocess, wave
B = os.path.dirname(os.path.abspath(__file__))
TARGET = 60.0
os.makedirs(f"{B}/chunks", exist_ok=True)
manifest = {}
for wav in sorted(glob.glob(f"{B}/wav/*.wav")):
    n = os.path.basename(wav)[:-4]
    dur = wave.open(wav).getnframes() / 16000
    log = subprocess.run(["ffmpeg", "-nostdin", "-i", wav, "-af", "silencedetect=n=-35dB:d=0.4",
                          "-f", "null", "-"], capture_output=True, text=True).stderr
    starts = [float(x) for x in re.findall(r"silence_start: ([\d.]+)", log)]
    ends = [float(x) for x in re.findall(r"silence_end: ([\d.]+)", log)]
    mids = [(s + e) / 2 for s, e in zip(starts, ends)]
    cuts, at = [0.0], TARGET
    while at < dur - 20:
        near = [m for m in mids if at - 20 <= m <= at + 20]
        cut = min(near, key=lambda m: abs(m - at)) if near else at
        cuts.append(cut); at = cut + TARGET
    cuts.append(dur)
    files = []
    for i, (a, b) in enumerate(zip(cuts, cuts[1:])):
        out = f"{B}/chunks/{n}_{i:03d}.wav"
        subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-y", "-i", wav, "-ss", f"{a:.2f}",
                        "-to", f"{b:.2f}", "-c", "copy", out], check=True)
        files.append(out)
    manifest[n] = files
json.dump(manifest, open(f"{B}/chunks.json", "w"), indent=1)
print(sum(len(v) for v in manifest.values()), "chunks")

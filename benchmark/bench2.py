"""Per-chunk prompts against a running whisper-server (model loaded once).

Arms, all on the same ~60 s chunks:
  A  fixed: most frequent glossary terms
  B  fixed: most frequent *hard* terms (ASCII form not in the English dictionary)
  C  two-pass: terms resembling what arm B heard around this chunk, then B's list
  D  rolling: terms resembling what this run heard in the previous two chunks, then B's list
"""
import json, os, re, sys, time
import requests
import whisper.tokenizer
from rapidfuzz.distance import Levenshtein
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from terms import key, ascii_form

B = os.path.dirname(os.path.abspath(__file__))
OUT = f"{B}/out2"; os.makedirs(OUT, exist_ok=True)
MODEL = sys.argv[1]; ARMS = sys.argv[2].split(",")
URL = os.environ.get("WHISPER_URL", "http://127.0.0.1:8178/inference")
GLOSSARY = [t for t in open(f"{B}/g3/glossary_full.txt").read().split("\n") if t]
DICT = set(w.strip().lower() for w in open("/usr/share/dict/words"))
TOK = whisper.tokenizer.get_tokenizer(multilingual=True)
MANIFEST = json.load(open(f"{B}/chunks.json"))

def hard(term):
    a = ascii_form(term).lower()
    return not (a in DICT or a.rstrip("s") in DICT)

def fill(preferred, fallback):
    """Prompt text from preferred terms first, then fallback, within 180 tokens."""
    chosen = []
    for t in preferred + fallback:
        form = ascii_form(t)
        if form in chosen: continue
        if len(TOK.encode(" " + ", ".join(chosen + [form]))) > 180: break
        chosen.append(form)
    return ", ".join(chosen)

LIST_A = GLOSSARY
LIST_B = [t for t in GLOSSARY if hard(t)]
KEYS = [(key(t), t) for t in GLOSSARY]

def resembling(text):
    """Glossary terms that some 1-3 word span of `text` resembles, best first."""
    words = [w for w in re.findall(r"[^\W\d_]+", text) if len(w) >= 3]
    spans = {key("".join(words[i:i + n])) for n in (1, 2, 3) for i in range(len(words) - n + 1)}
    spans = {s for s in spans if len(s) >= 4}
    scored = {}
    for k, t in KEYS:
        if len(k) < 4: continue
        best = max((Levenshtein.normalized_similarity(k, s) for s in spans), default=0)
        if best >= 0.75: scored[t] = best
    return sorted(scored, key=lambda t: -scored[t])

def transcribe(path, prompt):
    for attempt in range(3):
        try:
            with open(path, "rb") as f:
                r = requests.post(URL, files={"file": f}, timeout=600,
                                  data={"prompt": prompt, "response_format": "json", "language": "en"})
            r.raise_for_status()
            return r.json()["text"]
        except Exception as e:
            print("retry", path, e, flush=True); time.sleep(5)
    raise RuntimeError(path)

def chunk_texts(arm, n):
    return [c["text"] for c in json.load(open(f"{OUT}/{MODEL}.{arm}.{n}.json"))["transcription"]]

for arm in ARMS:
    for n, chunks in MANIFEST.items():
        out = f"{OUT}/{MODEL}.{arm}.{n}.json"
        if os.path.exists(out): continue
        start, segs = time.time(), []
        pass1 = chunk_texts("B", n) if arm == "C" else None
        for i, path in enumerate(chunks):
            if arm == "A": prompt = fill(LIST_A, [])
            elif arm == "B": prompt = fill(LIST_B, [])
            elif arm == "C": prompt = fill(resembling(" ".join(pass1[max(0, i - 1):i + 2])), LIST_B)
            elif arm == "D": prompt = fill(resembling(" ".join(s["text"] for s in segs[-2:])), LIST_B)
            segs.append({"text": " " + transcribe(path, prompt).strip(), "prompt": prompt})
        json.dump({"transcription": segs}, open(out, "w"), ensure_ascii=False)
        print(f"done {MODEL} {arm} {n} {time.time() - start:.0f}s", flush=True)
print("ALL_DONE", flush=True)

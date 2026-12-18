"""Score Scribello transcripts against reference transcripts (benchmark 3).

Same metrics as evaluate.py: WER on transliteration-tolerant keys, glossary
terms recognised, exact spelling of recognised terms, glossary words inserted
where the reference has none. Each track's reference passage is located once
(from the accurate baseline) and reused for every arm.

Layout of $CORPUS_DIR (not in the repository: the recordings are not ours to publish):
  pdf/<set>-<n>.pdf                  reference transcripts of one set (event)
  out/<set>-<n>.<quality>.<arm>.txt  output of examples/transcribe.rs (or renormalize.rs)
Arms are listed in $VARIANTS (default "baseline,fixed"); $EXCLUDE lists tracks to skip.
Run from padmakara-pipeline/read-along: uv run --with jiwer python <this file>
"""
import collections, glob, json, os, re, sys, unicodedata
from pathlib import Path

sys.path.insert(0, "/Users/jeremy/Documents/Programming/padmakara-backend-frontend/padmakara-pipeline/read-along")
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import align, jiwer
from terms import key

E = os.environ["CORPUS_DIR"]
GLOSSARY = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../src-tauri/resources/glossaries/buddhism.txt")
glossary = {key(t): t for t in open(GLOSSARY, encoding="utf-8").read().split("\n") if t.strip()}
PUNCT = re.compile(r"^[^\w]+|[^\w]+$")
ARMS = [(q, v) for q in ("accurate", "fast") for v in os.environ.get("VARIANTS", "baseline,fixed").split(",")]


def clean(w):
    return unicodedata.normalize("NFC", PUNCT.sub("", w))


def hyp_words(path):
    words = []
    for line in open(path, encoding="utf-8"):
        if not re.match(r"^\[\d+:\d\d\] Speaker", line):
            continue
        text = re.sub(r"^\[[^\]]*\] Speaker \d+:", "", line)
        text = re.sub(r"\[[^\]]*\]", "", text)  # heard forms
        words += text.split()
    return words


def pdf_words(pdf):
    cache = pdf.with_suffix(".words.json")
    if cache.exists():
        return json.load(open(cache))
    sections = align.extract_pdf_sections(pdf)
    words = [w for k in sorted(sections) for w in sections[k]]
    json.dump(words, open(cache, "w"))
    return words


def region(track):
    tag = track.split("-")[0]
    heard = hyp_words(f"{E}/out/{track}.accurate.baseline.txt")
    spoken = [{"word": w, "start": 0.0, "end": 0.0} for w in heard]
    for pdf in sorted(Path(f"{E}/pdf").glob(f"{tag}-*.pdf")):
        corpus = pdf_words(pdf)
        found = align.locate_section(spoken, corpus)
        if found and 0.6 <= (found[1] - found[0]) / len(heard) <= 1.5:
            return corpus, found, pdf.name
    return None, None, None


def score(corpus, lo, hi, hw):
    ref_raw = [clean(w) for w in corpus[lo:hi] if clean(w)]
    hyp_raw = [clean(w) for w in hw if clean(w)]
    ref, hyp = [key(w) for w in ref_raw], [key(w) for w in hyp_raw]
    out = jiwer.process_words(" ".join(ref), " ".join(hyp))
    a = collections.Counter(ref_words=len(ref), errors=out.substitutions + out.deletions + out.insertions)
    misses = collections.Counter()
    for chunk in out.alignments[0]:
        for i in range(chunk.ref_end_idx - chunk.ref_start_idx):
            r = ref[chunk.ref_start_idx + i]
            if r not in glossary:
                continue
            a["term_ref"] += 1
            if chunk.type == "equal":
                a["term_hit"] += 1
                if hyp_raw[chunk.hyp_start_idx + i].lower() == glossary[r].lower() or \
                        hyp_raw[chunk.hyp_start_idx + i].lower() == ref_raw[chunk.ref_start_idx + i].lower():
                    a["term_exact"] += 1
            else:
                misses[glossary[r]] += 1
        if chunk.type in ("insert", "substitute"):
            for j in range(chunk.hyp_start_idx, chunk.hyp_end_idx):
                if hyp[j] in glossary:
                    a["term_false"] += 1
    return a, misses


tracks = sorted({os.path.basename(p).split(".")[0] for p in glob.glob(f"{E}/out/*.accurate.baseline.txt")} - set(filter(None, os.environ.get("EXCLUDE", "").split(","))))
groups = collections.defaultdict(lambda: collections.defaultdict(collections.Counter))
all_misses = collections.defaultdict(collections.Counter)
for t in tracks:
    corpus, found, pdf = region(t)
    if not found:
        print(f"{t}: reference passage not found, excluded", file=sys.stderr)
        continue
    print(f"{t}: {pdf} words {found[0]}-{found[1]}", file=sys.stderr)
    for q, v in ARMS:
        path = f"{E}/out/{t}.{q}.{v}.txt"
        if not os.path.exists(path) or "FIRST WORDS" not in open(path, encoding="utf-8").read():
            continue
        a, misses = score(corpus, *found, hyp_words(path))
        for g in (t.split("-")[0], "jkr" if t.startswith("jkr") else t.split("-")[0], "ALL"):
            groups[g][(q, v)] += a
        all_misses[(q, v)] += misses

print(f"{'set':6} {'model':8} {'arm':9} {'WER':>6} {'terms ok':>9} {'exact':>7} {'false':>6}  terms in ref")
for g in sorted(groups, key=lambda g: (g == "ALL", g)):
    for (q, v), a in sorted(groups[g].items()):
        if not a["ref_words"]:
            continue
        print(f"{g:6} {q:8} {v:9} {a['errors']/a['ref_words']:6.1%} {a['term_hit']/max(1,a['term_ref']):8.1%} "
              f"{a['term_exact']/max(1,a['term_hit']):7.1%} {a['term_false']:6d}  {a['term_ref']}")
print()
for arm, m in all_misses.items():
    print(arm, "most missed:", m.most_common(12))

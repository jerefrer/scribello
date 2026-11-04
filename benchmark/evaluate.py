"""Score each (model, arm) against the edited Part 3 transcript.

The reference is an edited "provisional edition", not a verbatim transcript, so
absolute WER is inflated for every arm alike; only differences between arms mean
something. Each track's reference passage is located once, from the turbo
no-glossary output, and reused for every arm.
"""
import json, re, sys, os, glob, unicodedata, collections
sys.path.insert(0, "/Users/jeremy/Documents/Programming/padmakara-backend-frontend/padmakara-pipeline/read-along")
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import align, jiwer
from terms import key

B = os.path.dirname(os.path.abspath(__file__))
corpus = json.load(open(f"{B}/sections.json"))["Part_3_of_3"]["0"]
if os.environ.get("TERMS") == "full":
    glossary = {key(t): t for t in open(os.environ.get("GLOSSARY", f"{B}/glossary_full.txt")).read().split("\n") if t}
else:
    glossary = {key(t): t for t in open(f"{B}/glossary_ascii.txt").read().split(", ")}
if os.environ.get("TAIL"):
    # the long tail: glossary terms that the fixed top-40 prompt (arm A) leaves out
    top = {key(t) for t in open(os.environ["TAIL"]).read().split(", ")}
    glossary = {k: t for k, t in glossary.items() if k not in top}
iast = {key(t) for t in open(f"{B}/glossary_iast.txt").read().split(", ")}
PUNCT = re.compile(r"^[^\w]+|[^\w]+$")

def clean(w): return unicodedata.normalize("NFC", PUNCT.sub("", w))
def tolerant(words): return [key(w) for w in (clean(w) for w in words) if w]

def hyp_words(path):
    segs = json.load(open(path))["transcription"]
    texts = [s["text"].strip() for s in segs]
    # a loop = the same non-trivial segment text three or more times in a row
    loops = sum(1 for i in range(2, len(texts))
                if len(texts[i]) > 10 and texts[i] == texts[i-1] == texts[i-2])
    return " ".join(texts).split(), loops

OUT = os.environ.get("OUT", f"{B}/out")
REGION_FROM = os.environ.get("REGION_FROM", "large-v3-turbo.none")
tracks = sorted(os.path.basename(p)[:-4] for p in glob.glob(f"{B}/wav/*.wav"))
regions = {}
for n in tracks:
    words, _ = hyp_words(f"{OUT}/{REGION_FROM}.{n}.json")
    spoken = [{"word": w, "start": 0.0, "end": 0.0} for w in words]
    regions[n] = align.locate_section(spoken, corpus)
    # A located passage far longer or shorter than what was heard is a misplacement.
    if regions[n] and not 0.6 <= (regions[n][1] - regions[n][0]) / len(words) <= 1.5:
        print(f"track {n}: reference size implausible, excluded", file=sys.stderr)
        regions[n] = None
    print(f"track {n}: {len(words)} words heard, reference {regions[n]}", file=sys.stderr)

rows = []
per_track = {}
term_detail = collections.defaultdict(collections.Counter)
for model in os.environ.get("MODELS", "large-v3-turbo,large-v3").split(","):
    for arm in os.environ.get("ARMS", "none,none+norm,iast_carry,iast_carry+norm,ascii_carry,ascii_carry+norm").split(","):
        agg = collections.Counter()
        for n in tracks:
            path = f"{OUT}/{model}.{arm}.{n}.json"
            if not os.path.exists(path) or regions[n] is None: continue
            hw, loops = hyp_words(path)
            lo, hi = regions[n]
            ref_raw = [clean(w) for w in corpus[lo:hi] if clean(w)]
            hyp_raw = [clean(w) for w in hw if clean(w)]
            ref, hyp = [key(w) for w in ref_raw], [key(w) for w in hyp_raw]
            out = jiwer.process_words(" ".join(ref), " ".join(hyp))
            agg["ref_words"] += len(ref); agg["errors"] += out.substitutions + out.deletions + out.insertions
            agg["loops"] += loops
            per_track.setdefault((model, arm), {})[n] = (out.substitutions + out.deletions + out.insertions) / len(ref)
            for chunk in out.alignments[0]:
                for i in range(chunk.ref_end_idx - chunk.ref_start_idx):
                    r = ref[chunk.ref_start_idx + i]
                    if r not in glossary: continue
                    agg["term_ref"] += 1
                    term_detail[(model, arm)][(r, "ref")] += 1
                    if chunk.type == "equal":
                        agg["term_hit"] += 1
                        term_detail[(model, arm)][(r, "hit")] += 1
                        h_raw = hyp_raw[chunk.hyp_start_idx + i]
                        if h_raw.lower() == ref_raw[chunk.ref_start_idx + i].lower():
                            agg["term_exact"] += 1
                if chunk.type in ("insert", "substitute"):
                    for j in range(chunk.hyp_start_idx, chunk.hyp_end_idx):
                        if hyp[j] in glossary: agg["term_false"] += 1
        if not agg["ref_words"]: continue
        rows.append((model, arm, agg))

print(f"{'model':16} {'arm':13} {'WER':>6} {'terms ok':>9} {'exact sp.':>9} {'false':>6} {'loops':>6}")
for model, arm, a in rows:
    print(f"{model:16} {arm:13} {a['errors']/a['ref_words']:6.1%} "
          f"{a['term_hit']/a['term_ref']:8.1%} {a['term_exact']/max(1,a['term_hit']):9.1%} "
          f"{a['term_false']:6d} {a['loops']:6d}   (terms in ref: {a['term_ref']})")

sys.exit(0)
for (model, arm), t in per_track.items():
    print(f"{model:16} {arm:13} " + "  ".join(f"{n}:{v:5.1%}" for n, v in t.items()))
print()
base = term_detail[("large-v3-turbo", "none")]
refs = sorted({k for k, kind in base if kind == "ref"}, key=lambda k: -base[(k, "ref")])
arms = [a for a in term_detail if a[0] == sys.argv[1]] if len(sys.argv) > 1 else list(term_detail)
print(f"{'term':22} {'ref':>4} " + " ".join(f"{a[1][:11]:>11}" for a in arms))
for k in refs:
    print(f"{glossary[k]:22} {base[(k,'ref')]:4d} " + " ".join(f"{term_detail[a][(k,'hit')]:11d}" for a in arms))

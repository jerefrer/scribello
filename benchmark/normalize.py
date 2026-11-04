"""Rewrite glossary terms Whisper heard into the glossary's exact spelling.

A word (or a run of up to three words, for terms Whisper split) is replaced when
its transliteration-tolerant key is close enough to a glossary term's key. Words
found in the language dictionary are never rewritten on their own, and a run must
contain at least one non-dictionary word, so ordinary text is left alone.
"""
import json, re, sys, os, glob, collections
from rapidfuzz.distance import Levenshtein
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from terms import key

B = os.path.dirname(os.path.abspath(__file__))
DICT = set(w.strip().lower() for w in open("/usr/share/dict/words"))
TERMS = {key(t): t for t in open(os.environ.get("GLOSSARY", f"{B}/glossary_full.txt")).read().split("\n") if t}
OUT = os.environ.get("OUT", f"{B}/out")
AFFIX = re.compile(r"^([^\w]*)(.*?)([^\w]*)$")

def in_dict(w):
    w = w.lower()
    return w in DICT or w.rstrip("s") in DICT or (w.endswith("es") and w[:-2] in DICT)

def best_term(k):
    """Glossary term whose key matches k, if close enough for its length."""
    if k in TERMS: return TERMS[k]
    if len(k) < 6: return None                 # short words: exact key only
    floor = 0.88 if len(k) < 9 else 0.82
    scored = [(Levenshtein.normalized_similarity(k, t), t) for t in TERMS]
    score, t = max(scored)
    return TERMS[t] if score >= floor else None

def inflect(term, heard):
    """Carry the heard word's plural and sentence capital onto the canonical form."""
    plural_heard = heard.lower().endswith("s") and not heard.lower().endswith("ss")
    if plural_heard and not term.endswith("s"): term += "s"
    if not plural_heard and term.endswith("s") and not key(heard).endswith("s"):
        term = term[:-1]
    if heard[:1].isupper() and term[:1].islower(): term = term[0].upper() + term[1:]
    return term

def normalize_text(text, changes):
    toks = text.split()
    out, i = [], 0
    while i < len(toks):
        done = False
        for n in (3, 2, 1):
            run = toks[i:i + n]
            if len(run) < n: continue
            parts = [AFFIX.match(t).groups() for t in run]
            cores = [c for _, c, _ in parts]
            if not all(c.isalpha() for c in cores): continue
            # Dictionary words are rewritten only on an exact key match: English
            # dictionaries carry samsara, nirvana, Mahayana in plain spelling.
            if n == 1 and in_dict(cores[0]) and key(cores[0]) not in TERMS: continue
            # A split term is rejoined only from substantial pieces: letting a
            # run take in "of" or "is" would delete the neighbouring word.
            if n > 1 and (all(in_dict(c) for c in cores) or min(len(c) for c in cores) < 4): continue
            if n > 1 and any(a or (z and j < n - 1) for j, (a, _, z) in enumerate(parts) if j): continue
            term = best_term(key("".join(cores)))
            if term is None: continue
            new = inflect(term, cores[-1] if n > 1 else cores[0])
            original = " ".join(cores)
            if new != original: changes[(original, new)] += 1
            out.append(parts[0][0] + new + parts[-1][2])
            i += n; done = True
            break
        if not done:
            out.append(toks[i]); i += 1
    return " ".join(out)

if __name__ == "__main__":
    changes = collections.Counter()
    for path in glob.glob(f"{OUT}/*.json"):
        name = os.path.basename(path)
        if "+norm" in name: continue
        model, arm, n, _ = name.rsplit(".", 3)
        data = json.load(open(path))
        for seg in data["transcription"]:
            seg["text"] = " " + normalize_text(seg["text"], changes)
        json.dump(data, open(f"{OUT}/{model}.{arm}+norm.{n}.json", "w"), ensure_ascii=False)
    print(f"{sum(changes.values())} replacements, {len(changes)} distinct")
    for (a, b), c in sorted(changes.items(), key=lambda x: -x[1]):
        print(f"{c:4d}  {a}  →  {b}")

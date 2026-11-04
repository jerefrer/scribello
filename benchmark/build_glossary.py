"""Build the glossary from Parts 1-2 only (Part 3 is the test set).

A term qualifies when it is absent from the system dictionary and either carries a
diacritic or is mostly written capitalised. Ordinary English inflections that slip
past the dictionary are removed by an explicit stoplist; no term is added by hand.
"""
import json, re, sys, os, collections, unicodedata
import whisper.tokenizer
sys.path.insert(0, __file__.rsplit('/', 1)[0])
from terms import key, ascii_form
s = json.load(open(sys.argv[1]))
dic = set(w.strip().lower() for w in open("/usr/share/dict/words"))
STOP = set("""having translated realized bodies described referring earlier refuted perceived referred
qualities arising accumulated discarded liberated became categories eliminated faculties activities
apprehended parties stories tendencies entities expounded elaborated regarded possibilities began
examined denies marvellous deluded skilful anymore samsaric cognizing cognized negating compounded
centuries selves negated implies theories stored ceased experiencing colour propelled refuting
commentaries consciousnesses imputed lapis buddhists""".split())
def nfc(t): return unicodedata.normalize("NFC", t)
cnt = collections.Counter(); forms = collections.defaultdict(collections.Counter)
for part in ("Part_1", "Part_2"):
    for v in s[part].values():
        for w in v:
            t = re.sub(r"['’]s$", "", re.sub(r"^[^\w]+|[^\w]+$", "", w))
            if len(t) < 4 or not t.isalpha(): continue
            k = nfc(t).lower()
            if k in dic or k in STOP: continue
            cnt[k] += 1; forms[k][nfc(t)] += 1
tok = whisper.tokenizer.get_tokenizer(multilingual=True)
ranked = []
for k, c in cnt.most_common():
    if c < int(os.environ.get("MIN_COUNT", 5)): break
    form = forms[k].most_common(1)[0][0]
    caps = sum(n for f, n in forms[k].items() if f[0].isupper()) / c
    if not (not k.isascii() or caps > 0.8): continue
    if any(key(form) == key(t) for t in ranked): continue   # one spelling per term
    ranked.append(form)
def fill(convert):
    terms = []
    for form in ranked:
        trial = ", ".join(terms + [convert(form)])
        if len(tok.encode(" " + trial)) > 180: break
        terms.append(convert(form))
    return terms
iast, asc = fill(lambda t: t), fill(ascii_form)
open(f"{sys.argv[2]}/glossary_full.txt", "w").write("\n".join(ranked))
print("full list:", len(ranked), "terms")
for name, terms in (("iast", iast), ("ascii", asc)):
    text = ", ".join(terms)
    print(name, len(terms), "terms,", len(tok.encode(" " + text)), "tokens:", text)
    open(f"{sys.argv[2]}/glossary_{name}.txt", "w").write(text)

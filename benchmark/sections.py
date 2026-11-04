import sys, json, os, unicodedata
sys.path.insert(0, "/Users/jeremy/Documents/Programming/padmakara-backend-frontend/padmakara-pipeline/read-along")
from pathlib import Path
import align
root = "/Users/jeremy/Documents/Programming/padmakara-backend-frontend/IGNORE/transcripts-corpus"
pdfs = {}
for d,_,fs in os.walk(root):
    for f in fs:
        n = unicodedata.normalize("NFC", f)
        for part in ("Part_1","Part_2","Part_3_of_3"):
            if "IXChapter-"+part in n: pdfs[part] = os.path.join(d,f)
out = {}
for part, p in pdfs.items():
    s = align.extract_pdf_sections(Path(p))
    out[part] = {str(k): v for k, v in s.items()}
    print(part, len(s), "sections", sum(len(v) for v in s.values()), "words", sorted(s)[:5], sorted(s)[-3:])
json.dump(out, open(sys.argv[1], "w"))

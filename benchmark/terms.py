import re, unicodedata
def strip(t):
    return "".join(ch for ch in unicodedata.normalize("NFD", t) if not unicodedata.combining(ch))
def key(t):
    """Transliteration-tolerant identity: Śāntideva == Shantideva, Cittamātra == Chittamatra."""
    k = strip(t).lower()
    k = k.replace("sh", "s").replace("ch", "c")
    k = re.sub(r"(.)\1", r"\1", k)
    return re.sub(r"s$", "", k)
def ascii_form(t):
    if t.isascii(): return t
    nfd = unicodedata.normalize("NFD", t)
    out = []
    for i, ch in enumerate(nfd):
        base = ch
        if unicodedata.combining(ch): continue
        nxt = nfd[i+1] if i + 1 < len(nfd) else ""
        if ch.lower() == "s" and nxt in ("́", "̣"):  # ś ṣ
            base = "Sh" if ch.isupper() else "sh"
        elif ch.lower() == "c" and not nfd[i+1:i+2].lower() == "h":
            base = "Ch" if ch.isupper() else "ch"
        out.append(base)
    return "".join(out)

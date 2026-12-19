"""One-shot developer localization helper for the GUI.

Extracts static Simplified-Chinese display literals from src/gui.rs, translates
them with the public Google Translate gtx endpoint while developing, writes
locales/*.json + src/i18n_data.rs, and wraps the literals in tr("...").
The shipped EXE never uses the network. Results are cached in
tools/translation_cache.json so repeated runs are deterministic and offline.
"""
from __future__ import annotations
import concurrent.futures as futures
import json, re, sys, time, urllib.parse, urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
GUI = ROOT / "src" / "gui.rs"
CACHE = ROOT / "tools" / "translation_cache.json"
LOCALES = ROOT / "locales"
LANGS = {"zh-TW":"zh-TW", "en":"en", "ru":"ru", "de":"de", "fr":"fr", "ja":"ja", "ko":"ko"}
# Chinese runtime values produced by backend classifiers. They are displayed
# dynamically, but must remain Simplified internally because filter logic compares them.
EXCLUDE = {"现存","可能现存","活动","账号级","逐角色","全局","普通目录","完全相同","（TOC 未提供简介）"}
HAS_CJK = re.compile(r"[\u3400-\u9fff]")
MACRO = re.compile(r"\b(?:format|write|writeln|print|println|eprintln|panic|assert|assert_eq|assert_ne|concat|include_str|include_bytes|env|option_env|dbg|log_syntax|matches)[!]\s*\(\s*$")

def extract(src: str):
    stop = src.find("\n#[cfg(test)]")
    if stop >= 0: src = src[:stop]
    out=[]; i=0; n=len(src)
    while i<n:
        if src.startswith("//",i):
            j=src.find("\n",i); i=n if j<0 else j; continue
        c=src[i]
        if c=='"':
            start=i; i+=1
            while i<n:
                if src[i]=='\\': i+=2; continue
                if src[i]=='"': i+=1; break
                i+=1
            raw=src[start:i]
            try: val=json.loads(raw)
            except Exception: continue
            if not HAS_CJK.search(val) or val in EXCLUDE: continue
            prefix=src[max(0,start-45):start]
            if MACRO.search(prefix): continue
            if re.search(r"\btr\s*\(\s*$",prefix): continue
            out.append((start,i,val))
            continue
        i+=1
    return out

def request_one(text, target):
    # The dict-chrome-ex endpoint accepts one text and returns a compact JSON
    # list; it remained available when the gtx endpoint rate-limited long runs.
    qs=[("client","dict-chrome-ex"),("sl","zh-CN"),("tl",target),("q",text)]
    url="https://clients5.google.com/translate_a/t?"+urllib.parse.urlencode(qs)
    last=None
    for attempt in range(7):
        try:
            req=urllib.request.Request(url,headers={"User-Agent":"Mozilla/5.0 WTFKeeper localization build"})
            data=json.load(urllib.request.urlopen(req,timeout=30))
            if isinstance(data,list) and data and isinstance(data[0],str):
                result="".join(data)
            elif isinstance(data,list) and data and isinstance(data[0],list):
                result="".join(str(seg[0]) for seg in data if seg and isinstance(seg[0],str))
            else:
                result="".join(seg[0] for seg in data[0] if seg and isinstance(seg[0],str))
            if not result.strip(): raise ValueError("empty translation")
            return result
        except Exception as e:
            last=e; time.sleep(min(20, 1.2*(attempt+1)*(attempt+1)))
    raise RuntimeError(f"{target}: {last} :: {text[:60]}")

def translate_all(values):
    CACHE.parent.mkdir(parents=True,exist_ok=True)
    cache=json.loads(CACHE.read_text(encoding="utf-8")) if CACHE.exists() else {}
    total=len(LANGS)*len(values)
    cached=sum(len(cache.get(t,{})) for t in LANGS)
    print(f"strings={len(values)} cached_jobs={cached} pending={total-cached}",flush=True)
    # The endpoint accepts several q fields and returns translations in order.
    # Batching is dramatically faster and triggers fewer rate limits than one
    # HTTP request per UI phrase.
    for t in LANGS:
        pending=[v for v in values if v not in cache.get(t,{})]
        # Long paragraphs are sent one-by-one: the public endpoint tends to
        # rate-limit multi-q batches containing long texts.
        for v in [x for x in pending if len(x)>140]:
            tr=request_one(v,t);cache.setdefault(t,{})[v]=tr
            CACHE.write_text(json.dumps(cache,ensure_ascii=False,indent=1),encoding="utf-8")
            print(t,len(cache[t]),"/",len(values),"(long)",flush=True)
            time.sleep(1.0)
        pending=[v for v in pending if len(v)<=140 and v not in cache.get(t,{})]
        # Pack many short labels into ONE text separated by a rare delimiter.
        # A single q request is not subject to the multi-q rate limit; translate
        # preserves the delimiter/newlines so we can split back to 1:1 phrases.
        batches=[];cur=[];chars=0
        for v in pending:
            if cur and (len(cur)>=36 or chars+len(v)>2100): batches.append(cur);cur=[];chars=0
            cur.append(v);chars+=len(v)+5
        if cur:batches.append(cur)
        sep="\n§§§\n"
        for batch in batches:
            translated=request_one(sep.join(batch),t)
            parts=re.split(r"\s*§§§\s*",translated)
            if len(parts)!=len(batch):
                print(f"WARN {t} packed split mismatch {len(parts)} != {len(batch)}; individual fallback",flush=True)
                parts=[request_one(v,t) for v in batch]
            for v,tr in zip(batch,parts): cache.setdefault(t,{})[v]=tr.strip()
            CACHE.write_text(json.dumps(cache,ensure_ascii=False,indent=1),encoding="utf-8")
            print(t,len(cache[t]),"/",len(values),flush=True)
            time.sleep(0.8)
    CACHE.write_text(json.dumps(cache,ensure_ascii=False,indent=1),encoding="utf-8")
    return cache

def rust_str(s):
    # JSON string escaping is valid Rust for the characters used here.
    return json.dumps(s,ensure_ascii=False)

def write_data(values,cache):
    LOCALES.mkdir(exist_ok=True)
    for t in LANGS:
        (LOCALES/f"{t}.json").write_text(json.dumps({v:cache[t][v] for v in values},ensure_ascii=False,indent=2),encoding="utf-8")
    (LOCALES/"zh-CN.json").write_text(json.dumps({v:v for v in values},ensure_ascii=False,indent=2),encoding="utf-8")
    lines=["// GENERATED by tools/localize.py. Edit locales/*.json or the cache and regenerate.","pub static ENTRIES: &[(&str, [&str; 7])] = &["]
    for v in values:
        lines.append("    ("+rust_str(v)+", ["+", ".join(rust_str(cache[t][v]) for t in LANGS)+"]),")
    lines.append("];")
    (ROOT/"src"/"i18n_data.rs").write_text("\n".join(lines)+"\n",encoding="utf-8")

def wrap(src,matches):
    for start,end,val in reversed(matches):
        src=src[:start]+"tr("+src[start:end]+")"+src[end:]
    return src

def main():
    src=GUI.read_text(encoding="utf-8")
    matches=extract(src)
    values=sorted({m[2] for m in matches})
    print(f"wrap occurrences={len(matches)} unique={len(values)}",flush=True)
    cache=translate_all(values)
    write_data(values,cache)
    if "--wrap" in sys.argv:
        GUI.write_text(wrap(src,matches),encoding="utf-8")
        print("wrapped",len(matches),"literals")

if __name__=="__main__": main()

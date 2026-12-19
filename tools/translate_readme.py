"""Generate localized README files from README.en.md (development-time only).
Protects fenced code, inline code, links and Markdown table separators. Uses the
public dict-chrome-ex endpoint in batches; output is cached for reproducibility.
"""
from __future__ import annotations
import json,re,time,urllib.parse,urllib.request
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
TARGETS={"README.zh-TW.md":"zh-TW","README.ru.md":"ru","README.de.md":"de","README.fr.md":"fr","README.ja.md":"ja","README.ko.md":"ko"}
CACHE=ROOT/"tools"/"readme_translation_cache.json"
TOKEN=re.compile(r"WTFKTOKEN\d{5}Z")

def protect(line):
    tokens=[]
    def store(m):
        tokens.append(m.group(0)); return f"WTFKTOKEN{len(tokens)-1:05d}Z"
    # Keep code spans and complete Markdown links untouched.
    s=re.sub(r"`[^`]+`",store,line)
    s=re.sub(r"\[[^\]]+\]\([^)]+\)",store,s)
    return s,tokens

def restore(s,tokens):
    for i,t in enumerate(tokens): s=s.replace(f"WTFKTOKEN{i:05d}Z",t)
    return s

def call(batch,target):
    # One q per HTTP request avoids the endpoint's multi-q quota. Pack short
    # Markdown lines with a rare delimiter; long paragraphs are sent alone.
    sep="\n§§§\n"
    text=sep.join(batch)
    qs=[("client","dict-chrome-ex"),("sl","en"),("tl",target),("q",text)]
    url="https://clients5.google.com/translate_a/t?"+urllib.parse.urlencode(qs)
    for attempt in range(9):
        try:
            req=urllib.request.Request(url,headers={"User-Agent":"Mozilla/5.0 WTFKeeper docs build"})
            out=json.load(urllib.request.urlopen(req,timeout=60))
            translated=out[0] if isinstance(out,list) and out and isinstance(out[0],str) else ""
            parts=re.split(r"\s*§§§\s*",translated)
            if len(parts)==len(batch): return parts
            if len(batch)>1: return [call([x],target)[0] for x in batch]
            raise ValueError(f"translation missing for {target}: {str(out)[:120]}")
        except Exception:
            if attempt==8: raise
            time.sleep(min(25,1.5*(attempt+1)**2))

def main():
    src=(ROOT/"README.en.md").read_text(encoding="utf-8").splitlines()
    cache=json.loads(CACHE.read_text(encoding="utf-8")) if CACHE.exists() else {}
    for filename,target in TARGETS.items():
        c=cache.setdefault(target,{})
        output=[]; in_fence=False
        pending=[]; pending_lines=[]
        def flush():
            nonlocal pending,pending_lines
            todo=[(idx,text) for idx,text in pending if text not in c]
            # Pack whole lines/paragraphs into size-bounded single-q requests.
            groups=[];cur=[];chars=0
            for item in todo:
                if cur and (len(cur)>=14 or chars+len(item[1])>2100):groups.append(cur);cur=[];chars=0
                cur.append(item);chars+=len(item[1])
            if cur:groups.append(cur)
            for group in groups:
                got=call([x[1] for x in group],target)
                for (idx,_),val in zip(group,got): c[idx]=val
                CACHE.write_text(json.dumps(cache,ensure_ascii=False,indent=1),encoding="utf-8")
                time.sleep(1.1)
            pending=[]; pending_lines=[]
        for idx,line in enumerate(src):
            if line.strip().startswith("```"):
                flush(); output.append(("RAW",line)); in_fence=not in_fence; continue
            if in_fence or not line.strip() or re.fullmatch(r"\s*\|?[\s:|-]+\|?\s*",line): output.append(("RAW",line)); continue
            s,toks=protect(line); key=str(idx)
            if key not in c: pending.append((key,s))
            output.append(("LINE",idx,toks))
        flush()
        rendered=[]
        for item in output:
            if item[0]=="RAW": rendered.append(item[1])
            else:
                _,idx,toks=item; val=c[str(idx)]
                if len(TOKEN.findall(val))!=len(toks):
                    # Extremely long/awkward line: fall back to source rather than corrupting markup.
                    print(f"WARN {target} line {idx+1}: token mismatch, using English source"); val=protect(src[idx])[0]
                rendered.append(restore(val,toks))
        (ROOT/filename).write_text("\n".join(rendered)+"\n",encoding="utf-8")
        CACHE.write_text(json.dumps(cache,ensure_ascii=False,indent=1),encoding="utf-8")
        print("wrote",filename,len(rendered),"lines",flush=True)

if __name__=="__main__": main()

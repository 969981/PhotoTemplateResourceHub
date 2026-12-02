"""Discover public download URLs, not assets. No assumed redistribution rights."""
import hashlib, json, re, time
from html.parser import HTMLParser
from urllib.parse import urljoin, urlparse, unquote
from urllib.request import Request, urlopen
from pathlib import Path
BASE="https://www.gmic.eu/color_presets/"
class Links(HTMLParser):
    def __init__(self): super().__init__();self.links=[]
    def handle_starttag(self,tag,attrs):
        if tag=="a":
            href=dict(attrs).get("href")
            if href:self.links.append(href)
def page(url):
    with urlopen(Request(url,headers={"User-Agent":"PhotoTemplateResourceHub/0.3 (metadata catalog)"}),timeout=40) as r:
        raw=r.read(8*1024*1024+1)
    if len(raw)>8*1024*1024:raise ValueError("page too large")
    p=Links();p.feed(raw.decode("utf-8",errors="replace"))
    return p.links,hashlib.sha256(raw).hexdigest()
def inside(url):
    u=urlparse(url)
    return u.scheme=="https" and u.hostname in {"gmic.eu","www.gmic.eu"} and u.path.startswith("/color_presets/")
def collect():
    links,_=page(BASE)
    pages={BASE}
    for href in links:
        url=urljoin(BASE,href)
        if inside(url) and re.search(r"_sample_1\.html$",urlparse(url).path):pages.add(url)
    if len(pages)<15:raise ValueError("category discovery unexpectedly incomplete")
    entries={};evidence=[]
    for url in sorted(pages):
        links,sha=page(url);evidence.append({"url":url,"page_sha256":sha})
        for href in links:
            target=urljoin(url,href);p=urlparse(target)
            if not inside(target) or "/clut/" not in p.path or not p.path.lower().endswith((".png",".cube",".zip")):continue
            key=p.path.rsplit(".",1)[0]
            row=entries.setdefault(key,{"source_id":"gmic","name_original":unquote(key.rsplit("/",1)[-1]),"category":key.split("/")[2],"variants":{},"license_status":"pending_review","redistribution_allowed":False})
            ext=p.path.rsplit(".",1)[-1].lower()
            row["variants"][ext]=target
        time.sleep(0.2)
    if not entries:raise ValueError("no downloadable entries")
    return {"candidate_count":len(entries),"page_count":len(pages),"evidence":evidence,"entries":[entries[k] for k in sorted(entries)]}
if __name__=="__main__":
    data=collect();p=Path("build/gmic-inventory.json");p.parent.mkdir(exist_ok=True);p.write_text(json.dumps(data,ensure_ascii=False,indent=2)+"\n",encoding="utf-8");print(f'G MIC: {data["candidate_count"]} candidate styles, {data["page_count"]} pages')

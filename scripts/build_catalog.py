"""Build a metadata-only SQLite/JSON catalog from pinned snapshots and optional CI reports."""
import argparse, hashlib, json, re, sqlite3
from pathlib import Path
from format_probe import read
def key(*parts):return hashlib.sha256(json.dumps(parts,ensure_ascii=False,separators=(",",":")).encode()).hexdigest()
def main():
    p=argparse.ArgumentParser();p.add_argument("--gmic");p.add_argument("--probe");p.add_argument("--conversion");p.add_argument("--output",default="build/catalog");a=p.parse_args()
    out=Path(a.output);out.mkdir(parents=True,exist_ok=True)
    cats={x["id"]:x for x in read("taxonomy/categories.json")}
    rules=read("taxonomy/classification-rules.json")
    extra=[
      ("japanese.airy",r"\b(airy|pastel 400|airiness)\b"),
      ("korean.editorial",r"korean editorial|korean magazine"),
      ("cinematic",r"\b(cinematic|cinema)\b"),
      ("cinematic.bleach",r"bleach.?bypass"),
      ("vintage",r"\b(vintage|faded|retro)\b"),
      ("effects.mono",r"black\s*&\s*white|b&w|black.white"),
      ("landscape",r"landscape\s*&\s*nature"),
      ("street.night",r"city\s*&\s*night|night glow"),
      ("film",r"film\s*[·:]\s*(color|slide|instant|black)"),
      ("effects.infrared",r"infrared|infra.red"),
      ("landscape.sunset",r"sunset"),
      ("seasonal.autumn",r"fallcolors|autumn"),
    ]
    rules=rules+extra
    probe={}
    if a.probe:
        for x in json.loads(Path(a.probe).read_text()):
            if x["status"]=="pass":probe[(x["source_id"],x["path"],x.get("entry_id"))]=x
    conv={}
    if a.conversion:
        conv={x["entry_id"]:x for x in json.loads(Path(a.conversion).read_text())["entries"]}
    labels={e["entry_id"]:e for e in read("taxonomy/openstill-originals-labels.json")}
    rows=[]
    def add(src,rev,path,entry,name,fmt,categories,declared=None,git_sha=None,url=None,original=None):
        text=" ".join((name,path,original or "")).replace("_"," ")
        matched=set(categories)|{c for c,pat in rules if re.search(pat,text,re.I)}
        label=labels.get(entry,{}) if src=="openstill" else {}
        matched.update(label.get("categories",[]))
        assert matched<=cats.keys()
        verified=probe.get((src,path,entry),{})
        converted=conv.get(entry,{}) if src=="openstill" else {}
        rows.append({"id":key(src,path,entry),"source_id":src,"source_revision":rev,"source_path":path,"entry_id":entry,"name_original":name,"name_zh":label.get("name_zh"),"tags":label.get("tags",[]),"categories":sorted(matched),"format_candidate":fmt,"declared_license":declared,"git_blob_sha":git_sha,"source_url":url,"file_sha256":verified.get("sha256"),"decoded_sha256":converted.get("decoded_sha256") or verified.get("decoded_sha256"),"quantized_table_sha256":converted.get("quantized_table_sha256"),"format_verified":bool(verified or converted),"license_status":"pending_review","redistribution_allowed":False})
    for s in read("sources/lock.json")["resolved"]:
        snap=read("indexes/inventory/"+s["source_id"]+".json")
        for e in snap["entries"]:
            add(s["source_id"],s["revision"],e["source_path"],e.get("entry_id"),e["name_original"],e["format_candidate"],e["categories_candidate"],e.get("declared_license"),e["git_blob_sha"],original=e.get("upstream_category"))
    if a.gmic:
        g=json.loads(Path(a.gmic).read_text())
        assert g["candidate_count"]==len(g["entries"])
        rev=key(sorted((e["url"],e["page_sha256"]) for e in g["evidence"]))
        for e in g["entries"]:
            assert e["license_status"]=="pending_review" and not e["redistribution_allowed"]
            # Stable group key from full variant path stem; no payload or guessed format.
            variants=e["variants"]; u=next(iter(sorted(variants.values())))
            path=u.rsplit(".",1)[0]
            add("gmic",rev,path,None,e["name_original"],"web_variant_group",[],url=u,original=e.get("category"))
            rows[-1]["variant_urls"]=variants
    assert len({r["id"] for r in rows})==len(rows)
    rows.sort(key=lambda x:x["id"])
    dbpath=out/"catalog.sqlite"
    if dbpath.exists():dbpath.unlink()
    with sqlite3.connect(dbpath) as db:
        db.executescript("""
        PRAGMA foreign_keys=ON;
        CREATE TABLE category(id TEXT PRIMARY KEY, name_zh TEXT NOT NULL, name_en TEXT NOT NULL);
        CREATE TABLE candidate(id TEXT PRIMARY KEY, source_id TEXT NOT NULL, source_revision TEXT NOT NULL, source_path TEXT NOT NULL, entry_id TEXT, name_original TEXT NOT NULL, name_zh TEXT, format_candidate TEXT NOT NULL, declared_license TEXT, git_blob_sha TEXT, source_url TEXT, variant_urls_json TEXT, file_sha256 TEXT, decoded_sha256 TEXT, quantized_table_sha256 TEXT, format_verified INTEGER NOT NULL, license_status TEXT NOT NULL CHECK(license_status='pending_review'), redistribution_allowed INTEGER NOT NULL CHECK(redistribution_allowed=0));
        CREATE TABLE tag(id TEXT PRIMARY KEY, name_zh TEXT NOT NULL, name_en TEXT NOT NULL);
        CREATE TABLE candidate_tag(candidate_id TEXT REFERENCES candidate(id), tag_id TEXT REFERENCES tag(id), PRIMARY KEY(candidate_id,tag_id));
        CREATE TABLE candidate_category(candidate_id TEXT REFERENCES candidate(id), category_id TEXT REFERENCES category(id), PRIMARY KEY(candidate_id,category_id));
        CREATE INDEX candidate_source ON candidate(source_id);
        CREATE INDEX candidate_format ON candidate(format_candidate);
        CREATE INDEX candidate_file_hash ON candidate(file_sha256);
        CREATE INDEX candidate_numeric_hash ON candidate(quantized_table_sha256);
        CREATE INDEX category_candidates ON candidate_category(category_id);
        """)
        db.executemany("INSERT INTO category VALUES(?,?,?)",[(c["id"],c["name_zh"],c["name_en"]) for c in cats.values()])
        cols=["id","source_id","source_revision","source_path","entry_id","name_original","name_zh","format_candidate","declared_license","git_blob_sha","source_url","variant_urls_json","file_sha256","decoded_sha256","quantized_table_sha256","format_verified","license_status","redistribution_allowed"]
        db.executemany("INSERT INTO candidate VALUES("+",".join("?" for _ in cols)+")",[[json.dumps(r.get("variant_urls"),ensure_ascii=False) if k=="variant_urls_json" and r.get("variant_urls") else r.get(k) for k in cols] for r in rows])
        db.executemany("INSERT INTO candidate_category VALUES(?,?)",[(r["id"],c) for r in rows for c in r["categories"]])
        db.executemany("INSERT INTO tag VALUES(?,?,?)",[(t["id"],t["name_zh"],t["name_en"]) for t in read("taxonomy/tags.json")])
        db.executemany("INSERT INTO candidate_tag VALUES(?,?)",[(r["id"],t) for r in rows for t in r["tags"]])
        assert db.execute("PRAGMA integrity_check").fetchone()[0]=="ok"
        assert not db.execute("PRAGMA foreign_key_check").fetchall()
        hashes=db.execute("SELECT count(*) FROM (SELECT file_sha256 FROM candidate WHERE file_sha256 IS NOT NULL GROUP BY file_sha256 HAVING count(*)>1)").fetchone()[0]
        numeric=db.execute("SELECT count(*) FROM (SELECT quantized_table_sha256 FROM candidate WHERE quantized_table_sha256 IS NOT NULL GROUP BY quantized_table_sha256 HAVING count(*)>1)").fetchone()[0]
    summary={"candidates":len(rows),"classified_candidates":sum(bool(r["categories"]) for r in rows),"format_verified":sum(r["format_verified"] for r in rows),"file_duplicate_groups":hashes,"numeric_duplicate_groups":numeric,"approved_assets":0,"translated_names":sum(bool(r["name_zh"]) for r in rows),"tagged_candidates":sum(bool(r["tags"]) for r in rows)}
    (out/"catalog.json").write_text(json.dumps(rows,ensure_ascii=False,indent=2)+"\n",encoding="utf-8")
    (out/"summary.json").write_text(json.dumps(summary,indent=2)+"\n",encoding="utf-8")
    print("Catalog:",json.dumps(summary))
if __name__=="__main__":main()

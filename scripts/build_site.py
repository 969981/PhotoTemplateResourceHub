"""Produce static site with metadata only. No LUT/photo files are copied."""
import argparse,json,shutil
from pathlib import Path
from format_probe import read
def main():
    p=argparse.ArgumentParser();p.add_argument("--catalog",default="build/catalog/catalog.json");p.add_argument("--output",default="build/site");a=p.parse_args()
    rows=json.loads(Path(a.catalog).read_text(encoding="utf-8"));out=Path(a.output)
    out.mkdir(parents=True,exist_ok=True)
    for name in ["index.html","style.css","app.mjs","core.mjs","recipe-core.mjs"]:shutil.copyfile(Path("site")/name,out/name)
    (out/"data").mkdir(exist_ok=True)
    safe=[]
    for r in rows:
        assert not r["redistribution_allowed"]
        safe.append({k:r[k] for k in ("id","source_id","name_original","name_zh","categories","tags","format_candidate","declared_license")})
    payload={"rows":safe,"categories":read("taxonomy/categories.json"),"tags":read("taxonomy/tags.json"),"aliases":read("taxonomy/aliases.json")}
    (out/"data/catalog.json").write_text(json.dumps(payload,ensure_ascii=False,separators=(",",":")),encoding="utf-8")
    shutil.copyfile(Path("recipes/chinese-styles.json"),out/"data/recipes.json")
    print(f"Static site: {len(safe)} candidates; {sum(bool(r['name_zh']) for r in safe)} Chinese names")
if __name__=="__main__":main()

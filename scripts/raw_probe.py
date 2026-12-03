"""Pinned real NEF regression. No RAW bytes or derived images published."""
import json,subprocess
from pathlib import Path
from format_probe import read,get,digest
def main():
    out=Path("build/raw");out.mkdir(parents=True,exist_ok=True)
    results=[]
    for s in read("samples/raw-registry.json"):
        data=get(s["url"],max_size=s["size_bytes"])
        if len(data)!=s["size_bytes"] or digest(data)!=s["sha256"]:raise ValueError("RAW fixture hash or length mismatch")
        p=out/(s["id"]+".nef");p.write_bytes(data)
        def run(command):
            return json.loads(subprocess.check_output(["target/release/photo-cli",command,str(p)],text=True))
        meta=run("raw-info")
        if "nikon" not in meta["make"].lower() or meta["components"]!=1:raise ValueError("unexpected Nikon CFA")
        linear=run("raw-linear-stats")
        results.append({"id":s["id"],"sha256":s["sha256"],"metadata":meta,"linear":linear})
        print(f"RAW: {meta['make']} {meta['model']}; {meta['width']}x{meta['height']}; {meta['cfa']}; camera-linear {linear['width']}x{linear['height']}")
    (out/"report.json").write_text(json.dumps({"count":len(results),"results":results,"display_render_validated":False},indent=2)+"\n")
    print(f"RAW probe: {len(results)} pinned files decoded and linearized")
if __name__=="__main__":main()

"""Fetch pinned Hald samples, verify Git blobs, test Rust decoder and CUBE output."""
import json,subprocess
from pathlib import Path
from format_probe import read,raw,require_blob,digest
from lut_convert import parse_export
def main():
    out=Path("build/native-hald");out.mkdir(parents=True,exist_ok=True)
    rows=[]
    for source in ["natron","t3mujin","rawtherapee"]:
        s=read("indexes/inventory/"+source+".json")
        for fmt in ["hald_png","hald_tiff"]:
            entries=[e for e in s["entries"] if e["format_candidate"]==fmt][:2]
            for j,e in enumerate(entries):
                data=raw(s["repository"],s["revision"],e["source_path"]);require_blob(data,e)
                path=out/f"{source}-{fmt}-{j}.{('png' if fmt=='hald_png' else 'tif')}"
                path.write_bytes(data);cube=path.with_suffix(".cube")
                if cube.exists():cube.unlink()
                proc=subprocess.run(["target/release/photo-cli","hald-cube",str(path),str(cube)],capture_output=True,text=True,check=True)
                text=cube.read_text();n=int(text.splitlines()[0].split()[1]);t=parse_export(text,n)
                if t.min()<0 or t.max()>1:raise ValueError("invalid normalized table")
                rows.append({"source_id":source,"source_path":e["source_path"],"sha256":digest(data),"dimension":n,"decoder":proc.stdout.strip(),"cube_sha256":digest(cube.read_bytes())})
    (out/"report.json").write_text(json.dumps({"count":len(rows),"entries":rows,"redistribution_approved":False},indent=2)+"\n")
    print("Native Hald: "+str(len(rows))+" actual files decoded; "+str(sum("16-bit" in r["decoder"] for r in rows))+" 16-bit")
if __name__=="__main__":main()

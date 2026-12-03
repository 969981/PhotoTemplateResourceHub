"""Audit mapped and unsupported keys on pinned upstream XMPs; publish no preset values."""
import collections,json,subprocess
from pathlib import Path
from format_probe import read,require_blob,digest
def main():
    root=Path("build/upstream-xmp").resolve()
    snap=read("indexes/inventory/emulsion.json")
    assert subprocess.check_output(["git","-C",str(root),"rev-parse","HEAD"],text=True).strip()==snap["revision"]
    out=Path("build/xmp-mapping");out.mkdir(parents=True,exist_ok=True)
    rows=[];freq={k:collections.Counter() for k in ("observed","mapped","unsupported","rejected","metadata")}
    first=None; converted=0; hashes=set(); cube=out/'sample.cube'
    for e in snap["entries"]:
        path=(root/e["source_path"]).resolve()
        assert path.is_relative_to(root)
        b=path.read_bytes();require_blob(b,e)
        r=json.loads(subprocess.check_output(["target/release/photo-cli","xmp-info",str(path)],text=True))
        assert not r["adobe_equivalence_validated"]
        for k,v in freq.items():v.update(r[k])
        rows.append({"path":e["source_path"],"sha256":digest(b),**{k:sorted(r[k]) for k in freq}})
        if r["mapped"]:
            if first is None:first=path
            subprocess.run(["target/release/photo-cli","xmp-cube",str(path),"17",str(cube),"--accept-approximation"],check=True,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
            lines=cube.read_text().splitlines();assert len(lines)==17**3+3 and lines[0]=="LUT_3D_SIZE 17"
            for line in lines[3:]:
                rgb=list(map(float,line.split()));assert len(rgb)==3 and all(0<=x<=1 for x in rgb)
            hashes.add(digest(cube.read_bytes()));cube.unlink();converted+=1
    assert len(rows)==451 and first is not None
    assert converted==451
    report={"count":len(rows),"converted":converted,"distinct_cube_hashes":len(hashes),"files_with_mapping":sum(bool(x["mapped"]) for x in rows),"key_counts":{k:len(v) for k,v in freq.items()},"frequency":{k:dict(v) for k,v in freq.items()},"entries":rows,"adobe_equivalence_validated":False}
    (out/"report.json").write_text(json.dumps(report,indent=2)+"\n")
    print("XMP full CUBE conversion:",converted,"files;",len(hashes),"distinct file hashes")
    print("XMP mapping:",len(rows),"files;",report["files_with_mapping"],"with mapped parameters;",report["key_counts"])
if __name__=="__main__":main()

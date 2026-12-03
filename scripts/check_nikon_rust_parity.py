"""Compare independently decoded Rust JSON and bytes against Python on pinned corpora."""
import argparse
import json
import subprocess
import tempfile
from pathlib import Path
import nikon_picture_control as n

def project(info):
    keys=("version","format","name","semantic_status","records","bytes","base_mode_hex","comment","parameters","parameter_states","color_blender","color_blender_tail_hex","color_grading")
    out={k:info[k] for k in keys if k in info}
    if "curve" in info:
        out["curve"]={k:info["curve"][k] for k in ("length","raw_hex","points","lut_u16_be","header_hex","point_count","levels","points_strictly_increasing") if k in info["curve"]}
    return out

def main():
    p=argparse.ArgumentParser();p.add_argument("binary",type=Path);p.add_argument("root",type=Path);p.add_argument("--expected",type=int,required=True);a=p.parse_args()
    paths=[f for f in sorted(a.root.rglob("*")) if f.is_file() and ".git" not in f.relative_to(a.root).parts and (f.suffix.lower() in {".np3",".np2",".ncp"} or (not f.suffix and f.read_bytes()[:4]==n.MAGIC))]
    counts={"files":len(paths),"byte_roundtrip":0,"semantic_parity":0,"flexible_parity":0,"curve_parity":0,"classic_container_parity":0,"comment_parity":0}
    if len(paths)!=a.expected:raise ValueError("corpus size mismatch")
    with tempfile.TemporaryDirectory() as tmp:
        for i,f in enumerate(paths):
            data=f.read_bytes();py=n.inspect(data,fit_curves=False)
            rust=json.loads(subprocess.check_output([str(a.binary), "inspect",str(f)],text=True,encoding="utf-8"))
            if project(py)!=project(rust) or not rust["roundtrip"]:
                keys=[k for k in project(py).keys()|project(rust).keys() if project(py).get(k)!=project(rust).get(k)]
                raise ValueError(f"{f}: semantic mismatch {keys}")
            output=Path(tmp)/str(i)
            subprocess.run([str(a.binary),"roundtrip",str(f),str(output)],check=True)
            if output.read_bytes()!=data:raise ValueError(f"{f}: byte mismatch")
            counts["byte_roundtrip"]+=1;counts["semantic_parity"]+=1
            counts["flexible_parity"]+=py["semantic_status"]=="flexible_color"
            counts["classic_container_parity"]+=py["semantic_status"] in {"classic_np3_candidate","legacy_ncp_candidate"}
            counts["curve_parity"]+="curve" in py;counts["comment_parity"]+="comment" in py
    print(json.dumps(counts,indent=2))
if __name__=="__main__":main()

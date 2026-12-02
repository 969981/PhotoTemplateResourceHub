"""Independent OpenStill planar data -> red-fast CUBE and numerical fingerprints.
No color-space equivalence is inferred; use only for technical comparisons.
"""
import hashlib, io, struct, json
from pathlib import Path
import numpy as np
from format_probe import read, raw, require_blob, pack_entry

def table_from_planes(decoded,n,bits):
    a=np.frombuffer(decoded,dtype="<u2")
    if a.size!=3*n**3 or not 8<=bits<=16 or a.max()>(1<<bits)-1: raise ValueError("bad planes")
    return a.reshape(3,-1).T.astype(np.float64)/((1<<bits)-1)

def cube_text(table,n):
    if table.shape!=(n**3,3) or not np.isfinite(table).all(): raise ValueError("invalid table")
    out=io.StringIO()
    out.write(f"LUT_3D_SIZE {n}\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n")
    np.savetxt(out,table,fmt="%.6f")
    return out.getvalue()

def parse_export(text,n):
    lines=text.splitlines()
    if lines[:3]!=[f"LUT_3D_SIZE {n}","DOMAIN_MIN 0 0 0","DOMAIN_MAX 1 1 1"]: raise ValueError("unexpected cube header")
    table=np.loadtxt(io.StringIO("\n".join(lines[3:])),dtype=np.float64)
    if table.shape!=(n**3,3) or not np.isfinite(table).all(): raise ValueError("bad cube samples")
    return table

def fingerprint(table,n):
    # Exact equality at six-decimal quantization, same dimension and unit domain.
    # This does NOT establish same appearance across color spaces or different dimensions.
    micro=np.floor(table*1_000_000+0.5).astype("<i4")
    return hashlib.sha256(b"RGB_RED_FAST_UNIT_DOMAIN_MICRO_V1\0"+struct.pack("<I",n)+micro.tobytes()).hexdigest()

def sample(table,n,points):
    p=np.clip(np.asarray(points,dtype=np.float64),0,1)*(n-1)
    lo=np.floor(p).astype(int); hi=np.minimum(lo+1,n-1); f=p-lo
    out=np.zeros_like(p)
    for b in (0,1):
        for g in (0,1):
            for r in (0,1):
                selector=np.array([r,g,b],dtype=bool)
                x=np.where(selector,hi,lo)
                w=np.prod(np.where(selector,f,1-f),axis=1)
                out+=table[x[:,0]+n*(x[:,1]+n*x[:,2])]*w[:,None]
    return out

def main():
    snap=read("indexes/inventory/openstill.json"); repo,rev=snap["repository"],snap["revision"]
    pack=raw(repo,rev,snap["entries"][0]["source_path"]); require_blob(pack,snap["entries"][0])
    catalog=json.loads(raw(repo,rev,"Resources/LUTs/catalog.json"))
    meta={e["id"]:e for e in catalog["entries"]}
    rows=[]; groups={}
    # A fixed synthetic RGB chart; not a photograph, and no upstream-derived image is published.
    points=np.array([[r,g,b] for b in np.linspace(0,1,9) for g in np.linspace(0,1,9) for r in np.linspace(0,1,9)])
    for row in snap["entries"]:
        key=row["entry_id"]; bits=meta[key].get("bits",16); n=row["dimension"]
        info,planes=pack_entry(pack,row,bits,return_planes=True)
        table=table_from_planes(planes,n,bits); text=cube_text(table,n)
        decoded=parse_export(text,n); err=float(np.max(np.abs(table-decoded)))
        if err>0.500001e-6: raise ValueError(f"roundtrip error {key}: {err}")
        fp=fingerprint(decoded,n); groups.setdefault(fp,[]).append(key)
        result=sample(decoded,n,points)
        rows.append({"entry_id":key,"dimension":n,"bits":bits,"decoded_sha256":info["decoded_sha256"],"cube_sha256":hashlib.sha256(text.encode()).hexdigest(),"quantized_table_sha256":fp,"max_roundtrip_error":err,"chart_mean_absolute_delta":float(np.mean(np.abs(result-points))),"declared_license":meta[key].get("license"),"redistribution_allowed":False})
    report={"entries":rows,"count":len(rows),"unique_quantized_tables":len(groups),"exact_numeric_duplicate_groups":[v for v in groups.values() if len(v)>1],"max_roundtrip_error":max(r["max_roundtrip_error"] for r in rows),"color_space_validated":False}
    p=Path("build/lut-conversion-report.json"); p.parent.mkdir(exist_ok=True);p.write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    print(f'Cube roundtrip: {len(rows)}/{len(rows)} passed; {len(groups)} unique quantized tables; max error {report["max_roundtrip_error"]:.9g}')
if __name__=="__main__": main()

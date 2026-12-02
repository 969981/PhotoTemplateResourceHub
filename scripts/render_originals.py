"""Real-photo technical rendering of CC0-declared original LUTs.
Default: publish metrics only; --write-previews saves images locally for review.
"""
import argparse, hashlib, io, json
from pathlib import Path
import numpy as np
from PIL import Image, ImageCms, ImageOps
from format_probe import read, raw, require_blob, pack_entry, digest, git_blob
from lut_convert import table_from_planes, sample

STRENGTHS=(0.3,0.7,1.0)

def rgb_image(data):
    with Image.open(io.BytesIO(data)) as im:
        im=ImageOps.exif_transpose(im)
        icc=im.info.get("icc_profile")
        if icc:
            im=ImageCms.profileToProfile(im,ImageCms.ImageCmsProfile(io.BytesIO(icc)),ImageCms.createProfile("sRGB"),outputMode="RGB")
            policy="embedded_ICC_to_sRGB"
        else:
            im=im.convert("RGB");policy="untagged_assumed_sRGB"
        im.thumbnail((256,256),Image.Resampling.LANCZOS)
        return np.asarray(im).copy(),policy

def blend(original,mapped,strength):
    if not 0<=strength<=1 or original.shape!=mapped.shape: raise ValueError("invalid blend")
    mixed=original*(1-strength)+mapped*strength
    return np.floor(np.clip(mixed,0,1)*255+0.5).astype(np.uint8)

def main():
    p=argparse.ArgumentParser();p.add_argument("--output",default="build/render-report.json");p.add_argument("--write-previews",action="store_true");args=p.parse_args()
    output=Path(args.output);output.parent.mkdir(parents=True,exist_ok=True)
    evidence=read("indexes/openstill-originals-evidence.json")
    repo,rev=evidence["source_repository"],evidence["source_revision"]
    upstream={}
    for e in evidence["evidence_files"]:
        data=raw(repo,rev,e["path"])
        if git_blob(data)!=e["git_blob_sha"]:raise ValueError("evidence blob mismatch")
        upstream[e["path"]]=data
    catalog=json.loads(upstream["Resources/LUTs/catalog.json"])
    recipes=json.loads(upstream["Resources/LUTs/originals.json"])
    provenance=upstream["Resources/Licenses/LUTs/PROVENANCE.md"].decode()
    if "CC0 1.0 Universal" not in upstream["Resources/Licenses/LUTs/CC0-1.0.txt"].decode():raise ValueError("license text mismatch")
    assert "display (sRGB)" in recipes["about"]
    metas={e["id"]:e for e in catalog["entries"]}
    recipe_names=[x["name"] for x in recipes["looks"]]
    snap=read("indexes/inventory/openstill.json")
    assert snap["revision"]==rev
    entries={e["entry_id"]:e for e in snap["entries"]}
    pack=raw(repo,rev,snap["entries"][0]["source_path"]);require_blob(pack,snap["entries"][0])
    photos={}
    sample_meta=[]
    for s in read("samples/registry.json"):
        data=raw(s["repository"],s["revision"],s["path"])
        if digest(data)!=s["sha256"]:raise ValueError("sample SHA256 mismatch")
        pixels,policy=rgb_image(data)
        photos[s["id"]]=pixels
        sample_meta.append({"id":s["id"],"sha256":s["sha256"],"width":pixels.shape[1],"height":pixels.shape[0],"color_policy":policy,"credit":s["credit"],"license_declaration":s["license_declaration"]})
    rows=[];checked=set()
    for e in evidence["entries"]:
        k=e["entry_id"];m=metas[k];row=entries[k]
        if k in checked or not k.startswith("openstill-") or m["name"]!=e["recipe_name"] or recipe_names.count(m["name"])!=1 or m["license"]!="CC0-1.0" or m["creator"]!="OpenStill":raise ValueError("original provenance mismatch "+k)
        line=f'| {k} | {m["name"]} | CC0-1.0 | OpenStill | originals.json |'
        if line not in provenance.splitlines() or e["decoded_sha256"]!=m["checksum"]:raise ValueError("original evidence mismatch "+k)
        checked.add(k)
        bits=m.get("bits",16);n=row["dimension"]
        info,planes=pack_entry(pack,row,bits,return_planes=True)
        table=table_from_planes(planes,n,bits)
        for sid,pixels in photos.items():
            original=pixels.astype(np.float64)/255
            mapped=sample(table,n,original.reshape(-1,3)).reshape(original.shape)
            assert np.isfinite(mapped).all()
            assert np.array_equal(blend(original,mapped,0),pixels)
            for strength in STRENGTHS:
                result=blend(original,mapped,strength)
                rows.append({"entry_id":k,"sample_id":sid,"strength":strength,"pixel_sha256":digest(result.tobytes()),"mean_absolute_delta":float(np.mean(np.abs(result.astype(np.float64)-pixels))/255),"clipped_channel_fraction":float(np.mean((result==0)|(result==255)))})
                if args.write_previews:
                    dest=output.parent/"local-previews"/sid/k
                    dest.mkdir(parents=True,exist_ok=True)
                    original_path=dest/"original.png"
                    if not original_path.exists():Image.fromarray(pixels).save(original_path)
                    Image.fromarray(result).save(dest/f"strength-{int(strength*100)}.png")
    assert len(checked)==77 and len(rows)==77*len(photos)*len(STRENGTHS)
    report={"originals_evidence_matched":len(checked),"samples":sample_meta,"strengths":list(STRENGTHS),"renders":len(rows),"results":rows,"human_publication_approved":False}
    output.write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    print(f"Original evidence: {len(checked)}/77 matched; photo rendering: {len(rows)} results, {len(photos)} samples, {len(STRENGTHS)} strengths")
if __name__=="__main__":main()

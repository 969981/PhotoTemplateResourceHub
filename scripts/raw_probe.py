"""Pinned NEF end-to-end regression using explicit LibRaw development backend."""
import json,subprocess,struct
from pathlib import Path
from PIL import Image
from format_probe import read,get,digest
def main():
    out=Path("build/raw");out.mkdir(parents=True,exist_ok=True)
    results=[]
    for s in read("samples/raw-registry.json"):
        data=get(s["url"],max_size=s["size_bytes"])
        if len(data)!=s["size_bytes"] or digest(data)!=s["sha256"]:raise ValueError("RAW fixture hash or length mismatch")
        p=out/(s["id"]+Path(s["url"]).suffix.lower());p.write_bytes(data)
        legacy=subprocess.run(["target/release/photo-cli","raw-info",str(p)],capture_output=True,text=True)
        row={"id":s["id"],"sha256":s["sha256"],"rawloader_status":"passed" if legacy.returncode==0 else "unsupported_or_failed","rawloader_error":legacy.stderr.strip() if legacy.returncode else None}
        if legacy.returncode==0:row["rawloader_metadata"]=json.loads(legacy.stdout)
        renders=[]
        for strength in ["0","0.7"]:
            dest=out/f"{s['id']}-{strength}.png"
            if dest.exists():dest.unlink()
            subprocess.run(["target/release/photo-cli","raw-apply","korean-cream-v2",strength,"dcraw_emu",str(p),str(dest)],check=True)
            with dest.open("rb") as f:header=f.read(33)
            assert header[:8]==b"\x89PNG\r\n\x1a\n" and header[24]==16 and header[25]==6
            w,h=struct.unpack(">II",header[16:24])
            with Image.open(dest) as im:
                assert im.size==(w,h) and im.info.get("icc_profile")
                im.thumbnail((128,128));im=im.convert("RGB")
                pixels=im.tobytes();assert len(set(pixels))>32
                thumb_hash=digest(pixels)
            renders.append({"strength":float(strength),"width":w,"height":h,"depth":16,"icc":True,"thumbnail_pixel_sha256":thumb_hash,"png_sha256":digest(dest.read_bytes())})
        assert renders[0]["width"]==renders[1]["width"] and renders[0]["height"]==renders[1]["height"]
        assert renders[0]["thumbnail_pixel_sha256"]!=renders[1]["thumbnail_pixel_sha256"]
        if s["id"]=="nikon-z6-nef":
            dest=out/"z6-half-auto.png"
            if dest.exists():dest.unlink()
            subprocess.run(["target/release/photo-cli","raw-apply-options","korean-cream-v2","0.7","dcraw_emu",str(p),str(dest),"auto","1.25","2","3","half","tetrahedral"],check=True)
            with Image.open(dest) as im:
                assert im.width<renders[0]["width"] and im.height<renders[0]["height"] and im.info.get("icc_profile")
                row["half_auto"]={"width":im.width,"height":im.height,"sha256":digest(dest.read_bytes())}
            assert dest.read_bytes()[24]==16
        row["renders"]=renders;results.append(row)
        print(f"RAW develop: {s['id']}; {renders[0]['width']}x{renders[0]['height']}; 2 RGB16 renders with ICC; distinct pixels")
    (out/"report.json").write_text(json.dumps({"count":len(results),"results":results,"backend":"LibRaw dcraw_emu","visual_review_approved":False},indent=2)+"\n")
    print(f"RAW end-to-end: {len(results)} pinned files; {sum(len(x['renders']) for x in results)} renders passed")
if __name__=="__main__":main()

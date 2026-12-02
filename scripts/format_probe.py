"""Private transient byte validation; no upstream payload is published."""
import argparse, array, hashlib, io, json, math, re, sys, zlib, zipfile
from pathlib import Path
from urllib.parse import quote
from urllib.request import Request, urlopen
from xml.etree import ElementTree as ET
from configparser import ConfigParser
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
CRS = "http://ns.adobe.com/camera-raw-settings/1.0/"
def digest(data): return hashlib.sha256(data).hexdigest()
def read(p): return json.loads((ROOT / p).read_text(encoding="utf-8"))
def get(url, max_size=64*1024*1024):
    with urlopen(Request(url, headers={"User-Agent":"PhotoTemplateResourceHub/0.3"}), timeout=60) as r:
        b = r.read(max_size+1)
    if len(b)>max_size: raise ValueError("response too large")
    return b
def raw(repo, rev, path):
    return get(f"https://raw.githubusercontent.com/{repo}/{rev}/{quote(path, safe='/')}")
def git_blob(data):
    return hashlib.sha1(f"blob {len(data)}\0".encode()+data).hexdigest()
def require_blob(data, row):
    if git_blob(data)!=row["git_blob_sha"]: raise ValueError("Git blob mismatch")
def xmp(data):
    root=ET.fromstring(data)
    keys=set()
    for node in root.iter():
        keys.update(k[len(CRS)+2:] for k in node.attrib if k.startswith("{"+CRS+"}"))
        if node.tag.startswith("{"+CRS+"}"): keys.add(node.tag[len(CRS)+2:])
    if not keys: raise ValueError("no camera raw settings")
    return {"parameter_keys":sorted(keys),"parameter_count":len(keys)}
def pp3(data):
    p=ConfigParser(interpolation=None, strict=False);p.optionxform=str;p.read_string(data.decode("utf-8-sig"))
    if not p.sections(): raise ValueError("no PP3 sections")
    return {"sections":p.sections(),"parameter_count":sum(len(p[s]) for s in p.sections())}
def dtstyle(data):
    root=ET.fromstring(data)
    if root.tag!="darktable_style": raise ValueError("not darktable_style")
    return {"plugin_count":len(root.findall(".//plugin"))}
def hald(data):
    with Image.open(io.BytesIO(data)) as im:
        w,h=im.size; mode=im.mode; fmt=im.format
        level=next((n for n in range(2,17) if n**3==w==h),None)
        if level is None or mode not in ("RGB","RGBA"): raise ValueError("not supported RGB Hald geometry")
        im.load()
        if mode=="RGBA" and im.getchannel("A").getextrema()!=(255,255): raise ValueError("non-opaque Hald alpha")
        return {"width":w,"height":h,"level":level,"lut_size":level**2,"mode":mode,"image_format":fmt,"layout_only":True}
def pack_entry(pack, row, bits=16, return_planes=False):
    n,o,l=row["dimension"],row["pack_offset"],row["pack_length"]
    if pack[:8]!=b"OSLUTPK1" or not 2<=n<=65 or not 8<=bits<=16 or o<8 or l<=0 or o+l>len(pack): raise ValueError("invalid pack bounds")
    expected=n**3*6
    z=zlib.decompressobj(-15)
    delta=z.decompress(pack[o:o+l],expected+1)
    if len(delta)!=expected or not z.eof or z.unused_data or z.unconsumed_tail: raise ValueError("invalid raw deflate length")
    a=array.array("H");a.frombytes(delta)
    if sys.byteorder!="little": a.byteswap()
    previous=0
    top=(1<<bits)-1
    for i,v in enumerate(a):
        previous=(previous+v)&65535
        if previous>top: raise ValueError("value exceeds declared bit depth")
        a[i]=previous
    if sys.byteorder!="little": a.byteswap()
    decoded=a.tobytes()
    sha=digest(decoded)
    if sha!=row["declared_checksum"]: raise ValueError("decoded SHA256 mismatch")
    report={"decoded_sha256":sha,"compressed_sha256":digest(pack[o:o+l]),"dimension":n,"bits":bits}
    return (report, decoded) if return_planes else report
def main():
    p=argparse.ArgumentParser();p.add_argument("--per-format",type=int,default=3);p.add_argument("--output",default="build/probe.json");args=p.parse_args()
    if not 1<=args.per_format<=20: raise ValueError("sample count outside 1..20")
    reports=[]
    for source in read("sources/lock.json")["resolved"]:
        snap=read("indexes/inventory/"+source["source_id"]+".json"); repo,rev=snap["repository"],snap["revision"]
        entries=snap["entries"]
        if source["source_id"]=="openstill":
            pack=raw(repo,rev,entries[0]["source_path"]);require_blob(pack,entries[0])
            catalog=json.loads(raw(repo,rev,"Resources/LUTs/catalog.json"))
            bits={e["id"]:e.get("bits",16) for e in catalog["entries"]}
            for row in entries:
                try:
                    result=pack_entry(pack,row,bits[row["entry_id"]])
                    reports.append({"source_id":source["source_id"],"path":row["source_path"],"entry_id":row["entry_id"],"status":"pass",**result})
                except Exception as e:
                    reports.append({"source_id":source["source_id"],"path":row["source_path"],"entry_id":row["entry_id"],"status":"fail","error":str(e)})
            continue
        counts={}
        for row in entries:
            f=row["format_candidate"]
            if counts.get(f,0)>=args.per_format: continue
            counts[f]=counts.get(f,0)+1
            result={"source_id":source["source_id"],"path":row["source_path"],"format":f}
            try:
                data=raw(repo,rev,row["source_path"]);require_blob(data,row)
                result["sha256"]=digest(data)
                result.update({"xmp":xmp,"pp3":pp3,"dtstyle":dtstyle,"hald_png":hald,"hald_tiff":hald}[f](data))
                result["status"]="pass"
            except Exception as e: result.update(status="fail",error=str(e))
            reports.append(result)
    out=Path(args.output);out.parent.mkdir(parents=True,exist_ok=True)
    out.write_text(json.dumps(reports,ensure_ascii=False,indent=2)+"\n",encoding="utf-8")
    failed=sum(r["status"]!="pass" for r in reports)
    print(f"Format probe: {len(reports)-failed}/{len(reports)} passed; {failed} failed")
    if failed: sys.exit(1)
if __name__=="__main__": main()

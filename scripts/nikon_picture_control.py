"""Nikon Picture Control research reference implementation (stdlib only).

Container: observed NCP magic, big-endian TLV, zero tag terminator.
Flexible Color semantics cross-checked with ssssota/nikon-flexible-color-picture-control
(src/offset.ts, src/deserialize.ts); no third-party source copied.
"""
import argparse
import collections
import csv
import hashlib
import json
import sqlite3
import struct
from pathlib import Path
from xml.etree import ElementTree as ET

MAGIC = b"NCP\0"
END = b"\0"*4
CHANNELS = "red orange yellow green cyan blue purple magenta".split()
TONES = "highlights midtones shadows".split()
FIELDS = {
    "sharpening": (0x600, 4, -3, 9),
    "clarity": (0x700, 4, -5, 5),
    "mid_range_sharpening": (0x1600, 4, -5, 5),
    "contrast": (0x1900, 1, -100, 100),
    "highlights": (0x1a00, 1, -100, 100),
    "shadows": (0x1b00, 1, -100, 100),
    "whites": (0x1c00, 1, -100, 100),
    "blacks": (0x1d00, 1, -100, 100),
    "saturation": (0x1e00, 1, -100, 100),
}
CURVE_EXCLUSIVE = {"contrast", "highlights", "shadows", "whites", "blacks"}
def parse(data):
    if not data.startswith(MAGIC):
        raise ValueError("bad magic")
    pos, records = 4, []
    while pos < len(data):
        if data[pos:] == END:
            return records
        if pos + 8 > len(data):
            raise ValueError("missing terminator or truncated header")
        tag, length = struct.unpack_from(">II", data, pos)
        if tag == 0 or length > len(data)-pos-8:
            raise ValueError("invalid tag or length")
        records.append((tag, data[pos+8:pos+8+length]))
        pos += 8+length
    raise ValueError("missing terminator")

def serialize(records):
    return MAGIC+b"".join(struct.pack(">II", t, len(v))+v for t,v in records)+END

def one(records, tag):
    matches = [v for t,v in records if t == tag]
    if len(matches)>1:
        raise ValueError(f"duplicate semantic tag {tag:#x}")
    return matches[0] if matches else None

def txt(data, encoding="utf-8"):
    return data.split(b"\0",1)[0].decode(encoding,errors="replace")


BASE_NAMES={0x0001:"Standard",0x03c2:"Neutral",0x00c3:"Vivid",0x0014:"D2XMode1",0x03d5:"D2XMode2",0x00d6:"D2XMode3",0x0486:"Portrait",0x04c7:"Landscape",0x064d:"Monochrome",0x0020:"Flexible Color"}
LEGACY_FIELDS=["sharpening","contrast","brightness","saturation","hue","filter_effect","toning_type","toning_strength"]
CLASSIC_TAGS={"sharpening":(0x600,4),"clarity":(0x700,4),"contrast":(0x800,4),"brightness":(0x900,4),"saturation":(0xa00,4),"hue":(0xb00,4),"filter_effect":(0xc00,1),"toning_type":(0xd00,1),"toning_strength":(0xe00,4),"mid_range_sharpening":(0x1600,4)}
def scalar(raw, scale):
    if raw is None:
        return {"state":"missing","value":None,"raw":None}
    state={0:"auto_candidate",1:"curve_or_special",255:"not_applicable"}.get(raw,"numeric")
    return {"state":state,"value":(raw-128)/scale if state=="numeric" else None,"raw":raw}
def classic_info(records, legacy=None):
    if legacy is not None:
        if len(legacy)!=36:
            return {}
        code=int.from_bytes(legacy[24:26],"big")
        fields={k:scalar(legacy[28+i],1) for i,k in enumerate(LEGACY_FIELDS)}
        return {"base_code":f"0x{code:04x}","base_name":BASE_NAMES.get(code),"modified_raw":legacy[26],"reserved_raw":legacy[27],"fields":fields}
    mode=one(records,0x300)
    code=int.from_bytes(mode,"big") if mode and len(mode)==2 else None
    fields={}
    for key,(tag,scale) in CLASSIC_TAGS.items():
        raw=one(records,tag)
        item=scalar(raw[0] if raw and len(raw)==2 else None,scale)
        item["raw_hex"]=raw.hex() if raw is not None else None
        item["tag"]=f"0x{tag:04x}"
        if raw and len(raw)==2 and raw[1]!=(4 if scale==4 else 0):
            item.update(state="unverified_encoding",value=None)
        fields[key]=item
    return {"base_code":f"0x{code:04x}" if code is not None else None,"base_name":BASE_NAMES.get(code),"fields":fields}

def curve_info(raw):
    result = {"length":len(raw),"raw_hex":raw.hex()}
    if len(raw)!=578:
        return result
    n=raw[8]
    # 55-byte point area between count and 257 x uint16 table.
    if n<=20:
        result["points"] = [list(raw[i:i+2]) for i in range(9,9+2*n,2)]
    result["lut_u16_be"] = list(struct.unpack_from(">257H",raw,64))
    result["header_hex"] = raw[:8].hex()
    result["point_count"] = n
    result["levels"] = {"input_black":raw[2],"input_white":raw[3],"output_min":raw[4],"output_max":raw[5],"gamma_candidate":raw[6]+raw[7]/100}
    result["lut_layout_evidence"] = {"offset":64,"count":257,"all_15bit":all(x<=32767 for x in result["lut_u16_be"]),"alternative_offset":66,"alternative_count":256,"first_u16":result["lut_u16_be"][0]}
    pts=result.get("points",[])
    result["points_strictly_increasing"] = all(a[0]<b[0] for a,b in zip(pts,pts[1:]))
    result["status"] = "candidate_layout_not_render_validated"
    return result

def inspect(data):
    records=parse(data)
    result={"sha256":hashlib.sha256(data).hexdigest(),"bytes":len(data),
            "records":[{"tag":f"0x{t:08x}","length":len(v),"hex":v.hex()} for t,v in records],
            "roundtrip":serialize(records)==data}
    version=one(records,0x100)
    legacy=one(records,1)
    if version==b"0310":
        result["version"]="0310"
        name=one(records,0x200)
        mode=one(records,0x300)
        result["name"]=txt(name or b"")
        result["base_mode_hex"]=(mode or b"").hex()
        result["format"]="NP3"
        result["semantic_status"]="flexible_color" if mode==b"\x00\x20" else "classic_np3_candidate"
    elif legacy and legacy[:4]==b"0100":
        result.update(version="0100",name=txt(legacy[4:24]),format="NCP",semantic_status="legacy_ncp_candidate")
    else:
        result.update(version="unknown",name="",format="unknown",semantic_status="raw_only")
    curve=one(records,2)
    comment=one(records,0x10100)
    if curve is not None:
        result["curve"]=curve_info(curve)
    if comment is not None:
        result["comment"]=txt(comment)
    if result["semantic_status"]!="flexible_color":
        if result["semantic_status"] in {"classic_np3_candidate","legacy_ncp_candidate"}:
            result["classic"]=classic_info(records,legacy if result["format"]=="NCP" else None)
        return result
    params={}
    states={}
    for k,(tag,scale,lo,hi) in FIELDS.items():
        raw=one(records,tag)
        value=(raw[0]-128)/scale if raw and len(raw)==2 else None
        if curve is not None and k in CURVE_EXCLUSIVE:
            state="curve_exclusive"
        elif value is None or not lo<=value<=hi:
            state="missing_or_special"
        else:
            state="numeric"
        params[k]=value if state=="numeric" else None
        states[k]=state
    result["parameters"]=params
    result["parameter_states"]=states
    mix=one(records,0x1f00)
    if mix is not None and len(mix)==28:
        result["color_blender"]={c:dict(zip(("hue","chroma","brightness"),[x-128 for x in mix[i*3:i*3+3]])) for i,c in enumerate(CHANNELS)}
        result["color_blender_tail_hex"]=mix[24:].hex()
    grade=one(records,0x2000)
    if grade is not None and len(grade)==20:
        result["color_grading"]={c:{"hue":((grade[i*4]&15)<<8)+grade[i*4+1],"chroma":grade[i*4+2]-128,"brightness":grade[i*4+3]-128} for i,c in enumerate(TONES)}
        result["color_grading"].update(blending=grade[16]-128,balance=grade[18]-128)
    return result

def edit(data, name=None, changes=None):
    records=parse(data)
    info=inspect(data)
    replacements={}
    if info["semantic_status"]!="flexible_color":
        raise ValueError("editing supported only for Flexible Color 0310")
    if name is not None:
        raw=name.encode("ascii")
        if not 1<=len(raw)<=19 or not all(32<=b<=126 for b in raw):
            raise ValueError("name must be 1..19 printable ASCII bytes")
        original=one(records,0x200)
        if original is None or len(original)!=20:
            raise ValueError("unexpected name field")
        replacements[0x200]=raw.ljust(20,b"\0")
    for key,value in (changes or {}).items():
        tag,scale,lo,hi=FIELDS[key]
        if info["parameter_states"][key]!="numeric":
            raise ValueError(f"{key}: inactive or special")
        if not lo<=value<=hi or int(value*scale)!=value*scale:
            raise ValueError(f"{key}: outside range or step")
        original=one(records,tag)
        replacements[tag]=bytes([128+int(value*scale),original[1]])
    return serialize([(tag,replacements.get(tag,raw)) for tag,raw in records])

XMP_FIELDS={"contrast":"Contrast2012","highlights":"Highlights2012","shadows":"Shadows2012","whites":"Whites2012","blacks":"Blacks2012","saturation":"Saturation"}
def export_xmp(info):
    if info["semantic_status"]!="flexible_color":
        raise ValueError("no verified mapping for non-flexible presets")
    # Explicitly approximate and limited: no invented profile, curve, sharpening or color grade.
    x="adobe:ns:meta/"; r="http://www.w3.org/1999/02/22-rdf-syntax-ns#"; c="http://ns.adobe.com/camera-raw-settings/1.0/"
    for prefix,ns in [("x",x),("rdf",r),("crs",c)]:
        ET.register_namespace(prefix,ns)
    root=ET.Element(f"{{{x}}}xmpmeta")
    rdf=ET.SubElement(root,f"{{{r}}}RDF")
    desc=ET.SubElement(rdf,f"{{{r}}}Description",{f"{{{r}}}about":"",f"{{{c}}}PresetType":"Normal"})
    for k,v in XMP_FIELDS.items():
        val=info["parameters"].get(k)
        if val is not None:
            desc.set(f"{{{c}}}{v}",str(int(val)))
    for channel,values in info.get("color_blender",{}).items():
        # Channel names correspond approximately, not a colorimetric transform.
        mapped={"cyan":"Aqua"}.get(channel,channel.title())
        for a,b in [("hue","HueAdjustment"),("chroma","SaturationAdjustment"),("brightness","LuminanceAdjustment")]:
            if -100<=values[a]<=100:
                desc.set(f"{{{c}}}{b}{mapped}",str(values[a]))
    name=ET.SubElement(desc,f"{{{c}}}Name")
    alt=ET.SubElement(name,f"{{{r}}}Alt")
    ET.SubElement(alt,f"{{{r}}}li",{"{http://www.w3.org/XML/1998/namespace}lang":"x-default"}).text=info["name"]+" (Nikon approximate)"
    return ET.tostring(root,encoding="utf-8",xml_declaration=True)

def audit(root,out,expected=None):
    paths=[]
    for p in sorted(root.rglob("*")):
        if not p.is_file() or ".git" in p.relative_to(root).parts:
            continue
        if p.suffix.lower() in {".np3",".np2",".ncp"} or (not p.suffix and p.read_bytes()[:4]==MAGIC):
            paths.append(p)
    out.mkdir(parents=True,exist_ok=True)
    rows=[]; errors=[]; tags=collections.Counter()
    for p in paths:
        rel=p.relative_to(root).as_posix()
        try:
            info=inspect(p.read_bytes())
            if not info["roundtrip"]:
                raise ValueError("roundtrip mismatch")
            info["path"]=rel
            rows.append(info)
            tags.update((rec["tag"],rec["length"]) for rec in info["records"])
        except Exception as e:
            errors.append({"path":rel,"error":str(e)})
    summary={"files":len(paths),"parsed":len(rows),"roundtrip":sum(r["roundtrip"] for r in rows),
             "versions":dict(collections.Counter(r["version"] for r in rows)),
             "semantic_status":dict(collections.Counter(r["semantic_status"] for r in rows)),
             "curves":sum("curve" in r for r in rows),"comments":sum("comment" in r for r in rows),
             "classic_base_codes":dict(collections.Counter(str(r["classic"].get("base_code")) for r in rows if "classic" in r)),
             "curve_layout_257_15bit":sum(r.get("curve",{}).get("lut_layout_evidence",{}).get("all_15bit",False) for r in rows),
             "curve_first_word":dict(collections.Counter(str(r["curve"]["lut_layout_evidence"]["first_u16"]) for r in rows if "lut_layout_evidence" in r.get("curve",{}))),
             "curve_point_counts":dict(collections.Counter(str(r["curve"].get("point_count")) for r in rows if "curve" in r)),
             "curve_points_increasing":sum(r.get("curve",{}).get("points_strictly_increasing",False) for r in rows),
             "tag_lengths":[{"tag":t,"length":n,"count":c} for (t,n),c in sorted(tags.items())],"errors":errors}
    (out/"audit.json").write_text(json.dumps(summary,ensure_ascii=False,indent=2),encoding="utf-8")
    (out/"recipes.json").write_text(json.dumps(rows,ensure_ascii=False,indent=2),encoding="utf-8")
    columns=["path","name","format","version","bytes","sha256","semantic_status","comment",*FIELDS]
    with (out/"recipes.csv").open("w",encoding="utf-8-sig",newline="") as f:
        w=csv.DictWriter(f,fieldnames=columns,extrasaction="ignore")
        w.writeheader()
        for r in rows:
            w.writerow({**r,**r.get("parameters",{})})
    db=out/"recipes.sqlite"
    with sqlite3.connect(db) as conn:
        conn.executescript("DROP TABLE IF EXISTS recipes; CREATE TABLE recipes(path TEXT PRIMARY KEY, name TEXT, format TEXT, version TEXT, sha256 TEXT, payload_json TEXT);")
        conn.executemany("INSERT INTO recipes VALUES (?,?,?,?,?,?)",[(r["path"],r["name"],r["format"],r["version"],r["sha256"],json.dumps(r,ensure_ascii=False)) for r in rows])
    print(json.dumps(summary,ensure_ascii=False,indent=2))
    if errors or not paths or (expected is not None and len(paths)!=expected):
        raise SystemExit(1)

def main():
    p=argparse.ArgumentParser()
    sub=p.add_subparsers(dest="cmd",required=True)
    a=sub.add_parser("audit");a.add_argument("root",type=Path);a.add_argument("out",type=Path);a.add_argument("--expected",type=int)
    a=sub.add_parser("inspect");a.add_argument("file",type=Path)
    a=sub.add_parser("edit");a.add_argument("file",type=Path);a.add_argument("out",type=Path);a.add_argument("--name");a.add_argument("--set",action="append",default=[])
    a=sub.add_parser("xmp");a.add_argument("file",type=Path);a.add_argument("out",type=Path);a.add_argument("--approximate",action="store_true",required=True)
    args=p.parse_args()
    if args.cmd=="audit":
        audit(args.root,args.out,args.expected)
    elif args.cmd=="inspect":
        print(json.dumps(inspect(args.file.read_bytes()),ensure_ascii=False,indent=2))
    elif args.cmd=="edit":
        if args.file.resolve()==args.out.resolve():
            p.error("refusing to overwrite source")
        changes={k:float(v) for k,v in (s.split("=",1) for s in args.set)}
        args.out.write_bytes(edit(args.file.read_bytes(),args.name,changes))
    elif args.cmd=="xmp":
        if args.file.resolve()==args.out.resolve():
            p.error("refusing to overwrite source")
        args.out.write_bytes(export_xmp(inspect(args.file.read_bytes())))

if __name__=="__main__":
    main()

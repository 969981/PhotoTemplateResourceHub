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
import uuid
import math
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


def restore_json(info):
    """Restore authoritative ordered raw records, validating length and digest."""
    if not isinstance(info,dict) or not isinstance(info.get("records"),list):
        raise ValueError("expected a recipe object with ordered records")
    records=[]
    for rec in info["records"]:
        tag=int(rec["tag"],16)
        raw=bytes.fromhex(rec["hex"])
        if not 0<tag<=0xffffffff or type(rec["length"]) is not int or len(raw)!=rec["length"]:
            raise ValueError("invalid JSON record tag/length")
        records.append((tag,raw))
    data=serialize(records)
    if parse(data)!=records or len(data)!=info.get("bytes") or hashlib.sha256(data).hexdigest()!=info.get("sha256"):
        raise ValueError("JSON length or SHA-256 mismatch")
    # Detect stale semantic edits rather than silently ignoring them.
    decoded=inspect(data,fit_curves=False)
    for key in ("version","format","name","base_mode_hex","semantic_status","parameters","parameter_states","color_blender","color_grading","classic","comment"):
        if key in info and info[key]!=decoded.get(key):
            raise ValueError("semantic JSON differs from raw records: "+key)
    if "curve" in info:
        if "curve" not in decoded or any(v!=decoded["curve"].get(k) for k,v in info["curve"].items() if k!="fit_candidates"):
            raise ValueError("curve JSON differs from raw records")
    return data

def select_json_recipe(value, source_path=None):
    if isinstance(value,dict):
        if source_path is not None and value.get("path")!=source_path:
            raise ValueError("recipe path mismatch")
        return value
    if not isinstance(value,list) or source_path is None:
        raise ValueError("catalog JSON requires --source-path")
    matches=[v for v in value if isinstance(v,dict) and v.get("path")==source_path]
    if len(matches)!=1:
        raise ValueError("source path not unique or absent")
    return matches[0]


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


def curve_fit(curve):
    points=curve.get("points",[])
    if len(points)<2 or not curve["points_strictly_increasing"]:
        return {}
    x=[p[0] for p in points]; y=[p[1] for p in points]
    h=[b-a for a,b in zip(x,x[1:])]
    m=[0.0]*len(x)
    c=[]; d=[]
    for i in range(1,len(x)-1):
        diag=2*(h[i-1]+h[i])
        rhs=6*((y[i+1]-y[i])/h[i]-(y[i]-y[i-1])/h[i-1])
        if c:
            diag-=h[i-1]*c[-1];rhs-=h[i-1]*d[-1]
        c.append(h[i]/diag);d.append(rhs/diag)
    for i in range(len(x)-2,0,-1):
        m[i]=d[i-1]-c[i-1]*m[i+1]
    def at(v,cubic):
        if v<=x[0]: return y[0]
        if v>=x[-1]: return y[-1]
        i=next(i for i in range(len(h)) if x[i+1]>=v)
        a=(x[i+1]-v)/h[i];b=1-a
        base=a*y[i]+b*y[i+1]
        if cubic:
            base+=((a**3-a)*m[i]+(b**3-b)*m[i+1])*h[i]**2/6
        return max(0,min(255,base))
    lut=curve["lut_u16_be"]
    scores={}
    for label,actual in [("257",lut),("256_skip_first",lut[1:]),("256_skip_last",lut[:-1])]:
        for method in ("linear","natural_cubic"):
            pred=[at(i*255/(len(actual)-1),method=="natural_cubic")*32767/255 for i in range(len(actual))]
            diffs=[abs(a-b) for a,b in zip(actual,pred)]
            scores[label+"_"+method]={"mae":sum(diffs)/len(diffs),"rmse":(sum(d*d for d in diffs)/len(diffs))**.5,"max_error":max(diffs)}
    # Additional hypotheses: sample grid, 15-bit quantization, gamma and levels.
    levels=curve["levels"]
    g=levels["gamma_candidate"]
    low,high=levels["input_black"],levels["input_white"]
    omin,omax=levels["output_min"],levels["output_max"]
    if high>low and omax>=omin and g>0:
        clamp=lambda v: max(0,min(1,v))
        for grid in ("255_over_256","256_clamp"):
            for transform in ("none","gamma_before","gamma_after","levels_before","levels_after","levels_gamma_before"):
                for quant in ("round32767","floor32768"):
                    pred=[]
                    for i in range(257):
                        v=i*255/256 if grid=="255_over_256" else min(i,255)
                        if transform in {"levels_before","levels_gamma_before"}:
                            v=clamp((v-low)/(high-low))*255
                        if transform in {"gamma_before","levels_gamma_before"}:
                            v=clamp(v/255)**(1/g)*255
                        z=at(v,True)/255
                        if transform=="gamma_after":
                            z=clamp(z)**(1/g)
                        if transform in {"levels_after","levels_gamma_before"}:
                            z=(omin+(omax-omin)*z)/255
                        n=round(clamp(z)*32767) if quant=="round32767" else min(32767,math.floor(clamp(z)*32768))
                        pred.append(n)
                    diffs=[abs(a-b) for a,b in zip(lut,pred)]
                    scores[grid+"_"+transform+"_"+quant]={"mae":sum(diffs)/len(diffs),"rmse":(sum(d*d for d in diffs)/len(diffs))**.5,"max_error":max(diffs)}
    return scores

def edit_comment(data, comment):
    records=parse(data)
    old=one(records,0x10100)
    if old is None or b"\0" not in old or any(old[old.index(0):]):
        raise ValueError("no supported existing comment")
    raw=comment.encode("utf-8")
    if b"\0" in raw or len(raw)>=len(old):
        raise ValueError("comment must fit existing payload")
    return serialize([(t,raw.ljust(len(v),b"\0") if t==0x10100 else v) for t,v in records])

def edit_color(data, changes):
    records=parse(data)
    if inspect(data,fit_curves=False)["semantic_status"]!="flexible_color":
        raise ValueError("Flexible Color only")
    replacements={}
    for key,value in changes.items():
        parts=key.split(".")
        if not isinstance(value,int):
            raise ValueError("integer required")
        hue=False
        if len(parts)==3 and parts[0]=="blender":
            tag=0x1f00;size=28
            offset=CHANNELS.index(parts[1])*3+["hue","chroma","brightness"].index(parts[2])
            lo,hi=-100,100
        elif len(parts)==3 and parts[0]=="grading":
            tag=0x2000;size=20;hue=parts[2]=="hue"
            offset=TONES.index(parts[1])*4+{"hue":0,"chroma":2,"brightness":3}[parts[2]]
            lo,hi=(0,360) if hue else (-100,100)
        elif key in {"grading.blending","grading.balance"}:
            tag=0x2000;size=20;offset=16 if key.endswith("blending") else 18
            lo,hi=(0,100) if offset==16 else (-100,100)
        else:
            raise ValueError("unknown color field")
        if not lo<=value<=hi:
            raise ValueError("color field out of range")
        raw=one(records,tag)
        if raw is None or len(raw)!=size:
            raise ValueError("unexpected color record")
        v=replacements.setdefault(tag,bytearray(raw))
        if hue:
            v[offset]=(v[offset]&0xf0)|(value>>8)
            v[offset+1]=value&255
        else:
            v[offset]=value+128
    return serialize([(t,bytes(replacements[t]) if t in replacements else v) for t,v in records])

def verify_color_edit(data, before):
    if before["semantic_status"]!="flexible_color":
        return False
    out=edit_color(data,{"blender.red.hue":17,"grading.shadows.hue":245,"grading.blending":50})
    after=inspect(out)
    if after["color_blender"]["red"]["hue"]!=17 or after["color_grading"]["shadows"]["hue"]!=245 or after["color_grading"]["blending"]!=50:
        raise ValueError("color edit readback failed")
    original=parse(data); changed=parse(out)
    if len(original)!=len(changed):
        raise ValueError("record count changed")
    allowed={0x1f00:{0},0x2000:{8,9,16}}
    for (t,a),(u,b) in zip(original,changed):
        if t!=u or len(a)!=len(b) or any(i not in allowed.get(t,set()) for i,(v,w) in enumerate(zip(a,b)) if v!=w):
            raise ValueError("unexpected color edit byte")
        if t==0x2000 and (a[8]&0xf0)!=(b[8]&0xf0):
            raise ValueError("reserved hue bits changed")
    return True


def inspect(data,fit_curves=True):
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
        if fit_curves and "lut_u16_be" in result["curve"]:
            result["curve"]["fit_candidates"]=curve_fit(result["curve"])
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
    info=inspect(data,fit_curves=False)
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

CRS="http://ns.adobe.com/camera-raw-settings/1.0/"
RDF="http://www.w3.org/1999/02/22-rdf-syntax-ns#"

def generate_lut(points, levels, endpoint='clamp', quantization='round32767'):
    """Experimental natural spline, 257 samples; not Nikon-exact."""
    if not 2<=len(points)<=20 or any(len(p)!=2 or any(type(v) is not int or not 0<=v<=255 for v in p) for p in points):
        raise ValueError("expected 2..20 integer xy points in 0..255")
    if any(a[0]>=b[0] for a,b in zip(points,points[1:])):
        raise ValueError("curve x coordinates must increase")
    x=[p[0] for p in points]; y=[p[1] for p in points]
    h=[b-a for a,b in zip(x,x[1:])]
    m=[0.0]*len(x); c=[]; d=[]
    for i in range(1,len(x)-1):
        diag=2*(h[i-1]+h[i]); rhs=6*((y[i+1]-y[i])/h[i]-(y[i]-y[i-1])/h[i-1])
        if c:
            diag-=h[i-1]*c[-1];rhs-=h[i-1]*d[-1]
        c.append(h[i]/diag);d.append(rhs/diag)
    for i in range(len(x)-2,0,-1):
        m[i]=d[i-1]-c[i-1]*m[i+1]
    def at(v):
        if v<x[0]:
            if endpoint=="clamp": return y[0]
            i=0
        elif v>x[-1]:
            if endpoint=="clamp": return y[-1]
            i=len(h)-1
        else:
            i=next(i for i in range(len(h)) if x[i+1]>=v)
        if endpoint=="linear" and v<x[0]:
            slope=(y[1]-y[0])/h[0]-h[0]*(2*m[0]+m[1])/6
            return y[0]+slope*(v-x[0])
        if endpoint=="linear" and v>x[-1]:
            slope=(y[-1]-y[-2])/h[-1]+h[-1]*(m[-2]+2*m[-1])/6
            return y[-1]+slope*(v-x[-1])
        a=(x[i+1]-v)/h[i]; b=1-a
        return a*y[i]+b*y[i+1]+((a**3-a)*m[i]+(b**3-b)*m[i+1])*h[i]**2/6
    low,high=levels["input_black"],levels["input_white"]
    omin,omax=levels["output_min"],levels["output_max"]
    g=levels["gamma_candidate"]
    if high<=low or omax<omin or not math.isfinite(g) or g<=0:
        raise ValueError("invalid curve levels")
    clamp=lambda v:max(0,min(1,v))
    if endpoint not in {'clamp','linear','cubic'} or quantization not in {'round32767','half_up32767','floor32768'}:
        raise ValueError('unsupported LUT hypothesis')
    result=[]
    for i in range(257):
        v=clamp((i*255/256-low)/(high-low))**(1/g)*255
        z=(omin+(omax-omin)*clamp(at(v)/255))/255
        value=clamp(z)
        result.append(round(value*32767) if quantization=='round32767' else math.floor(value*32767+0.5) if quantization=='half_up32767' else min(32767,math.floor(value*32768)))
    return result


DEFAULT_CURVE_LEVELS={"input_black":0,"input_white":255,"output_min":0,"output_max":255,"gamma_candidate":1.0}
def new_curve_block(points):
    lut=generate_lut(points,DEFAULT_CURVE_LEVELS)
    raw=bytearray(578)
    raw[:8]=bytes.fromhex("493000ff00ff0100")
    raw[8]=len(points)
    raw[9:9+2*len(points)]=bytes(v for p in points for v in p)
    struct.pack_into(">257H",raw,64,*lut)
    return bytes(raw)

def curve_mode(data,points=None,restore=None,experimental=False):
    """Add or remove a curve only for the observed five-tag 01 01 transition."""
    if not experimental:
        raise ValueError("experimental mode required")
    records=parse(data)
    info=inspect(data,fit_curves=False)
    if info["semantic_status"]!="flexible_color":
        raise ValueError("Flexible Color template required")
    tags={FIELDS[k][0]:k for k in CURVE_EXCLUSIVE}
    original=one(records,2)
    if points is not None:
        if original is not None:
            raise ValueError("curve already exists; use edit-curve")
        for tag,key in tags.items():
            raw=one(records,tag)
            if raw is None or len(raw)!=2 or raw[1]!=1 or info["parameter_states"][key]!="numeric":
                raise ValueError("unverified scalar state: "+key)
        # All observed curve records follow the base fields and optional comment.
        if records[-1][0] not in (0x2000,0x10100):
            raise ValueError("unverified final record ordering")
        return serialize([(t,b"\x01\x01" if t in tags else v) for t,v in records]+[(2,new_curve_block(points))])
    if original is None:
        raise ValueError("no existing curve")
    if restore is None or set(restore)!=CURVE_EXCLUSIVE:
        raise ValueError("explicit values for all five scalar fields required")
    replacements={}
    for tag,key in tags.items():
        if one(records,tag)!=b"\x01\x01":
            raise ValueError("unverified curve marker: "+key)
        value=restore[key]
        if type(value) is not int or not -100<=value<=100:
            raise ValueError("invalid scalar restore value: "+key)
        replacements[tag]=bytes([128+value,1])
    return serialize([(t,replacements.get(t,v)) for t,v in records if t!=2])

def verify_curve_mode(data,info):
    if info["semantic_status"]!="flexible_color":
        return None
    records=parse(data)
    tags={FIELDS[k][0] for k in CURVE_EXCLUSIVE}
    old=one(records,2)
    if old is None:
        if records[-1][0] not in (0x2000,0x10100) or any(one(records,t) is None or len(one(records,t))!=2 or one(records,t)[1]!=1 for t in tags) or any(info["parameter_states"][k]!="numeric" for k in CURVE_EXCLUSIVE):
            return "unsupported_add"
        values={k:int(info["parameters"][k]) for k in CURVE_EXCLUSIVE}
        added=curve_mode(data,[[0,0],[128,128],[255,255]],experimental=True)
        ar=parse(added)
        if len(ar)!=len(records)+1 or ar[-1][0]!=2 or any(one(ar,t)!=b"\x01\x01" for t in tags):
            raise ValueError("curve addition readback")
        if any(a!=b for a,b in zip(records,ar) if a[0] not in tags):
            raise ValueError("unrelated addition bytes changed")
        if curve_mode(added,restore=values,experimental=True)!=data:
            raise ValueError("curve addition removal roundtrip")
        return "add_remove_verified"
    if any(one(records,t)!=b"\x01\x01" for t in tags):
        return "unsupported_remove"
    removed=curve_mode(data,restore={k:0 for k in CURVE_EXCLUSIVE},experimental=True)
    rr=parse(removed)
    if one(rr,2) is not None or any(one(rr,t)!=b"\x80\x01" for t in tags):
        raise ValueError("curve removal readback")
    if [(t,v) for t,v in records if t not in tags and t!=2]!=[(t,v) for t,v in rr if t not in tags]:
        raise ValueError("unrelated removal bytes changed")
    return "remove_verified"


def edit_curve(data, points, experimental=False, resize=False):
    if not experimental:
        raise ValueError("experimental curve writing requires explicit opt-in")
    records=parse(data)
    if inspect(data)["semantic_status"]!="flexible_color":
        raise ValueError("Flexible Color only")
    old=one(records,2)
    if old is None or len(old)!=578:
        raise ValueError("existing 578-byte curve required")
    info=curve_info(old)
    if not info.get("points_strictly_increasing") or not 2<=info["point_count"]<=20:
        raise ValueError("unsupported existing control points")
    if points==info["points"]:
        return data
    lut=generate_lut(points,info["levels"])
    v=bytearray(old)
    if len(points)!=info["point_count"]:
        if not resize:
            raise ValueError("point count must match template unless resize is enabled")
        # Only the documented 20-slot candidate point area may change.
        # The unused slots must show homogeneous 00 or FF fill in this template.
        pad=old[9+2*info["point_count"]:49]
        if not pad or len(set(pad))!=1 or pad[0] not in (0,255):
            raise ValueError("unverified curve point padding")
        v[8]=len(points)
        v[9:49]=bytes(z for p in points for z in p)+bytes([pad[0]])*(40-2*len(points))
    else:
        v[9:9+2*len(points)]=bytes(z for p in points for z in p)
    struct.pack_into(">257H",v,64,*lut)
    return serialize([(t,bytes(v) if t==2 else raw) for t,raw in records])

def verify_curve_edit(data,info):
    if info["semantic_status"]!="flexible_color" or "curve" not in info:
        return False
    pts=[list(p) for p in info["curve"]["points"]]
    if edit_curve(data,pts,True)!=data:
        raise ValueError("curve no-op changed bytes")
    pts[1][1]=pts[1][1]+1 if pts[1][1]<255 else 254
    out=edit_curve(data,pts,True)
    orig=parse(data); changed=parse(out)
    if len(orig)!=len(changed):
        raise ValueError("curve edit changed record count")
    for (t,a),(u,b) in zip(orig,changed):
        if t!=u or len(a)!=len(b):
            raise ValueError("curve edit changed record layout")
        if t!=2 and a!=b:
            raise ValueError("non-curve record changed")
        if t==2 and (a[:9]!=b[:9] or a[9+2*len(pts):64]!=b[9+2*len(pts):64]):
            raise ValueError("curve header/padding changed")
    after=curve_info(one(changed,2))
    if after["points"]!=pts or after["lut_u16_be"]!=generate_lut(pts,after["levels"]):
        raise ValueError("curve edit readback failed")
    return True


def verify_resize(data, info):
    if info["semantic_status"]!="flexible_color" or "curve" not in info:
        return None
    cv=info["curve"]; old=one(parse(data),2); n=cv["point_count"]
    pad=old[9+2*n:49]
    if not pad or len(set(pad))!=1 or pad[0] not in (0,255):
        return "unsupported_padding"
    # Test shrinking and growing independently with original template.
    candidates=[[[0,0],[255,255]],[[round(i*255/19),round(i*255/19)] for i in range(20)]]
    for pts in candidates:
        out=edit_curve(data,pts,True,True)
        before=parse(data); after=parse(out)
        if len(before)!=len(after):
            raise ValueError("resize record count")
        for (t,a),(u,b) in zip(before,after):
            if t!=u or len(a)!=len(b) or (t!=2 and a!=b):
                raise ValueError("resize changed unrelated data")
            if t==2 and (a[:8]!=b[:8] or a[49:64]!=b[49:64]):
                raise ValueError("resize modified unknown curve fields")
        new=curve_info(one(after,2))
        if new["points"]!=pts or new["point_count"]!=len(pts) or new["lut_u16_be"]!=generate_lut(pts,new["levels"]):
            raise ValueError("resize readback")
    return "verified"


def gamma_candidates(points, levels, actual):
    """Compare physically plausible transforms on identical original samples."""
    x=[p[0] for p in points]; y=[p[1] for p in points]
    h=[b-a for a,b in zip(x,x[1:])]
    m=[0.0]*len(x); c=[]; d=[]
    for i in range(1,len(x)-1):
        diag=2*(h[i-1]+h[i]); rhs=6*((y[i+1]-y[i])/h[i]-(y[i]-y[i-1])/h[i-1])
        if c:
            diag-=h[i-1]*c[-1];rhs-=h[i-1]*d[-1]
        c.append(h[i]/diag);d.append(rhs/diag)
    for i in range(len(x)-2,0,-1):
        m[i]=d[i-1]-c[i-1]*m[i+1]
    clamp=lambda v:max(0,min(1,v))
    def spline(t):
        v=t*255
        if v<=x[0]:return y[0]/255
        if v>=x[-1]:return y[-1]/255
        i=next(i for i in range(len(h)) if x[i+1]>=v)
        a=(x[i+1]-v)/h[i];b=1-a
        return clamp((a*y[i]+b*y[i+1]+((a**3-a)*m[i]+(b**3-b)*m[i+1])*h[i]**2/6)/255)
    lo=levels["input_black"]/255; hi=levels["input_white"]/255
    omin=levels["output_min"]/255; omax=levels["output_max"]/255
    g=levels["gamma_candidate"]
    def normalize(t):return clamp((t-lo)/(hi-lo))
    def output(t):return omin+(omax-omin)*t
    result={}
    for exponent_name,e in [("inverse",1/g),("direct",g),("unity",1.0)]:
        for order in ("input_gamma_spline_output","gamma_input_spline_output","gamma_mapped_input_spline_output","input_spline_gamma_output","input_spline_output_gamma","spline_input_gamma_output","spline_gamma_input_output"):
            for input_mode in ("normalize","clip"):
                for output_mode in ("scale","clip"):
                    def ni(t):return normalize(t) if input_mode=="normalize" else max(lo,min(hi,t))
                    def ou(t):return output(t) if output_mode=="scale" else max(omin,min(omax,t))
                    pred=[]
                    for i in range(257):
                        t=i/256
                        if order=="input_gamma_spline_output": v=ou(spline(ni(t)**e))
                        elif order=="gamma_input_spline_output": v=ou(spline(ni(t**e)))
                        elif order=="gamma_mapped_input_spline_output": v=ou(spline(clamp((t**e-lo**e)/(hi**e-lo**e))))
                        elif order=="input_spline_gamma_output":v=ou(spline(ni(t))**e)
                        elif order=="input_spline_output_gamma":v=ou(spline(ni(t)))**e
                        elif order=="spline_input_gamma_output":v=ou(ni(spline(t))**e)
                        else:v=ou(ni(spline(t)**e))
                        pred.append(round(clamp(v)*32767))
                    diff=[abs(a-b) for a,b in zip(actual,pred)]
                    key="|".join((exponent_name,order,input_mode,output_mode))
                    result[key]={"sum_error":sum(diff),"exact_samples":sum(d==0 for d in diff),"max_error":max(diff)}
    return result

def summarize_gamma(rows):
    # Deduplicate identical curve payloads; retain both corpus and unique views.
    unique={}
    for r in rows:
        unique.setdefault(r["curve_sha256"],r)
    def rank(group):
        scores=collections.defaultdict(lambda:[0,0,0,0])
        for row in group:
            for key,s in row["gamma_candidates"].items():
                v=scores[key];v[0]+=s["sum_error"];v[1]+=s["exact_samples"];v[2]+=s["sum_error"]==0;v[3]+=1
        return [{"algorithm":k,"mean_mae":round(v[0]/(257*v[3]),6),"exact_samples":v[1],"exact_curves":v[2],"curves":v[3]} for k,v in sorted(scores.items(),key=lambda kv:(kv[1][0],-kv[1][2],kv[0]))[:10]]
    unresolved=[r for r in rows if r["exact_samples"]!=257]
    unique_unresolved=[r for r in unique.values() if r["exact_samples"]!=257]
    return {"curve_count":len(rows),"unique_curve_payloads":len(unique),"duplicate_payloads":len(rows)-len(unique),
            "unresolved":len(unresolved),"unique_unresolved":len(unique_unresolved),
            "candidate_count":len(rows[0]["gamma_candidates"]) if rows else 0,
            "all_rank":rank(rows),"unique_rank":rank(list(unique.values())),"unresolved_rank":rank(unresolved),
            "unique_unresolved_rank":rank(unique_unresolved),
            "oracle_exact_curves":sum(any(s["sum_error"]==0 for s in r["gamma_candidates"].values()) for r in rows),
            "oracle_only_diagnostic":True}


def classify_residual(cv, rel):
    lut=cv["lut_u16_be"]; pts=cv["points"]; levels=cv["levels"]
    base=generate_lut(pts,levels)
    diffs=[abs(a-b) for a,b in zip(lut,base)]
    scores={}
    for endpoint in ("clamp","linear","cubic"):
        for quant in ("round32767","half_up32767","floor32768"):
            pred=generate_lut(pts,levels,endpoint,quant)
            scores[endpoint+"_"+quant]=sum(abs(a-b) for a,b in zip(lut,pred))/257
    flags=[]
    if levels["gamma_candidate"]!=1: flags.append("nondefault_gamma")
    if (levels["input_black"],levels["input_white"])!=(0,255): flags.append("nondefault_input")
    if (levels["output_min"],levels["output_max"])!=(0,255): flags.append("nondefault_output")
    if pts[0][0]!=0 or pts[-1][0]!=255: flags.append("interior_endpoints")
    if any(a[1]>b[1] for a,b in zip(pts,pts[1:])): flags.append("nonmonotonic_points")
    if not flags: flags=["default_levels_full_endpoints"]
    return {"path":rel,"mae":sum(diffs)/257,"max_error":max(diffs),"exact_samples":sum(d==0 for d in diffs),"flags":flags,"candidate_mae":scores,"curve_sha256":hashlib.sha256(bytes.fromhex(cv["raw_hex"])).hexdigest(),"gamma_candidates":gamma_candidates(pts,levels,lut)}

def summarize_residuals(rows):
    groups=collections.defaultdict(list); candidates=collections.defaultdict(list)
    for row in rows:
        for flag in row["flags"]:
            groups[flag].append(row["mae"])
        for k,v in row["candidate_mae"].items():
            candidates[k].append(v)
    return {"groups":{k:{"count":len(v),"mean_mae":round(sum(v)/len(v),3),"high_mae_100":sum(x>100 for x in v)} for k,v in sorted(groups.items())},
            "candidate_mean_mae":{k:round(sum(v)/len(v),3) for k,v in sorted(candidates.items())},
            "exact_curves":sum(r["exact_samples"]==257 for r in rows),
            "high_mae_100":sum(r["mae"]>100 for r in rows),
            "high_mae_500":sum(r["mae"]>500 for r in rows),
            "top10":[{"mae":round(r["mae"],3),"max_error":r["max_error"],"flags":r["flags"]} for r in sorted(rows,key=lambda r:r["mae"],reverse=True)[:10]]}


def verify_xmp_fields(data,info):
    """Mutate each available field independently, checking only target bytes."""
    if info["semantic_status"]!="flexible_color":
        return {}
    fields={a:(k,-100,100) for k,a in XMP_FIELDS.items()}
    fields.update(xmp_color_map())
    result={}
    for attribute,(key,lo,hi) in fields.items():
        parts=key.split(".")
        if len(parts)==1:
            old=info["parameters"].get(key)
            tag=FIELDS[key][0]; allowed={0}
        elif parts[0]=="blender":
            old=info["color_blender"][parts[1]][parts[2]]
            tag=0x1f00; allowed={CHANNELS.index(parts[1])*3+["hue","chroma","brightness"].index(parts[2])}
        elif len(parts)==3:
            old=info["color_grading"][parts[1]][parts[2]]
            tag=0x2000
            offset=TONES.index(parts[1])*4+{"hue":0,"chroma":2,"brightness":3}[parts[2]]
            allowed={offset,offset+1} if parts[2]=="hue" else {offset}
        else:
            old=info["color_grading"][parts[1]]
            tag=0x2000;allowed={16 if key=="grading.blending" else 18}
        if old is None or not lo<=old<=hi:
            result[attribute]="inapplicable"
            continue
        target=hi if old!=hi and not (key.startswith("grading.") and key.endswith(".hue") and old==0 and hi==360) else lo
        if target==old or (key.startswith("grading.") and key.endswith(".hue") and target%360==old%360):
            target=lo+1
        xml=ET.Element(f"{{{RDF}}}Description",{f"{{{CRS}}}{attribute}":str(target)})
        out,report=apply_xmp(data,ET.tostring(xml),strict=True)
        changes={**report["applied_base"],**report["applied_color"]}
        if changes!={key:target} or out==data:
            raise ValueError("XMP mutation failed: "+attribute)
        before=parse(data); after=parse(out)
        if len(before)!=len(after):
            raise ValueError("record count changed")
        for (t,a),(u,b) in zip(before,after):
            if t!=u or len(a)!=len(b) or any(i not in (allowed if t==tag else set()) for i,(v,w) in enumerate(zip(a,b)) if v!=w):
                raise ValueError("unexpected mutation: "+attribute)
            if t==tag==0x2000 and len(allowed)==2:
                i=min(allowed)
                if a[i]&0xf0!=b[i]&0xf0:
                    raise ValueError("reserved hue bits changed")
        # Direct independent readback from mutated byte field, not just report.
        raw=one(after,tag)
        if tag==0x2000 and len(allowed)==2:
            i=min(allowed); decoded=((raw[i]&15)<<8)+raw[i+1]
        elif len(parts)==1:
            decoded=(raw[0]-128)/FIELDS[key][1]
        else:
            decoded=raw[min(allowed)]-128
        if decoded!=target:
            raise ValueError("XMP mutation readback failed: "+attribute)
        result[attribute]="verified"
    return result


def xmp_color_map():
    result={}
    for channel in CHANNELS:
        mapped={"cyan":"Aqua"}.get(channel,channel.title())
        for a,b in [("hue","HueAdjustment"),("chroma","SaturationAdjustment"),("brightness","LuminanceAdjustment")]:
            result[b+mapped]=(f"blender.{channel}.{a}",-100,100)
    for tone,prefix in [("highlights","Highlight"),("midtones","Midtone"),("shadows","Shadow")]:
        result["ColorGradeMidtoneHue" if tone=="midtones" else "SplitToning"+prefix+"Hue"]=(f"grading.{tone}.hue",0,360)
        result["ColorGradeMidtoneSat" if tone=="midtones" else "SplitToning"+prefix+"Saturation"]=(f"grading.{tone}.chroma",0,100)
        result["ColorGrade"+prefix+"Lum"]=(f"grading.{tone}.brightness",-100,100)
    result["ColorGradeBlending"]=("grading.blending",0,100)
    result["SplitToningBalance"]=("grading.balance",-100,100)
    return result

def read_xmp(xml):
    if len(xml)>2_000_000 or b"<!DOCTYPE" in xml.upper() or b"<!ENTITY" in xml.upper():
        raise ValueError("unsupported XML document")
    root=ET.fromstring(xml)
    attrs={}; points=None
    for desc in root.iter(f"{{{RDF}}}Description"):
        for k,v in desc.attrib.items():
            if k.startswith("{"+CRS+"}"):
                name=k.split("}",1)[1]
                if name in attrs and attrs[name]!=v:
                    raise ValueError("conflicting XMP property "+name)
                attrs[name]=v
        for el in desc:
            if not el.tag.startswith("{"+CRS+"}"):
                continue
            name=el.tag.split("}",1)[1]
            if name=="ToneCurvePV2012":
                seq=el.find(f"{{{RDF}}}Seq")
                if seq is None or points is not None:
                    raise ValueError("invalid or duplicate XMP curve")
                points=[]
                for li in seq:
                    if li.tag!=f"{{{RDF}}}li":
                        raise ValueError("invalid curve element")
                    a,b=(int(v.strip()) for v in (li.text or "").split(","))
                    points.append([a,b])
                if not 2<=len(points)<=256 or any(not 0<=z<=255 for p in points for z in p) or any(a[0]>=b[0] for a,b in zip(points,points[1:])):
                    raise ValueError("invalid curve points")
            elif len(el)==0 and el.text is not None:
                if name in attrs and attrs[name]!=el.text:
                    raise ValueError("conflicting XMP property "+name)
                attrs[name]=el.text
            else:
                attrs.setdefault(name,"[structured property]")
    return attrs,points

def xmp_points(curve,bake=False):
    pts=[list(p) for p in curve.get("points",[])]
    if len(pts)<2 or not curve.get("points_strictly_increasing"):
        return []
    if bake:
        # Sample stored rendered response rather than inventing a gamma formula.
        # Sixteen points are a bounded approximation for Adobe's curve editor.
        lut=curve["lut_u16_be"]
        pts=[]
        for i in range(16):
            x=round(i*255/15)
            t=x*256/255
            j=min(255,int(t)); f=t-j
            y=round((lut[j]*(1-f)+lut[j+1]*f)*255/32767)
            pts.append([x,max(0,min(255,y))])
    if pts[0][0]>0: pts.insert(0,[0,pts[0][1]])
    if pts[-1][0]<255: pts.append([255,pts[-1][1]])
    return pts

def apply_xmp(data,xml,strict=False,experimental_curve=False):
    info=inspect(data,fit_curves=False)
    if info["semantic_status"]!="flexible_color":
        raise ValueError("Flexible Color template required")
    attrs,points=read_xmp(xml)
    base={}; color={}; skipped={}; same=[]; curve_output=None
    metadata={"UUID","Name","PresetType","HasSettings","Version","ProcessVersion","Group","Cluster","SupportsAmount","SupportsColor","SupportsMonochrome"}
    def numeric(v,lo,hi):
        try: n=float(v)
        except (ValueError,TypeError): return None
        if not math.isfinite(n) or not lo<=n<=hi or n!=int(n): return None
        return int(n)
    for k,attribute in XMP_FIELDS.items():
        if attribute not in attrs: continue
        val=numeric(attrs[attribute],-100,100)
        old=info["parameters"].get(k)
        if val is None or old is None:
            skipped[attribute]="invalid value or inactive template field"
        elif old==val:
            same.append(attribute)
        else:
            base[k]=val
    cmap=xmp_color_map()
    for attribute,(key,lo,hi) in cmap.items():
        if attribute not in attrs: continue
        val=numeric(attrs[attribute],lo,hi)
        parts=key.split(".")
        if parts[0]=="blender":
            old=info.get("color_blender",{}).get(parts[1],{}).get(parts[2])
        elif len(parts)==3:
            old=info.get("color_grading",{}).get(parts[1],{}).get(parts[2])
        else:
            old=info.get("color_grading",{}).get(parts[1])
        if val is None or old is None:
            skipped[attribute]="invalid value or absent template field"
        elif old==val or (key.endswith(".hue") and parts[0]=="grading" and old%360==val%360):
            same.append(attribute)
        else:
            color[key]=val
    for attribute in attrs:
        if attribute not in metadata and attribute not in cmap and attribute not in XMP_FIELDS.values():
            skipped[attribute]="unmapped Adobe property"
    if points is not None:
        curve=info.get("curve",{})
        if points in [xmp_points(curve),xmp_points(curve,True)]:
            same.append("ToneCurvePV2012")
        elif experimental_curve:
            try:
                if not 2<=len(points)<=20: raise ValueError("curve must contain 2..20 points")
                if curve:
                    if curve["levels"]!=DEFAULT_CURVE_LEVELS:
                        raise ValueError("non-default template levels; explicit normalization not yet supported")
                    curve_output=edit_curve(data,points,True,True)
                else:
                    curve_output=curve_mode(data,points=points,experimental=True)
            except ValueError as e:
                skipped["ToneCurvePV2012"]=str(e)
        else:
            skipped["ToneCurvePV2012"]="modified or new curve requires experimental opt-in"
    if curve_output is not None:
        for key in CURVE_EXCLUSIVE:
            attribute=XMP_FIELDS[key]
            if key in base:
                skipped[attribute]="curve mode disables scalar changes"
                del base[key]
    if strict and skipped:
        raise ValueError("unmapped or incompatible fields: "+json.dumps(skipped,sort_keys=True))
    out=curve_output if curve_output is not None else data
    out=edit(out,changes=base) if base else out
    if color: out=edit_color(out,color)
    return out,{"applied_curve_experimental":curve_output is not None,"applied_base":base,"applied_color":color,"unchanged":sorted(same),"skipped":skipped,"template_sha256":info["sha256"],"output_sha256":hashlib.sha256(out).hexdigest()}


def export_xmp(info,bake_curve=False):
    if info["semantic_status"]!="flexible_color":
        raise ValueError("no verified mapping for non-flexible presets")
    # Explicitly approximate: do not invent camera profile or spatial sharpening mapping.
    x="adobe:ns:meta/"; r="http://www.w3.org/1999/02/22-rdf-syntax-ns#"; c="http://ns.adobe.com/camera-raw-settings/1.0/"
    for prefix,ns in [("x",x),("rdf",r),("crs",c)]:
        ET.register_namespace(prefix,ns)
    root=ET.Element(f"{{{x}}}xmpmeta")
    rdf=ET.SubElement(root,f"{{{r}}}RDF")
    desc=ET.SubElement(rdf,f"{{{r}}}Description",{f"{{{r}}}about":"",f"{{{c}}}PresetType":"Normal",f"{{{c}}}UUID":uuid.uuid5(uuid.NAMESPACE_URL,"nikon:"+info["sha256"]).hex.upper(),f"{{{c}}}HasSettings":"True"})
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
    # Saturation is non-negative in Adobe grading. Preserve loss information separately.
    grade=info.get("color_grading",{})
    for tone,prefix in [("highlights","Highlight"),("midtones","Midtone"),("shadows","Shadow")]:
        v=grade.get(tone)
        if v is None:
            continue
        if 0<=v["hue"]<=360:
            key="ColorGradeMidtoneHue" if tone=="midtones" else "SplitToning"+prefix+"Hue"
            desc.set(f"{{{c}}}{key}",str(v["hue"]%360))
        if -100<=v["chroma"]<=100:
            key="ColorGradeMidtoneSat" if tone=="midtones" else "SplitToning"+prefix+"Saturation"
            desc.set(f"{{{c}}}{key}",str(max(0,v["chroma"])))
        if -100<=v["brightness"]<=100:
            desc.set(f"{{{c}}}ColorGrade{prefix}Lum",str(v["brightness"]))
    for key,attribute,lo,hi in [("blending","ColorGradeBlending",0,100),("balance","SplitToningBalance",-100,100)]:
        v=grade.get(key)
        if v is not None and lo<=v<=hi:
            desc.set(f"{{{c}}}{attribute}",str(v))
    curve=info.get("curve",{})
    points=xmp_points(curve,bake_curve)
    if points:
        seq=ET.SubElement(ET.SubElement(desc,f"{{{c}}}ToneCurvePV2012"),f"{{{r}}}Seq")
        for a,b in points:
            ET.SubElement(seq,f"{{{r}}}li").text=f"{a}, {b}"
    name=ET.SubElement(desc,f"{{{c}}}Name")
    alt=ET.SubElement(name,f"{{{r}}}Alt")
    ET.SubElement(alt,f"{{{r}}}li",{"{http://www.w3.org/XML/1998/namespace}lang":"x-default"}).text=info["name"]+" (Nikon approximate)"
    return ET.tostring(root,encoding="utf-8",xml_declaration=True)



def classic_export(info):
    """Conservative partial XMP, no guessed camera profile or creative enum."""
    if info["semantic_status"] not in {"classic_np3_candidate","legacy_ncp_candidate"}:
        raise ValueError("classic template required")
    classic=info["classic"]; fields=classic["fields"]
    attrs={}; losses=["base_profile_not_reproduced","classic_rendering_not_reproduced","sharpening_brightness_hue_filter_toning_not_mapped"]
    # For the classic -3..3 scale use an explicit illustrative linear mapping.
    # Nikon and Adobe sliders are not colorimetrically calibrated.
    for k,a in [("contrast","Contrast2012"),("saturation","Saturation")]:
        value=fields.get(k,{}).get("value")
        if (k!="contrast" or "curve" not in info) and value is not None and -3<=value<=3:
            attrs[a]=str(round(value*100/3))
    if classic.get("base_name")=="Monochrome":
        attrs["ConvertToGrayscale"]="True"
    if classic.get("base_name") is None:
        losses.append("unknown_base_code")
    points=xmp_points(info.get("curve",{}),True)
    if not attrs and not points:
        return None,{"status":"unmapped","base_code":classic.get("base_code"),"losses":losses,"mapped_fields":[]}
    x="adobe:ns:meta/"
    for prefix,ns in [("x",x),("rdf",RDF),("crs",CRS)]: ET.register_namespace(prefix,ns)
    root=ET.Element(f"{{{x}}}xmpmeta")
    rdf=ET.SubElement(root,f"{{{RDF}}}RDF")
    desc=ET.SubElement(rdf,f"{{{RDF}}}Description",{f"{{{RDF}}}about":"",f"{{{CRS}}}PresetType":"Normal",f"{{{CRS}}}UUID":uuid.uuid5(uuid.NAMESPACE_URL,"nikon-classic:"+info["sha256"]).hex.upper(),f"{{{CRS}}}HasSettings":"True"})
    for k,v in attrs.items(): desc.set(f"{{{CRS}}}{k}",v)
    if points:
        seq=ET.SubElement(ET.SubElement(desc,f"{{{CRS}}}ToneCurvePV2012"),f"{{{RDF}}}Seq")
        for a,b in points: ET.SubElement(seq,f"{{{RDF}}}li").text=f"{a}, {b}"
        losses.append("curve_sampled_16_points")
    name=ET.SubElement(desc,f"{{{CRS}}}Name")
    alt=ET.SubElement(name,f"{{{RDF}}}Alt")
    ET.SubElement(alt,f"{{{RDF}}}li",{"{http://www.w3.org/XML/1998/namespace}lang":"x-default"}).text=info["name"]+" (Nikon classic PARTIAL)"
    xml=ET.tostring(root,encoding="utf-8",xml_declaration=True)
    ET.fromstring(xml)
    return xml,{"status":"partial","base_code":classic.get("base_code"),"losses":losses,"mapped_fields":sorted(list(attrs)+(["ToneCurvePV2012"] if points else []))}

def audit_classic(rows,out):
    manifest=[]; folder=out/"xmp-classic-partial"; folder.mkdir(parents=True,exist_ok=True)
    codes=collections.defaultdict(lambda:{"count":0,"formats":collections.Counter(),"fields":collections.defaultdict(collections.Counter)})
    for info in rows:
        if "classic" not in info or not info["classic"].get("fields"): continue
        xml,item=classic_export(info)
        item.update(source=info["path"],source_sha256=info["sha256"])
        if xml is not None:
            fn=hashlib.sha256(info["path"].encode()).hexdigest()[:24]+".xmp"
            (folder/fn).write_bytes(xml); item["file"]=fn
        manifest.append(item)
        entry=codes[str(info["classic"]["base_code"])]
        entry["count"]+=1; entry["formats"][info["format"]]+=1
        entry["base_name"]=info["classic"]["base_name"]
        for k,v in info["classic"]["fields"].items():entry["fields"][k][v["state"]]+=1
    (out/"classic-manifest.json").write_text(json.dumps(manifest,ensure_ascii=False,indent=2),encoding="utf-8")
    return {"count":len(manifest),"partial":sum(m["status"]=="partial" for m in manifest),"unmapped":sum(m["status"]=="unmapped" for m in manifest),"known_base":sum(v["count"] for v in codes.values() if v["base_name"] is not None),"unknown_base":sum(v["count"] for v in codes.values() if v["base_name"] is None),"mapped_field_counts":dict(collections.Counter(k for m in manifest for k in m["mapped_fields"])),"base_evidence":codes}


def batch_xmp(rows,out):
    folder=out/"xmp"
    folder.mkdir(parents=True,exist_ok=True)
    manifest=[]
    roundtrip=0; baked=0; edited=0
    c="http://ns.adobe.com/camera-raw-settings/1.0/"
    r="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
    for info in rows:
        item={"source":info["path"],"source_sha256":info["sha256"]}
        if info["semantic_status"]!="flexible_color":
            item.update(status="skipped",reason="classic mode not validated")
        else:
            xml=export_xmp(info)
            raw=serialize([(int(rec["tag"],16),bytes.fromhex(rec["hex"])) for rec in info["records"]])
            restored,report=apply_xmp(raw,xml,strict=True)
            if restored!=raw or report["skipped"]:
                raise ValueError("XMP template no-op roundtrip failed")
            roundtrip+=1
            baked_xml=export_xmp(info,bake_curve=True)
            baked_restored,_=apply_xmp(raw,baked_xml,strict=True)
            if baked_restored!=raw:
                raise ValueError("baked XMP no-op roundtrip failed")
            if "curve" in info: baked+=1
            changed_root=ET.fromstring(xml)
            changed_desc=changed_root.find(f".//{{{r}}}Description")
            target=17 if info["color_blender"]["red"]["hue"]!=17 else 18
            changed_desc.set(f"{{{c}}}HueAdjustmentRed",str(target))
            changed,change_report=apply_xmp(raw,ET.tostring(changed_root),strict=True)
            if inspect(changed)["color_blender"]["red"]["hue"]!=target or set(change_report["applied_color"])!={"blender.red.hue"} or change_report["applied_base"]:
                raise ValueError("XMP edited hue readback failed")
            edited+=1
            root=ET.fromstring(xml)
            desc=root.find(f".//{{{r}}}Description")
            if desc is None or f"{{{c}}}UUID" not in desc.attrib:
                raise ValueError("invalid XMP preset structure")
            path_id=hashlib.sha256(info["path"].encode("utf-8")).hexdigest()[:24]
            # Unique deterministic ID per source path (duplicate content may occur).
            desc.set(f"{{{c}}}UUID",uuid.uuid5(uuid.NAMESPACE_URL,"nikon:"+info["path"]+":"+info["sha256"]).hex.upper())
            xml=ET.tostring(root,encoding="utf-8",xml_declaration=True)
            ET.fromstring(xml)
            fn=path_id+".xmp"
            (folder/fn).write_bytes(xml)
            item.update(status="approximate",file=fn,sha256=hashlib.sha256(xml).hexdigest(),
                curve_exported=desc.find(f"{{{c}}}ToneCurvePV2012") is not None,
                grading_exported=f"{{{c}}}ColorGradeMidtoneHue" in desc.attrib,
                losses=["camera_profile","rendering_engine","sharpening_clarity","curve_levels_gamma_not_mapped"])
            if any(info.get("color_grading",{}).get(t,{}).get("chroma",0)<0 for t in TONES):
                item["losses"].append("negative_grading_chroma_clamped")
        manifest.append(item)
    (out/"xmp-manifest.json").write_text(json.dumps(manifest,ensure_ascii=False,indent=2),encoding="utf-8")
    return {"template_noop_verified":roundtrip,"baked_curve_noop_verified":baked,"edited_hue_verified":edited,"exported":sum(m["status"]=="approximate" for m in manifest),"skipped":sum(m["status"]=="skipped" for m in manifest),"curves":sum(m.get("curve_exported",False) for m in manifest),"grading":sum(m.get("grading_exported",False) for m in manifest),"negative_chroma_clamped":sum("negative_grading_chroma_clamped" in m.get("losses",[]) for m in manifest)}


def layout_evidence(raw):
    if len(raw)!=578 or not 2<=raw[8]<=20:
        raise ValueError("unsupported curve block")
    n=raw[8]
    primary=[list(raw[i:i+2]) for i in range(9,9+2*n,2)]
    shifted=[list(raw[i:i+2]) for i in range(11,11+2*n,2)]
    increasing=lambda p: all(a[0]<b[0] for a,b in zip(p,p[1:]))
    cv=curve_info(raw)
    actual=cv["lut_u16_be"]
    predicted=generate_lut(primary,cv["levels"]) if increasing(primary) else None
    diffs=[abs(a-b) for a,b in zip(actual,predicted)] if predicted is not None else []
    return {"count":n,"primary_increasing":increasing(primary),"shifted_increasing":increasing(shifted),
            "shifted_equals_primary_without_first_plus_next_slot":shifted==primary[1:]+[list(raw[9+2*n:11+2*n])],
            "primary_first":primary[0],"primary_last":primary[-1],"shifted_last":shifted[-1],
            "first_lut_word":actual[0],"all_15bit":all(v<=32767 for v in actual),
            "primary_mae":sum(diffs)/257 if diffs else None,"exact_samples":sum(d==0 for d in diffs),
            "exact_curve":bool(diffs) and not any(diffs)}

def audit_external(root,out,expected=None):
    paths=sorted(p for p in root.rglob("*") if p.is_file() and p.suffix.lower() in {".np3",".ncp",".np2"})
    rows=[]; errors=[]
    for p in paths:
        try:
            data=p.read_bytes(); info=inspect(data,fit_curves=False)
            if not info["roundtrip"] or restore_json(info)!=data:
                raise ValueError("container or JSON roundtrip")
            row={"path":p.relative_to(root).as_posix(),"sha256":info["sha256"],"bytes":len(data),"format":info["format"],"version":info["version"],"roundtrip":True}
            cv=one(parse(data),2)
            if cv is not None:
                row["curve"]=layout_evidence(cv)
                if not row["curve"]["primary_increasing"]:
                    raise ValueError("primary curve layout not supported")
            comment=one(parse(data),0x10100)
            if comment is not None:
                if not comment or b"\0" not in comment or any(comment[comment.index(0):]):
                    raise ValueError("unverified comment terminator")
                if info["comment"].encode("utf-8")!=comment.split(b"\0",1)[0]:
                    raise ValueError("comment UTF-8 roundtrip")
                if edit_comment(edit_comment(data,"x"),info["comment"])!=data:
                    raise ValueError("comment write/restore")
                row["comment_verified"]=True
                row["comment_bytes"]=len(comment)
            rows.append(row)
        except Exception as e:
            errors.append({"path":p.relative_to(root).as_posix(),"error":str(e)})
    curves=[r["curve"] for r in rows if "curve" in r]
    result={"files":len(paths),"parsed":len(rows),"roundtrip":sum(r["roundtrip"] for r in rows),
            "curves":len(curves),"primary_increasing":sum(c["primary_increasing"] for c in curves),
            "shifted_increasing":sum(c["shifted_increasing"] for c in curves),
            "shifted_equivalent":sum(c["shifted_equals_primary_without_first_plus_next_slot"] for c in curves),
            "first_lut_zero":sum(c["first_lut_word"]==0 for c in curves),
            "exact_curves":sum(c["exact_curve"] for c in curves),
            "exact_samples":sum(c["exact_samples"] for c in curves),
            "samples":257*len(curves),"max_point_count":max((c["count"] for c in curves),default=0),
            "comments_verified":sum(r.get("comment_verified",False) for r in rows),
            "max_comment_bytes":max((r.get("comment_bytes",0) for r in rows),default=0),
            "rows":rows,"errors":errors}
    out.mkdir(parents=True,exist_ok=True)
    (out/"external-audit.json").write_text(json.dumps(result,ensure_ascii=False,indent=2),encoding="utf-8")
    print(json.dumps(result,ensure_ascii=False,indent=2))
    if errors or not paths or (expected is not None and len(paths)!=expected):
        raise SystemExit(1)


def audit(root,out,expected=None):
    paths=[]
    for p in sorted(root.rglob("*")):
        if not p.is_file() or ".git" in p.relative_to(root).parts:
            continue
        if p.suffix.lower() in {".np3",".np2",".ncp"} or (not p.suffix and p.read_bytes()[:4]==MAGIC):
            paths.append(p)
    out.mkdir(parents=True,exist_ok=True)
    rows=[]; errors=[]; tags=collections.Counter(); color_verified=0; comment_verified=0; comment_unsupported=0; fits=collections.defaultdict(list); mutations=collections.defaultdict(collections.Counter); curve_edits=0; residuals=[]; json_verified=0; resize_counts=collections.Counter(); mode_counts=collections.Counter(); xmp_curve_counts=collections.Counter()
    for p in paths:
        rel=p.relative_to(root).as_posix()
        try:
            data=p.read_bytes()
            info=inspect(data)
            if not info["roundtrip"]:
                raise ValueError("roundtrip mismatch")
            info["path"]=rel
            if restore_json(json.loads(json.dumps(info)))!=data:
                raise ValueError("JSON restore mismatch")
            json_verified+=1
            mode_status=verify_curve_mode(data,info)
            if mode_status: mode_counts[mode_status]+=1
            if mode_status=="add_remove_verified" or (mode_status=="remove_verified" and info["curve"]["levels"]==DEFAULT_CURVE_LEVELS):
                pts=[[0,1],[128,126],[255,254]]
                node=ET.Element(f"{{{RDF}}}Description"); seq=ET.SubElement(ET.SubElement(node,f"{{{CRS}}}ToneCurvePV2012"),f"{{{RDF}}}Seq")
                for x,y in pts: ET.SubElement(seq,f"{{{RDF}}}li").text=f"{x}, {y}"
                try:
                    modified,report=apply_xmp(data,ET.tostring(node),strict=True,experimental_curve=True)
                except ValueError:
                    xmp_curve_counts["unsupported_template"]+=1
                else:
                    if not report["applied_curve_experimental"] or curve_info(one(parse(modified),2))["points"]!=pts:
                        raise ValueError("XMP curve readback")
                    xmp_curve_counts["verified"]+=1
            elif mode_status: xmp_curve_counts["unsupported_template"]+=1
            resize_status=verify_resize(data,info)
            if resize_status: resize_counts[resize_status]+=1
            for field,status in verify_xmp_fields(data,info).items():
                mutations[field][status]+=1
            if verify_curve_edit(data,info):
                curve_edits+=1
            if "curve" in info:
                residuals.append(classify_residual(info["curve"],rel))
            if verify_color_edit(data,info):
                color_verified+=1
            if "comment" in info:
                old=one(parse(data),0x10100)
                if old and b"\0" in old and not any(old[old.index(0):]) and len(old)>1 and info["comment"].encode("utf-8")==old.split(b"\0",1)[0]:
                    altered=edit_comment(data,"x")
                    if inspect(altered)["comment"]!="x" or edit_comment(altered,info["comment"])!=data:
                        raise ValueError("comment roundtrip failed")
                    comment_verified+=1
                else:
                    comment_unsupported+=1
            for key,score in info.get("curve",{}).get("fit_candidates",{}).items():
                fits[key].append(score["mae"])
            rows.append(info)
            tags.update((rec["tag"],rec["length"]) for rec in info["records"])
        except Exception as e:
            errors.append({"path":rel,"error":str(e)})
    summary={"classic_partial_xmp":audit_classic(rows,out),"curve_mode_transitions":dict(mode_counts),"xmp_experimental_curve_import":dict(xmp_curve_counts),"json_restore_verified":json_verified,"curve_resize":dict(resize_counts),"curve_residual_classification":summarize_residuals(residuals),"gamma_study":summarize_gamma(residuals),"xmp_field_mutations":{k:dict(v) for k,v in sorted(mutations.items())},"xmp_mutations_verified":sum(v["verified"] for v in mutations.values()),"xmp_mutations_inapplicable":sum(v["inapplicable"] for v in mutations.values()),"experimental_curve_edits":curve_edits,"curve_residuals":{"count":len(residuals),"mean_mae":round(sum(r["mae"] for r in residuals)/len(residuals),3) if residuals else None,"exact_samples":sum(r["exact_samples"] for r in residuals),"samples":257*len(residuals),"worst_mae":round(max((r["mae"] for r in residuals),default=0),3)},"xmp_batch":batch_xmp(rows,out),"color_edit_verified":color_verified,"comment_edit_verified":comment_verified,"comment_unsupported":comment_unsupported,
             "curve_fit_mean_mae":{k:{"curves":len(v),"mean_mae":round(sum(v)/len(v),3)} for k,v in sorted(fits.items())},
             "curve_header_histograms":{k:dict(collections.Counter(str(r["curve"]["levels"][k]) for r in rows if "levels" in r.get("curve",{}))) for k in ("gamma_candidate","input_black","input_white","output_min","output_max")},
             "files":len(paths),"parsed":len(rows),"roundtrip":sum(r["roundtrip"] for r in rows),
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
    (out/"curve-residuals.json").write_text(json.dumps(residuals,ensure_ascii=False,indent=2),encoding="utf-8")
    print(json.dumps(summary,ensure_ascii=False,indent=2))
    if errors or not paths or (expected is not None and len(paths)!=expected):
        raise SystemExit(1)

def main():
    p=argparse.ArgumentParser()
    sub=p.add_subparsers(dest="cmd",required=True)
    a=sub.add_parser("audit");a.add_argument("root",type=Path);a.add_argument("out",type=Path);a.add_argument("--expected",type=int)
    a=sub.add_parser("inspect");a.add_argument("file",type=Path)
    a=sub.add_parser("edit");a.add_argument("file",type=Path);a.add_argument("out",type=Path);a.add_argument("--name");a.add_argument("--set",action="append",default=[]);a.add_argument("--color",action="append",default=[]);a.add_argument("--comment")
    a=sub.add_parser("xmp");a.add_argument("file",type=Path);a.add_argument("out",type=Path);a.add_argument("--approximate",action="store_true",required=True);a.add_argument("--bake-curve",action="store_true")
    a=sub.add_parser("from-xmp");a.add_argument("file",type=Path);a.add_argument("template",type=Path);a.add_argument("out",type=Path);a.add_argument("--strict",action="store_true");a.add_argument("--report",type=Path);a.add_argument("--experimental-curve",action="store_true")
    a=sub.add_parser("edit-curve");a.add_argument("file",type=Path);a.add_argument("out",type=Path);a.add_argument("--points",type=Path,required=True);a.add_argument("--experimental",action="store_true",required=True);a.add_argument("--resize",action="store_true")
    a=sub.add_parser("from-json");a.add_argument("file",type=Path);a.add_argument("out",type=Path);a.add_argument("--source-path")
    a=sub.add_parser("audit-external");a.add_argument("root",type=Path);a.add_argument("out",type=Path);a.add_argument("--expected",type=int)
    a=sub.add_parser("add-curve");a.add_argument("file",type=Path);a.add_argument("out",type=Path);a.add_argument("--points",type=Path,required=True);a.add_argument("--experimental",action="store_true",required=True)
    a=sub.add_parser("remove-curve");a.add_argument("file",type=Path);a.add_argument("out",type=Path);a.add_argument("--restore",type=Path,required=True);a.add_argument("--experimental",action="store_true",required=True)
    a=sub.add_parser("classic-xmp");a.add_argument("file",type=Path);a.add_argument("out",type=Path);a.add_argument("--approximate",action="store_true",required=True)
    args=p.parse_args()
    if args.cmd=="audit":
        audit(args.root,args.out,args.expected)
    elif args.cmd=="audit-external":
        audit_external(args.root,args.out,args.expected)
    elif args.cmd=="inspect":
        print(json.dumps(inspect(args.file.read_bytes()),ensure_ascii=False,indent=2))
    elif args.cmd=="edit":
        if args.file.resolve()==args.out.resolve():
            p.error("refusing to overwrite source")
        changes={k:float(v) for k,v in (s.split("=",1) for s in args.set)}
        data=args.file.read_bytes()
        if args.name is not None or changes:
            data=edit(data,args.name,changes)
        if args.color:
            data=edit_color(data,{k:int(v) for k,v in (s.split("=",1) for s in args.color)})
        if args.comment is not None:
            data=edit_comment(data,args.comment)
        args.out.write_bytes(data)
    elif args.cmd=="classic-xmp":
        if args.file.resolve()==args.out.resolve(): p.error("refusing to overwrite source")
        xml,report=classic_export(inspect(args.file.read_bytes(),fit_curves=False))
        print(json.dumps(report,ensure_ascii=False,indent=2))
        if xml is None: raise SystemExit(2)
        args.out.write_bytes(xml)
    elif args.cmd=="xmp":
        if args.file.resolve()==args.out.resolve():
            p.error("refusing to overwrite source")
        args.out.write_bytes(export_xmp(inspect(args.file.read_bytes()),args.bake_curve))
    elif args.cmd in {"add-curve","remove-curve"}:
        settings=args.points if args.cmd=="add-curve" else args.restore
        if args.out.resolve() in {args.file.resolve(),settings.resolve()}: p.error("refusing to overwrite input")
        value=json.loads(settings.read_text(encoding="utf-8"))
        kwargs={"points":value} if args.cmd=="add-curve" else {"restore":value}
        args.out.write_bytes(curve_mode(args.file.read_bytes(),experimental=args.experimental,**kwargs))
    elif args.cmd=="edit-curve":
        if args.out.resolve() in {args.file.resolve(),args.points.resolve()}:
            p.error("refusing to overwrite input")
        args.out.write_bytes(edit_curve(args.file.read_bytes(),json.loads(args.points.read_text(encoding="utf-8")),args.experimental,args.resize))
    elif args.cmd=="from-json":
        if args.file.resolve()==args.out.resolve(): p.error("refusing to overwrite input")
        value=json.loads(args.file.read_text(encoding="utf-8"))
        args.out.write_bytes(restore_json(select_json_recipe(value,args.source_path)))
    elif args.cmd=="from-xmp":
        if args.out.resolve() in {args.file.resolve(),args.template.resolve()} or (args.report and args.report.resolve() in {args.file.resolve(),args.template.resolve(),args.out.resolve()}):
            p.error("refusing to overwrite inputs or output with report")
        data,report=apply_xmp(args.template.read_bytes(),args.file.read_bytes(),args.strict,args.experimental_curve)
        args.out.write_bytes(data)
        result=json.dumps(report,ensure_ascii=False,indent=2)
        if args.report: args.report.write_text(result,encoding="utf-8")
        print(result)

if __name__=="__main__":
    main()

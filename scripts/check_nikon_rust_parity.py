"""Compare independently decoded Rust JSON and bytes against Python on pinned corpora."""
import argparse
import json
import subprocess
import tempfile
from xml.etree import ElementTree as ET
from pathlib import Path
import nikon_picture_control as n

def project(info):
    keys=("version","format","name","semantic_status","records","bytes","base_mode_hex","comment","parameters","parameter_states","color_blender","color_blender_tail_hex","color_grading","classic")
    out={k:info[k] for k in keys if k in info}
    if "curve" in info:
        out["curve"]={k:info["curve"][k] for k in ("length","raw_hex","points","lut_u16_be","header_hex","point_count","levels","points_strictly_increasing") if k in info["curve"]}
    return out

def main():
    p=argparse.ArgumentParser();p.add_argument("binary",type=Path);p.add_argument("root",type=Path);p.add_argument("--expected",type=int,required=True);a=p.parse_args()
    paths=[f for f in sorted(a.root.rglob("*")) if f.is_file() and ".git" not in f.relative_to(a.root).parts and (f.suffix.lower() in {".np3",".np2",".ncp"} or (not f.suffix and f.read_bytes()[:4]==n.MAGIC))]
    counts={"files":len(paths),"byte_roundtrip":0,"semantic_parity":0,"flexible_parity":0,"curve_parity":0,"classic_container_parity":0,"comment_parity":0,"classic_semantic_parity":0,"edit_fields_verified":0,"edit_fields_inapplicable":0,"edit_batch_verified":0,"lut_prediction_parity":0,"lut_prediction_samples":0,"curve_fixed_edit_parity":0,"curve_resize_parity":0,"curve_resize_inapplicable":0,"curve_add_parity":0,"curve_remove_parity":0,"curve_mode_inapplicable":0,"rust_json_restore":0,"python_json_rust_restore":0,"rust_json_python_restore":0,"xmp_export_parity":0,"xmp_baked_parity":0,"rust_xmp_noop":0,"rust_xmp_baked_noop":0,"rust_xmp_mutation":0,"rust_xmp_curve_import":0,"rust_xmp_curve_inapplicable":0,"rust_classic_xmp":0}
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
            req_json=Path(tmp)/"restore.json"; restored=Path(tmp)/"restored.NP3"
            if n.restore_json(rust)!=data:raise ValueError(f"{f}: Rust JSON Python restore mismatch")
            counts["rust_json_python_restore"]+=1
            for source,key in [(rust,"rust_json_restore"),(py,"python_json_rust_restore")]:
                req_json.write_text(json.dumps(source,ensure_ascii=False),encoding="utf-8")
                subprocess.run([str(a.binary),"from-json",str(req_json),str(restored)],check=True)
                if restored.read_bytes()!=data:raise ValueError(f"{f}: {key} mismatch")
                restored.unlink();counts[key]+=1
            counts["byte_roundtrip"]+=1;counts["semantic_parity"]+=1
            counts["flexible_parity"]+=py["semantic_status"]=="flexible_color"
            counts["classic_container_parity"]+=py["semantic_status"] in {"classic_np3_candidate","legacy_ncp_candidate"}
            counts["curve_parity"]+="curve" in py;counts["comment_parity"]+="comment" in py
            counts["classic_semantic_parity"]+="classic" in py
            if "curve" in py:
                cv=py["curve"]
                expected=n.generate_lut(cv["points"],cv["levels"])
                actual=json.loads(subprocess.check_output([str(a.binary),"predict-lut",str(f)],text=True,encoding="utf-8"))
                if actual!=expected:
                    raise ValueError(f"{f}: candidate LUT mismatch")
                counts["lut_prediction_parity"]+=1;counts["lut_prediction_samples"]+=len(actual)
            if "classic" in py:
                xml,report=n.classic_export(py)
                if xml is not None:
                    path=Path(tmp)/"classic.xmp"
                    subprocess.run([str(a.binary),"classic-xmp",str(f),str(path),"--approximate"],check=True)
                    if n.read_xmp(path.read_bytes())!=n.read_xmp(xml):raise ValueError(f"{f}: classic XMP mismatch")
                    path.unlink();counts["rust_classic_xmp"]+=1
            if py["semantic_status"]=="flexible_color":
                xmpfile=Path(tmp)/"recipe.xmp"
                for bake,key in [(False,"xmp_export_parity"),(True,"xmp_baked_parity")]:
                    cmd=[str(a.binary),"xmp",str(f),str(xmpfile),"--approximate"]
                    if bake:cmd.append("--bake-curve")
                    subprocess.run(cmd,check=True)
                    xml=xmpfile.read_bytes()
                    if n.read_xmp(xml)!=n.read_xmp(n.export_xmp(py,bake)):
                        raise ValueError(f"{f}: {key} mapped value mismatch")
                    if n.apply_xmp(data,xml,strict=True)[0]!=data:
                        raise ValueError(f"{f}: {key} Python no-op mismatch")
                    ET.fromstring(xml)
                    dest=Path(tmp)/"xmp-restored.NP3"
                    report=json.loads(subprocess.check_output([str(a.binary),"from-xmp",str(xmpfile),str(f),str(dest),"--strict"],text=True,encoding="utf-8"))
                    if dest.read_bytes()!=data or report["skipped"]:raise ValueError(f"{f}: Rust XMP no-op mismatch")
                    dest.unlink();xmpfile.unlink();counts[key]+=1
                    counts["rust_xmp_baked_noop" if bake else "rust_xmp_noop"]+=1
                def check_xmp(xml,experimental=False):
                    expected,pyreport=n.apply_xmp(data,xml,strict=True,experimental_curve=experimental)
                    xmpfile.write_bytes(xml)
                    cmd=[str(a.binary),"from-xmp",str(xmpfile),str(f),str(dest),"--strict"]
                    if experimental:cmd.append("--experimental-curve")
                    report=json.loads(subprocess.check_output(cmd,text=True,encoding="utf-8"))
                    if dest.read_bytes()!=expected or report!=pyreport:raise ValueError(f"{f}: Rust XMP mutation mismatch")
                    dest.unlink();xmpfile.unlink()
                # Mutate every applicable mapped field independently, preserving raw unknowns.
                root=ET.fromstring(n.export_xmp(py))
                desc=root.find(f".//{{{n.RDF}}}Description")
                for attr,(key,lo,hi) in {**{a:(k,-100,100) for k,a in n.XMP_FIELDS.items()},**n.xmp_color_map()}.items():
                    name=f"{{{n.CRS}}}{attr}"
                    if name not in desc.attrib:continue
                    old=desc.attrib[name];v=int(old)
                    target=hi if v!=hi else lo
                    if key.startswith("grading.") and key.endswith(".hue") and target%360==v%360:target=1
                    desc.set(name,str(target))
                    check_xmp(ET.tostring(root));counts["rust_xmp_mutation"]+=1
                    desc.set(name,old)
                node=ET.Element(f"{{{n.RDF}}}Description")
                seq=ET.SubElement(ET.SubElement(node,f"{{{n.CRS}}}ToneCurvePV2012"),f"{{{n.RDF}}}Seq")
                for x,y in [[0,1],[128,126],[255,254]]:ET.SubElement(seq,f"{{{n.RDF}}}li").text=f"{x}, {y}"
                xml=ET.tostring(node)
                try:n.apply_xmp(data,xml,strict=True,experimental_curve=True)
                except ValueError:counts["rust_xmp_curve_inapplicable"]+=1
                else:check_xmp(xml,True);counts["rust_xmp_curve_import"]+=1
                cases=[]
                for k,(_,scale,lo,hi) in n.FIELDS.items():
                    if py["parameter_states"][k]!="numeric":
                        counts["edit_fields_inapplicable"]+=1;continue
                    target=hi if py["parameters"][k]!=hi else lo
                    cases.append(("parameters",k,target))
                for k,lo,hi in n.xmp_color_map().values():
                    parts=k.split(".")
                    if parts[0]=="blender": old=py["color_blender"][parts[1]][parts[2]]
                    elif len(parts)==3:old=py["color_grading"][parts[1]][parts[2]]
                    else:old=py["color_grading"][parts[1]]
                    if not lo<=old<=hi:
                        counts["edit_fields_inapplicable"]+=1;continue
                    target=hi if old!=hi else lo
                    cases.append(("colors",k,target))
                req=Path(tmp)/"request.json";dest=Path(tmp)/"edited.NP3"
                def check(request,expected):
                    req.write_text(json.dumps(request,ensure_ascii=False),encoding="utf-8")
                    subprocess.run([str(a.binary),"edit",str(f),str(req),str(dest)],check=True)
                    if dest.read_bytes()!=expected:raise ValueError(f"{f}: edit mismatch {request}")
                    dest.unlink()
                batch={"parameters":{},"colors":{}}
                for group,key,value in cases:
                    expected=n.edit(data,changes={key:value}) if group=="parameters" else n.edit_color(data,{key:value})
                    check({group:{key:value}},expected)
                    batch[group][key]=value;counts["edit_fields_verified"]+=1
                batch["name"]="Parity Edit"
                expected=n.edit(data,name=batch["name"],changes=batch["parameters"])
                expected=n.edit_color(expected,batch["colors"])
                if "comment" in py:
                    raw=n.one(n.parse(data),0x10100)
                    if raw and len(raw)>1 and b"\0" in raw and not any(raw[raw.index(0):]):
                        batch["comment"]="验" if len(raw)>3 else "x"
                        expected=n.edit_comment(expected,batch["comment"])
                check(batch,expected);counts["edit_batch_verified"]+=1
                def check_curve(request,expected):
                    req.write_text(json.dumps(request),encoding="utf-8")
                    subprocess.run([str(a.binary),"curve",str(f),str(req),str(dest),"--experimental"],check=True)
                    if dest.read_bytes()!=expected:
                        raise ValueError(f"{f}: curve operation mismatch {request['operation']}")
                    dest.unlink()
                if "curve" in py:
                    pts=[list(p) for p in py["curve"]["points"]]
                    check_curve({"operation":"edit","points":pts},data)
                    pts[1][1]=pts[1][1]+1 if pts[1][1]<255 else 254
                    check_curve({"operation":"edit","points":pts},n.edit_curve(data,pts,True))
                    counts["curve_fixed_edit_parity"]+=1
                    if n.verify_resize(data,py)=="verified":
                        for pts in [[[0,0],[255,255]],[[round(i*255/19),round(i*255/19)] for i in range(20)]]:
                            check_curve({"operation":"edit","points":pts,"resize":True},n.edit_curve(data,pts,True,True))
                        counts["curve_resize_parity"]+=1
                    else: counts["curve_resize_inapplicable"]+=1
                mode=n.verify_curve_mode(data,py)
                if mode=="add_remove_verified":
                    pts=[[0,0],[128,128],[255,255]]
                    check_curve({"operation":"add","points":pts},n.curve_mode(data,points=pts,experimental=True))
                    counts["curve_add_parity"]+=1
                elif mode=="remove_verified":
                    restore={k:0 for k in n.CURVE_EXCLUSIVE}
                    check_curve({"operation":"remove","restore":restore},n.curve_mode(data,restore=restore,experimental=True))
                    counts["curve_remove_parity"]+=1
                else: counts["curve_mode_inapplicable"]+=1
    print(json.dumps(counts,indent=2))
if __name__=="__main__":main()

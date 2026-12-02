"""Pinned full XMP parse: publish metadata only, optionally retain parameter values locally."""
import argparse, collections, json, subprocess
from pathlib import Path
from xml.etree import ElementTree as ET
from format_probe import read, require_blob, digest, CRS
NS="{"+CRS+"}"
def extract(data):
    root=ET.fromstring(data)
    attrs=collections.defaultdict(list); nodes=collections.defaultdict(list)
    for node in root.iter():
        for k,v in node.attrib.items():
            if k.startswith(NS): attrs[k[len(NS):]].append(v)
        if node.tag.startswith(NS):
            nodes[node.tag[len(NS):]].append(ET.tostring(node,encoding="unicode"))
    keys=sorted(set(attrs)|set(nodes))
    if not keys:raise ValueError("no Camera Raw parameters")
    return keys,dict(attrs),dict(nodes)
def main():
    p=argparse.ArgumentParser();p.add_argument("checkout");p.add_argument("--local-values",action="store_true");a=p.parse_args()
    snap=read("indexes/inventory/emulsion.json");root=Path(a.checkout).resolve()
    rev=subprocess.check_output(["git","-C",str(root),"rev-parse","HEAD"],text=True).strip()
    if rev!=snap["revision"]:raise ValueError("wrong checkout revision")
    rows=[];values=[];freq=collections.Counter()
    for r in snap["entries"]:
        path=(root/r["source_path"]).resolve()
        if not path.is_relative_to(root):raise ValueError("path escape")
        b=path.read_bytes();require_blob(b,r)
        keys,attrs,nodes=extract(b);freq.update(keys)
        rows.append({"path":r["source_path"],"sha256":digest(b),"parameter_keys":keys,"parameter_count":len(keys)})
        if a.local_values: values.append({"path":r["source_path"],"attributes":attrs,"elements":nodes})
    out=Path("build");out.mkdir(exist_ok=True)
    report={"revision":rev,"count":len(rows),"unique_parameter_keys":len(freq),"frequency":dict(sorted(freq.items())),"entries":rows,"render_equivalence_validated":False}
    (out/"xmp-report.json").write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    if a.local_values:(out/"xmp-local-values.json").write_text(json.dumps(values,ensure_ascii=False,indent=2)+"\n",encoding="utf-8")
    print(f"XMP full extraction: {len(rows)}/{len(snap['entries'])} files; {len(freq)} distinct Camera Raw keys")
if __name__=="__main__":main()

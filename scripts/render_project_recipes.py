"""Real-photo numerical regression for project-authored recipes."""
import json
from pathlib import Path
import numpy as np
from format_probe import read, raw, digest
from lut_convert import parse_export, sample
from render_originals import rgb_image, blend, STRENGTHS

def main():
    photos={}
    for s in read("samples/registry.json"):
        data=raw(s["repository"],s["revision"],s["path"])
        if digest(data)!=s["sha256"]:raise ValueError("sample hash mismatch")
        photos[s["id"]]=rgb_image(data)
    recipes=read("recipes/chinese-styles.json")["recipes"]
    report=json.loads(Path("build/recipe-report.json").read_text())
    expected={(x["id"],x["resolution"]):x["sha256"] for x in report["results"]}
    results=[]
    for r in recipes:
        name=r["id"]
        data=Path(f"build/recipe-luts/{name}-33.cube").read_bytes()
        if digest(data)!=expected[(name,33)]:raise ValueError("generated cube hash mismatch")
        table=parse_export(data.decode(),33)
        for sid,(pixels,policy) in photos.items():
            original=pixels.astype(np.float64)/255
            mapped=sample(table,33,original.reshape(-1,3)).reshape(original.shape)
            if not np.isfinite(mapped).all() or not np.array_equal(blend(original,mapped,0),pixels):raise ValueError("render integrity")
            for strength in STRENGTHS:
                result=blend(original,mapped,strength)
                results.append({"id":name,"sample":sid,"strength":strength,"color_policy":policy,"pixel_sha256":digest(result.tobytes()),"mean_absolute_delta":float(np.mean(np.abs(result.astype(np.float64)-pixels))/255),"clipped_channel_fraction":float(np.mean((result==0)|(result==255)))})
    assert len(results)==len(recipes)*len(photos)*len(STRENGTHS)
    Path("build/project-render-report.json").write_text(json.dumps({"recipes":len(recipes),"samples":len(photos),"renders":len(results),"visual_review_approved":False,"results":results},indent=2)+"\n")
    print(f"Project recipes: {len(results)} photo renders; {len(recipes)} recipes; {len(photos)} samples")
if __name__=="__main__":main()

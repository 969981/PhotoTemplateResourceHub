"""Cross-platform CLI smoke checks. No external RAW backend required."""
import json,subprocess,sys,hashlib
from pathlib import Path
from PIL import Image,ImageCms

def main():
    exe=sys.argv[1]
    def run(*args,ok=True):
        p=subprocess.run([exe,*map(str,args)],capture_output=True)
        if (p.returncode==0)!=ok:raise RuntimeError(p.stderr.decode(errors="replace"))
        return p.stdout
    d=Path("build/windows-smoke");d.mkdir(parents=True,exist_ok=True)
    names=run("list").decode("utf-8").splitlines()
    assert len(names)==len(json.loads(Path('recipes/chinese-styles.json').read_text(encoding='utf-8'))['recipes'])
    cube=d/"cream.cube";run("cube","korean-cream-v2","33",cube)
    assert len(cube.read_text().splitlines())==35940
    icc=ImageCms.ImageCmsProfile(ImageCms.createProfile("sRGB")).tobytes()
    source=d/"input.png";Image.new("RGB",(6,4),(112,72,48)).save(source,icc_profile=icc)
    out=d/"out"
    run("apply-managed","korean-cream-v2","0.7","tetrahedral","embedded",out,source)
    dest=out/"input.png.korean-cream-v2.managed.png"
    assert dest.read_bytes()[24]==16
    with Image.open(dest) as im:assert im.size==(6,4) and im.info.get("icc_profile")
    before=hashlib.sha256(dest.read_bytes()).hexdigest()
    run("apply-managed","korean-cream-v2","0.7","tetrahedral","embedded",out,source,ok=False)
    assert hashlib.sha256(dest.read_bytes()).hexdigest()==before
    report={"recipe_count":len(names),"cube_33":True,"managed_png16":True,"icc":True,"overwrite_rejected":True,"external_raw_tested":False}
    (d/"report.json").write_text(json.dumps(report,indent=2)+"\n")
    print(f"Windows CLI smoke: {len(names)} recipes, CUBE33, managed PNG16 ICC and overwrite protection passed")

if __name__ == '__main__':
    main()

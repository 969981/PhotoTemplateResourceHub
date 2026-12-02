"""End-to-end ICC and orientation smoke tests; generated fixtures only."""
import subprocess, json
from pathlib import Path
from PIL import Image, ImageCms
def run(*args,ok=True):
    r=subprocess.run(["target/release/photo-cli",*args],capture_output=True,text=True)
    if (r.returncode==0)!=ok:raise RuntimeError(r.stdout+r.stderr)
    return r.stdout
def main():
    d=Path("build/managed");d.mkdir(parents=True,exist_ok=True)
    im=Image.new("RGB",(6,4),(113,67,29));im.putpixel((0,0),(249,8,8))
    exif=Image.Exif();exif[274]=6
    profile=ImageCms.ImageCmsProfile(ImageCms.createProfile("sRGB")).tobytes()
    tagged=d/"tagged.jpg";im.save(tagged,icc_profile=profile,exif=exif,quality=100)
    untagged=d/"untagged.png";im.save(untagged)
    prof=d/"srgb.icc";prof.write_bytes(profile)
    r="japanese-fresh";out=d/"out"
    run("apply-managed",r,"0","trilinear","embedded",str(out),str(tagged))
    dest=out/f"tagged.jpg.{r}.managed.png"
    with Image.open(dest) as img:
        assert img.size==(4,6) and img.info.get("icc_profile") and img.getexif().get(274,1)==1
    # PNG IHDR bit depth: byte 24.
    assert dest.read_bytes()[24]==16
    run("apply-managed",r,"0.7","tetrahedral","embedded",str(out),str(untagged),ok=False)
    run("apply-managed",r,"0.7","tetrahedral","assume-srgb",str(out),str(untagged))
    run("apply-managed",r,"0.7","tetrahedral","profile:"+str(prof),str(d/"external"),str(untagged))
    run("apply-managed",r,"0.7","tetrahedral","profile:"+str(prof),str(d/"external"),str(tagged),ok=False)
    report={"embedded_icc":True,"orientation_6":True,"output_depth":16,"untagged_rejected":True,"explicit_assumption":True,"external_profile":True,"conflicting_profile_rejected":True}
    (d/"report.json").write_text(json.dumps(report,indent=2)+"\n")
    print("Managed CLI: ICC embedding, EXIF orientation, 16-bit output and strict input policy passed")
if __name__=="__main__":main()

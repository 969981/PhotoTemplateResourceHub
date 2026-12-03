from pathlib import Path
from PIL import Image, ImageDraw
p=Path(__file__).resolve().parent/"src-tauri/icons";p.mkdir(parents=True,exist_ok=True)
im=Image.new("RGBA",(256,256),(41,46,43,255));d=ImageDraw.Draw(im)
d.rounded_rectangle((31,65,225,194),radius=24,fill=(166,194,161,255))
d.rectangle((80,46,156,69),fill=(166,194,161,255))
d.ellipse((85,85,171,171),fill=(41,46,43,255));d.ellipse((104,104,152,152),fill=(111,149,115,255))
im.save(p/"icon.ico",sizes=[(16,16),(32,32),(48,48),(64,64),(128,128),(256,256)])

import array, hashlib, io, struct, unittest, zlib
from PIL import Image
from format_probe import pack_entry, xmp, hald, pp3
class Formats(unittest.TestCase):
    def test_pack(self):
        values=list(range(24)); delta=[values[0]]+[(b-a)&65535 for a,b in zip(values,values[1:])]
        compressor=zlib.compressobj(wbits=-15)
        compressed=compressor.compress(struct.pack("<24H",*delta))+compressor.flush()
        pack=b"OSLUTPK1"+compressed
        row={"dimension":2,"pack_offset":8,"pack_length":len(compressed),"declared_checksum":hashlib.sha256(struct.pack("<24H",*values)).hexdigest()}
        self.assertEqual(pack_entry(pack,row,8)["dimension"],2)
        row["declared_checksum"]="0"*64
        with self.assertRaises(ValueError): pack_entry(pack,row,8)
    def test_xmp(self):
        self.assertIn("Exposure2012",xmp(b'<r xmlns:c="http://ns.adobe.com/camera-raw-settings/1.0/" c:Exposure2012="0.3"/>')["parameter_keys"])
    def test_hald(self):
        b=io.BytesIO();Image.new("RGB",(8,8)).save(b,"PNG")
        self.assertEqual(hald(b.getvalue())["lut_size"],4)
    def test_pp3(self):
        self.assertEqual(pp3(b"[Exposure]\nContrast=3\n")["parameter_count"],1)
if __name__=="__main__":unittest.main()

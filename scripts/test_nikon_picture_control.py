import unittest
import tempfile
from pathlib import Path
import sqlite3
import nikon_picture_control as n

def fixture(curve=False):
    records=[(0x100,b"0310"),(0x200,b"Sample".ljust(20,b"\0")),(0x300,b"\0\x20")]
    for key,(tag,scale,lo,hi) in n.FIELDS.items():
        records.append((tag,b"\x01\x01" if curve and key in n.CURVE_EXCLUSIVE else b"\x80\x01"))
    records.extend([(0x1f00,b"\x80"*28),(0x2000,b"\x80"*20),(0x123456,b"unknown")])
    if curve:
        records.append((2,b"\0"*578))
    return n.serialize(records)

class TestNikon(unittest.TestCase):
    def test_roundtrip(self):
        for data in [fixture(),fixture(True),n.serialize([(1,b"0100"+b"Legacy".ljust(20,b"\0")+b"\0"*12)])]:
            self.assertEqual(n.serialize(n.parse(data)),data)
    def test_edit_preserves_unknown(self):
        data=fixture()
        out=n.edit(data,"Edited",{"contrast":40,"sharpening":2.25})
        self.assertEqual(n.inspect(out)["parameters"]["contrast"],40)
        self.assertEqual(n.inspect(out)["parameters"]["sharpening"],2.25)
        self.assertEqual(n.one(n.parse(out),0x123456),b"unknown")
        self.assertEqual(n.inspect(out)["name"],"Edited")
    def test_curve_exclusive(self):
        self.assertIsNone(n.inspect(fixture(True))["parameters"]["contrast"])
        with self.assertRaises(ValueError):
            n.edit(fixture(True),changes={"contrast":10})
    def test_classic_legacy(self):
        raw=b"0100"+b"Legacy".ljust(20,b"\0")+b"\x03\xc2\x02\xff\x85\x01\x01\x80\x81\xff\xff\xff"
        out=n.inspect(n.serialize([(1,raw)]))
        self.assertEqual(out["classic"]["base_name"],"Neutral")
        self.assertEqual(out["classic"]["fields"]["sharpening"]["value"],5)
        self.assertIsNone(out["classic"]["fields"]["contrast"]["value"])
    def test_classic_np3(self):
        records=[(0x100,b"0310"),(0x300,b"\x00\x01"),(0x600,b"\x8c\x04"),(0x800,b"\x01\x04")]
        out=n.inspect(n.serialize(records))
        self.assertEqual(out["classic"]["fields"]["sharpening"]["value"],3)
        self.assertIsNone(out["classic"]["fields"]["contrast"]["value"])
    def test_curve_layout(self):
        raw=bytearray(578);raw[8]=2;raw[9:13]=bytes([0,0,255,255])
        raw[576:578]=b"\x7f\xff"
        out=n.curve_info(bytes(raw))
        self.assertEqual(len(out["lut_u16_be"]),257)
        self.assertEqual(out["points"],[[0,0],[255,255]])
        self.assertTrue(out["lut_layout_evidence"]["all_15bit"])
    def test_color_edit(self):
        data=fixture()
        self.assertTrue(n.verify_color_edit(data,n.inspect(data)))
        out=n.edit_color(data,{"blender.orange.chroma":-25,"grading.midtones.hue":360,"grading.balance":-10})
        self.assertEqual(n.inspect(out)["color_blender"]["orange"]["chroma"],-25)
        self.assertEqual(n.inspect(out)["color_grading"]["midtones"]["hue"],360)
        self.assertEqual(n.inspect(out)["color_grading"]["balance"],-10)
        with self.assertRaises(ValueError):
            n.edit_color(data,{"grading.midtones.hue":361})
    def test_comment_edit(self):
        data=n.serialize(n.parse(fixture())+[(0x10100,b"hello\0\0\0")])
        out=n.edit_comment(data,"ok")
        self.assertEqual(n.inspect(out)["comment"],"ok")
        self.assertEqual(n.edit_comment(out,"hello"),data)
        with self.assertRaises(ValueError):
            n.edit_comment(data,"too long!")
    def test_curve_fit(self):
        raw=bytearray(578);raw[8]=2;raw[9:13]=bytes([0,0,255,255])
        import struct
        struct.pack_into(">257H",raw,64,*[round(i*32767/256) for i in range(257)])
        scores=n.curve_fit(n.curve_info(bytes(raw)))
        self.assertLess(scores["257_linear"]["mae"],0.51)
        self.assertGreater(scores["256_skip_first_linear"]["mae"],10)
    def test_malformed(self):
        for data in [b"",fixture()[:-1],b"NCP\0\0\0\0\1\xff\xff\xff\xff"]:
            with self.assertRaises(ValueError):
                n.parse(data)
    def test_xmp(self):
        xml=n.export_xmp(n.inspect(fixture()))
        self.assertIn(b'Contrast2012="0"',xml)
        self.assertNotIn(b"Contrast2012",n.export_xmp(n.inspect(fixture(True))))
    def test_audit(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)/"src";root.mkdir()
            (root/"sample.NP3").write_bytes(fixture())
            (root/"legacy").write_bytes(n.serialize([(1,b"0100"+b"Legacy".ljust(20,b"\0")+b"\0"*12)]))
            out=Path(tmp)/"out";n.audit(root,out,2)
            with sqlite3.connect(out/"recipes.sqlite") as conn:
                self.assertEqual(conn.execute("select count(*) from recipes").fetchone()[0],2)
if __name__=="__main__":
    unittest.main()

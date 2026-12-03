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
    def test_extended_xmp(self):
        import struct
        raw=bytearray(578);raw[2:8]=bytes([0,255,0,255,1,0]);raw[8]=2;raw[9:13]=bytes([0,10,255,240])
        struct.pack_into(">257H",raw,64,*[round((10+230*i/256)*32767/255) for i in range(257)])
        data=n.serialize(n.parse(fixture())+[(2,bytes(raw))])
        info=n.inspect(data)
        self.assertEqual(len(info["curve"]["fit_candidates"]),30)
        xml=n.export_xmp(info)
        self.assertIn(b"ToneCurvePV2012",xml)
        self.assertIn(b"ColorGradeMidtoneHue",xml)
        self.assertIn(b"0, 10",xml)
        self.assertNotIn(b"Contrast2012",xml)
    def test_batch_xmp(self):
        with tempfile.TemporaryDirectory() as tmp:
            info=n.inspect(fixture());info["path"]="a.NP3"
            second=dict(info,path="b.NP3")
            result=n.batch_xmp([info,second],Path(tmp))
            self.assertEqual(result["exported"],2)
            from xml.etree import ElementTree as ET
            ns="{http://ns.adobe.com/camera-raw-settings/1.0/}UUID"
            ids=[next(e.attrib[ns] for e in ET.parse(p).iter() if ns in e.attrib) for p in (Path(tmp)/"xmp").glob("*.xmp")]
            self.assertEqual(len(set(ids)),2)
    def test_reverse_xmp(self):
        data=fixture()
        # Synthetic fixture grading contains zero saturation and valid 0-degree hue.
        xml=n.export_xmp(n.inspect(data))
        out,report=n.apply_xmp(data,xml,strict=True)
        self.assertEqual(data,out)
        self.assertEqual(report["skipped"],{})
        from xml.etree import ElementTree as ET
        root=ET.fromstring(xml)
        desc=root.find(f".//{{{n.RDF}}}Description")
        desc.set(f"{{{n.CRS}}}HueAdjustmentRed","21")
        desc.set(f"{{{n.CRS}}}Contrast2012","30")
        out,report=n.apply_xmp(data,ET.tostring(root),strict=True)
        self.assertEqual(n.inspect(out)["color_blender"]["red"]["hue"],21)
        self.assertEqual(n.inspect(out)["parameters"]["contrast"],30)
        self.assertEqual(n.one(n.parse(out),0x123456),b"unknown")
        desc.set(f"{{{n.CRS}}}Exposure2012","1.0")
        with self.assertRaises(ValueError):
            n.apply_xmp(data,ET.tostring(root),strict=True)
        self.assertIn("Exposure2012",n.apply_xmp(data,ET.tostring(root))[1]["skipped"])
    def test_baked_curve(self):
        import struct
        raw=bytearray(578);raw[2:8]=bytes([0,255,0,255,1,0]);raw[8]=2;raw[9:13]=bytes([0,10,255,240])
        struct.pack_into(">257H",raw,64,*[round((10+230*i/256)*32767/255) for i in range(257)])
        data=n.serialize(n.parse(fixture())+[(2,bytes(raw))])
        xml=n.export_xmp(n.inspect(data),True)
        self.assertEqual(len(n.read_xmp(xml)[1]),16)
        self.assertEqual(n.apply_xmp(data,xml,strict=True)[0],data)
        xml=xml.replace(b"0, 10",b"0, 20")
        with self.assertRaises(ValueError):
            n.apply_xmp(data,xml,strict=True)
    def test_all_xmp_fields(self):
        data=fixture()
        info=n.inspect(data)
        result=n.verify_xmp_fields(data,info)
        self.assertEqual(len(result),41)
        self.assertEqual(set(result.values()),{"verified"})
    def test_experimental_curve_edit(self):
        import struct
        raw=bytearray(578);raw[2:8]=bytes([0,255,0,255,1,0]);raw[8]=3;raw[9:15]=bytes([0,0,128,128,255,255])
        struct.pack_into(">257H",raw,64,*[round(i*32767/256) for i in range(257)])
        data=n.serialize(n.parse(fixture())+[(2,bytes(raw))])
        self.assertTrue(n.verify_curve_edit(data,n.inspect(data)))
        with self.assertRaises(ValueError):
            n.edit_curve(data,[[0,0],[128,140],[255,255]])
        with self.assertRaises(ValueError):
            n.edit_curve(data,[[0,0],[255,255]],True)
    def test_json_restore(self):
        import json
        data=fixture()
        info=json.loads(json.dumps(n.inspect(data)))
        self.assertEqual(n.restore_json(info),data)
        info["parameters"]["contrast"]=25
        with self.assertRaises(ValueError):
            n.restore_json(info)
        info=n.inspect(data);info["records"][0]["length"]+=1
        with self.assertRaises(ValueError):
            n.restore_json(info)
        self.assertEqual(n.select_json_recipe([dict(n.inspect(data),path="a")],"a")["path"],"a")
    def test_resize(self):
        import struct
        raw=bytearray(578);raw[2:8]=bytes([0,255,0,255,1,0]);raw[8]=3;raw[9:15]=bytes([0,0,128,128,255,255]);raw[49:64]=b"\xa5"*15
        struct.pack_into(">257H",raw,64,*[round(i*32767/256) for i in range(257)])
        data=n.serialize(n.parse(fixture())+[(2,bytes(raw))])
        self.assertEqual(n.verify_resize(data,n.inspect(data)),"verified")
        out=n.edit_curve(data,[[0,0],[255,255]],True,True)
        self.assertEqual(n.curve_info(n.one(n.parse(out),2))["point_count"],2)
        raw[20]=7
        data=n.serialize(n.parse(fixture())+[(2,bytes(raw))])
        self.assertEqual(n.verify_resize(data,n.inspect(data)),"unsupported_padding")
        with self.assertRaises(ValueError):
            n.edit_curve(data,[[0,0],[255,255]],True,True)
    def test_residual_classification(self):
        raw=bytearray(578);raw[2:8]=bytes([0,255,0,255,1,0]);raw[8]=2;raw[9:13]=bytes([0,0,255,255])
        import struct
        struct.pack_into(">257H",raw,64,*[round(i*32767/256) for i in range(257)])
        row=n.classify_residual(n.curve_info(bytes(raw)),"fixture")
        self.assertEqual(row["exact_samples"],257)
        self.assertEqual(len(row["candidate_mae"]),9)
        self.assertEqual(n.summarize_residuals([row])["exact_curves"],1)
    def test_gamma_candidates(self):
        points=[[0,0],[128,100],[255,255]]
        levels={"input_black":0,"input_white":255,"output_min":0,"output_max":255,"gamma_candidate":1.0}
        lut=n.generate_lut(points,levels)
        scores=n.gamma_candidates(points,levels,lut)
        self.assertEqual(len(scores),84)
        self.assertEqual(scores["inverse|input_gamma_spline_output|normalize|scale"]["sum_error"],0)
        row={"curve_sha256":"a","exact_samples":257,"gamma_candidates":scores}
        summary=n.summarize_gamma([row,row])
        self.assertEqual(summary["duplicate_payloads"],1)
        self.assertEqual(summary["unique_rank"][0]["exact_curves"],1)
    def test_external_layout(self):
        raw=bytearray(578);raw[:9]=bytes.fromhex("493000ff00ff010003")
        raw[9:15]=bytes([0,0,128,128,255,255])
        import struct
        struct.pack_into(">257H",raw,64,*[round(i*32767/256) for i in range(257)])
        result=n.layout_evidence(bytes(raw))
        self.assertTrue(result["primary_increasing"])
        self.assertFalse(result["shifted_increasing"])
        self.assertTrue(result["shifted_equals_primary_without_first_plus_next_slot"])
        self.assertTrue(result["exact_curve"])
        data=n.serialize(n.parse(fixture())+[(2,bytes(raw))])
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)/"src";root.mkdir()
            (root/"curve.NP3").write_bytes(data)
            n.audit_external(root,Path(tmp)/"out",1)
            import json
            audit=json.loads((Path(tmp)/"out"/"external-audit.json").read_text())
            self.assertEqual(audit["exact_curves"],1)
    def test_curve_mode_transitions(self):
        # Match observed final record ordering; synthetic fixture has extra unknown tag.
        data=n.serialize([(t,v) for t,v in n.parse(fixture()) if t!=0x123456])
        values={k:0 for k in n.CURVE_EXCLUSIVE}
        points=[[0,0],[128,120],[255,255]]
        added=n.curve_mode(data,points=points,experimental=True)
        self.assertEqual(n.inspect(added)["curve"]["points"],points)
        self.assertEqual(n.curve_mode(added,restore=values,experimental=True),data)
        with self.assertRaises(ValueError):
            n.curve_mode(added,restore={},experimental=True)
        with self.assertRaises(ValueError):
            n.curve_mode(data,points=points)
        self.assertEqual(n.verify_curve_mode(data,n.inspect(data)),"add_remove_verified")
        self.assertEqual(n.verify_curve_mode(added,n.inspect(added)),"remove_verified")
    def test_xmp_curve_import_optin(self):
        from xml.etree import ElementTree as ET
        data=n.serialize([(t,v) for t,v in n.parse(fixture()) if t!=0x123456])
        desc=ET.Element(f"{{{n.RDF}}}Description")
        seq=ET.SubElement(ET.SubElement(desc,f"{{{n.CRS}}}ToneCurvePV2012"),f"{{{n.RDF}}}Seq")
        for p in ("0, 0","128, 120","255, 255"):
            ET.SubElement(seq,f"{{{n.RDF}}}li").text=p
        xml=ET.tostring(desc)
        with self.assertRaises(ValueError):
            n.apply_xmp(data,xml,strict=True)
        out,report=n.apply_xmp(data,xml,strict=True,experimental_curve=True)
        self.assertTrue(report["applied_curve_experimental"])
        self.assertEqual(n.inspect(out)["curve"]["points"],[[0,0],[128,120],[255,255]])
        seq[1].text="128, 150"
        out2,report=n.apply_xmp(out,ET.tostring(desc),strict=True,experimental_curve=True)
        self.assertEqual(n.inspect(out2)["curve"]["points"][1],[128,150])
        desc.set(f"{{{n.CRS}}}Contrast2012","10")
        with self.assertRaises(ValueError):
            n.apply_xmp(data,ET.tostring(desc),strict=True,experimental_curve=True)
    def test_classic_partial_export(self):
        records=[(0x100,b"0310"),(0x200,b"Mono".ljust(20,b"\0")),(0x300,b"\x06\x4d"),(0x800,b"\x84\x04")]
        info=n.inspect(n.serialize(records))
        xml,report=n.classic_export(info)
        self.assertEqual(report["status"],"partial")
        self.assertIn(b'Contrast2012="33"',xml)
        self.assertIn(b'ConvertToGrayscale="True"',xml)
        self.assertNotIn(b"CameraProfile",xml)
        info=n.inspect(n.serialize([(0x100,b"0310"),(0x300,b"\x08\x0f")]))
        xml,report=n.classic_export(info)
        self.assertIsNone(xml)
        self.assertIn("unknown_base_code",report["losses"])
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

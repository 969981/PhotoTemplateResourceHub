import json, pathlib, unittest
ROOT=pathlib.Path(__file__).resolve().parents[1]
class ParameterDictionary(unittest.TestCase):
    def test_dictionary(self):
        from collections import Counter
        rows=json.loads((ROOT/"taxonomy/photography-parameters.json").read_text(encoding="utf-8"))["entries"]
        self.assertEqual(Counter(r["format"] for r in rows), {"XMP":80,"Nikon":45,"Recipe":23})
        self.assertEqual(len({(r["format"],r["key"]) for r in rows}),len(rows))
        for r in rows:
            self.assertTrue(all(r[k] for k in ("name_zh","name_en","group","concept","unit","status")))
            if r["min"] is not None:
                self.assertLessEqual(r["min"],r["max"])
        import re
        advanced=(ROOT/"crates/xmp-core/src/advanced.rs").read_text()
        expected=set(re.findall(r'\("([A-Za-z0-9]+)",-?\d+\.,-?\d+\.\)',advanced))
        self.assertTrue(expected <= {r["key"] for r in rows if r["format"]=="XMP"})

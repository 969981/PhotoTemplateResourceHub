import unittest
import numpy as np
from lut_convert import cube_text, parse_export, fingerprint, sample, table_from_planes
class Conversion(unittest.TestCase):
    def test_roundtrip(self):
        t=np.array([[r,g,b] for b in (0.,1.) for g in (0.,1.) for r in (0.,1.)])
        a=parse_export(cube_text(t,2),2)
        np.testing.assert_array_equal(a,t)
        np.testing.assert_allclose(sample(a,2,[[.1,.3,.8]]),[[.1,.3,.8]])
        self.assertEqual(fingerprint(a,2),fingerprint(t,2))
        self.assertNotEqual(fingerprint(a,2),fingerprint(a[::-1],2))
    def test_planar(self):
        a=np.arange(24,dtype="<u2")
        t=table_from_planes(a.tobytes(),2,8)
        np.testing.assert_allclose(t[0],[0,8/255,16/255])
        np.testing.assert_allclose(t[-1],[7/255,15/255,23/255])
if __name__=="__main__":unittest.main()

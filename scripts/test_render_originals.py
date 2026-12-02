import io,unittest
import numpy as np
from PIL import Image
from render_originals import blend,rgb_image
class Rendering(unittest.TestCase):
    def test_blend(self):
        a=np.array([[[0.,.2,1.]]]);b=np.array([[[1.,.4,0.]]])
        np.testing.assert_array_equal(blend(a,b,0),[[[0,51,255]]])
        np.testing.assert_array_equal(blend(a,b,1),[[[255,102,0]]])
        np.testing.assert_array_equal(blend(a,b,.5),[[[128,77,128]]])
        with self.assertRaises(ValueError):blend(a,b,2)
    def test_sample_image(self):
        f=io.BytesIO();Image.new("RGB",(512,256),(20,40,60)).save(f,"PNG")
        p,policy=rgb_image(f.getvalue())
        self.assertEqual(p.shape,(128,256,3));self.assertEqual(policy,"untagged_assumed_sRGB")
if __name__=="__main__":unittest.main()

//! Experimental display-referred multi-scale local contrast. Not Nikon's algorithm.
use image::{DynamicImage,ImageBuffer,Rgb,Rgba};
#[derive(Clone,Copy,Debug,Default)]
pub struct Spatial{pub sharpening:f32,pub mid_range:f32,pub clarity:f32}
impl Spatial{
 pub fn validate(self)->Result<(),String>{
  if !(-3. ..=9.).contains(&self.sharpening)||!(-5. ..=5.).contains(&self.mid_range)||!(-5. ..=5.).contains(&self.clarity){return Err("invalid spatial parameters".into());}Ok(())
 }
 pub fn neutral(self)->bool{self.sharpening==0.&&self.mid_range==0.&&self.clarity==0.}
}
/// Radius scales relative to image short edge, independently for preview and export.
pub fn radii(w:u32,h:u32)->[usize;3]{
 let scale=(w.min(h)as f32/1000.).max(0.1);
 [1.,4.,16.].map(|r|(r*scale).round().clamp(1.,128.)as usize)
}
/// Separable running-sum box filter, edge extension, O(pixels) per scale.
fn pass(src:&[f32],dst:&mut[f32],w:usize,h:usize,r:usize,vertical:bool){
 let (lines,len,stride,line_stride)=if vertical{(w,h,w,1)}else{(h,w,1,w)};
 for line in 0..lines{
  let start=line*line_stride;let at=|i:isize|src[start+i.clamp(0,len as isize-1)as usize*stride];
  let rr=r as isize;let mut sum:f64=(-rr..=rr).map(|k|f64::from(at(k))).sum();
  let denom=(2*r+1)as f64;
  for i in 0..len{dst[start+i*stride]=(sum/denom)as f32;sum+=f64::from(at(i as isize+rr+1))-f64::from(at(i as isize-rr));}
 }
}
fn details(y:&[f32],w:usize,h:usize,p:Spatial,strength:f32)->Vec<f32>{
 let mut result=vec![0.;y.len()];let mut tmp=vec![0.;y.len()];let mut blur=vec![0.;y.len()];
 let rs=radii(w as u32,h as u32);
 // Explicit heuristic gains, not calibrated camera parameters.
 for (r,gain) in rs.into_iter().zip([p.sharpening*0.12,p.mid_range*0.10,p.clarity*0.08]){
  if gain==0.{continue}
  pass(y,&mut tmp,w,h,r,false);pass(&tmp,&mut blur,w,h,r,true);
  for i in 0..y.len(){result[i]+=(y[i]-blur[i])*gain*strength;}
 }
 result
}
/// Preserve RGB/RGBA integer depth and alpha. Reject nonopaque alpha rather
/// than bleeding hidden RGB into surrounding pixels. Zero strength is exact.
pub fn apply(image:DynamicImage,p:Spatial,strength:f32)->Result<DynamicImage,String>{
 p.validate()?;if !(0. ..=1.).contains(&strength){return Err("invalid spatial strength".into());}
 if strength==0.||p.neutral(){return Ok(image)}
 let (w,h)=(image.width(),image.height());let count=u64::from(w)*u64::from(h);
 if count==0||count>60_000_000{return Err("spatial processing requires 1–60 million pixels".into());}
 macro_rules! process{
  ($im:expr,$channels:expr,$max:expr,$pixel:ty,$variant:ident)=>{
   {let mut raw=$im.into_raw();let max=$max as f32;
    if $channels==4&&raw.chunks_exact($channels).any(|p|p[3] as f32!=max){return Err("spatial filter requires opaque alpha".into());}
    let y:Vec<f32>=raw.chunks_exact($channels).map(|p|(0.2126*p[0]as f32+0.7152*p[1]as f32+0.0722*p[2]as f32)/max).collect();
    let delta=details(&y,w as usize,h as usize,p,strength);
    for (pixel,d) in raw.chunks_exact_mut($channels).zip(delta){for c in 0..3{pixel[c]=((pixel[c]as f32/max+d).clamp(0.,1.)*max).round()as _;}}
    let out:ImageBuffer<$pixel,_>=ImageBuffer::from_raw(w,h,raw).ok_or("invalid spatial image")?;
    Ok(DynamicImage::$variant(out))
   }
  }
 }
 match image{
  DynamicImage::ImageRgb8(im)=>process!(im,3,255,Rgb<u8>,ImageRgb8),
  DynamicImage::ImageRgba8(im)=>process!(im,4,255,Rgba<u8>,ImageRgba8),
  DynamicImage::ImageRgb16(im)=>process!(im,3,65535,Rgb<u16>,ImageRgb16),
  DynamicImage::ImageRgba16(im)=>process!(im,4,65535,Rgba<u16>,ImageRgba16),
  _=>Err("spatial filter requires RGB/RGBA integer image".into())
 }
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn uniform_and_zero(){
  let im=DynamicImage::ImageRgb16(ImageBuffer::from_pixel(13,11,Rgb([12000,22000,32000])));
  let p=Spatial{sharpening:9.,mid_range:5.,clarity:5.};assert_eq!(apply(im.clone(),p,1.).unwrap().as_rgb16(),im.as_rgb16());
  assert_eq!(apply(im.clone(),p,0.).unwrap().as_rgb16(),im.as_rgb16());
 }
 #[test]fn signed_edge_and_alpha(){
  let im=DynamicImage::ImageRgba16(ImageBuffer::from_fn(32,16,|x,_|{let v=if x<16{22000}else{42000};Rgba([v,v,v,65535])}));
  let a=apply(im.clone(),Spatial{clarity:5.,..Spatial::default()},1.).unwrap();let b=apply(im.clone(),Spatial{clarity:-5.,..Spatial::default()},1.).unwrap();
  assert!(a.as_rgba16().unwrap().get_pixel(15,8)[0]<22000);assert!(b.as_rgba16().unwrap().get_pixel(15,8)[0]>22000);
  assert!(a.as_rgba16().unwrap().pixels().all(|p|p[3]==65535));
  let transparent=DynamicImage::ImageRgba8(ImageBuffer::from_pixel(2,2,Rgba([20,50,90,128])));
  assert!(apply(transparent,Spatial{clarity:1.,..Spatial::default()},1.).is_err());
  assert!(apply(im,Spatial{clarity:f32::NAN,..Spatial::default()},1.).is_err());
 }
 #[test]fn separable_reference(){
  let a=[0.,0.5,1.];let mut b=[0.;3];pass(&a,&mut b,3,1,1,false);
  assert!((b[0]-1./6.).abs()<1e-6);assert!((b[1]-0.5).abs()<1e-6);assert!((b[2]-5./6.).abs()<1e-6);
 }
}

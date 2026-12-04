//! Sampling evidence in display RGB; not a proof of functional or perceptual identity.
use super::Lut;
pub const VERSION:&str="display-rgb-dual-grid9-offset8-q4096-v1";
pub const GRID_POINTS:usize=9*9*9+8*8*8;
pub const CHANNELS:usize=GRID_POINTS*3*2;
pub const QUANTIZATION:f64=4096.;
#[derive(Debug)]
pub struct Signature{pub values:Vec<f32>}
#[derive(Debug,Clone,Copy)]
pub struct Distance{pub max_abs:f64,pub rmse:f64}
impl Signature{
 pub fn new(lut:&Lut)->Result<Self,String>{
  let mut values=Vec::with_capacity(CHANNELS);
  for mode in [false,true]{
   for offset in [false,true]{
    let n=if offset{8}else{9};
    for b in 0..n{for g in 0..n{for r in 0..n{
     let coordinate=|x:usize|(x as f32+if offset{0.5}else{0.})/8.;
     let p=[coordinate(r),coordinate(g),coordinate(b)];
     let v=if mode{lut.sample_tetrahedral(p)?}else{lut.sample(p)?};
     if v.iter().any(|x|!x.is_finite()||x.abs()>16.){return Err("unsupported sampled range".into());}
     values.extend(v);
    }}}
   }
  }
  Ok(Self{values})
 }
 pub fn quantized_bytes(&self)->Result<Vec<u8>,String>{
  if self.values.len()!=CHANNELS{return Err("invalid signature length".into());}
  let mut out=Vec::with_capacity(CHANNELS*4);
  for &v in &self.values{
   if !v.is_finite()||v.abs()>16.{return Err("invalid signature value".into());}
   out.extend_from_slice(&((v as f64*QUANTIZATION).round() as i32).to_le_bytes());
  }Ok(out)
 }
 pub fn compare(&self,other:&Self)->Result<Distance,String>{
  if self.values.len()!=CHANNELS||other.values.len()!=CHANNELS{return Err("invalid signature length".into());}
  let mut max_abs=0f64;let mut sum=0f64;
  for (&a,&b) in self.values.iter().zip(&other.values){
   if !a.is_finite()||!b.is_finite(){return Err("nonfinite signature".into());}
   let d=(a as f64-b as f64).abs();max_abs=max_abs.max(d);sum+=d*d;
  }
  Ok(Distance{max_abs,rmse:(sum/CHANNELS as f64).sqrt()})
 }
}
#[cfg(test)]mod tests{
 use super::*;
 fn affine(n:usize,shift:f32)->Lut{
  Lut::new(n,[0.;3],[1.;3],(0..n*n*n).map(|i|[i%n,(i/n)%n,i/(n*n)].map(|x|x as f32/(n-1)as f32+shift)).collect()).unwrap()
 }
 #[test]fn cross_resolution_and_hald(){
  let a=Signature::new(&affine(2,0.)).unwrap();
  let b=Signature::new(&affine(17,0.)).unwrap();
  let hald=Lut::from_hald(8,8,affine(4,0.).samples().to_vec()).unwrap();
  let c=Signature::new(&hald).unwrap();
  assert_eq!(a.values.len(),CHANNELS);
  assert_eq!(a.quantized_bytes().unwrap(),b.quantized_bytes().unwrap());
  assert_eq!(a.quantized_bytes().unwrap(),c.quantized_bytes().unwrap());
  assert!(a.compare(&c).unwrap().max_abs<1e-6);
 }
 #[test]fn domain_and_out_of_range_not_clipped(){
  let a=Signature::new(&affine(2,0.)).unwrap();
  let shifted=Signature::new(&affine(2,0.01)).unwrap();
  let d=a.compare(&shifted).unwrap();assert!((d.max_abs-0.01).abs()<1e-6);assert!((d.rmse-0.01).abs()<1e-6);
  let b=Lut::new(2,[0.;3],[2.;3],affine(2,0.).samples().to_vec()).unwrap();
  assert!(a.compare(&Signature::new(&b).unwrap()).unwrap().max_abs>=0.5);
  assert!(Signature::new(&affine(2,20.)).is_err());
 }
}

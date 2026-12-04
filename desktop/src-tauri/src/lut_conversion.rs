//! Hald is a numeric RGB lattice, not a photograph. No ICC transformation.
use crate::{Result,err,catalog};
use lut_core::{Lut,resample::{self,Method}};
use serde::Serialize;
use std::io::Cursor;
#[derive(Debug,Serialize)]
pub struct Audit{pub source_grid:usize,pub target_grid:usize,pub domain_min:[f32;3],pub domain_max:[f32;3],pub format:String,pub channels:usize,pub trilinear_max_abs:f64,pub trilinear_rmse:f64,pub tetrahedral_max_abs:f64,pub tetrahedral_rmse:f64}
pub fn convert(source:&Lut,target:&str,n:usize)->Result<(Vec<u8>,Audit)>{
 let (data,decoded)=match target{
  "cube"=>{let lut=resample::resample(source,n,Method::Trilinear)?;let data=resample::cube(&lut)?;let decoded=Lut::parse_cube(std::str::from_utf8(&data).map_err(err)?)?;(data,decoded)},
  "png"|"tiff"=>{
   if !(2..=8).contains(&n){return Err("Hald level outside 2..8".into());}
   if source.domain()!=([0.;3],[1.;3])||source.samples().iter().flatten().any(|v|!(0. ..=1.).contains(v)){return Err("Hald cannot encode non-unit domain or out-of-range samples".into());}
   let lut=resample::resample(source,n*n,Method::Trilinear)?;
   let side=n.pow(3)as u32;
   let pixels=lut.samples().iter().flat_map(|p|p.iter().map(|v|(v.clamp(0.,1.)*65535.).round()as u16)).collect::<Vec<_>>();
   let im=image::DynamicImage::ImageRgb16(image::ImageBuffer::from_raw(side,side,pixels).ok_or("invalid Hald buffer")?);
   let fmt=if target=="png"{image::ImageFormat::Png}else{image::ImageFormat::Tiff};
   let mut out=Cursor::new(Vec::new());im.write_to(&mut out,fmt).map_err(err)?;
   let data=out.into_inner();let decoded=catalog::parse_local(&data,"roundtrip","hald")?.lut;(data,decoded)
  },
  _=>return Err("unsupported LUT target".into())
 };
 let t=resample::compare(source,&decoded,Method::Trilinear)?;let q=resample::compare(source,&decoded,Method::Tetrahedral)?;let(min,max)=source.domain();
 Ok((data,Audit{source_grid:source.size(),target_grid:decoded.size(),domain_min:min,domain_max:max,format:target.into(),channels:t.channels,trilinear_max_abs:t.max_abs,trilinear_rmse:t.rmse,tetrahedral_max_abs:q.max_abs,tetrahedral_rmse:q.rmse}))
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn sixteen_bit_hald_and_cube(){
  let l=Lut::new(2,[0.;3],[1.;3],(0..8).map(|i|[(i%2)as f32,((i/2)%2)as f32,((i/4)%2)as f32]).collect()).unwrap();
  for target in ["png","tiff"]{let(data,a)=convert(&l,target,4).unwrap();assert_eq!(a.target_grid,16);assert_eq!(a.channels,27027);assert!(a.trilinear_max_abs<0.00002);let decoded=catalog::parse_local(&data,"hald","hald").unwrap();let(_,a)=convert(&decoded.lut,"cube",33).unwrap();assert!(a.trilinear_max_abs<0.00002);}
  let ext=Lut::new(2,[-1.;3],[1.;3],vec![[1.2;3];8]).unwrap();assert!(convert(&ext,"png",4).is_err());let(_,a)=convert(&ext,"cube",17).unwrap();assert_eq!(a.domain_min,[-1.;3]);assert!(a.trilinear_max_abs<1e-6);
 }
}

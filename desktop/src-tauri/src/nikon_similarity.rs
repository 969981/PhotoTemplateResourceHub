//! A reproducible approximate display-RGB distance, not Nikon visual equivalence.
use crate::{Result,nikon_preview};
use serde_json::Value;
pub const VERSION:&str="nikon-rgb-probes-v1";
// 5x5x5 uniform RGB probes plus 17 grayscale probes. Compare like-for-like.
pub const DIM:usize=426;
pub fn vector(name:&str,bytes:&[u8])->Result<Vec<f32>>{
 let(cube,_)=nikon_preview::prepare_size(name,bytes,17)?;
 let lut=crate::catalog::parse_local(&cube,name,"cube")?.lut;
 let mut result=Vec::with_capacity(DIM);
 for b in 0..5{for g in 0..5{for r in 0..5{
  result.extend(lut.sample_tetrahedral([r as f32/4.,g as f32/4.,b as f32/4.])?);
 }}}
 for i in 0..17{result.extend(lut.sample_tetrahedral([i as f32/16.;3])?);}
 Ok(result)
}
pub fn valid(v:&[f32])->bool{v.len()==DIM&&v.iter().all(|x|x.is_finite()&&(0. ..=1.).contains(x))}
pub fn distance(a:&[f32],b:&[f32])->Result<f64>{
 if !valid(a)||!valid(b){return Err("invalid feature vector".into());}
 Ok((a.iter().zip(b).map(|(a,b)|(f64::from(*a)-f64::from(*b)).powi(2)).sum::<f64>()/DIM as f64).sqrt())
}
pub fn thumbnail(name:&str,bytes:&[u8])->Result<(String,Value)>{
 // Fixed synthetic 144x96 RGB swatch card, not a user photo.
 let swatches=[[220,70,55],[230,160,85],[232,215,75],[85,175,100],[70,180,190],[65,105,220],[155,85,190],[205,85,155],[238,202,175],[160,108,78],[60,90,115],[180,200,215]];
 let img=image::RgbaImage::from_fn(144,96,|x,y|{
  let v=if y<64{swatches[(y/32*6+x/24)as usize]}else{let t=(x*255/143)as u8;[t,t,t]};
  image::Rgba([v[0],v[1],v[2],255])
 });
 let im=image::DynamicImage::ImageRgba8(img);
 let s=crate::Session{full:im.clone(),preview:im,icc:vec![],name:"synthetic-rgb-card".into(),source:"synthetic sRGB".into(),identity:"nikon-swatch-v1".into()};
 let r=nikon_preview::render(&s,name,bytes,1.)?;
 Ok((r["image"]["url"].as_str().ok_or("missing thumbnail")?.to_string(),r["report"].clone()))
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn metric(){let a=vec![0.;DIM];let b=vec![1.;DIM];assert_eq!(distance(&a,&a).unwrap(),0.);assert_eq!(distance(&a,&b).unwrap(),1.);assert_eq!(distance(&a,&b),distance(&b,&a));assert!(distance(&a,&[0.]).is_err());}
}

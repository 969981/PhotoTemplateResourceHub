//! Linked original and display-referred edit. Does not recover clipped colors in the edit.
use super::{native_archive::NativeArchive,table_color::{bake_srgb,GamutAudit}};
use recipe_core::inverse_fit::{fit_v2,persistence::{VerifiedFit,EditableFit,source_fingerprint}};
use sha2::{Digest,Sha256};
const MAGIC:&[u8;8]=b"PTRASST1";
const MAX_NATIVE:usize=500_076;
const MAX_FIT:usize=72+16+65536+12*65usize.pow(3);
const HEADER:usize=28;
const BAKE_VERSION:u32=1;
#[derive(Clone,Debug)]
pub struct LinkedAsset{
 pub native:NativeArchive,pub fit:VerifiedFit,pub strength:f64,pub bake_grid:usize,
}
impl LinkedAsset{
 pub fn from_native(native:NativeArchive,bake_grid:usize,residual_grid:usize)->Result<Self,String>{
  let (source,_)=bake_srgb(&native.lut,&native.metadata,bake_grid)?;
  let f=fit_v2(&source,residual_grid)?;
  let fit=VerifiedFit{source_sha256:source_fingerprint(&source),editable:EditableFit{parameters:f.parameters,residual:f.residual}};
  Ok(Self{native,fit,strength:1.,bake_grid})
 }
 /// Verifies derivation from canonical baked source, not originality of edited parameters.
 pub fn validate(&self)->Result<GamutAudit,String>{
  if !self.strength.is_finite()||!(0. ..=1.).contains(&self.strength){return Err("invalid asset strength".into());}
  self.native.encode()?;self.fit.editable.validate()?;
  let (source,audit)=bake_srgb(&self.native.lut,&self.native.metadata,self.bake_grid)?;
  if !self.fit.matches_source(&source){return Err("linked fit source fingerprint mismatch".into());}Ok(audit)
 }
 pub fn encode(&self)->Result<Vec<u8>,String>{
  self.validate()?;
  let a=self.native.encode()?;let f=self.fit.encode()?;
  let mut out=Vec::with_capacity(HEADER+a.len()+f.len()+32);
  out.extend_from_slice(MAGIC);out.extend_from_slice(&BAKE_VERSION.to_le_bytes());
  out.extend_from_slice(&(self.bake_grid as u32).to_le_bytes());
  out.extend_from_slice(&self.strength.to_le_bytes());
  out.extend_from_slice(&(a.len()as u32).to_le_bytes());
  out.extend_from_slice(&a);out.extend_from_slice(&f);
  let checksum=Sha256::digest(&out);out.extend_from_slice(&checksum);Ok(out)
 }
 pub fn decode(bytes:&[u8])->Result<Self,String>{
  if bytes.len()<HEADER+76+88+32||bytes.len()>HEADER+MAX_NATIVE+MAX_FIT+32||&bytes[..8]!=MAGIC{return Err("invalid PTRASST1 header".into());}
  let u=|i:usize|u32::from_le_bytes(bytes[i..i+4].try_into().unwrap());
  if u(8)!=BAKE_VERSION{return Err("unsupported source conversion version".into());}
  let n=u(12)as usize;let strength=f64::from_le_bytes(bytes[16..24].try_into().unwrap());
  let len=u(24)as usize;let end=bytes.len()-32;
  if !(76..=MAX_NATIVE).contains(&len)||HEADER+len>=end||end-HEADER-len>MAX_FIT{return Err("invalid linked asset lengths".into());}
  if Sha256::digest(&bytes[..end])[..]!=bytes[end..]{return Err("linked asset checksum mismatch".into());}
  let asset=Self{native:NativeArchive::decode(&bytes[HEADER..HEADER+len])?,fit:VerifiedFit::decode(&bytes[HEADER+len..end])?,strength,bake_grid:n};
  asset.validate()?;Ok(asset)
 }
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn linked_edit_strength_original_and_reject_mismatch(){
  let p=recipe_core::catalog().unwrap().recipes[0].parameters.clone();
  let lut=p.generate(17).unwrap();
  let xml=super::super::rgb_table::profile(&lut,"linked",&"a".repeat(32)).unwrap();
  let native=NativeArchive::from_xmp(xml.as_bytes()).unwrap();
  let (source,_)=bake_srgb(&native.lut,&native.metadata,17).unwrap();
  let fit=VerifiedFit::from_source(&source,p,17).unwrap();
  let mut a=LinkedAsset{native,fit,strength:0.42,bake_grid:17};
  a.fit.editable.parameters.exposure=0.15;
  let bytes=a.encode().unwrap();let b=LinkedAsset::decode(&bytes).unwrap();
  assert_eq!(b.native.source_bytes(),xml.as_bytes());assert_eq!(b.strength,0.42);
  assert_eq!(b.fit.editable.residual,a.fit.editable.residual);
  for x in [[0.2,0.3,0.4],[0.8,0.5,0.1]]{let y=a.fit.editable.apply(x,a.strength).unwrap();let z=b.fit.editable.apply(x,b.strength).unwrap();assert!((0..3).all(|i|(y[i]-z[i]).abs()<1e-12));}
  for i in [0,12,24,28,bytes.len()-1]{let mut c=bytes.clone();c[i]^=1;assert!(LinkedAsset::decode(&c).is_err());}
  assert!(LinkedAsset::decode(&bytes[..bytes.len()-1]).is_err());
  a.fit.source_sha256=[0;32];assert!(a.encode().is_err());
 }
}

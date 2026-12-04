//! Lossless original XMP archive; not a wide-gamut parametric editor.
use super::rgb_table::{extract_native,TableMetadata,profile_native};
use sha2::{Sha256,Digest};
use lut_core::Lut;
const MAGIC:&[u8;8]=b"PTRRGB01";
const MAX:usize=500_000;
#[derive(Clone,Debug)]
pub struct NativeArchive{source:Vec<u8>,pub source_sha256:[u8;32],pub metadata:TableMetadata,pub lut:Lut}
impl NativeArchive{
 pub fn from_xmp(bytes:&[u8])->Result<Self,String>{
  if bytes.len()>MAX{return Err("native profile exceeds archive limit".into());}
  let xml=std::str::from_utf8(bytes).map_err(|e|e.to_string())?;
  let (lut,metadata)=extract_native(xml)?;
  Ok(Self{source:bytes.to_vec(),source_sha256:Sha256::digest(bytes).into(),metadata,lut})
 }
 pub fn source_bytes(&self)->&[u8]{&self.source}
 pub fn encode(&self)->Result<Vec<u8>,String>{
  // Verify public fields were not edited independently of the immutable source.
  let original=Self::from_xmp(&self.source)?;
  if original.source_sha256!=self.source_sha256||original.metadata!=self.metadata||original.lut!=self.lut{return Err("native source identity changed".into());}
  let mut out=Vec::with_capacity(76+self.source.len());
  out.extend_from_slice(MAGIC);out.extend_from_slice(&(self.source.len()as u32).to_le_bytes());
  out.extend_from_slice(&self.source_sha256);out.extend_from_slice(&self.source);
  let sum=Sha256::digest(&out);out.extend_from_slice(&sum);
  Ok(out)
 }
 pub fn decode(bytes:&[u8])->Result<Self,String>{
  if bytes.len()<76||bytes.len()>76+MAX||&bytes[..8]!=MAGIC{return Err("invalid PTRRGB01 header".into());}
  let len=u32::from_le_bytes(bytes[8..12].try_into().unwrap())as usize;
  if len>MAX||bytes.len()!=76+len{return Err("invalid PTRRGB01 length".into());}
  let end=44+len;
  if Sha256::digest(&bytes[..end])[..]!=bytes[end..]{return Err("PTRRGB01 checksum mismatch".into());}
  let a=Self::from_xmp(&bytes[44..end])?;
  if a.source_sha256[..]!=bytes[12..44]{return Err("PTRRGB01 source mismatch".into());}Ok(a)
 }
 pub fn repack(&self,name:&str,uuid:&str)->Result<String,String>{
  self.encode()?;profile_native(&self.lut,&self.metadata,name,uuid)
 }
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn original_bytes_and_corruption(){
  let p=recipe_core::catalog().unwrap().recipes[0].parameters.generate(17).unwrap();
  let xml=super::super::rgb_table::profile(&p,"archive",&"a".repeat(32)).unwrap()+"\n";
  let a=NativeArchive::from_xmp(xml.as_bytes()).unwrap();let bytes=a.encode().unwrap();
  let b=NativeArchive::decode(&bytes).unwrap();
  assert_eq!(b.source_bytes(),xml.as_bytes());assert_eq!(a.source_sha256,b.source_sha256);
  assert_eq!(a.metadata,b.metadata);assert_eq!(a.lut,b.lut);
  for i in [0,12,44,bytes.len()-1]{let mut q=bytes.clone();q[i]^=1;assert!(NativeArchive::decode(&q).is_err());}
  assert!(NativeArchive::decode(&bytes[..bytes.len()-1]).is_err());
  let mut b=b;b.metadata.gamma=3;assert!(b.encode().is_err());
 }
}

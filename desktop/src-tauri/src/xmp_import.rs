//! Two-phase import: inspect a bounded immutable source snapshot, then explicitly
//! approve the known lossy conversion. Only derived CUBE and audit metadata persist.
use crate::{Result,err};
use std::{io::Read,path::Path,fmt::Write,collections::BTreeMap};
use serde::Serialize;
use sha2::{Sha256,Digest};
#[derive(Clone)]
pub struct Pending{pub name:String,pub sha256:String,pub report:xmp_core::Report}
#[derive(Serialize)]
pub struct Review<'a>{pub name:&'a str,pub sha256:&'a str,pub report:&'a xmp_core::Report,pub fields:Vec<xmp_core::editor::Field>,pub labels:BTreeMap<String,String>,pub curves:Vec<xmp_core::editor::CurveField>}
impl Pending{
 pub fn read(path:&Path)->Result<Self>{
  let mut b=Vec::new();
  std::fs::File::open(path).map_err(err)?.take(8*1024*1024+1).read_to_end(&mut b).map_err(err)?;
  let name=path.file_name().ok_or("invalid filename")?.to_string_lossy().into_owned();
  Self::from_bytes(name,&b)
 }
 pub fn from_bytes(name:String,b:&[u8])->Result<Self>{
  if b.len()>8*1024*1024{return Err("XMP exceeds 8MiB".into());}
  let report=xmp_core::inspect(std::str::from_utf8(b).map_err(err)?)?;
  Ok(Self{name,sha256:format!("{:x}",Sha256::digest(b)),report})
 }
 pub fn review(&self)->Review<'_>{Review{name:&self.name,sha256:&self.sha256,report:&self.report,fields:xmp_core::editor::fields(&self.report),labels:self.report.observed.iter().map(|k|(k.clone(),xmp_core::editor::label(k))).collect(),curves:xmp_core::editor::curve_fields(&self.report)}}
 pub fn edited(&self,changes:&BTreeMap<String,f64>)->Result<Self>{self.edited_full(changes,&Default::default())}
 pub fn edited_full(&self,changes:&BTreeMap<String,f64>,curves:&xmp_core::editor::CurveChanges)->Result<Self>{Ok(Self{name:self.name.clone(),sha256:self.sha256.clone(),report:xmp_core::editor::edited_full(&self.report,changes,curves)?})}
 pub fn cube(&self)->Result<Vec<u8>>{
  if self.report.mapped.is_empty(){return Err("没有可映射的全局 XMP 参数".into());}
  let lut=self.report.generate_lut(33)?;
  let mut text=String::from("LUT_3D_SIZE 33\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n");
  for [r,g,b] in lut.samples(){writeln!(&mut text,"{r:.6} {g:.6} {b:.6}").map_err(err)?;}
  Ok(text.into_bytes())
 }
}

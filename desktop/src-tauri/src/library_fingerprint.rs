//! Read-only comparison against one selected local LUT, paged by stable ID.
use super::{Store,Result,err,catalog};
use lut_core::fingerprint::{Signature,VERSION,GRID_POINTS,CHANNELS};
use serde::Serialize;
use sha2::{Sha256,Digest};
use rusqlite::params;
const PAGE:usize=128;
#[derive(Serialize,Debug)]
pub struct Match{pub id:String,pub name:String,pub format:String,pub size:usize,pub archived:bool,pub fingerprint:String,pub same_quantized_signature:bool,pub max_abs:f64,pub rmse:f64,pub classification:&'static str}
#[derive(Serialize,Debug)]
pub struct Skip{pub id:String,pub reason:String}
#[derive(Serialize,Debug)]
pub struct DuplicateReport{pub version:&'static str,pub input_points:usize,pub channel_values:usize,pub reference_id:String,pub reference_fingerprint:String,pub checked:usize,pub skipped:Vec<Skip>,pub matches:Vec<Match>,pub next_after:Option<String>}
pub(super) fn hash(s:&Signature)->Result<String>{let mut h=Sha256::new();h.update(VERSION.as_bytes());h.update(s.quantized_bytes()?);Ok(format!("{:x}",h.finalize()))}
impl Store{
 pub fn compare_local(&mut self,id:&str,after:&str)->Result<DuplicateReport>{
  if id.len()!=70||!id.starts_with("local:")||after.len()>70{return Err("invalid LUT comparison identity".into());}
  self.active=None;let reference=self.get(id)?;
  let sig=Signature::new(&reference.lut)?;let fingerprint=hash(&sig)?;
  let mut report=DuplicateReport{version:VERSION,input_points:GRID_POINTS,channel_values:CHANNELS,reference_id:id.into(),reference_fingerprint:fingerprint.clone(),checked:0,skipped:vec![],matches:vec![],next_after:None};
  let mut st=self.db.prepare("SELECT l.id,COALESCE(m.display_name,l.name),l.format,l.size,l.payload,COALESCE(m.archived,0) FROM local_lut l LEFT JOIN local_metadata m ON l.id=m.local_id WHERE l.id>?1 AND l.id<>?2 ORDER BY l.id LIMIT 129").map_err(err)?;
  let mut rows=st.query(params![after,id]).map_err(err)?;
  let mut last=String::new();
  while let Some(row)=rows.next().map_err(err)?{
   if report.checked==PAGE{report.next_after=Some(last);break;}
   let candidate:String=row.get(0).map_err(err)?;last=candidate.clone();report.checked+=1;
   let outcome=(||->Result<Option<Match>>{
    let name:String=row.get(1).map_err(err)?;let format:String=row.get(2).map_err(err)?;let size:usize=row.get(3).map_err(err)?;let payload:Vec<u8>=row.get(4).map_err(err)?;let archived:bool=row.get(5).map_err(err)?;
    let local=catalog::parse_local(&payload,&name,&format)?;
    if local.info.id!=candidate||local.info.size!=size{return Err("LUT identity mismatch".into());}
    let sample=Signature::new(&local.lut)?;let d=sig.compare(&sample)?;
    let classification=if d.max_abs<=0.00002{"sample_near_identical"}else if d.max_abs<=0.008&&d.rmse<=0.002{"sample_similar"}else{return Ok(None)};
    let fp=hash(&sample)?;
    Ok(Some(Match{id:candidate.clone(),name,format,size,archived,same_quantized_signature:fp==fingerprint,fingerprint:fp,max_abs:d.max_abs,rmse:d.rmse,classification}))
   })();
   match outcome{Ok(Some(m))=>report.matches.push(m),Ok(None)=>{},Err(reason)=>report.skipped.push(Skip{id:candidate,reason})}
  }
  report.matches.sort_by(|a,b|a.rmse.total_cmp(&b.rmse).then_with(||a.id.cmp(&b.id)));
  Ok(report)
 }
}
#[cfg(test)]mod tests{
 use super::*;use std::{collections::BTreeMap,path::Path};
 #[test]fn compare_is_read_only_and_cross_format(){
  let mut store=Store::open(Path::new(":memory:")).unwrap();
  let neutral=crate::recipe_editor::Draft::new("neutral").unwrap();
  let id=store.save_authored(&neutral,&BTreeMap::new(),"identity").unwrap().id;
  // A native Hald16 file is a separate byte identity, but equivalent within quantization.
  let mut img=image::RgbImage::new(8,8);
  for (i,p) in img.pixels_mut().enumerate(){*p=image::Rgb([(i%4)as u8*85,((i/4)%4)as u8*85,(i/16)as u8*85]);}
  let mut cursor=std::io::Cursor::new(Vec::new());image::DynamicImage::ImageRgb8(img).write_to(&mut cursor,image::ImageFormat::Png).unwrap();
  let data=cursor.into_inner();let h=catalog::parse_local(&data,"identity hald","hald").unwrap();
  store.db.execute("INSERT INTO local_lut VALUES(?1,'identity hald','hald',?2,?3)",params![h.info.id,h.info.size,data]).unwrap();
  let different=store.save_authored(&neutral,&BTreeMap::from([("exposure".into(),0.8)]),"different").unwrap();
  let r=store.compare_local(&id,"").unwrap();assert_eq!(r.checked,2);assert_eq!(r.matches.len(),1);assert_eq!(r.matches[0].id,h.info.id);assert_eq!(r.matches[0].classification,"sample_near_identical");
  assert_ne!(r.matches[0].id,different.id);assert_eq!(store.list().unwrap().len(),3);
  assert!(store.compare_local("bad","").is_err());
 }
}

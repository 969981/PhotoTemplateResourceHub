//! Bounded user-selected folder scan. Snapshots bytes before review; no directory
//! paths sent to the WebView. Each accepted source is saved atomically by Store.
use crate::{Result,err,template_adapter::Adapter,local_store::Store};
use serde::Serialize;
use sha2::{Digest,Sha256};
use std::{path::{Path,PathBuf},io::Read};
const LIMIT:usize=500;
const MAX_BYTES:usize=2_000_000;
#[derive(Clone)]
pub struct Batch{items:Vec<Adapter>,pub summary:Summary}
#[derive(Clone,Serialize)]
pub struct Item{pub name:String,pub sha256:Option<String>,pub format:Option<String>,pub status:String,pub losses:Vec<String>}
#[derive(Clone,Serialize)]
pub struct Summary{pub token:String,pub candidates:usize,pub accepted:usize,pub rejected:usize,pub items:Vec<Item>}
#[derive(Serialize)]
pub struct ExportEntry{pub source_name:String,pub source_sha256:String,pub source_format:String,pub target:String,pub file:Option<String>,pub sha256:Option<String>,pub bytes:usize,pub status:String,pub lut_audit:Option<crate::lut_conversion::Audit>}
#[derive(Serialize)]
pub struct ExportSummary{pub schema_version:u32,pub batch_token:String,pub directory:String,pub grid_size:usize,pub requested_formats:Vec<String>,pub written:usize,pub skipped:usize,pub failed:usize,pub bytes:usize,pub entries:Vec<ExportEntry>,pub scan_rejections:Vec<Item>}
#[derive(Serialize)]
pub struct Saved{pub saved:usize,pub failed:usize,pub unique_luts:usize,pub failures:Vec<Item>}
fn paths(root:&Path,mixed:bool)->Result<Vec<PathBuf>>{
 let mut stack=vec![root.to_path_buf()];let mut out=Vec::new();let mut visited=0usize;
 while let Some(dir)=stack.pop(){for entry in std::fs::read_dir(dir).map_err(err)?{
  let e=entry.map_err(err)?;visited+=1;if visited>20_000{return Err("folder exceeds 20000 entries".into());}
  let t=e.file_type().map_err(err)?;let p=e.path();if t.is_symlink(){continue;}
  if t.is_dir(){if e.file_name()!=".git"{stack.push(p);}continue;}if !t.is_file(){continue;}
  let ext=p.extension().and_then(|v|v.to_str()).unwrap_or("").to_ascii_lowercase();
  if matches!(ext.as_str(),"np3"|"ncp")||(mixed&&matches!(ext.as_str(),"xmp"|"json"|"cube"|"png"|"tiff"|"tif"))||(ext.is_empty()&&{
   let mut h=[0u8;4];std::fs::File::open(&p).and_then(|mut f|f.read_exact(&mut h)).is_ok()&&&h==b"NCP\0"
  }){out.push(p);if out.len()>LIMIT{return Err("more than 500 template candidates; split folder".into());}}
 }}out.sort();Ok(out)
}
impl Batch{
 pub fn scan(root:&Path)->Result<Self>{
  Self::scan_mixed(root,false)
 }
 pub fn scan_mixed(root:&Path,mixed:bool)->Result<Self>{
  let paths=paths(root,mixed)?;let mut items=Vec::new();let mut audit=Vec::new();let mut hash=Sha256::new();let mut bytes_total=0usize;let mut lut_memory=0usize;
  for p in paths{
   let name=p.strip_prefix(root).unwrap_or(&p).to_string_lossy().into_owned();
   let result=(||->Result<Adapter>{
    let ext=p.extension().and_then(|v|v.to_str()).unwrap_or("").to_ascii_lowercase();
    let max=match ext.as_str(){"xmp"=>8*1024*1024,"json"=>256*1024,"cube"|"png"|"tiff"|"tif"=>32*1024*1024,_=>MAX_BYTES};
    let remaining=(32usize*1024*1024).saturating_sub(bytes_total);
    if remaining==0{return Err("batch byte budget exhausted".into());}
    let cap=max.min(remaining);
    let mut bytes=Vec::new();std::fs::File::open(&p).map_err(err)?.take(cap as u64+1).read_to_end(&mut bytes).map_err(err)?;
    bytes_total=bytes_total.saturating_add(bytes.len());
    if bytes.len()>cap{return Err("source exceeds file or remaining batch byte budget".into());}
    let a=Adapter::from_bytes(name.clone(),&ext,&bytes)?;
    if serde_json::to_vec(&a.review()).map_err(err)?.len()>250*1024{return Err("source report exceeds batch report limit".into());}
    if let Some(n)=a.detail["source_grid"].as_u64(){let cost=(n as usize).pow(3)*12;if lut_memory.saturating_add(cost)>128*1024*1024{return Err("decoded LUT memory budget exceeded".into());}lut_memory+=cost;}
    Ok(a)
   })();
   match result{
    Ok(a)=>{audit.push(Item{name,sha256:Some(a.source_sha256.clone()),format:Some(a.source_format.clone()),status:"ready".into(),losses:a.losses.clone()});items.push(a);}
    Err(reason)=>audit.push(Item{name,sha256:None,format:None,status:reason,losses:vec![]})
   }
  }
  hash.update(serde_json::to_vec(&audit).map_err(err)?);
  let summary=Summary{token:format!("{:x}",hash.finalize()),candidates:audit.len(),accepted:items.len(),rejected:audit.len()-items.len(),items:audit};
  Ok(Self{items,summary})
 }
 /// Export only a reviewed snapshot into a newly created directory. File names
 /// are generated, not taken from untrusted input paths. No overwrite.
 pub fn export(&self,root:&Path,token:&str,confirmed:bool,formats:&[String],size:usize,hald_level:usize)->Result<ExportSummary>{
  if !confirmed||token!=self.summary.token{return Err("batch review confirmation mismatch".into());}
  if self.items.is_empty()||formats.is_empty()||formats.len()>6||!matches!(size,17|33|65)||!(2..=8).contains(&hald_level){return Err("invalid batch export request".into());}
  let set:std::collections::BTreeSet<_>=formats.iter().map(String::as_str).collect();
  if set.len()!=formats.len()||set.iter().any(|f|!matches!(*f,"native"|"xmp"|"cube"|"json"|"png"|"tiff")){return Err("unsupported or duplicate export format".into());}
  let directory=format!("photo-template-{}-{}", &token[..12],size);
  let dir=root.join(&directory);std::fs::create_dir(&dir).map_err(err)?;
  let mut result=ExportSummary{schema_version:1,batch_token:token.into(),directory,grid_size:size,requested_formats:formats.to_vec(),written:0,skipped:0,failed:0,bytes:0,entries:vec![],scan_rejections:self.summary.items.iter().filter(|i|i.status!="ready").cloned().collect()};
  for(i,a)in self.items.iter().enumerate(){for kind in formats{
   let target=if kind=="native"{match a.source_format.as_str(){"NP3"=>"np3","NCP"=>"ncp",_=>"native"}}else{kind.as_str()};
   let mut entry=ExportEntry{source_name:a.name.clone(),source_sha256:a.source_sha256.clone(),source_format:a.source_format.clone(),target:target.into(),file:None,sha256:None,bytes:0,status:String::new(),lut_audit:None};
   if target=="native"||(target=="xmp"&&!a.review().can_export_xmp){
    entry.status="unsupported target for source".into();result.skipped+=1;
   }else{
    let attempt=(||->Result<()>{
     if result.bytes>=512*1024*1024{return Err("512 MiB output budget exhausted".into());}
     let data=if matches!(target,"png"|"tiff")||(target=="cube"&&matches!(a.source_format.as_str(),"CUBE"|"Hald")){
      let (bytes,audit)=a.convert_lut(target,if target=="cube"{size}else{hald_level})?;entry.lut_audit=Some(audit);bytes
     }else{a.export_bytes(target,size)?};
     if result.bytes.saturating_add(data.len())>512*1024*1024{return Err("512 MiB output budget exceeded".into());}
     let file=format!("{:04}-{}.{}",i+1,&a.source_sha256[..12],target);
     crate::recipe_editor::write_new(&dir.join(&file),&data)?;
     entry.sha256=Some(format!("{:x}",Sha256::digest(&data)));entry.bytes=data.len();entry.file=Some(file);Ok(())
    })();
    match attempt{Ok(())=>{entry.status="written".into();result.written+=1;result.bytes+=entry.bytes;},Err(reason)=>{entry.status=reason;result.failed+=1;}}
   }
   result.entries.push(entry);
  }}
  // If the final manifest cannot be written, retain already completed outputs and
  // report the error; never delete a user-selected directory.
  let manifest=serde_json::to_vec_pretty(&result).map_err(err)?;
  crate::recipe_editor::write_new(&dir.join("manifest.json"),&manifest).map_err(|e|format!("output directory {} created; manifest write failed: {e}",result.directory))?;
  Ok(result)
 }
 pub fn save(&self,store:&mut Store,token:&str,confirmed:bool)->Result<Saved>{
  if !confirmed||self.summary.token!=token{return Err("batch review confirmation mismatch".into());}
  let mut ids=std::collections::BTreeSet::new();let mut saved=0;let mut failures=vec![];
  for a in &self.items{match store.import_adapter(a){Ok(l)=>{saved+=1;ids.insert(l.id);},Err(reason)=>failures.push(Item{name:a.name.clone(),sha256:Some(a.source_sha256.clone()),format:Some(a.source_format.clone()),status:reason,losses:vec![]})}}
  Ok(Saved{saved,failed:failures.len(),unique_luts:ids.len(),failures})
 }
}
#[cfg(test)]mod tests{
 use super::*;use nikon_core::{Container,Record};
 #[test]fn mixed_scan_and_unsupported_targets(){
  let dir=std::env::temp_dir().join(format!("ptr-mixed-batch-{}",std::process::id()));std::fs::create_dir_all(&dir).unwrap();
  let xml=br#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:c="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:Description c:Exposure2012="0.4"/></rdf:RDF>"#;
  std::fs::write(dir.join("a.xmp"),xml).unwrap();std::fs::write(dir.join("invalid.json"),b"{}").unwrap();
  assert_eq!(Batch::scan(&dir).unwrap().summary.candidates,0);
  let b=Batch::scan_mixed(&dir,true).unwrap();assert_eq!((b.summary.accepted,b.summary.rejected),(1,1));
  let r=b.export(&dir,&b.summary.token,true,&["native".into(),"xmp".into(),"cube".into(),"json".into()],17,4).unwrap();
  assert_eq!((r.written,r.skipped,r.failed),(2,2,0));assert_eq!(r.scan_rejections.len(),1);std::fs::remove_dir_all(dir).unwrap();
 }
 #[test]fn batch_snapshot_and_partial_rejection(){
  let dir=std::env::temp_dir().join(format!("ptr-nikon-batch-{}",std::process::id()));std::fs::create_dir_all(&dir).unwrap();
  let bytes=Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1e00,payload:vec![128,1]}]}.serialize().unwrap();
  std::fs::write(dir.join("a.np3"),&bytes).unwrap();std::fs::write(dir.join("alias"),&bytes).unwrap();std::fs::write(dir.join("bad.ncp"),b"bad").unwrap();
  let batch=Batch::scan(&dir).unwrap();assert_eq!((batch.summary.candidates,batch.summary.accepted,batch.summary.rejected),(3,2,1));
  std::fs::remove_file(dir.join("a.np3")).unwrap();
  let mut store=Store::open(Path::new(":memory:")).unwrap();assert!(batch.save(&mut store,"bad",true).is_err());
  assert!(batch.save(&mut store,&batch.summary.token,false).is_err());
  let r=batch.save(&mut store,&batch.summary.token,true).unwrap();assert_eq!((r.saved,r.failed,r.unique_luts),(2,0,1));
  let id=store.list().unwrap()[0].id.clone();assert_eq!(store.adapter_reports(&id).unwrap().len(),2);
  let dest=dir.join("exports");std::fs::create_dir(&dest).unwrap();
  let kinds=vec!["native".into(),"cube".into(),"xmp".into(),"json".into()];
  assert!(batch.export(&dest,"bad",true,&kinds,17,4).is_err());
  let report=batch.export(&dest,&batch.summary.token,true,&kinds,17,4).unwrap();
  assert_eq!((report.written,report.skipped,report.failed),(8,0,0));
  let out=dest.join(&report.directory);assert!(out.join("manifest.json").is_file());
  for e in &report.entries{let data=std::fs::read(out.join(e.file.as_ref().unwrap())).unwrap();assert_eq!(e.sha256.as_deref(),Some(format!("{:x}",Sha256::digest(&data)).as_str()));if e.target=="np3"{assert_eq!(data,bytes);}}
  assert!(batch.export(&dest,&batch.summary.token,true,&kinds,17,4).is_err());
  assert_eq!(std::fs::read(dir.join("alias")).unwrap(),bytes);
  std::fs::remove_dir_all(dir).unwrap();
 }
}

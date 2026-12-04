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
pub struct Saved{pub saved:usize,pub failed:usize,pub unique_luts:usize,pub failures:Vec<Item>}
fn paths(root:&Path)->Result<Vec<PathBuf>>{
 let mut stack=vec![root.to_path_buf()];let mut out=Vec::new();let mut visited=0usize;
 while let Some(dir)=stack.pop(){for entry in std::fs::read_dir(dir).map_err(err)?{
  let e=entry.map_err(err)?;visited+=1;if visited>20_000{return Err("folder exceeds 20000 entries".into());}
  let t=e.file_type().map_err(err)?;let p=e.path();if t.is_symlink(){continue;}
  if t.is_dir(){if e.file_name()!=".git"{stack.push(p);}continue;}if !t.is_file(){continue;}
  let ext=p.extension().and_then(|v|v.to_str()).unwrap_or("").to_ascii_lowercase();
  if matches!(ext.as_str(),"np3"|"ncp")||(ext.is_empty()&&{
   let mut h=[0u8;4];std::fs::File::open(&p).and_then(|mut f|f.read_exact(&mut h)).is_ok()&&&h==b"NCP\0"
  }){out.push(p);if out.len()>LIMIT{return Err("more than 500 Nikon candidates; split folder".into());}}
 }}out.sort();Ok(out)
}
impl Batch{
 pub fn scan(root:&Path)->Result<Self>{
  let paths=paths(root)?;let mut items=Vec::new();let mut audit=Vec::new();let mut hash=Sha256::new();let mut bytes_total=0usize;
  for p in paths{
   let name=p.strip_prefix(root).unwrap_or(&p).to_string_lossy().into_owned();
   let result=(||->Result<Adapter>{
    let mut bytes=Vec::new();std::fs::File::open(&p).map_err(err)?.take(MAX_BYTES as u64+1).read_to_end(&mut bytes).map_err(err)?;
    if bytes.len()>MAX_BYTES{return Err("preset exceeds 2 MB".into());}
    bytes_total+=bytes.len();if bytes_total>32*1024*1024{return Err("batch byte budget exceeded".into());}
    let ext=p.extension().and_then(|v|v.to_str()).unwrap_or("").to_ascii_lowercase();
    let a=Adapter::from_bytes(name.clone(),&ext,&bytes)?;
    if serde_json::to_vec(&a.review()).map_err(err)?.len()>250*1024{return Err("source report exceeds batch report limit".into());}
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
 pub fn save(&self,store:&mut Store,token:&str,confirmed:bool)->Result<Saved>{
  if !confirmed||self.summary.token!=token{return Err("batch review confirmation mismatch".into());}
  let mut ids=std::collections::BTreeSet::new();let mut saved=0;let mut failures=vec![];
  for a in &self.items{match store.import_adapter(a){Ok(l)=>{saved+=1;ids.insert(l.id);},Err(reason)=>failures.push(Item{name:a.name.clone(),sha256:Some(a.source_sha256.clone()),format:Some(a.source_format.clone()),status:reason,losses:vec![]})}}
  Ok(Saved{saved,failed:failures.len(),unique_luts:ids.len(),failures})
 }
}
#[cfg(test)]mod tests{
 use super::*;use nikon_core::{Container,Record};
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
  std::fs::remove_dir_all(dir).unwrap();
 }
}

//! Merge a V0.31+ backup without replacing or executing its schema.
use super::{Store,LocalMetadata,Result,err,catalog};
use rusqlite::{Connection,OpenFlags,params,params_from_iter,types::Value};
use serde::Serialize;
use sha2::{Sha256,Digest};
use std::{path::Path,collections::BTreeSet};
const MAX_FILE:u64=2*1024*1024*1024;
const MAX_ROWS:usize=100_000;
const MAX_REPORT:usize=256*1024;
const TABLES:[&str;6]=["local_lut","local_metadata","xmp_origin","xmp_edit_origin","authored_recipe","authored_lineage"];
#[derive(Debug,Default,Serialize)]
pub struct MergeReport{pub new_templates:usize,pub reused_templates:usize,pub new_metadata:usize,pub retained_metadata:usize,pub new_provenance:usize,pub reused_provenance:usize,pub new_favorites:usize,pub retained_favorites:usize}
fn sha(s:&str)->bool{s.len()==64&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}
fn local_id(s:&str)->bool{s.strip_prefix("local:").is_some_and(sha)}
fn bounded(s:&str,n:usize)->bool{!s.is_empty()&&s.len()<=n&&!s.chars().any(char::is_control)}
fn check_source(db:&Connection)->Result<()>{
 // Only ordinary tables; reject views, virtual/shadow tables and extra application tables.
 let mut stmt=db.prepare("PRAGMA table_list").map_err(err)?;
 let mut rows=stmt.query([]).map_err(err)?;let mut found=BTreeSet::new();
 while let Some(r)=rows.next().map_err(err)?{
  let schema:String=r.get(0).map_err(err)?;let name:String=r.get(1).map_err(err)?;let kind:String=r.get(2).map_err(err)?;
  if schema!="main"||name=="sqlite_schema"{continue;}
  if (name=="lut_fingerprint"||name=="local_favorite"||name=="adapter_origin")&&kind=="table"{continue;}
  if kind!="table"||!TABLES.contains(&name.as_str()){return Err(format!("unsupported backup table: {name}"));}
  found.insert(name);
 }
 if found.len()!=TABLES.len(){return Err("backup schema incomplete; requires V0.31+".into());}
 drop(rows);drop(stmt);
 let check:String=db.query_row("PRAGMA integrity_check",[],|r|r.get(0)).map_err(err)?;
 if check!="ok"{return Err("backup integrity check failed".into());}
 if db.prepare("PRAGMA foreign_key_check").map_err(err)?.exists([]).map_err(err)?{return Err("backup foreign key check failed".into());}
 Ok(())
}
fn strval(v:&Value)->Result<&str>{if let Value::Text(s)=v{Ok(s)}else{Err("invalid provenance text type".into())}}
fn validate_provenance(table:&str,v:&[Value])->Result<()>{
 let id=strval(&v[0])?;if !local_id(id){return Err("invalid provenance LUT id".into());}
 if table=="authored_lineage"{
  if !sha(strval(&v[1])?)||!bounded(strval(&v[2])?,320)||!local_id(strval(&v[3])?)||!sha(strval(&v[4])?)||!bounded(strval(&v[5])?,320){return Err("invalid lineage record".into());}
  return Ok(());
 }
 if !sha(strval(&v[1])?){return Err("invalid provenance fingerprint".into());}
 let text=strval(v.last().ok_or("missing report")?)?;
 if text.len()>MAX_REPORT{return Err("provenance report too large".into());}
 let j:serde_json::Value=serde_json::from_str(text).map_err(err)?;
 if table=="adapter_origin"{
  if !sha(strval(&v[3])?)||format!("{:x}",Sha256::digest(text.as_bytes()))!=strval(&v[3])?||j["local_id"].as_str()!=Some(id)||j["grid_size"]!=33||j["review"]["source_sha256"].as_str()!=Some(strval(&v[1])?)||j["review"]["version"].as_str()!=Some(strval(&v[2])?){return Err("adapter provenance identity mismatch".into());}
 }else if table=="authored_recipe"{
  if j["local_id"].as_str()!=Some(id)||j["recipe_sha256"].as_str()!=Some(strval(&v[1])?)||j["name"].as_str()!=Some(strval(&v[2])?){return Err("authored provenance identity mismatch".into());}
 }else{
  let alg=strval(&v[2])?;
  if !bounded(alg,128)||j["sha256"].as_str()!=Some(strval(&v[1])?)||j["report"]["algorithm"].as_str()!=Some(alg){return Err("XMP provenance identity mismatch".into());}
  if table=="xmp_edit_origin"&&(!sha(strval(&v[3])?)||j["edit_sha256"].as_str()!=Some(strval(&v[3])?)){return Err("XMP edit identity mismatch".into());}
 }
 Ok(())
}
impl Store{
 pub fn merge_backup(&mut self,path:&Path)->Result<MergeReport>{
  if std::fs::metadata(path).map_err(err)?.len()>MAX_FILE{return Err("backup exceeds 2GiB".into());}
  let src=Connection::open_with_flags(path,OpenFlags::SQLITE_OPEN_READ_ONLY|OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(err)?;
  src.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON; BEGIN;").map_err(err)?;
  check_source(&src)?;
  // The source read transaction pins the snapshot; the destination transaction is all-or-nothing.
  let tx=self.db.transaction().map_err(err)?;let mut report=MergeReport::default();
  {
   let mut stmt=src.prepare("SELECT id,name,format,size,length(payload),payload FROM local_lut ORDER BY id").map_err(err)?;
   let mut rows=stmt.query([]).map_err(err)?;let mut count=0;
   while let Some(r)=rows.next().map_err(err)?{
    count+=1;if count>MAX_ROWS{return Err("too many templates".into());}
    let id:String=r.get(0).map_err(err)?;let name:String=r.get(1).map_err(err)?;let format:String=r.get(2).map_err(err)?;let size:usize=r.get(3).map_err(err)?;let len:usize=r.get(4).map_err(err)?;
    if !local_id(&id)||!bounded(&name,4096)||len>32*1024*1024{return Err("invalid backup LUT header".into());}
    let payload:Vec<u8>=r.get(5).map_err(err)?;let l=catalog::parse_local(&payload,&name,&format)?;
    if l.info.id!=id||l.info.size!=size{return Err("backup LUT identity mismatch".into());}
    let inserted=tx.execute("INSERT INTO local_lut(id,name,format,size,payload) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(id) DO NOTHING",params![id,name,format,size,payload]).map_err(err)?;
    if inserted==1{report.new_templates+=1;}else{
     let same:bool=tx.query_row("SELECT format=?2 AND size=?3 AND payload=?4 FROM local_lut WHERE id=?1",params![id,format,size,payload],|r|r.get(0)).map_err(err)?;
     if !same{return Err("existing LUT identity conflict".into());}report.reused_templates+=1;
    }
   }
  }
  {
   let mut st=src.prepare("SELECT local_id,display_name,category,length(tags_json),tags_json,archived FROM local_metadata ORDER BY local_id").map_err(err)?;
   let mut rows=st.query([]).map_err(err)?;let mut count=0;
   while let Some(r)=rows.next().map_err(err)?{
    count+=1;if count>MAX_ROWS{return Err("too many metadata records".into());}
    let id:String=r.get(0).map_err(err)?;let len:usize=r.get(3).map_err(err)?;let archived:i64=r.get(5).map_err(err)?;
    if !local_id(&id)||len>8192||!(0..=1).contains(&archived){return Err("invalid backup metadata".into());}
    let raw:String=r.get(4).map_err(err)?;
    let m=Store::normalize_metadata(LocalMetadata{name:r.get(1).map_err(err)?,category:r.get(2).map_err(err)?,tags:serde_json::from_str(&raw).map_err(err)?,archived:archived==1})?;
    let n=tx.execute("INSERT INTO local_metadata(local_id,display_name,category,tags_json,archived) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(local_id) DO NOTHING",params![id,m.name,m.category,serde_json::to_string(&m.tags).map_err(err)?,m.archived]).map_err(err)?;
    if n==1{report.new_metadata+=1}else{report.retained_metadata+=1}
   }
  }
  // Optional V0.36 table; existing explicit favorite preference wins.
  let has_favorites:bool=src.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='local_favorite')",[],|r|r.get(0)).map_err(err)?;
  if has_favorites{
   let mut st=src.prepare("SELECT local_id,favorite FROM local_favorite ORDER BY local_id").map_err(err)?;
   let mut rows=st.query([]).map_err(err)?;let mut count=0;
   while let Some(r)=rows.next().map_err(err)?{
    count+=1;if count>MAX_ROWS{return Err("too many favorites".into());}
    let id:String=r.get(0).map_err(err)?;let favorite:i64=r.get(1).map_err(err)?;
    if !local_id(&id)||!(0..=1).contains(&favorite){return Err("invalid favorite record".into());}
    let n=tx.execute("INSERT INTO local_favorite VALUES(?1,?2) ON CONFLICT(local_id) DO NOTHING",params![id,favorite]).map_err(err)?;
    if n==1{report.new_favorites+=1}else{report.retained_favorites+=1}
   }
  }
  // Fixed allowlisted columns, no SQL read from the backup. Verify exact duplicate
  // provenance rather than silently discarding conflicting reports.
  for (table,cols,keys,n) in [
   ("xmp_origin","local_id,source_sha256,algorithm,source_name,report_json",3,5),
   ("xmp_edit_origin","local_id,source_sha256,algorithm,edit_sha256,report_json",4,5),
   ("authored_recipe","local_id,recipe_sha256,name,report_json",3,4),
   ("authored_lineage","local_id,recipe_sha256,name,parent_local_id,parent_recipe_sha256,parent_name",6,6),
   ("adapter_origin","local_id,source_sha256,algorithm,report_sha256,report_json",4,5),
  ]{
   if table=="adapter_origin"&&!src.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='adapter_origin')",[],|r|r.get::<_,bool>(0)).map_err(err)?{continue;}
   let columns:Vec<_>=cols.split(',').collect();
   let marks=(1..=n).map(|i|format!("?{i}")).collect::<Vec<_>>().join(",");
   let where_keys=columns[..keys].iter().enumerate().map(|(i,c)|format!("{c}=?{}",i+1)).collect::<Vec<_>>().join(" AND ");
   let select=format!("SELECT {cols} FROM {table} ORDER BY {}",columns[..keys].join(","));
   let insert=format!("INSERT INTO {table}({cols}) VALUES({marks}) ON CONFLICT DO NOTHING");
   let lookup=format!("SELECT {cols} FROM {table} WHERE {where_keys}");
   let mut st=src.prepare(&select).map_err(err)?;let mut rows=st.query([]).map_err(err)?;let mut count=0;
   while let Some(row)=rows.next().map_err(err)?{
    count+=1;if count>MAX_ROWS{return Err("too many provenance records".into());}
    let mut v=Vec::with_capacity(n);
    for i in 0..n{let raw=row.get_ref(i).map_err(err)?;match raw{rusqlite::types::ValueRef::Text(b) if b.len()<=MAX_REPORT=>{},_=>return Err("invalid or oversized provenance value".into())};v.push(row.get::<_,Value>(i).map_err(err)?);}
    validate_provenance(table,&v)?;
    if table=="authored_lineage"{
     for offset in [0,3]{if !tx.prepare("SELECT 1 FROM authored_recipe WHERE local_id=?1 AND recipe_sha256=?2 AND name=?3").map_err(err)?.exists(params_from_iter(v[offset..offset+3].iter())).map_err(err)?{return Err("lineage references missing authored recipe".into());}}
    }
    let added=tx.execute(&insert,params_from_iter(v.iter())).map_err(err)?;
    if added==1{report.new_provenance+=1;}else{
     let old=tx.query_row(&lookup,params_from_iter(v[..keys].iter()),|r|(0..n).map(|i|r.get::<_,Value>(i)).collect::<rusqlite::Result<Vec<_>>>()).map_err(err)?;
     // V0.28/0.29/0.30 can serialize equivalent authored rows with optional
     // extra report fields; fail closed instead of silently changing provenance.
     if old!=v{return Err(format!("conflicting provenance in {table}"));}
     report.reused_provenance+=1;
    }
   }
  }
  if tx.prepare("PRAGMA foreign_key_check").map_err(err)?.exists([]).map_err(err)?{return Err("merged foreign key check failed".into());}
  tx.commit().map_err(err)?;self.active=None;Ok(report)
 }
}
#[cfg(test)]mod tests{
 use super::*;use std::collections::BTreeMap;
 #[test]fn merge_preserves_current_metadata_and_rolls_back(){
  let dir=std::env::temp_dir().join(format!("ptr-merge-{}",std::process::id()));std::fs::create_dir_all(&dir).unwrap();let path=dir.join("source.sqlite");let _=std::fs::remove_file(&path);
  let mut src=Store::open(Path::new(":memory:")).unwrap();let mut dst=Store::open(Path::new(":memory:")).unwrap();let d=crate::recipe_editor::Draft::new("neutral").unwrap();
  let a=src.save_authored(&d,&BTreeMap::new(),"original").unwrap();let b=src.save_authored(&d,&BTreeMap::from([("exposure".into(),0.5)]),"new").unwrap();
  dst.save_authored(&d,&BTreeMap::new(),"original").unwrap();
  let metadata=|name:&str|LocalMetadata{name:name.into(),category:"".into(),tags:vec!["人像".into()],archived:false};
  src.set_metadata(&a.id,metadata("backup name")).unwrap();dst.set_metadata(&a.id,metadata("current name")).unwrap();
  src.set_metadata(&b.id,metadata("new name")).unwrap();
  src.batch_update(&[a.id.clone(),b.id.clone()],crate::local_store::BatchPatch{favorite:Some(true),..Default::default()}).unwrap();
  dst.batch_update(&[a.id.clone()],crate::local_store::BatchPatch{favorite:Some(false),..Default::default()}).unwrap();src.backup(&path).unwrap();
  let r=dst.merge_backup(&path).unwrap();assert_eq!((r.new_templates,r.reused_templates),(1,1));assert_eq!((r.new_metadata,r.retained_metadata),(1,1));assert_eq!((r.new_favorites,r.retained_favorites),(1,1));assert!(!dst.managed().unwrap().iter().find(|x|x.id==a.id).unwrap().favorite);assert!(dst.managed().unwrap().iter().find(|x|x.id==b.id).unwrap().favorite);
  assert_eq!(dst.managed().unwrap().iter().find(|x|x.id==a.id).unwrap().metadata.name,"current name");
  let again=dst.merge_backup(&path).unwrap();assert_eq!(again.new_templates,0);assert_eq!(again.new_provenance,0);
  let mut empty=Store::open(Path::new(":memory:")).unwrap();
  {let corrupt=Connection::open(&path).unwrap();corrupt.execute("UPDATE authored_recipe SET report_json='{}' WHERE local_id=?1",params![b.id]).unwrap();}
  assert!(empty.merge_backup(&path).is_err());assert!(empty.list().unwrap().is_empty());assert!(dst.merge_backup(&path).is_err());assert_eq!(dst.list().unwrap().len(),2);
  std::fs::remove_dir_all(dir).unwrap();
 }
}

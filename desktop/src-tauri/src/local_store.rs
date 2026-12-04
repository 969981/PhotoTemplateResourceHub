//! User-owned LUTs only, stored separately from read-only candidate metadata.
use std::{path::Path,sync::Arc,collections::BTreeMap};
use sha2::{Sha256,Digest};
use rusqlite::{Connection,params};
use serde::{Serialize,Deserialize};
use crate::{catalog::{self,Local,LocalInfo},Result,err};
#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalMetadata{pub name:String,pub category:String,pub tags:Vec<String>,pub archived:bool}
#[derive(Serialize)]
pub struct ManagedLocal{pub id:String,pub name_zh:String,pub size:usize,pub format:String,pub original_name:String,pub metadata:LocalMetadata,pub favorite:bool}
#[derive(Serialize)]
pub struct BackupReport{pub templates:usize,pub payload_bytes:u64,pub backup_bytes:u64,pub sha256:String,pub archived:usize}
pub struct Store{db:Connection,active:Option<Arc<Local>>}
#[path="library_merge.rs"]
mod library_merge;
pub use library_merge::MergeReport;
#[path="library_fingerprint.rs"]
mod library_fingerprint;
pub use library_fingerprint::DuplicateReport;
#[path="fingerprint_index.rs"]
mod fingerprint_index;
pub use fingerprint_index::{IndexPage,GroupPage};
#[path="library_batch.rs"]
mod library_batch;
pub use library_batch::{BatchPatch,BatchReport};
impl Store{
 pub fn open(path:&Path)->Result<Self>{
  let db=Connection::open(path).map_err(err)?;
  db.execute_batch("PRAGMA busy_timeout=5000; PRAGMA foreign_keys=ON;
  CREATE TABLE IF NOT EXISTS local_lut(id TEXT PRIMARY KEY,name TEXT NOT NULL,format TEXT NOT NULL CHECK(format IN ('cube','hald')),size INTEGER NOT NULL CHECK(size BETWEEN 2 AND 65),payload BLOB NOT NULL CHECK(length(payload)<=33554432));
  CREATE TABLE IF NOT EXISTS xmp_origin(local_id TEXT NOT NULL REFERENCES local_lut(id),source_sha256 TEXT NOT NULL,algorithm TEXT NOT NULL,source_name TEXT NOT NULL,report_json TEXT NOT NULL,PRIMARY KEY(local_id,source_sha256,algorithm));
  CREATE TABLE IF NOT EXISTS xmp_edit_origin(local_id TEXT NOT NULL REFERENCES local_lut(id),source_sha256 TEXT NOT NULL,algorithm TEXT NOT NULL,edit_sha256 TEXT NOT NULL,report_json TEXT NOT NULL,PRIMARY KEY(local_id,source_sha256,algorithm,edit_sha256));
  CREATE TABLE IF NOT EXISTS authored_recipe(local_id TEXT NOT NULL REFERENCES local_lut(id),recipe_sha256 TEXT NOT NULL,name TEXT NOT NULL,report_json TEXT NOT NULL,PRIMARY KEY(local_id,recipe_sha256,name));
  CREATE TABLE IF NOT EXISTS authored_lineage(local_id TEXT NOT NULL REFERENCES local_lut(id),recipe_sha256 TEXT NOT NULL,name TEXT NOT NULL,parent_local_id TEXT NOT NULL REFERENCES local_lut(id),parent_recipe_sha256 TEXT NOT NULL,parent_name TEXT NOT NULL,PRIMARY KEY(local_id,recipe_sha256,name,parent_local_id,parent_recipe_sha256,parent_name));
  CREATE TABLE IF NOT EXISTS local_metadata(local_id TEXT PRIMARY KEY REFERENCES local_lut(id),display_name TEXT NOT NULL,category TEXT NOT NULL,tags_json TEXT NOT NULL,archived INTEGER NOT NULL CHECK(archived IN (0,1)));
  CREATE TABLE IF NOT EXISTS lut_fingerprint(local_id TEXT NOT NULL REFERENCES local_lut(id),version TEXT NOT NULL,fingerprint TEXT NOT NULL,PRIMARY KEY(local_id,version));
  CREATE INDEX IF NOT EXISTS lut_fingerprint_group ON lut_fingerprint(version,fingerprint,local_id);
  CREATE TABLE IF NOT EXISTS local_favorite(local_id TEXT PRIMARY KEY REFERENCES local_lut(id),favorite INTEGER NOT NULL CHECK(favorite IN (0,1)));
  CREATE TABLE IF NOT EXISTS adapter_origin(local_id TEXT NOT NULL REFERENCES local_lut(id),source_sha256 TEXT NOT NULL,algorithm TEXT NOT NULL,report_sha256 TEXT NOT NULL,report_json TEXT NOT NULL,PRIMARY KEY(local_id,source_sha256,algorithm,report_sha256));
  ").map_err(err)?;
  Ok(Self{db,active:None})
 }
 pub fn list(&self)->Result<Vec<LocalInfo>>{
  let mut st=self.db.prepare("SELECT l.id,COALESCE(m.display_name,l.name),l.size FROM local_lut l LEFT JOIN local_metadata m ON m.local_id=l.id ORDER BY COALESCE(m.display_name,l.name),l.id").map_err(err)?;
  let rows=st.query_map([],|r|Ok(LocalInfo{id:r.get(0)?,name_zh:format!("本地 · {}",r.get::<_,String>(1)?),size:r.get(2)?})).map_err(err)?;
  rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
 }
 pub fn managed(&self)->Result<Vec<ManagedLocal>>{
  let mut st=self.db.prepare("SELECT l.id,l.name,l.size,l.format,COALESCE(m.display_name,l.name),COALESCE(m.category,''),COALESCE(m.tags_json,'[]'),COALESCE(m.archived,0),COALESCE(f.favorite,0) FROM local_lut l LEFT JOIN local_metadata m ON l.id=m.local_id LEFT JOIN local_favorite f ON l.id=f.local_id ORDER BY COALESCE(m.display_name,l.name),l.id").map_err(err)?;
  let rows=st.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,usize>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?,r.get::<_,String>(5)?,r.get::<_,String>(6)?,r.get::<_,bool>(7)?,r.get::<_,bool>(8)?))).map_err(err)?;
  let mut out=Vec::new();
  for row in rows{let (id,original_name,size,format,name,category,tags,archived,favorite)=row.map_err(err)?;let tags=serde_json::from_str(&tags).map_err(err)?;out.push(ManagedLocal{id,name_zh:format!("本地 · {name}"),size,format,original_name,metadata:LocalMetadata{name,category,tags,archived},favorite});}
  Ok(out)
 }
 fn normalize_metadata(m:LocalMetadata)->Result<LocalMetadata>{
  let name=crate::recipe_editor::validate_name(&m.name)?;
  let category=m.category.trim().to_string();
  if !category.is_empty()&&!catalog::categories()?.iter().any(|c|c.id==category){return Err("unknown category".into());}
  if m.tags.len()>16{return Err("最多16个标签".into());}
  let mut tags=Vec::<String>::new();
  for tag in m.tags{let t=tag.trim().to_string();if t.is_empty()||t.chars().count()>32||t.chars().any(char::is_control){return Err("标签须为1–32个非控制字符".into());}if !tags.iter().any(|x|x.to_lowercase()==t.to_lowercase()){tags.push(t);}}
  Ok(LocalMetadata{name,category,tags,archived:m.archived})
 }
 pub fn set_metadata(&mut self,id:&str,m:LocalMetadata)->Result<()>{
  let m=Self::normalize_metadata(m)?;
  self.db.execute("INSERT INTO local_metadata VALUES(?1,?2,?3,?4,?5) ON CONFLICT(local_id) DO UPDATE SET display_name=excluded.display_name,category=excluded.category,tags_json=excluded.tags_json,archived=excluded.archived",params![id,m.name,m.category,serde_json::to_string(&m.tags).map_err(err)?,m.archived]).map_err(err)?;
  self.active=None;Ok(())
 }
 pub fn backup(&self,path:&Path)->Result<BackupReport>{
  // Reserve the filename atomically. VACUUM INTO accepts an existing empty file.
  let file=std::fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(err)?;drop(file);
  let result=(||{
   let target=path.to_str().ok_or("backup path must be Unicode")?;
   self.db.execute("VACUUM INTO ?1",params![target]).map_err(err)?;
   let db=Connection::open_with_flags(path,rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(err)?;
   let check:String=db.query_row("PRAGMA integrity_check",[],|r|r.get(0)).map_err(err)?;
   if check!="ok"{return Err("backup integrity check failed".into());}
   if db.prepare("PRAGMA foreign_key_check").map_err(err)?.exists([]).map_err(err)?{return Err("backup foreign key check failed".into());}
   let mut st=db.prepare("SELECT id,name,format,size,payload FROM local_lut ORDER BY id").map_err(err)?;
   let mut rows=st.query([]).map_err(err)?;let mut templates=0usize;let mut payload_bytes=0u64;
   while let Some(row)=rows.next().map_err(err)?{
    let id:String=row.get(0).map_err(err)?;let name:String=row.get(1).map_err(err)?;let format:String=row.get(2).map_err(err)?;let size:usize=row.get(3).map_err(err)?;let data:Vec<u8>=row.get(4).map_err(err)?;
    let lut=catalog::parse_local(&data,&name,&format)?;if lut.info.id!=id||lut.info.size!=size{return Err("backup LUT identity mismatch".into());}
    templates+=1;payload_bytes+=data.len() as u64;
   }
   let archived:usize=db.query_row("SELECT count(*) FROM local_metadata WHERE archived=1",[],|r|r.get(0)).map_err(err)?;
   drop(rows);drop(st);drop(db);
   let mut file=std::fs::File::open(path).map_err(err)?;let backup_bytes=file.metadata().map_err(err)?.len();
   use std::io::Read;let mut hash=Sha256::new();let mut buf=[0u8;65536];loop{let n=file.read(&mut buf).map_err(err)?;if n==0{break;}hash.update(&buf[..n]);}
   Ok(BackupReport{templates,payload_bytes,backup_bytes,sha256:format!("{:x}",hash.finalize()),archived})
  })();
  if result.is_err(){let _=std::fs::remove_file(path);}result
 }
 pub fn import(&mut self,path:&Path,format:&str)->Result<LocalInfo>{
  let data=catalog::read_local(path)?;
  let name=path.file_name().ok_or("invalid filename")?.to_string_lossy().into_owned();
  let local=catalog::parse_local(&data,&name,format)?;
  let id=local.info.id.clone();
  // Validate before insertion. Duplicate bytes retain original stored name.
  self.db.execute("INSERT OR IGNORE INTO local_lut(id,name,format,size,payload) VALUES(?1,?2,?3,?4,?5)",params![id,name,format,local.info.size,data]).map_err(err)?;
  self.active=None;
  Ok(self.get(&id)?.info.clone())
 }
 pub fn import_adapter(&mut self,a:&crate::template_adapter::Adapter)->Result<LocalInfo>{
  let data=a.cube(33)?;let name=format!("{} · {}转换",a.name,a.source_format);let l=catalog::parse_local(&data,&name,"cube")?;let id=l.info.id.clone();
  let report=serde_json::to_string(&serde_json::json!({"local_id":id,"grid_size":33,"review":a.review()})).map_err(err)?;
  if report.len()>256*1024{return Err("adapter report exceeds 256KiB".into());}
  let digest=format!("{:x}",Sha256::digest(report.as_bytes()));
  let tx=self.db.transaction().map_err(err)?;
  tx.execute("INSERT OR IGNORE INTO local_lut(id,name,format,size,payload) VALUES(?1,?2,'cube',?3,?4)",params![id,name,l.info.size,data]).map_err(err)?;
  let same:bool=tx.query_row("SELECT format='cube' AND size=?2 AND payload=?3 FROM local_lut WHERE id=?1",params![id,l.info.size,data],|r|r.get(0)).map_err(err)?;
  if !same{return Err("existing LUT identity conflict".into());}
  tx.execute("INSERT OR IGNORE INTO adapter_origin VALUES(?1,?2,?3,?4,?5)",params![id,a.source_sha256,crate::template_adapter::VERSION,digest,report]).map_err(err)?;
  tx.commit().map_err(err)?;self.active=None;Ok(self.get(&id)?.info.clone())
 }
 pub fn adapter_reports(&self,id:&str)->Result<Vec<serde_json::Value>>{
  let mut st=self.db.prepare("SELECT report_json,report_sha256 FROM adapter_origin WHERE local_id=?1 ORDER BY source_sha256,algorithm,report_sha256 LIMIT 32").map_err(err)?;
  let rows=st.query_map(params![id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).map_err(err)?;
  let mut out=Vec::new();for row in rows{let (text,digest)=row.map_err(err)?;if format!("{:x}",Sha256::digest(text.as_bytes()))!=digest{return Err("adapter report hash mismatch".into());}out.push(serde_json::from_str(&text).map_err(err)?);}Ok(out)
 }
 pub fn reopen_adapter(&mut self,id:&str,index:usize,source_sha:&str)->Result<crate::template_adapter::Adapter>{
  if index>=32{return Err("invalid adapter history index".into());}
  self.active=None;self.get(id)?;
  let row=self.adapter_reports(id)?.into_iter().nth(index).ok_or("missing adapter history")?;
  if row["review"]["source_sha256"].as_str()!=Some(source_sha){return Err("adapter history selection changed".into());}
  crate::template_adapter::Adapter::reopen_history(id,&row)
 }
 pub fn import_xmp(&mut self,p:&crate::xmp_import::Pending)->Result<LocalInfo>{
  let data=p.cube()?;
  let name=format!("{} · XMP近似",p.name);
  let l=catalog::parse_local(&data,&name,"cube")?;
  let id=l.info.id.clone();
  let report=serde_json::to_string(&p.review()).map_err(err)?;
  let tx=self.db.transaction().map_err(err)?;
  tx.execute("INSERT OR IGNORE INTO local_lut(id,name,format,size,payload) VALUES(?1,?2,'cube',?3,?4)",params![id,name,l.info.size,data]).map_err(err)?;
  tx.execute("INSERT OR IGNORE INTO xmp_origin VALUES(?1,?2,?3,?4,?5)",params![id,p.sha256,p.report.algorithm,p.name,report]).map_err(err)?;
  tx.commit().map_err(err)?;
  self.active=None;Ok(self.get(&id)?.info.clone())
 }
 pub fn import_xmp_edited(&mut self,p:&crate::xmp_import::Pending,changes:&BTreeMap<String,f64>)->Result<LocalInfo>{
  self.import_xmp_edited_full(p,changes,&Default::default())
 }
 pub fn import_xmp_edited_full(&mut self,p:&crate::xmp_import::Pending,changes:&BTreeMap<String,f64>,curves:&xmp_core::editor::CurveChanges)->Result<LocalInfo>{
  if changes.is_empty()&&curves.is_empty(){
   if let Some(parent)=&p.parent{return Ok(self.get(&parent.local_id)?.info.clone());}
   return self.import_xmp(p);
  }
  let edited=p.edited_full(changes,curves)?;let data=edited.cube()?;
  let name=format!("{} · XMP自定义",p.name);let l=catalog::parse_local(&data,&name,"cube")?;let id=l.info.id.clone();
  let edit_sha256=format!("{:x}",Sha256::digest(if let Some(parent)=&p.parent{serde_json::to_vec(&(parent,changes,curves))}else if curves.is_empty(){serde_json::to_vec(changes)}else{serde_json::to_vec(&(changes,curves))}.map_err(err)?));
  let report=serde_json::to_string(&serde_json::json!({"name":p.name,"sha256":p.sha256,"report":edited.report,"fields":xmp_core::editor::fields(&edited.report),"original_report":p.report,"edits":changes,"curve_edits":curves,"parent":p.parent,"curves":xmp_core::editor::curve_fields(&edited.report),"edit_sha256":edit_sha256})).map_err(err)?;
  let tx=self.db.transaction().map_err(err)?;
  tx.execute("INSERT OR IGNORE INTO local_lut(id,name,format,size,payload) VALUES(?1,?2,'cube',?3,?4)",params![id,name,l.info.size,data]).map_err(err)?;
  tx.execute("INSERT OR IGNORE INTO xmp_edit_origin VALUES(?1,?2,?3,?4,?5)",params![id,p.sha256,p.report.algorithm,edit_sha256,report]).map_err(err)?;
  tx.commit().map_err(err)?;self.active=None;Ok(self.get(&id)?.info.clone())
 }
 pub fn save_authored(&mut self,base:&crate::recipe_editor::Draft,changes:&BTreeMap<String,f64>,name:&str)->Result<LocalInfo>{
  self.save_authored_full(base,changes,None,name)
 }
 pub fn save_authored_full(&mut self,base:&crate::recipe_editor::Draft,changes:&BTreeMap<String,f64>,shape:Option<&crate::recipe_editor::Shape>,name:&str)->Result<LocalInfo>{
  self.save_authored_child(base,changes,shape,name,None)
 }
 pub fn save_authored_child(&mut self,base:&crate::recipe_editor::Draft,changes:&BTreeMap<String,f64>,shape:Option<&crate::recipe_editor::Shape>,name:&str,parent:Option<&crate::recipe_editor::HistoryParent>)->Result<LocalInfo>{
  let name=crate::recipe_editor::validate_name(name)?;let draft=base.edited_full(changes,shape)?;let data=draft.cube()?;
  let l=catalog::parse_local(&data,&name,"cube")?;let id=l.info.id.clone();let fingerprint=draft.token()?;
  let report=serde_json::to_string(&serde_json::json!({"schema_version":"1.0","algorithm":crate::recipe_editor::ALGORITHM,"name":name,"recipe_sha256":fingerprint,"draft":draft,"base":base,"changes":changes,"shape":shape,"parent":parent,"local_id":id})).map_err(err)?;
  let tx=self.db.transaction().map_err(err)?;
  tx.execute("INSERT OR IGNORE INTO local_lut(id,name,format,size,payload) VALUES(?1,?2,'cube',?3,?4)",params![id,name,l.info.size,data]).map_err(err)?;
  tx.execute("INSERT OR IGNORE INTO authored_recipe VALUES(?1,?2,?3,?4)",params![id,fingerprint,name,report]).map_err(err)?;
  if let Some(p)=parent{if id!=p.local_id||fingerprint!=p.recipe_sha256||name!=p.name{
   tx.execute("INSERT OR IGNORE INTO authored_lineage VALUES(?1,?2,?3,?4,?5,?6)",params![id,fingerprint,name,p.local_id,p.recipe_sha256,p.name]).map_err(err)?;
  }}
  tx.commit().map_err(err)?;self.active=None;Ok(self.get(&id)?.info.clone())
 }
 pub fn authored_reports(&self,id:&str)->Result<Vec<serde_json::Value>>{
  let mut st=self.db.prepare("SELECT report_json FROM authored_recipe WHERE local_id=?1 ORDER BY recipe_sha256,name LIMIT 32").map_err(err)?;
  let rows=st.query_map(params![id],|r|r.get::<_,String>(0)).map_err(err)?;
  let mut out=Vec::new();for row in rows{out.push(serde_json::from_str(&row.map_err(err)?).map_err(err)?);}Ok(out)
 }
 pub fn reopen_authored(&mut self,id:&str,index:usize)->Result<(String,crate::recipe_editor::Draft,crate::recipe_editor::HistoryParent)>{
  if index>=32{return Err("invalid provenance index".into());}
  self.active=None;self.get(id)?;
  let row=self.authored_reports(id)?.into_iter().nth(index).ok_or("没有对应自主配方记录")?;
  crate::recipe_editor::Draft::restore_history(id,&row)
 }
 pub fn authored_parents(&self,id:&str)->Result<Vec<serde_json::Value>>{
  let mut st=self.db.prepare("SELECT recipe_sha256,name,parent_local_id,parent_recipe_sha256,parent_name FROM authored_lineage WHERE local_id=?1 ORDER BY recipe_sha256,name,parent_local_id,parent_recipe_sha256,parent_name LIMIT 128").map_err(err)?;
  let rows=st.query_map(params![id],|r|Ok(serde_json::json!({"recipe_sha256":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"parent_local_id":r.get::<_,String>(2)?,"parent_recipe_sha256":r.get::<_,String>(3)?,"parent_name":r.get::<_,String>(4)?}))).map_err(err)?;
  rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
 }
 pub fn xmp_reports(&self,id:&str)->Result<Vec<serde_json::Value>>{
  let mut st=self.db.prepare("SELECT report_json FROM (SELECT report_json,source_sha256,algorithm,'' AS edit_sha256 FROM xmp_origin WHERE local_id=?1 UNION ALL SELECT report_json,source_sha256,algorithm,edit_sha256 FROM xmp_edit_origin WHERE local_id=?1) ORDER BY source_sha256,algorithm,edit_sha256 LIMIT 32").map_err(err)?;
  let rows=st.query_map(params![id],|r|r.get::<_,String>(0)).map_err(err)?;
  let mut out=Vec::new();for r in rows{out.push(serde_json::from_str(&r.map_err(err)?).map_err(err)?);}
  Ok(out)
 }
 pub fn reopen_xmp(&mut self,id:&str,index:usize)->Result<crate::xmp_import::Pending>{
  if index>=32{return Err("invalid provenance index".into());}
  // get() validates the stored payload hash; invalidate the decoded cache first.
  self.active=None;self.get(id)?;
  let rows=self.xmp_reports(id)?;
  let row=rows.into_iter().nth(index).ok_or("没有对应的 XMP 历史记录")?;
  crate::xmp_import::Pending::from_history(id,row)
 }
 pub fn get(&mut self,id:&str)->Result<Arc<Local>>{
  if let Some(l)=&self.active{if l.info.id==id{return Ok(l.clone());}}
  let (name,format,size,data):(String,String,usize,Vec<u8>)=self.db.query_row("SELECT COALESCE(m.display_name,l.name),l.format,l.size,l.payload FROM local_lut l LEFT JOIN local_metadata m ON l.id=m.local_id WHERE l.id=?1",params![id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).map_err(err)?;
  let l=catalog::parse_local(&data,&name,&format)?;
  if l.info.id!=id||l.info.size!=size{return Err("local LUT integrity mismatch".into());}
  let l=Arc::new(l);self.active=Some(l.clone());Ok(l)
 }
}
#[cfg(test)]
mod tests{
 use super::*;use image::{ImageBuffer,Rgb};
 #[test]fn xmp_confirmation_and_persisted_report(){
  let dir=std::env::temp_dir().join(format!("ptr-xmp-{}",std::process::id()));std::fs::create_dir_all(&dir).unwrap();
  let db=dir.join("local.sqlite");let _=std::fs::remove_file(&db);
  let xml=br#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:c="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:Description c:Exposure2012="0.4" c:Temperature="6000"/></rdf:RDF>"#;
  let p=crate::xmp_import::Pending::from_bytes("test.xmp".into(),xml).unwrap();
  assert_eq!(p.report.mapped,vec!["Exposure2012"]);assert_eq!(p.report.unsupported,vec!["Temperature"]);
  let id={let mut store=Store::open(&db).unwrap();let a=store.import_xmp(&p).unwrap();assert_eq!(a.size,33);assert_eq!(store.import_xmp(&p).unwrap().id,a.id);assert_eq!(store.list().unwrap().len(),1);a.id};
  {let mut store=Store::open(&db).unwrap();let reports=store.xmp_reports(&id).unwrap();assert_eq!(reports.len(),1);assert_eq!(reports[0]["sha256"],p.sha256);assert_eq!(reports[0]["report"]["adobe_equivalence_validated"],false);let l=store.get(&id).unwrap();assert!(l.lut.sample([0.3;3]).unwrap()[0]>0.3);}
  let variant={let mut store=Store::open(&db).unwrap();let changes=BTreeMap::from([("Exposure2012".into(),1.)]);let a=store.import_xmp_edited(&p,&changes).unwrap();assert_ne!(a.id,id);assert_eq!(store.import_xmp_edited(&p,&changes).unwrap().id,a.id);assert_eq!(store.list().unwrap().len(),2);a.id};
  {let store=Store::open(&db).unwrap();let rows=store.xmp_reports(&variant).unwrap();assert_eq!(rows.len(),1);assert_eq!(rows[0]["original_report"]["parameters"]["exposure"],0.4);assert_eq!(rows[0]["report"]["parameters"]["exposure"],1.);assert_eq!(store.xmp_reports(&id).unwrap().len(),1);}
  let unsupported=br#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:c="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:Description c:Temperature="6000"/></rdf:RDF>"#;
  assert!(crate::xmp_import::Pending::from_bytes("no.xmp".into(),unsupported).unwrap().cube().is_err());
  std::fs::remove_dir_all(dir).unwrap();
 }
 #[test]fn curve_variant_persistence(){
  let mut store=Store::open(Path::new(":memory:")).unwrap();
  let p=crate::xmp_import::Pending::from_bytes("curve.xmp".into(),br#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:c="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:Description c:HueAdjustmentGreen="0"><c:ToneCurvePV2012><rdf:Seq><rdf:li>0, 0</rdf:li><rdf:li>255, 255</rdf:li></rdf:Seq></c:ToneCurvePV2012></rdf:Description></rdf:RDF>"#).unwrap();
  let original=store.import_xmp(&p).unwrap();
  let curves=xmp_core::editor::CurveChanges::from([("ToneCurvePV2012".into(),vec![[0.,0.],[128.,180.],[255.,255.]])]);
  let changes=BTreeMap::from([("HueAdjustmentGreen".into(),40.)]);
  let draft=p.edited_full(&changes,&curves).unwrap().cube().unwrap();
  let a=store.import_xmp_edited_full(&p,&changes,&curves).unwrap();assert_ne!(original.id,a.id);
  assert_eq!(a.id,format!("local:{:x}",Sha256::digest(draft)));assert_eq!(store.import_xmp_edited_full(&p,&changes,&curves).unwrap().id,a.id);
  let report=store.xmp_reports(&a.id).unwrap();assert_eq!(report[0]["curve_edits"]["ToneCurvePV2012"][1][1],180.);
  assert_eq!(store.list().unwrap().len(),2);
 }
 #[test]fn history_reopen_and_chain(){
  let mut store=Store::open(Path::new(":memory:")).unwrap();
  let p=crate::xmp_import::Pending::from_bytes("history.xmp".into(),br#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:c="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:Description c:Exposure2012="0.4" c:Vibrance="20"/></rdf:RDF>"#).unwrap();
  let root=store.import_xmp(&p).unwrap();
  let base=store.reopen_xmp(&root.id,0).unwrap();assert_ne!(base.token(),p.token());assert_eq!(base.cube().unwrap(),p.cube().unwrap());
  assert_eq!(store.import_xmp_edited_full(&base,&Default::default(),&Default::default()).unwrap().id,root.id);
  let changes=BTreeMap::from([("Exposure2012".into(),0.8)]);
  let child=store.import_xmp_edited(&base,&changes).unwrap();
  let child_base=store.reopen_xmp(&child.id,0).unwrap();assert_eq!(child_base.report.parameters["exposure"],0.8);assert_ne!(base.token(),child_base.token());
  let grand=store.import_xmp_edited(&child_base,&BTreeMap::from([("Vibrance".into(),40.)])).unwrap();
  let grand_report=store.xmp_reports(&grand.id).unwrap();
  assert_eq!(grand_report[0]["parent"]["local_id"],child.id);
  assert_eq!(grand_report[0]["report"]["parameters"]["exposure"],0.8);
  assert_eq!(grand_report[0]["report"]["advanced"]["controls"]["Vibrance"],40.);
  assert_eq!(store.list().unwrap().len(),3);
  assert!(store.reopen_xmp(&root.id,31).is_err());
  let mut wrong=store.xmp_reports(&root.id).unwrap().remove(0);wrong["report"]["algorithm"]=serde_json::json!("xmp-display-approx-v2");
  assert!(crate::xmp_import::Pending::from_history(&root.id,wrong).is_err());
  let mut wrong=store.xmp_reports(&root.id).unwrap().remove(0);wrong["report"]["parameters"]["exposure"]=serde_json::json!(1.2);
  assert!(crate::xmp_import::Pending::from_history(&root.id,wrong).is_err());
 }
 #[test]fn authored_recipe_dedup_and_provenance(){
  let mut store=Store::open(Path::new(":memory:")).unwrap();let d=crate::recipe_editor::Draft::new("neutral").unwrap();
  let changes=BTreeMap::from([("exposure".into(),0.4),("gain.2".into(),1.05)]);
  let a=store.save_authored(&d,&changes,"自定义暖色").unwrap();
  assert_eq!(a.id,format!("local:{:x}",Sha256::digest(d.edited(&changes).unwrap().cube().unwrap())));
  assert_eq!(store.save_authored(&d,&changes,"自定义暖色").unwrap().id,a.id);
  let report=store.authored_reports(&a.id).unwrap();assert_eq!(report.len(),1);assert_eq!(report[0]["draft"]["parameters"]["exposure"],0.4);assert_eq!(report[0]["base"]["parameters"]["exposure"],0.);
  assert!(store.save_authored(&d,&changes,"  ").is_err());assert_eq!(store.list().unwrap().len(),1);
 }
 #[test]fn authored_shape_save_matches_export(){
  let mut store=Store::open(Path::new(":memory:")).unwrap();let d=crate::recipe_editor::Draft::new("neutral").unwrap();
  let shape=crate::recipe_editor::Shape{hsl:vec![recipe_core::Band{center:120.,width:50.,hue:12.,saturation:-0.2,lightness:0.03}],curves:recipe_core::Curves{r:Some(vec![[0.,0.],[0.5,0.55],[1.,1.]]),..Default::default()}};
  let changes=BTreeMap::from([("exposure".into(),0.2)]);
  let result=d.edited_full(&changes,Some(&shape)).unwrap();let local=store.save_authored_full(&d,&changes,Some(&shape),"我的配方").unwrap();
  assert_eq!(local.id,format!("local:{:x}",Sha256::digest(result.cube().unwrap())));
  let portable=crate::recipe_editor::Portable::new(&result,"我的配方").unwrap();
  let recovered=crate::recipe_editor::Portable::decode(&serde_json::to_vec(&portable).unwrap()).unwrap();assert_eq!(recovered.draft.cube().unwrap(),result.cube().unwrap());
  assert_eq!(store.authored_reports(&local.id).unwrap()[0]["draft"]["parameters"]["hsl"][0]["center"],120.);
 }
 #[test]fn authored_history_verified_and_chained(){
  let mut store=Store::open(Path::new(":memory:")).unwrap();let d=crate::recipe_editor::Draft::new("neutral").unwrap();
  let a=store.save_authored(&d,&BTreeMap::from([("exposure".into(),0.4)]),"原始").unwrap();
  let (name,base,parent)=store.reopen_authored(&a.id,0).unwrap();assert_eq!(name,"原始");assert_eq!(base.parameters.exposure,0.4);
  let b=store.save_authored_child(&base,&BTreeMap::from([("exposure".into(),0.7)]),None,"派生",Some(&parent)).unwrap();
  assert_ne!(a.id,b.id);let (_,reopened,_)=store.reopen_authored(&b.id,0).unwrap();assert_eq!(reopened.parameters.exposure,0.7);
  let edges=store.authored_parents(&b.id).unwrap();assert_eq!(edges.len(),1);assert_eq!(edges[0]["parent_local_id"],a.id);
  assert_eq!(store.save_authored_child(&base,&BTreeMap::new(),None,"原始",Some(&parent)).unwrap().id,a.id);assert!(store.authored_parents(&a.id).unwrap().is_empty());
  let mut bad=store.authored_reports(&a.id).unwrap().remove(0);bad["draft"]["parameters"]["exposure"]=serde_json::json!(0.9);
  assert!(crate::recipe_editor::Draft::restore_history(&a.id,&bad).is_err());assert!(store.reopen_authored(&a.id,31).is_err());
 }
 #[test]fn managed_library_and_verified_backup(){
  let dir=std::env::temp_dir().join(format!("ptr-backup-{}",std::process::id()));std::fs::create_dir_all(&dir).unwrap();
  let backup=dir.join("backup.sqlite");let _=std::fs::remove_file(&backup);
  let mut store=Store::open(Path::new(":memory:")).unwrap();let d=crate::recipe_editor::Draft::new("neutral").unwrap();
  let a=store.save_authored(&d,&BTreeMap::new(),"原始").unwrap();
  let cat=catalog::categories().unwrap()[0].id.clone();
  store.set_metadata(&a.id,LocalMetadata{name:"新名称".into(),category:cat.clone(),tags:vec!["Portrait".into(),"portrait".into(),"人像".into()],archived:true}).unwrap();
  let rows=store.managed().unwrap();assert_eq!(rows.len(),1);assert_eq!(rows[0].metadata.tags,vec!["Portrait","人像"]);assert!(rows[0].metadata.archived);assert_eq!(rows[0].original_name,"原始");assert_eq!(store.get(&a.id).unwrap().info.name_zh,"本地 · 新名称");
  let report=store.backup(&backup).unwrap();assert_eq!(report.templates,1);assert_eq!(report.archived,1);assert!(report.payload_bytes>0);assert_eq!(report.sha256,format!("{:x}",Sha256::digest(std::fs::read(&backup).unwrap())));
  assert!(store.backup(&backup).is_err());
  {let mut restored=Store::open(&backup).unwrap();let rows=restored.managed().unwrap();assert_eq!(rows[0].metadata.category,cat);assert!(rows[0].metadata.archived);assert_eq!(restored.get(&a.id).unwrap().info.id,a.id);assert_eq!(restored.authored_reports(&a.id).unwrap().len(),1);}
  store.set_metadata(&a.id,LocalMetadata{name:"新名称".into(),category:cat,tags:vec![],archived:false}).unwrap();assert!(!store.managed().unwrap()[0].metadata.archived);
  assert!(store.set_metadata("local:bad",LocalMetadata{name:"bad".into(),category:"".into(),tags:vec![],archived:false}).is_err());
  std::fs::remove_dir_all(dir).unwrap();
 }
 #[test]fn adapter_source_and_backup_roundtrip(){
  let mut store=Store::open(Path::new(":memory:")).unwrap();
  let d=crate::recipe_editor::Draft::new("neutral").unwrap();let p=crate::recipe_editor::Portable::new(&d,"source").unwrap();
  let a=crate::template_adapter::Adapter::from_bytes("source.json".into(),"json",&serde_json::to_vec(&p).unwrap()).unwrap();
  let l=store.import_adapter(&a).unwrap();assert_eq!(l.id,format!("local:{:x}",Sha256::digest(a.cube(33).unwrap())));
  assert_eq!(store.import_adapter(&a).unwrap().id,l.id);let reports=store.adapter_reports(&l.id).unwrap();assert_eq!(reports.len(),1);assert_eq!(reports[0]["review"]["source_sha256"],a.source_sha256);
  let dir=std::env::temp_dir().join(format!("ptr-adapter-{}",std::process::id()));std::fs::create_dir_all(&dir).unwrap();let path=dir.join("backup.sqlite");let _=std::fs::remove_file(&path);
  store.backup(&path).unwrap();let mut restored=Store::open(Path::new(":memory:")).unwrap();restored.merge_backup(&path).unwrap();assert_eq!(restored.adapter_reports(&l.id).unwrap(),reports);
  std::fs::remove_dir_all(dir).unwrap();
 }
 #[test]fn persistent_dedup_hald_and_cube(){
  let d=std::env::temp_dir().join(format!("ptr-store-{}",std::process::id()));std::fs::create_dir_all(&d).unwrap();
  let db=d.join("local.sqlite");let _=std::fs::remove_file(&db);
  let cube=d.join("identity.cube");let copy=d.join("copy.cube");
  std::fs::write(&cube,"LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n").unwrap();
  std::fs::copy(&cube,&copy).unwrap();
  let hald=d.join("hald.png");let im:ImageBuffer<Rgb<u16>,Vec<u16>>=ImageBuffer::from_fn(8,8,|x,y|{let i=x+y*8;Rgb([(i%4*21845)as u16,((i/4)%4*21845)as u16,(i/16*21845)as u16])});im.save(&hald).unwrap();
  let (id,hid)={let mut s=Store::open(&db).unwrap();let a=s.import(&cube,"cube").unwrap();let b=s.import(&copy,"cube").unwrap();assert_eq!(a.id,b.id);assert_eq!(a.name_zh,b.name_zh);let h=s.import(&hald,"hald").unwrap();assert_eq!(h.size,4);assert_eq!(s.list().unwrap().len(),2);(a.id,h.id)};
  {let mut s=Store::open(&db).unwrap();assert_eq!(s.list().unwrap().len(),2);let l=s.get(&id).unwrap();assert_eq!(l.lut.size(),2);let l=s.get(&hid).unwrap();for (a,b) in l.lut.sample([0.2,0.4,0.8]).unwrap().iter().zip([0.2,0.4,0.8]){assert!((a-b).abs()<1e-6);}
   s.db.execute("UPDATE local_lut SET payload=?1 WHERE id=?2",params![b"corrupt".as_slice(),id]).unwrap();s.active=None;assert!(s.get(&id).is_err());}
  std::fs::remove_dir_all(d).unwrap();
 }
}

//! Fixed schema, read-only source, no execution of imported schema.
use super::{Library,inspect,digest,hex,name,MAX,Result,err};
use rusqlite::{Connection,OpenFlags,params};
use serde::Serialize;
use std::{path::Path,collections::BTreeSet,io::Read};
use sha2::{Digest,Sha256};
const MAX_FILE:u64=2*1024*1024*1024;
const MAX_ROWS:usize=100_000;
#[derive(Debug,Default,Serialize)]
pub struct Audit{pub assets:usize,pub aliases:usize,pub relations:usize,pub payload_bytes:u64}
#[derive(Debug,Serialize)]
pub struct Snapshot{pub audit:Audit,pub bytes:u64,pub sha256:String}
#[derive(Debug,Default,Serialize)]
pub struct Merge{pub new_assets:usize,pub reused_assets:usize,pub new_aliases:usize,pub new_relations:usize}
fn ext(kind:&str)->Result<&'static str>{match kind{
 "NP3"=>Ok("np3"),"NCP"=>Ok("ncp"),"XMP"|"PROFILE"=>Ok("xmp"),"CUBE"=>Ok("cube"),"HALD"=>Ok("hald"),
 "RECIPE"=>Ok("json"),"PTRFIT"=>Ok("ptrfit"),"PTRRGB"=>Ok("ptrrgb"),"PTRASSET"=>Ok("ptrasset"),_=>Err("unknown asset kind".into())
}}
fn open_source(path:&Path)->Result<Connection>{
 if std::fs::metadata(path).map_err(err)?.len()>MAX_FILE{return Err("asset backup exceeds 2 GiB".into());}
 let db=Connection::open_with_flags(path,OpenFlags::SQLITE_OPEN_READ_ONLY|OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(err)?;
 db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON; BEGIN;").map_err(err)?;
 let mut st=db.prepare("PRAGMA table_list").map_err(err)?;let mut rows=st.query([]).map_err(err)?;let mut tables=BTreeSet::new();
 while let Some(r)=rows.next().map_err(err)?{
  let schema:String=r.get(0).map_err(err)?;let table:String=r.get(1).map_err(err)?;let kind:String=r.get(2).map_err(err)?;
  if schema!="main"||table=="sqlite_schema"{continue;}
  if kind!="table"||!["asset","asset_alias","asset_relation"].contains(&table.as_str()){return Err(format!("unsupported asset backup table: {table}"));}
  tables.insert(table);
 }
 if tables.len()!=3{return Err("incomplete asset backup".into());}
 drop(rows);drop(st);
 let check:String=db.query_row("PRAGMA integrity_check",[],|r|r.get(0)).map_err(err)?;
 if check!="ok"||db.prepare("PRAGMA foreign_key_check").map_err(err)?.exists([]).map_err(err)?{return Err("asset backup integrity check failed".into());}
 Ok(db)
}
fn audit(db:&Connection)->Result<Audit>{
 let mut a=Audit::default();let mut expected=BTreeSet::new();let mut ids=BTreeSet::new();let mut primary=BTreeSet::new();
 let mut st=db.prepare("SELECT id,kind,name,length(metadata),length(payload),metadata,payload FROM asset ORDER BY id").map_err(err)?;
 let mut rows=st.query([]).map_err(err)?;
 while let Some(r)=rows.next().map_err(err)?{
  a.assets+=1;if a.assets>MAX_ROWS{return Err("too many assets".into());}
  let id:String=r.get(0).map_err(err)?;let kind:String=r.get(1).map_err(err)?;let n:String=r.get(2).map_err(err)?;
  name(&n)?;if !hex(&id)||!ids.insert(id.clone())||r.get::<_,usize>(3).map_err(err)?>262144||!(1..=MAX).contains(&r.get::<_,usize>(4).map_err(err)?){return Err("invalid asset header".into());}
  let b:Vec<u8>=r.get(6).map_err(err)?;a.payload_bytes+=b.len()as u64;
  let v=inspect(ext(&kind)?,&b)?;
  let meta:String=r.get(5).map_err(err)?;let canonical=serde_json::to_string(&v.meta).map_err(err)?;
  if digest(&b)!=id||v.kind!=kind||canonical!=meta{return Err("asset identity or metadata mismatch".into());}
  primary.insert((id.clone(),n));
  for (role,_,child) in v.children{expected.insert((id.clone(),digest(&child),role.to_string()));}
 }
 let mut aliases=BTreeSet::new();let mut st=db.prepare("SELECT id,name FROM asset_alias").map_err(err)?;let mut rows=st.query([]).map_err(err)?;
 while let Some(r)=rows.next().map_err(err)?{
  a.aliases+=1;if a.aliases>MAX_ROWS{return Err("too many aliases".into());}
  let id:String=r.get(0).map_err(err)?;let n:String=r.get(1).map_err(err)?;name(&n)?;
  if !ids.contains(&id)||!aliases.insert((id,n)){return Err("invalid alias identity".into());}
 }
 if !primary.is_subset(&aliases){return Err("missing primary aliases".into());}
 let mut actual=BTreeSet::new();let mut st=db.prepare("SELECT parent,child,role FROM asset_relation").map_err(err)?;let mut rows=st.query([]).map_err(err)?;
 while let Some(r)=rows.next().map_err(err)?{
  a.relations+=1;if a.relations>MAX_ROWS{return Err("too many relations".into());}
  let p:String=r.get(0).map_err(err)?;let c:String=r.get(1).map_err(err)?;let role:String=r.get(2).map_err(err)?;
  if !ids.contains(&p)||!ids.contains(&c)||!actual.insert((p,c,role)){return Err("invalid relation identity".into());}
 }
 if actual!=expected{return Err("asset relations differ from verified embedded children".into());}
 Ok(a)
}
impl Library{
 pub fn backup(&self,path:&Path)->Result<Snapshot>{
  let f=std::fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(err)?;drop(f);
  let result=(||{
   let target=path.to_str().ok_or("backup path must be Unicode")?;
   self.db.execute("VACUUM INTO ?1",params![target]).map_err(err)?;
   let src=open_source(path)?;let audit=audit(&src)?;drop(src);
   let mut f=std::fs::File::open(path).map_err(err)?;let bytes=f.metadata().map_err(err)?.len();
   let mut h=Sha256::new();let mut buf=[0u8;65536];loop{let n=f.read(&mut buf).map_err(err)?;if n==0{break;}h.update(&buf[..n]);}
   Ok(Snapshot{audit,bytes,sha256:format!("{:x}",h.finalize())})
  })();if result.is_err(){let _=std::fs::remove_file(path);}result
 }
 pub fn merge(&mut self,path:&Path)->Result<Merge>{
  let src=open_source(path)?;audit(&src)?;
  let tx=self.db.transaction().map_err(err)?;let mut m=Merge::default();
  {
   let mut st=src.prepare("SELECT id,kind,name,metadata,payload FROM asset ORDER BY id").map_err(err)?;let mut rows=st.query([]).map_err(err)?;
   while let Some(r)=rows.next().map_err(err)?{
    let id:String=r.get(0).map_err(err)?;let k:String=r.get(1).map_err(err)?;let n:String=r.get(2).map_err(err)?;let meta:String=r.get(3).map_err(err)?;let b:Vec<u8>=r.get(4).map_err(err)?;
    let added=tx.execute("INSERT INTO asset VALUES(?1,?2,?3,?4,?5) ON CONFLICT(id) DO NOTHING",params![id,k,n,meta,b]).map_err(err)?;
    if added==1{m.new_assets+=1}else{
     let same:bool=tx.query_row("SELECT kind=?2 AND payload=?3 AND metadata=?4 FROM asset WHERE id=?1",params![id,k,b,meta],|r|r.get(0)).map_err(err)?;
     if !same{return Err("destination asset conflict".into());}m.reused_assets+=1;
    }
   }
  }
  {
   let mut st=src.prepare("SELECT id,name FROM asset_alias").map_err(err)?;let mut rows=st.query([]).map_err(err)?;
   while let Some(r)=rows.next().map_err(err)?{m.new_aliases+=tx.execute("INSERT INTO asset_alias VALUES(?1,?2) ON CONFLICT DO NOTHING",params![r.get::<_,String>(0).map_err(err)?,r.get::<_,String>(1).map_err(err)?]).map_err(err)?;}
  }
  {
   let mut st=src.prepare("SELECT parent,child,role FROM asset_relation").map_err(err)?;let mut rows=st.query([]).map_err(err)?;
   while let Some(r)=rows.next().map_err(err)?{m.new_relations+=tx.execute("INSERT INTO asset_relation VALUES(?1,?2,?3) ON CONFLICT DO NOTHING",params![r.get::<_,String>(0).map_err(err)?,r.get::<_,String>(1).map_err(err)?,r.get::<_,String>(2).map_err(err)?]).map_err(err)?;}
  }
  tx.commit().map_err(err)?;Ok(m)
 }
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn embedded_relation_backup_and_tamper(){
  use xmp_core::native_archive::NativeArchive;
  let mut a=Library::open(Path::new(":memory:")).unwrap();
  let p=recipe_core::catalog().unwrap().recipes[0].parameters.generate(17).unwrap();
  let xml=xmp_core::rgb_table::profile(&p,"native",&"a".repeat(32)).unwrap();
  let native=NativeArchive::from_xmp(xml.as_bytes()).unwrap();
  let archive=native.encode().unwrap();
  let id=a.import_bytes("native.ptrrgb","ptrrgb",&archive).unwrap().id;
  assert_eq!(audit(&a.db).unwrap().relations,1);
  a.db.execute("DELETE FROM asset_relation WHERE parent=?1",params![id]).unwrap();
  assert!(audit(&a.db).is_err());
 }
 #[test]fn backup_merge_and_tamper(){
  let mut a=Library::open(Path::new(":memory:")).unwrap();
  let lut=recipe_core::catalog().unwrap().recipes[0].parameters.generate(17).unwrap();
  let b=lut_core::resample::cube(&lut).unwrap();
  let id=a.import_bytes("a.cube","cube",&b).unwrap().id;
  a.import_bytes("b.cube","cube",&b).unwrap();
  let dir=std::env::temp_dir().join(format!("ptr-asset-backup-{}",std::process::id()));
  std::fs::create_dir_all(&dir).unwrap();let path=dir.join("snapshot.sqlite");let _=std::fs::remove_file(&path);
  let report=a.backup(&path).unwrap();assert_eq!(report.audit.assets,1);assert_eq!(report.audit.aliases,2);
  assert!(a.backup(&path).is_err());
  let mut dest=Library::open(Path::new(":memory:")).unwrap();assert_eq!(dest.merge(&path).unwrap().new_assets,1);
  assert_eq!(dest.merge(&path).unwrap().reused_assets,1);assert_eq!(dest.read(&id).unwrap().2,b);
  let bad=Connection::open(&path).unwrap();bad.execute("UPDATE asset SET metadata='{}'",[]).unwrap();drop(bad);
  let mut empty=Library::open(Path::new(":memory:")).unwrap();assert!(empty.merge(&path).is_err());assert_eq!(empty.list("","","",10).unwrap().total,0);
  std::fs::remove_dir_all(dir).unwrap();
 }
}

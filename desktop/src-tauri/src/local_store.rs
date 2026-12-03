//! User-owned LUTs only, stored separately from read-only candidate metadata.
use std::{path::Path,sync::Arc};
use rusqlite::{Connection,params};
use crate::{catalog::{self,Local,LocalInfo},Result,err};
pub struct Store{db:Connection,active:Option<Arc<Local>>}
impl Store{
 pub fn open(path:&Path)->Result<Self>{
  let db=Connection::open(path).map_err(err)?;
  db.execute_batch("PRAGMA busy_timeout=5000;
  CREATE TABLE IF NOT EXISTS local_lut(id TEXT PRIMARY KEY,name TEXT NOT NULL,format TEXT NOT NULL CHECK(format IN ('cube','hald')),size INTEGER NOT NULL CHECK(size BETWEEN 2 AND 65),payload BLOB NOT NULL CHECK(length(payload)<=33554432));
  ").map_err(err)?;
  Ok(Self{db,active:None})
 }
 pub fn list(&self)->Result<Vec<LocalInfo>>{
  let mut st=self.db.prepare("SELECT id,name,size FROM local_lut ORDER BY name,id").map_err(err)?;
  let rows=st.query_map([],|r|Ok(LocalInfo{id:r.get(0)?,name_zh:format!("本地 · {}",r.get::<_,String>(1)?),size:r.get(2)?})).map_err(err)?;
  rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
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
 pub fn get(&mut self,id:&str)->Result<Arc<Local>>{
  if let Some(l)=&self.active{if l.info.id==id{return Ok(l.clone());}}
  let (name,format,size,data):(String,String,usize,Vec<u8>)=self.db.query_row("SELECT name,format,size,payload FROM local_lut WHERE id=?1",params![id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).map_err(err)?;
  let l=catalog::parse_local(&data,&name,&format)?;
  if l.info.id!=id||l.info.size!=size{return Err("local LUT integrity mismatch".into());}
  let l=Arc::new(l);self.active=Some(l.clone());Ok(l)
 }
}
#[cfg(test)]
mod tests{
 use super::*;use image::{ImageBuffer,Rgb};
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

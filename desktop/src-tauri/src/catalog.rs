//! Offline metadata index, separate from usable local LUTs.
use rusqlite::{Connection,params};
use serde::{Serialize,Deserialize};
use sha2::{Sha256,Digest};
use std::{collections::HashMap,path::Path,io::Read};
use crate::{Result,err};
#[derive(Deserialize)]
struct Snapshot{source_id:String,revision:String,entries:Vec<Entry>}
#[derive(Deserialize)]
struct Entry{source_path:String,entry_id:Option<String>,name_original:String,format_candidate:String,categories_candidate:Vec<String>,license_status:String,redistribution_allowed:bool,declared_license:Option<String>}
#[derive(Deserialize)]
struct Label{entry_id:String,name_zh:String,categories:Vec<String>}
#[derive(Serialize,Deserialize)]
pub struct Category{pub id:String,pub name_zh:String,pub name_en:String}
#[derive(Serialize)]
pub struct Candidate{pub id:String,pub source:String,pub name:String,pub name_zh:Option<String>,pub format:String,pub path:String,pub revision:String,pub declared_license:Option<String>}
#[derive(Serialize)]
pub struct Page{pub total:u32,pub items:Vec<Candidate>}
pub fn categories()->Result<Vec<Category>>{serde_json::from_str(include_str!("../../../taxonomy/categories.json")).map_err(err)}
pub fn init()->Result<Connection>{
 let mut db=Connection::open_in_memory().map_err(err)?;
 db.execute_batch("PRAGMA foreign_keys=ON;
 CREATE TABLE category(id TEXT PRIMARY KEY,name_zh TEXT NOT NULL);
 CREATE TABLE candidate(id TEXT PRIMARY KEY,source TEXT NOT NULL,name TEXT NOT NULL,name_zh TEXT,format TEXT NOT NULL,path TEXT NOT NULL,revision TEXT NOT NULL,declared_license TEXT,license_status TEXT NOT NULL CHECK(license_status='pending_review'),redistribution_allowed INTEGER NOT NULL CHECK(redistribution_allowed=0));
 CREATE TABLE link(id TEXT REFERENCES candidate(id),category TEXT REFERENCES category(id),PRIMARY KEY(id,category));
 CREATE INDEX link_category ON link(category); CREATE INDEX candidate_source ON candidate(source);").map_err(err)?;
 let tx=db.transaction().map_err(err)?;
 for c in categories()?{tx.execute("INSERT INTO category VALUES(?1,?2)",params![c.id,c.name_zh]).map_err(err)?;}
 let labels:Vec<Label>=serde_json::from_str(include_str!("../../../taxonomy/openstill-originals-labels.json")).map_err(err)?;
 let labels:HashMap<_,_>=labels.into_iter().map(|l|(l.entry_id.clone(),l)).collect();
 for text in [include_str!("../../../indexes/inventory/emulsion.json"),include_str!("../../../indexes/inventory/openstill.json"),include_str!("../../../indexes/inventory/natron.json"),include_str!("../../../indexes/inventory/t3mujin.json"),include_str!("../../../indexes/inventory/rawtherapee.json")]{
  let s:Snapshot=serde_json::from_str(text).map_err(err)?;
  for e in s.entries{
   let id=format!("{:x}",Sha256::digest(serde_json::to_vec(&(&s.source_id,&e.source_path,&e.entry_id)).map_err(err)?));
   let label=if s.source_id=="openstill"{e.entry_id.as_ref().and_then(|id|labels.get(id))}else{None};
   tx.execute("INSERT INTO candidate VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",params![id,s.source_id,e.name_original,label.map(|l|&l.name_zh),e.format_candidate,e.source_path,s.revision,e.declared_license,e.license_status,e.redistribution_allowed]).map_err(err)?;
   let mut cats=e.categories_candidate;if let Some(l)=label{cats.extend(l.categories.clone());}
   cats.sort();cats.dedup();for c in cats{tx.execute("INSERT INTO link VALUES(?1,?2)",params![id,c]).map_err(err)?;}
  }
 }
 tx.commit().map_err(err)?;
 Ok(db)
}
pub fn search(db:&Connection,q:&str,source:&str,category:&str,offset:u32)->Result<Page>{
 if q.len()>512||source.len()>64||category.len()>128||offset>100000{return Err("查询参数超限".into());}
 let filter=" FROM candidate c WHERE (?1='' OR instr(lower(c.name||' '||coalesce(c.name_zh,'')||' '||c.path),lower(?1))>0 OR EXISTS(SELECT 1 FROM link l JOIN category t ON t.id=l.category WHERE l.id=c.id AND instr(t.name_zh,?1)>0)) AND (?2='' OR c.source=?2) AND (?3='' OR EXISTS(SELECT 1 FROM link l WHERE l.id=c.id AND (l.category=?3 OR substr(l.category,1,length(?3)+1)=?3||'.')))";
 let total=db.query_row(&format!("SELECT count(*){filter}"),params![q,source,category],|r|r.get(0)).map_err(err)?;
 let mut st=db.prepare(&format!("SELECT id,source,name,name_zh,format,path,revision,declared_license{filter} ORDER BY coalesce(name_zh,name),id LIMIT 60 OFFSET ?4")).map_err(err)?;
 let rows=st.query_map(params![q,source,category,offset],|r|Ok(Candidate{id:r.get(0)?,source:r.get(1)?,name:r.get(2)?,name_zh:r.get(3)?,format:r.get(4)?,path:r.get(5)?,revision:r.get(6)?,declared_license:r.get(7)?})).map_err(err)?;
 Ok(Page{total,items:rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?})
}
#[derive(Serialize,Clone,Debug)]
pub struct LocalInfo{pub id:String,pub name_zh:String,pub size:usize}
pub struct Local{pub info:LocalInfo,pub lut:lut_core::Lut}
pub fn import_cube(path:&Path)->Result<Local>{
 let data=read_local(path)?;parse_local(&data,path.file_name().ok_or("invalid filename")?.to_string_lossy().as_ref(),"cube")
}
pub fn read_local(path:&Path)->Result<Vec<u8>>{
 let mut data=Vec::new();std::fs::File::open(path).map_err(err)?.take(32*1024*1024+1).read_to_end(&mut data).map_err(err)?;
 if data.len()>32*1024*1024{return Err("CUBE超过32MiB".into());}
 Ok(data)
}
pub fn parse_local(data:&[u8],name:&str,format:&str)->Result<Local>{
 if data.len()>32*1024*1024{return Err("LUT exceeds 32MiB".into());}
 if format=="hald"{
  use image::{ImageReader,ImageFormat};
  use std::io::Cursor;
  let reader=ImageReader::new(Cursor::new(data)).with_guessed_format().map_err(err)?;
  if !matches!(reader.format(),Some(ImageFormat::Png|ImageFormat::Tiff)){return Err("Hald must be PNG or TIFF".into());}
  let (w,h)=reader.into_dimensions().map_err(err)?;
  if !(2u32..=8).any(|l|w==h&&w==l.pow(3)){return Err("Hald geometry must be level 2..8".into());}
  let reader=ImageReader::new(Cursor::new(data)).with_guessed_format().map_err(err)?;
  let h=image_core::hald(reader.decode().map_err(err)?)?;
  let id=format!("local:{:x}",Sha256::digest(data));
  return Ok(Local{info:LocalInfo{id,name_zh:format!("本地 · {name}"),size:h.lut.size()},lut:h.lut});
 }
 if format!="cube"{return Err("unsupported LUT format".into());}
 let text=std::str::from_utf8(data).map_err(err)?;
 // Pre-check dimensions before allocating the decoded table.
 let size=text.lines().find_map(|l|{let mut t=l.trim_start_matches('\u{feff}').split_whitespace();if t.next()==Some("LUT_3D_SIZE"){t.next()?.parse::<usize>().ok()}else{None}}).ok_or("缺少3D尺寸")?;
 if !(2..=65).contains(&size){return Err("仅支持2至65阶3D CUBE".into());}
 let lut=lut_core::Lut::parse_cube(text)?;
 let id=format!("local:{:x}",Sha256::digest(&data));let name_zh=format!("本地 · {name}");
 Ok(Local{info:LocalInfo{id,name_zh,size:lut.size()},lut})
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn pinned_catalog_queries(){
  let db=init().unwrap();let all=search(&db,"","","",0).unwrap();assert_eq!(all.total,1334);assert_eq!(all.items.len(),60);
  assert_eq!(search(&db,"","emulsion","",0).unwrap().total,451);
  assert!(search(&db,"","","film",0).unwrap().total>0);
  assert_eq!(search(&db,"' OR 1=1 --","","",0).unwrap().total,0);
  assert_eq!(search(&db,"","","",1334).unwrap().items.len(),0);
 }
 #[test]fn cube_import(){let p=std::env::temp_dir().join(format!("ptr-local-{}.cube",std::process::id()));std::fs::write(&p,"LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n").unwrap();let l=import_cube(&p).unwrap();assert_eq!(l.info.size,2);assert!(l.info.id.starts_with("local:"));std::fs::write(&p,"LUT_3D_SIZE 256\n").unwrap();assert!(import_cube(&p).is_err());std::fs::remove_file(p).unwrap();}
}

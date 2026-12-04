//! User-selected originals only. Separate registry avoids silently changing legacy LUT backup schema.
use crate::{Result,err};
use std::path::Path;
use rusqlite::{Connection,params,OptionalExtension};
use serde::Serialize;
use serde_json::{Value,json};
use sha2::{Digest,Sha256};
use xmp_core::{native_archive::NativeArchive,linked_asset::LinkedAsset};
use recipe_core::inverse_fit::persistence::VerifiedFit;
const MAX:usize=32*1024*1024;
const KINDS:&[&str]=&["NP3","NCP","XMP","PROFILE","CUBE","HALD","RECIPE","PTRFIT","PTRRGB","PTRASSET"];
fn digest(b:&[u8])->String{format!("{:x}",Sha256::digest(b))}
fn name(s:&str)->Result<&str>{
 if s.is_empty()||s.len()>4096||s.chars().any(char::is_control){return Err("invalid asset name".into());}Ok(s)
}
fn hex(s:&str)->bool{s.len()==64&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}
#[derive(Debug,Serialize)]
pub struct Entry{pub id:String,pub kind:String,pub name:String,pub bytes:u64,pub aliases:usize,pub metadata:Value}
#[derive(Debug,Serialize)]
pub struct Import{pub id:String,pub kind:String,pub inserted:bool,pub aliases_added:bool,pub linked_children:usize}
#[derive(Debug,Serialize)]
pub struct Page{pub rows:Vec<Entry>,pub next:Option<String>,pub total:usize}
#[derive(Debug,Serialize)]
pub struct Relation{pub parent:String,pub child:String,pub role:String}
struct Checked{kind:&'static str,meta:Value,children:Vec<(&'static str,&'static str,Vec<u8>)>}
fn inspect(kind:&str,b:&[u8])->Result<Checked>{
 if b.is_empty()||b.len()>MAX{return Err("asset exceeds size limit or empty".into());}
 let mut children=Vec::new();
 let (k,m)=match kind{
  "np3"|"ncp"|""=>{
   if b.len()>2_000_000{return Err("Nikon asset too large".into());}
   let n=nikon_core::Container::parse(b)?;let j=n.recipe_json()?;
   let expected=match kind{"np3"=>"NP3","ncp"=>"NCP",_=>match j["format"].as_str(){Some("NP3")=>"NP3",Some("NCP")=>"NCP",_=>return Err("unknown extensionless Nikon container".into())}};
   if j["format"].as_str()!=Some(expected){return Err("Nikon extension mismatch".into());}
   (expected,json!({"semantic_status":j["semantic_status"],"native_format":expected}))
  },
  "xmp"=>{
   if b.len()>8*1024*1024{return Err("XMP too large".into());}
   let xml=std::str::from_utf8(b).map_err(err)?;
   // An RGBTable-bearing file must never silently fall back to a normal preset.
   if xml.contains(":RGBTable")||xml.contains(" RGBTable")||xml.contains(":Table_")||xml.contains(" Table_"){
    let a=NativeArchive::from_xmp(b)?;
    ("PROFILE",json!({"native":a.metadata,"source_sha256":digest(b)}))
   }else{
    let p=xmp_core::inspect(xml)?;
    if p.mapped.is_empty()||!p.rejected.is_empty(){return Err("no validated XMP global mapping or rejected fields".into());}
    ("XMP",json!({"algorithm":p.algorithm,"mapped":p.mapped,"unsupported":p.unsupported}))
   }
  },
  "cube"|"png"|"tif"|"tiff"|"hald"=>{
   let f=if kind=="cube"{"cube"}else{"hald"};
   let l=crate::catalog::parse_local(b,"asset",f)?.lut;let(lo,hi)=l.domain();
   (if f=="cube"{"CUBE"}else{"HALD"},json!({"grid":l.size(),"domain_min":lo,"domain_max":hi,"color_space":"unspecified numeric RGB"}))
  },
  "json"=>{if b.len()>256*1024{return Err("recipe too large".into());}
    let p=crate::recipe_editor::Portable::decode(b)?;
    ("RECIPE",json!({"algorithm":p.algorithm,"recipe_sha256":p.recipe_sha256}))},
  "ptrfit"=>{let a=VerifiedFit::decode(b)?;("PTRFIT",json!({"source_lut_sha256":a.source_sha256.iter().map(|x|format!("{x:02x}")).collect::<Vec<_>>().join(""),"residual_grid":a.editable.residual.size(),"color_space":"display sRGB"}))},
  "ptrrgb"=>{let a=NativeArchive::decode(b)?;children.push(("original","xmp",a.source_bytes().to_vec()));("PTRRGB",json!({"native":a.metadata,"original_sha256":digest(a.source_bytes())}))},
  "ptrasset"=>{let a=LinkedAsset::decode(b)?;children.push(("native_archive","ptrrgb",a.native.encode()?));children.push(("editable_fit","ptrfit",a.fit.encode()?));children.push(("original","xmp",a.native.source_bytes().to_vec()));("PTRASSET",json!({"native":a.native.metadata,"original_sha256":digest(a.native.source_bytes()),"strength":a.strength,"bake_grid":a.bake_grid,"residual_grid":a.fit.editable.residual.size()}))},
  _=>return Err("unsupported asset extension".into())
 };Ok(Checked{kind:k,meta:m,children})
}
pub struct Library{db:Connection}
#[path="asset_backup.rs"]
mod asset_backup;
pub use asset_backup::{Snapshot,Merge};
impl Library{
 pub fn open(path:&Path)->Result<Self>{
  let db=Connection::open(path).map_err(err)?;
  db.execute_batch("PRAGMA busy_timeout=5000; PRAGMA foreign_keys=ON;
   CREATE TABLE IF NOT EXISTS asset(id TEXT PRIMARY KEY CHECK(length(id)=64),kind TEXT NOT NULL CHECK(kind IN ('NP3','NCP','XMP','PROFILE','CUBE','HALD','RECIPE','PTRFIT','PTRRGB','PTRASSET')),name TEXT NOT NULL,metadata TEXT NOT NULL,payload BLOB NOT NULL CHECK(length(payload) BETWEEN 1 AND 33554432));
   CREATE TABLE IF NOT EXISTS asset_alias(id TEXT NOT NULL REFERENCES asset(id),name TEXT NOT NULL,PRIMARY KEY(id,name));
   CREATE TABLE IF NOT EXISTS asset_relation(parent TEXT NOT NULL REFERENCES asset(id),child TEXT NOT NULL REFERENCES asset(id),role TEXT NOT NULL CHECK(role IN ('original','native_archive','editable_fit','previous_edit')),CHECK(parent<>child),PRIMARY KEY(parent,child,role));
   CREATE INDEX IF NOT EXISTS asset_kind_id ON asset(kind,id);
   CREATE INDEX IF NOT EXISTS asset_relation_child ON asset_relation(child);
  ").map_err(err)?;Ok(Self{db})
 }
 fn put(tx:&rusqlite::Transaction<'_>,filename:&str,kind:&str,b:&[u8])->Result<Import>{
  name(filename)?;let v=inspect(kind,b)?;let id=digest(b);
  let meta=serde_json::to_string(&v.meta).map_err(err)?;
  let inserted=tx.execute("INSERT INTO asset VALUES(?1,?2,?3,?4,?5) ON CONFLICT(id) DO NOTHING",params![id,v.kind,filename,meta,b]).map_err(err)?==1;
  let same:bool=tx.query_row("SELECT kind=?2 AND payload=?3 FROM asset WHERE id=?1",params![id,v.kind,b],|r|r.get(0)).map_err(err)?;
  if !same{return Err("asset hash/type conflict".into());}
  let aliases_added=tx.execute("INSERT INTO asset_alias VALUES(?1,?2) ON CONFLICT DO NOTHING",params![id,filename]).map_err(err)?==1;
  let mut linked=0;
  for (role,ext,data) in v.children{
   let child=Self::put(tx,&format!("{}-{}.{}",role,&digest(&data)[..12],ext),ext,&data)?;
   tx.execute("INSERT INTO asset_relation VALUES(?1,?2,?3) ON CONFLICT DO NOTHING",params![id,child.id,role]).map_err(err)?;linked+=1;
  }
  Ok(Import{id,kind:v.kind.into(),inserted,aliases_added,linked_children:linked})
 }
 pub fn import_bytes(&mut self,filename:&str,kind:&str,b:&[u8])->Result<Import>{
  let tx=self.db.transaction().map_err(err)?;let r=Self::put(&tx,filename,kind,b)?;tx.commit().map_err(err)?;Ok(r)
 }
 pub fn import_file(&mut self,path:&Path)->Result<Import>{
  let filename=path.file_name().ok_or("missing filename")?.to_string_lossy();
  let ext=path.extension().and_then(|v|v.to_str()).unwrap_or("").to_ascii_lowercase();
  let b=crate::catalog::read_local(path)?;self.import_bytes(&filename,&ext,&b)
 }
 pub fn list(&self,kind:&str,query:&str,after:&str,limit:usize)->Result<Page>{
  if (!kind.is_empty()&&!KINDS.contains(&kind))||query.len()>256||(!after.is_empty()&&!hex(after))||!(1..=100).contains(&limit){return Err("invalid asset filter".into());}
  let filter="(?1='' OR a.kind=?1) AND (?2='' OR EXISTS(SELECT 1 FROM asset_alias n WHERE n.id=a.id AND instr(lower(n.name),lower(?2))>0))";
  let total=self.db.query_row(&format!("SELECT count(*) FROM asset a WHERE {filter}"),params![kind,query],|r|r.get(0)).map_err(err)?;
  let mut st=self.db.prepare(&format!("SELECT a.id,a.kind,a.name,length(a.payload),(SELECT count(*) FROM asset_alias n WHERE n.id=a.id),a.metadata FROM asset a WHERE {filter} AND a.id>?3 ORDER BY a.id LIMIT ?4")).map_err(err)?;
  let rows=st.query_map(params![kind,query,after,limit+1],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,u64>(3)?,r.get::<_,usize>(4)?,r.get::<_,String>(5)?))).map_err(err)?;
  let mut out=Vec::new();for row in rows{let(id,kind,name,bytes,aliases,meta)=row.map_err(err)?;out.push(Entry{id,kind,name,bytes,aliases,metadata:serde_json::from_str(&meta).map_err(err)?});}
  let more=out.len()>limit;out.truncate(limit);let next=if more{out.last().map(|r|r.id.clone())}else{None};
  Ok(Page{rows:out,next,total})
 }
 pub fn read(&self,id:&str)->Result<(String,String,Vec<u8>)>{
  if !hex(id){return Err("invalid asset id".into());}
  let row:Option<(String,String,Vec<u8>)>=self.db.query_row("SELECT name,kind,payload FROM asset WHERE id=?1",params![id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(err)?;
  let(n,k,b)=row.ok_or("asset not found")?;
  if digest(&b)!=id{return Err("stored asset fingerprint mismatch".into());}Ok((n,k,b))
 }
 pub fn relations(&self,id:&str)->Result<Vec<Relation>>{
  if !hex(id){return Err("invalid asset id".into());}
  let mut st=self.db.prepare("SELECT parent,child,role FROM asset_relation WHERE parent=?1 OR child=?1 ORDER BY parent,child,role LIMIT 100").map_err(err)?;
  let rows=st.query_map(params![id],|r|Ok(Relation{parent:r.get(0)?,child:r.get(1)?,role:r.get(2)?})).map_err(err)?;
  rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
 }
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn exact_dedup_and_alias_search(){
  let mut db=Library::open(Path::new(":memory:")).unwrap();
  let p=recipe_core::catalog().unwrap().recipes[0].parameters.generate(17).unwrap();
  let b=lut_core::resample::cube(&p).unwrap();
  let a=db.import_bytes("first.cube","cube",&b).unwrap();assert!(a.inserted);
  let d=db.import_bytes("第二名称.cube","cube",&b).unwrap();assert!(!d.inserted);assert!(d.aliases_added);assert_eq!(d.id,a.id);
  let page=db.list("CUBE","第二","",10).unwrap();assert_eq!(page.total,1);assert_eq!(page.rows[0].aliases,2);
  assert_eq!(db.read(&a.id).unwrap().2,b);
  assert!(db.import_bytes("bad.cube","cube",b"invalid").is_err());
  assert_eq!(db.list("","","",10).unwrap().total,1);
 }
 #[test]fn ordinary_xmp_and_rejected_import(){
  let mut db=Library::open(Path::new(":memory:")).unwrap();
  let x=r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:c="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:Description c:Exposure2012="0.5" c:RequiresRGBTables="False"/></rdf:RDF>"#;
  let a=db.import_bytes("normal.xmp","xmp",x.as_bytes()).unwrap();
  assert_eq!(a.kind,"XMP");assert_eq!(db.read(&a.id).unwrap().2,x.as_bytes());
  let bad=x.replace("c:RequiresRGBTables=\"False\"","c:RGBTable=\"invalid\"");
  assert!(db.import_bytes("bad.xmp","xmp",bad.as_bytes()).is_err());
  assert_eq!(db.list("","","",10).unwrap().total,1);
 }
 #[test]
 #[ignore="requires pinned Nikon-Recipes checkout"]
 fn pinned_nikon_asset_corpus(){
  use std::{fs,path::PathBuf,collections::{BTreeSet,BTreeMap}};
  let root=PathBuf::from(std::env::var("NIKON_CORPUS").unwrap());
  let output=PathBuf::from(std::env::var("NIKON_ASSET_AUDIT").unwrap());
  let mut stack=vec![root];let mut paths=Vec::new();
  while let Some(dir)=stack.pop(){for e in fs::read_dir(dir).unwrap(){let e=e.unwrap();let t=e.file_type().unwrap();let p=e.path();if t.is_symlink(){continue;}if t.is_dir(){if e.file_name()!=".git"{stack.push(p);}continue;}if !t.is_file(){continue;}
   let ext=p.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase();
   if ["np3","ncp"].contains(&ext.as_str())||(ext.is_empty()&&fs::read(&p).is_ok_and(|b|b.starts_with(b"NCP\0"))){paths.push(p);}
  }}
  paths.sort();assert_eq!(paths.len(),282);
  let mut db=Library::open(Path::new(":memory:")).unwrap();let mut ids=BTreeSet::new();let mut kinds=BTreeMap::<String,usize>::new();let mut extensionless=0;
  for p in &paths{
   let ext=p.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase();if ext.is_empty(){extensionless+=1;}
   let b=fs::read(p).unwrap();let a=db.import_file(p).unwrap();assert_eq!(db.read(&a.id).unwrap().2,b);
   assert!(!db.import_file(p).unwrap().inserted);ids.insert(a.id);*kinds.entry(a.kind).or_default()+=1;
  }
  assert_eq!(extensionless,3);assert_eq!(db.list("","","",100).unwrap().total,ids.len());
  fs::create_dir_all(output.parent().unwrap()).unwrap();let snapshot=output.with_extension("sqlite");let _=fs::remove_file(&snapshot);
  let s=db.backup(&snapshot).unwrap();let mut dst=Library::open(Path::new(":memory:")).unwrap();let m=dst.merge(&snapshot).unwrap();
  assert_eq!(m.new_assets,ids.len());assert_eq!(dst.merge(&snapshot).unwrap().new_assets,0);
  for id in &ids{assert_eq!(db.read(id).unwrap(),dst.read(id).unwrap());}
  fs::remove_file(&snapshot).unwrap();
  let report=json!({"revision":"5b5b2d6d5fc55a5b9b039ebcb1dbaecbad468697","files":paths.len(),"extensionless":extensionless,"unique_assets":ids.len(),"formats":kinds,"source_roundtrips":paths.len(),"duplicate_reimports":paths.len(),"backup":s,"merge":m});
  println!("Nikon asset corpus: {report}");fs::write(output,serde_json::to_vec_pretty(&report).unwrap()).unwrap();
 }
 #[test]fn linked_asset_children_and_no_duplicate_rows(){
  let mut db=Library::open(Path::new(":memory:")).unwrap();
  let p=recipe_core::catalog().unwrap().recipes[0].parameters.clone();
  let xml=xmp_core::rgb_table::profile(&p.generate(17).unwrap(),"asset",&"a".repeat(32)).unwrap();
  let native=NativeArchive::from_xmp(xml.as_bytes()).unwrap();
  let (source,_)=xmp_core::table_color::bake_srgb(&native.lut,&native.metadata,17).unwrap();
  let fit=VerifiedFit::from_source(&source,p,17).unwrap();
  let a=LinkedAsset{native,fit,strength:0.4,bake_grid:17};let bytes=a.encode().unwrap();
  let r=db.import_bytes("linked.ptrasset","ptrasset",&bytes).unwrap();
  assert_eq!(r.linked_children,3);assert_eq!(db.relations(&r.id).unwrap().len(),3);
  assert_eq!(db.list("","","",100).unwrap().total,4);
  assert!(!db.import_bytes("again.ptrasset","ptrasset",&bytes).unwrap().inserted);
  assert_eq!(db.list("","","",100).unwrap().total,4);
  let first=db.list("","","",2).unwrap();assert_eq!(first.rows.len(),2);
  assert_eq!(db.list("","",&first.next.unwrap(),2).unwrap().rows.len(),2);
 }
}

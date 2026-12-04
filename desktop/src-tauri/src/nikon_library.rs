//! Local Nikon preset database. Source files remain untouched; no bundled third-party recipes.
use crate::{Result,err,nikon_editor::{Draft,save_new}};
use nikon_core::{Container,json_recipe::digest};
use rusqlite::{Connection,params,OptionalExtension};
use serde_json::{Value,json};
use std::{collections::{BTreeSet,BTreeMap},fs,io::Read,path::{Path,PathBuf},sync::Mutex};
const MAX_FILE:u64=2_000_000;
const MAX_BATCH:usize=500;
pub struct NikonLibrary(pub Mutex<Store>);
pub struct Store{conn:Connection}
impl Store{
 pub fn open(path:&Path)->Result<Self>{let conn=Connection::open(path).map_err(err)?;Self::init(conn)}
 fn init(conn:Connection)->Result<Self>{
  conn.execute_batch("CREATE TABLE IF NOT EXISTS nikon_presets(sha256 TEXT PRIMARY KEY, file_name TEXT NOT NULL, name TEXT NOT NULL, format TEXT NOT NULL, status TEXT NOT NULL, bytes BLOB NOT NULL, favorite INTEGER NOT NULL DEFAULT 0 CHECK(favorite IN(0,1))); CREATE INDEX IF NOT EXISTS nikon_preset_name ON nikon_presets(name); CREATE TABLE IF NOT EXISTS nikon_metadata(sha256 TEXT PRIMARY KEY REFERENCES nikon_presets(sha256), category TEXT NOT NULL, tags TEXT NOT NULL); CREATE TABLE IF NOT EXISTS nikon_derivations(child_sha256 TEXT NOT NULL REFERENCES nikon_presets(sha256), parent_sha256 TEXT NOT NULL, PRIMARY KEY(child_sha256,parent_sha256)); CREATE TABLE IF NOT EXISTS nikon_feature_cache(sha256 TEXT NOT NULL REFERENCES nikon_presets(sha256), algorithm TEXT NOT NULL, vector TEXT NOT NULL, PRIMARY KEY(sha256,algorithm)); CREATE TABLE IF NOT EXISTS nikon_thumbnail_cache(sha256 TEXT NOT NULL REFERENCES nikon_presets(sha256), algorithm TEXT NOT NULL, url TEXT NOT NULL, PRIMARY KEY(sha256,algorithm)); PRAGMA foreign_keys=ON;").map_err(err)?;
  Ok(Self{conn})
 }
 pub fn insert(&self,name:&str,bytes:&[u8])->Result<bool>{
  if bytes.len() as u64>MAX_FILE{return Err("预设超过 2 MB".into());}
  let c=Container::parse(bytes)?;let info=c.recipe_json()?;
  if !matches!(info["format"].as_str(),Some("NP3"|"NCP")){return Err("未识别的 Nikon 预设格式".into());}
  let n=self.conn.execute("INSERT OR IGNORE INTO nikon_presets(sha256,file_name,name,format,status,bytes) VALUES (?1,?2,?3,?4,?5,?6)",params![digest(bytes),name,info["name"].as_str().unwrap_or(""),info["format"].as_str().unwrap_or(""),info["semantic_status"].as_str().unwrap_or(""),bytes]).map_err(err)?;
  Ok(n==1)
 }
 pub fn import(&self,paths:&[PathBuf])->Result<Value>{
  if paths.len()>MAX_BATCH{return Err("每批最多 500 个文件".into());}
  let mut added=0;let mut duplicates=0;let mut errors=Vec::new();
  for p in paths{
   let name=p.file_name().unwrap_or_default().to_string_lossy().into_owned();
   let result=(||{let mut data=Vec::new();fs::File::open(p).map_err(err)?.take(MAX_FILE+1).read_to_end(&mut data).map_err(err)?;self.insert(&name,&data)})();
   match result{Ok(true)=>added+=1,Ok(false)=>duplicates+=1,Err(e)=>errors.push(json!({"file":name,"error":e}))}
  }
  Ok(json!({"selected":paths.len(),"added":added,"duplicates":duplicates,"failed":errors.len(),"errors":errors}))
 }
 pub fn search(&self,q:&str,format:&str,favorite:bool,offset:u32)->Result<Value>{
  if q.len()>1024||!["","NP3","NCP","flexible_color","classic"].contains(&format){return Err("无效筛选条件".into());}
  let filter=" WHERE (instr(lower(name),lower(?1))>0 OR instr(lower(file_name),lower(?1))>0 OR instr(lower(coalesce(category,'')),lower(?1))>0 OR instr(lower(coalesce(tags,'')),lower(?1))>0 OR ?1='') AND (?2='' OR format=?2 OR status=?2 OR (?2='classic' AND status IN ('classic_np3_candidate','legacy_ncp_candidate'))) AND (?3=0 OR favorite=1)";
  let total:i64=self.conn.query_row(&format!("SELECT count(*) FROM nikon_presets LEFT JOIN nikon_metadata USING(sha256){filter}"),params![q,format,favorite],|r|r.get(0)).map_err(err)?;
  let mut stmt=self.conn.prepare(&format!("SELECT sha256,file_name,name,format,status,length(bytes),favorite,coalesce(category,''),coalesce(tags,'[]') FROM nikon_presets LEFT JOIN nikon_metadata USING(sha256){filter} ORDER BY favorite DESC,name COLLATE NOCASE,sha256 LIMIT 100 OFFSET ?4")).map_err(err)?;
  let rows=stmt.query_map(params![q,format,favorite,offset],|r|Ok(json!({"sha256":r.get::<_,String>(0)?,"file_name":r.get::<_,String>(1)?,"name":r.get::<_,String>(2)?,"format":r.get::<_,String>(3)?,"status":r.get::<_,String>(4)?,"bytes":r.get::<_,i64>(5)?,"favorite":r.get::<_,bool>(6)?,"category":r.get::<_,String>(7)?,"tags":serde_json::from_str::<Vec<String>>(&r.get::<_,String>(8)?).map_err(|e|rusqlite::Error::FromSqlConversionFailure(8,rusqlite::types::Type::Text,Box::new(e)))?}))).map_err(err)?.collect::<std::result::Result<Vec<_>,_>>().map_err(err)?;
  Ok(json!({"total":total,"offset":offset,"rows":rows}))
 }
 fn get(&self,id:&str)->Result<(String,Vec<u8>)>{
  let result=self.conn.query_row("SELECT file_name,bytes FROM nikon_presets WHERE sha256=?1",[id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,Vec<u8>>(1)?))).optional().map_err(err)?.ok_or("本地预设不存在")?;
  if digest(&result.1)!=id{return Err("本地预设 SHA-256 不一致".into());}Ok(result)
 }
 pub fn favorite(&self,id:&str,value:bool)->Result<()>{
  if self.conn.execute("UPDATE nikon_presets SET favorite=?1 WHERE sha256=?2",params![value,id]).map_err(err)?!=1{return Err("本地预设不存在".into());}Ok(())
 }
 pub fn metadata(&self,id:&str,category:&str,tags:&[String])->Result<()>{
  self.get(id)?;
  let category=category.trim();
  if category.chars().count()>40||category.chars().any(char::is_control)||tags.len()>12{return Err("分类最多40字，标签最多12个".into());}
  let mut unique=BTreeSet::new();
  for t in tags{let t=t.trim();if t.is_empty()||t.chars().count()>32||t.chars().any(char::is_control){return Err("每个标签须为1–32字".into());}unique.insert(t);}
  self.conn.execute("INSERT INTO nikon_metadata(sha256,category,tags) VALUES (?1,?2,?3) ON CONFLICT(sha256) DO UPDATE SET category=excluded.category,tags=excluded.tags",params![id,category,serde_json::to_string(&unique).map_err(err)?]).map_err(err)?;Ok(())
 }
 pub fn save_version(&self,name:&str,bytes:&[u8],parent:&str)->Result<Value>{
  if parent.len()!=64||!parent.bytes().all(|v|v.is_ascii_hexdigit()){return Err("invalid parent hash".into());}
  let id=digest(bytes);
  let tx=self.conn.unchecked_transaction().map_err(err)?;
  let added=self.insert(name,bytes)?;
  if id!=parent{tx.execute("INSERT OR IGNORE INTO nikon_derivations(child_sha256,parent_sha256) VALUES (?1,?2)",params![id,parent]).map_err(err)?;}
  tx.commit().map_err(err)?;
  Ok(json!({"sha256":id,"added":added,"parent_sha256":parent,"derived":id!=parent}))
 }
 pub fn parents(&self,id:&str)->Result<Vec<String>>{
  self.get(id)?;let mut s=self.conn.prepare("SELECT parent_sha256 FROM nikon_derivations WHERE child_sha256=?1 ORDER BY parent_sha256").map_err(err)?;
  let rows=s.query_map([id],|r|r.get::<_,String>(0)).map_err(err)?.collect::<std::result::Result<Vec<_>,_>>().map_err(err)?;Ok(rows)
 }
 fn feature(&self,id:&str)->Result<(Vec<f32>,bool)>{self.feature_version(id,crate::nikon_similarity::VERSION)}
 fn feature_version(&self,id:&str,version:&str)->Result<(Vec<f32>,bool)>{
  use crate::nikon_similarity as sim;
  sim::dimension(version)?;let(name,bytes)=self.get(id)?;
  if let Some(raw)=self.conn.query_row("SELECT vector FROM nikon_feature_cache WHERE sha256=?1 AND algorithm=?2",params![id,version],|r|r.get::<_,String>(0)).optional().map_err(err)?{
   if let Ok(v)=serde_json::from_str::<Vec<f32>>(&raw){if sim::valid_version(&v,version){return Ok((v,true));}}
  }
  let v=sim::vector_version(&name,&bytes,version)?;if !sim::valid_version(&v,version){return Err("invalid generated vector".into());}
  self.conn.execute("INSERT OR REPLACE INTO nikon_feature_cache VALUES(?1,?2,?3)",params![id,version,serde_json::to_string(&v).map_err(err)?]).map_err(err)?;
  Ok((v,false))
 }
 pub fn similar(&self,id:&str,limit:usize)->Result<Value>{
  use crate::nikon_similarity as sim;
  if !(1..=30).contains(&limit){return Err("limit must be 1–30".into());}
  let mode:String=self.conn.query_row("SELECT status FROM nikon_presets WHERE sha256=?1",[id],|r|r.get(0)).map_err(err)?;
  let(reference,hit)=self.feature(id)?;let mut hits=usize::from(hit);let mut errors=0;
  let mut stmt=self.conn.prepare("SELECT sha256,name,file_name FROM nikon_presets WHERE status=?1 AND sha256<>?2 ORDER BY sha256 LIMIT 501").map_err(err)?;
  let candidates=stmt.query_map(params![mode,id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).map_err(err)?.collect::<std::result::Result<Vec<_>,_>>().map_err(err)?;
  if candidates.len()>500{return Err("同模式预设超过500，请先缩小资源库范围".into());}
  let scanned=candidates.len();let mut ranked=Vec::new();
  for(key,name,file_name)in candidates{match self.feature(&key){Ok((v,hit))=>{hits+=usize::from(hit);let d=sim::distance(&reference,&v)?;ranked.push((d,key,name,file_name));},Err(_)=>errors+=1}}
  ranked.sort_by(|a,b|a.0.total_cmp(&b.0).then_with(||a.1.cmp(&b.1)));
  let rows:Vec<_>=ranked.into_iter().take(limit).map(|(d,id,name,file_name)|json!({"sha256":id,"name":name,"file_name":file_name,"distance":d})).collect();
  Ok(json!({"algorithm":sim::VERSION,"dimension":sim::DIM,"mode":mode,"scanned":scanned,"failed":errors,"cache_hits":hits,"rows":rows,"warning":"same-mode approximate display RGB RMS distance; not Nikon perceptual similarity"}))
 }
 pub fn style_analysis(&self,threshold:f64)->Result<Value>{self.style_analysis_version(threshold,crate::nikon_similarity::VERSION)}
 pub fn style_analysis_version(&self,threshold:f64,version:&str)->Result<Value>{
  use crate::nikon_similarity as sim;sim::dimension(version)?;
  if !threshold.is_finite()||!(0.0..=0.20).contains(&threshold){return Err("阈值须在0–0.20之间".into());}
  let mut stmt=self.conn.prepare("SELECT sha256,name,file_name,status,coalesce(category,'') FROM nikon_presets LEFT JOIN nikon_metadata USING(sha256) ORDER BY sha256 LIMIT 501").map_err(err)?;
  let source=stmt.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?))).map_err(err)?.collect::<std::result::Result<Vec<_>,_>>().map_err(err)?;
  if source.len()>500{return Err("全库分析最多500项".into());}
  let total=source.len();let mut hits=0;let mut failures=Vec::new();let mut entries=Vec::new();
  for(id,name,file_name,mode,category)in source{
   match self.feature_version(&id,version){
    Ok((vector,hit))=>{hits+=usize::from(hit);entries.push(sim::StyleEntry{id,name:if name.is_empty(){file_name}else{name},mode,category,vector});},
    Err(e)=>failures.push(json!({"sha256":id,"name":name,"error":e}))
   }
  }
  let mut r=sim::analyze_version(entries,threshold,version)?;r["library_count"]=json!(total);r["cache_hits"]=json!(hits);r["failures"]=json!(failures);Ok(r)
 }


 pub fn style_migration(&self,threshold:f64)->Result<Value>{
  use crate::nikon_similarity::{self as sim,VERSION,VERSION_V2};
  let old=self.style_analysis_version(threshold,VERSION)?;
  let new=self.style_analysis_version(threshold,VERSION_V2)?;
  if old["count"]!=old["library_count"]||new["count"]!=new["library_count"]{return Err("无法比较不完整的特征索引，请先检查分析失败记录".into());}
  sim::migration(&old,&new)
 }

 pub fn classic_evidence(&self)->Result<Value>{
  let mut stmt=self.conn.prepare("SELECT sha256 FROM nikon_presets WHERE status IN ('classic_np3_candidate','legacy_ncp_candidate') ORDER BY sha256 LIMIT 501").map_err(err)?;
  let ids=stmt.query_map([],|r|r.get::<_,String>(0)).map_err(err)?.collect::<std::result::Result<Vec<_>,_>>().map_err(err)?;
  if ids.len()>500{return Err("经典证据审计最多500项".into());}
  let items=ids.iter().map(|id|self.get(id)).collect::<Result<Vec<_>>>()?;
  crate::nikon_calibration::classic_evidence(&items)
 }
 pub fn zero_distance_audit(&self)->Result<Value>{
  let analysis=self.style_analysis(0.)?;self.audit_zero_pairs(&analysis)
 }
 fn audit_zero_pairs(&self,analysis:&Value)->Result<Value>{
  let entries=analysis["entries"].as_array().ok_or("missing entries")?;
  let expected=analysis["zero_distance_pairs"].as_u64().ok_or("missing zero count")?;
  if expected>200{return Err("零距离组合超过200对，请缩小资源库后再审计".into());}
  let mut rows=Vec::new();let mut classes=BTreeMap::<String,usize>::new();
  for i in 0..entries.len(){for j in i+1..entries.len(){
   if analysis["matrix"][i][j].as_f64()!=Some(0.){continue}
   let id=entries[i]["sha256"].as_str().ok_or("missing identity")?;let jd=entries[j]["sha256"].as_str().ok_or("missing identity")?;
   let(_,a)=self.get(id)?;let(_,b)=self.get(jd)?;
   let detail=crate::nikon_similarity::collision_detail(&a,&b)?;
   let fields=self.compare(id,jd)?;
   let field_names:Vec<_>=fields["differences"].as_array().ok_or("missing field differences")?.iter().map(|v|v["field"].clone()).collect();
   let class=detail["classification"].as_str().ok_or("missing classification")?.to_string();*classes.entry(class).or_default()+=1;
   rows.push(json!({"left":entries[i],"right":entries[j],"semantic_field_names":field_names,"detail":detail}));
  }}
  if rows.len() as u64!=expected{return Err("zero pair count mismatch".into());}
  Ok(json!({"algorithm":crate::nikon_similarity::VERSION,"library_count":analysis["library_count"],"analyzed":analysis["count"],"feature_failures":analysis["failures"],"zero_pairs":expected,"classes":classes,"rows":rows,"warning":"Audit reports approximate rendering collisions, never deletes or modifies presets"}))
 }

 pub fn thumbnails(&self,ids:&[String])->Result<Value>{
  if ids.is_empty()||ids.len()>12{return Err("每批1–12个缩略图".into());}
  const VERSION:&str="nikon-swatch-v1/nikon-xmp-display-approx-v1";
  let mut rows=Vec::new();
  for id in ids{
   let result:Result<Value>=(|| -> Result<Value>{
    let(name,bytes)=self.get(id)?;
    if let Some(url)=self.conn.query_row("SELECT url FROM nikon_thumbnail_cache WHERE sha256=?1 AND algorithm=?2",params![id,VERSION],|r|r.get::<_,String>(0)).optional().map_err(err)?{
     if url.starts_with("data:image/png;base64,")&&url.len()<200_000{return Ok(json!({"sha256":id,"name":name,"url":url,"cache_hit":true}));}
    }
    let(url,_)=crate::nikon_similarity::thumbnail(&name,&bytes)?;
    if url.len()>200_000{return Err("thumbnail too large".into());}
    self.conn.execute("INSERT OR REPLACE INTO nikon_thumbnail_cache VALUES(?1,?2,?3)",params![id,VERSION,url]).map_err(err)?;
    // Bound the disk cache without touching the originals.
    self.conn.execute("DELETE FROM nikon_thumbnail_cache WHERE rowid NOT IN (SELECT rowid FROM nikon_thumbnail_cache ORDER BY rowid DESC LIMIT 500)",[]).map_err(err)?;
    Ok(json!({"sha256":id,"name":name,"url":url,"cache_hit":false}))
   })();
   match result{Ok(v)=>rows.push(v),Err(e)=>rows.push(json!({"sha256":id,"error":e}))}
  }
  Ok(json!({"algorithm":VERSION,"rows":rows,"warning":"synthetic RGB swatch, not photo or Nikon rendering"}))
 }
 pub fn draft(&self,id:&str)->Result<Draft>{let(name,bytes)=self.get(id)?;Draft::from_bytes(name,&bytes)}
 pub fn compare(&self,left:&str,right:&str)->Result<Value>{
  let(a,ab)=self.get(left)?;let(b,bb)=self.get(right)?;
  let a_info=Container::parse(&ab)?.recipe_json()?;let b_info=Container::parse(&bb)?.recipe_json()?;
  fn flatten(prefix:&str,v:&Value,out:&mut BTreeMap<String,Value>){
   if let Some(m)=v.as_object(){for(k,v)in m{let p=if prefix.is_empty(){k.clone()}else{format!("{prefix}.{k}")};flatten(&p,v,out)}}
   else{out.insert(prefix.into(),v.clone());}
  }
  let mut x=BTreeMap::new();let mut y=BTreeMap::new();
  for k in ["parameters","parameter_states","color_blender","color_grading","classic","comment","name","format","version","semantic_status","base_mode_hex"]{
   if let Some(v)=a_info.get(k){flatten(k,v,&mut x)}if let Some(v)=b_info.get(k){flatten(k,v,&mut y)}
  }
  for k in ["points","levels","lut_u16_be"]{if let Some(v)=a_info["curve"].get(k){flatten(&format!("curve.{k}"),v,&mut x)}if let Some(v)=b_info["curve"].get(k){flatten(&format!("curve.{k}"),v,&mut y)}}
  let keys:BTreeSet<_>=x.keys().chain(y.keys()).cloned().collect();
  let mut rows=Vec::new();for k in keys{let av=x.get(&k);let bv=y.get(&k);if av!=bv{rows.push(json!({"field":k,"left":av,"right":bv,"left_present":av.is_some(),"right_present":bv.is_some()}));}}
  Ok(json!({"left":a,"right":b,"left_sha256":left,"right_sha256":right,"differences":rows,"byte_identical":ab==bb}))
 }
 pub fn export_xmp(&self,ids:&[String],folder:&Path,bake:bool)->Result<Value>{
  if ids.is_empty()||ids.len()>MAX_BATCH{return Err("请选择 1–500 个预设".into());}
  let unique:BTreeSet<_>=ids.iter().collect();let mut rows=Vec::new();let mut written=0;let mut failed=0;
  for id in unique{
   let result=(||{let(name,bytes)=self.get(id)?;let c=Container::parse(&bytes)?;
    let partial=c.inspect()?["semantic_status"]!="flexible_color";
    let xml=if partial{c.export_classic_xmp()?}else{c.export_xmp(bake)?};
    let file=format!("{id}.xmp");save_new(&folder.join(&file),xml.as_bytes())?;
    Ok::<_,String>(json!({"sha256":id,"source":name,"file":file,"status":if partial{"partial"}else{"approximate"}}))
   })();
   match result{Ok(v)=>{written+=1;rows.push(v)},Err(e)=>{failed+=1;rows.push(json!({"sha256":id,"status":"failed","error":e}))}}
  }
  Ok(json!({"written":written,"failed":failed,"results":rows,"warning":"XMP 为近似映射，经典模式为部分转换，不代表 Nikon/Adobe 实际渲染"}))
 }
}
pub fn folder_files(root:&Path)->Result<Vec<PathBuf>>{
 let mut stack=vec![root.to_path_buf()];let mut files=Vec::new();let mut scanned=0usize;
 while let Some(dir)=stack.pop(){for entry in fs::read_dir(dir).map_err(err)?{let e=entry.map_err(err)?;scanned+=1;if scanned>20000{return Err("目录扫描超过 20000 项，请缩小范围".into());}let kind=e.file_type().map_err(err)?;let p=e.path();
  if kind.is_symlink(){continue}if kind.is_dir(){if e.file_name()!=".git"{stack.push(p)}continue}if !kind.is_file(){continue}
  let ext=p.extension().and_then(|v|v.to_str()).unwrap_or("").to_ascii_lowercase();
  if ["np3","ncp","np2"].contains(&ext.as_str())||(ext.is_empty()&&{let mut head=[0u8;4];fs::File::open(&p).and_then(|mut f|f.read_exact(&mut head)).is_ok()&&&head==b"NCP\0"}){
   files.push(p);if files.len()>MAX_BATCH{return Err("目录包含超过 500 个候选文件，请分批导入".into());}
  }
 }}
 files.sort();Ok(files)
}
#[cfg(test)]mod tests{
 use super::*;use nikon_core::Record;
 fn sample(n:u8)->Vec<u8>{Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x200,payload:b"Sample".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1900,payload:vec![n,1]}]}.serialize().unwrap()}
 #[test]fn store_dedup_compare(){let s=Store::init(Connection::open_in_memory().unwrap()).unwrap();let a=sample(128);let b=sample(148);assert!(s.insert("a.NP3",&a).unwrap());assert!(!s.insert("alias",&a).unwrap());assert!(s.insert("b.NP3",&b).unwrap());assert!(s.insert("bad",b"bad").is_err());let x=digest(&a);let y=digest(&b);
 assert_eq!(s.search("Sample","NP3",false,0).unwrap()["total"],2);s.favorite(&x,true).unwrap();assert_eq!(s.search("","",true,0).unwrap()["total"],1);assert_eq!(s.search("","NCP",false,0).unwrap()["total"],0);
 let r=s.compare(&x,&y).unwrap();assert_eq!(r["differences"].as_array().unwrap().len(),1);assert_eq!(r["differences"][0]["field"],"parameters.contrast");assert_eq!(s.draft(&x).unwrap().review().unwrap()["token"],x);
 }
 #[test]fn similarity_cache(){
 let s=Store::init(Connection::open_in_memory().unwrap()).unwrap();let a=sample(128);let b=sample(148);let c=sample(200);let x=digest(&a);let y=digest(&b);
 for (n,v) in [("a",&a),("b",&b),("c",&c)]{s.insert(n,v).unwrap();}
 let r=s.similar(&x,2).unwrap();assert_eq!(r["dimension"],426);assert_eq!(r["rows"][0]["sha256"],y);assert_eq!(r["failed"],0);
 assert_eq!(s.similar(&x,2).unwrap()["cache_hits"],3);
 let thumbs=s.thumbnails(&[x.clone()]).unwrap();assert_eq!(thumbs["rows"][0]["cache_hit"],false);
 assert_eq!(s.thumbnails(&[x]).unwrap()["rows"][0]["cache_hit"],true);
 }
 #[test]fn metadata_and_version(){
 let s=Store::init(Connection::open_in_memory().unwrap()).unwrap();let a=sample(128);let b=sample(148);let x=digest(&a);let y=digest(&b);
 s.insert("a.NP3",&a).unwrap();s.metadata(&x,"日系写真",&["清新".into(),"清新".into()]).unwrap();
 let r=s.search("清新","",false,0).unwrap();assert_eq!(r["total"],1);assert_eq!(r["rows"][0]["tags"],json!(["清新"]));
 assert!(s.save_version("b.NP3",&b,&x).unwrap()["added"]==true);assert_eq!(s.parents(&y).unwrap(),vec![x.clone()]);
 assert!(s.save_version("same.NP3",&b,&x).unwrap()["added"]==false);assert_eq!(s.get(&x).unwrap().1,a);assert_eq!(s.get(&y).unwrap().1,b);
 }

 #[test]#[ignore="requires pinned Nikon-Recipes corpus"]fn pinned_style_v2(){
 use crate::nikon_similarity::{VERSION,VERSION_V2};
 let root=PathBuf::from(std::env::var("NIKON_CORPUS").unwrap());let s=Store::init(Connection::open_in_memory().unwrap()).unwrap();
 let files=folder_files(&root).unwrap();assert_eq!(s.import(&files).unwrap()["added"],282);
 let old=s.style_analysis_version(0.03,VERSION).unwrap();let new=s.style_analysis_version(0.03,VERSION_V2).unwrap();
 assert_eq!(old["count"],282);assert_eq!(new["count"],282);assert_eq!(new["dimension"],474);assert_eq!(new["failures"].as_array().unwrap().len(),0);
 assert_eq!(old["entries"],new["entries"]);assert_eq!(old["comparable_pairs"],new["comparable_pairs"]);
 let entries=new["entries"].as_array().unwrap();let mut changed=0;let mut separated=0;let mut preserved=0;let mut new_zero=0;
 for i in 0..282{assert_eq!(new["matrix"][i][i],0.);for j in i+1..282{
  let a=old["matrix"][i][j].as_f64();let b=new["matrix"][i][j].as_f64();
  assert_eq!(new["matrix"][i][j],new["matrix"][j][i]);assert_eq!(a.is_some(),b.is_some());
  if let(Some(x),Some(y))=(a,b){assert!((0. ..=1.).contains(&y));if x!=y{changed+=1;}if x==0.{if y>0.{separated+=1;}else{preserved+=1;}println!("Nikon V2 old zero pair: {}",json!({"left":entries[i]["name"],"right":entries[j]["name"],"distance":y}));}else if y==0.{new_zero+=1;}}
 }}
 let mut members=BTreeSet::new();for group in new["clusters"].as_array().unwrap(){assert!(group["diameter"].as_f64().unwrap()<=0.03);for id in group["members"].as_array().unwrap(){assert!(members.insert(id.as_str().unwrap()));}}assert_eq!(members.len(),282);
 let again=s.style_analysis_version(0.03,VERSION_V2).unwrap();assert_eq!(again["cache_hits"],282);assert_eq!(again["matrix"],new["matrix"]);
 let old_again=s.style_analysis_version(0.03,VERSION).unwrap();assert_eq!(old_again["cache_hits"],282);assert_eq!(old_again["matrix"],old["matrix"]);
 assert_eq!(separated+preserved,12);
 println!("Nikon style V2 corpus: count=282 dimension=474 changed_pairs={changed} old_zero_separated={separated} old_zero_preserved={preserved} new_zero={new_zero} near_pairs={} clusters={} cache_hits=282",new["near_pairs"],new["clusters"].as_array().unwrap().len());
 let migration=crate::nikon_similarity::migration(&old,&new).unwrap();assert_eq!(migration["count"],282);assert_eq!(migration["changed_distances"],34804);assert_eq!(migration["old_groups"],264);assert_eq!(migration["new_groups"],259);
 let near=&migration["near_pairs"];assert_eq!(near["old_only"].as_u64().unwrap()+near["both"].as_u64().unwrap(),22);assert_eq!(near["new_only"].as_u64().unwrap()+near["both"].as_u64().unwrap(),27);
 let overlap=migration["group_overlap"].as_array().unwrap();assert_eq!(overlap.iter().map(|v|v["count"].as_u64().unwrap()).sum::<u64>(),282);
 let sweep=migration["threshold_sweep"].as_array().unwrap();assert!(sweep.windows(2).all(|p|p[0]["old_near"].as_u64()<=p[1]["old_near"].as_u64()&&p[0]["new_near"].as_u64()<=p[1]["new_near"].as_u64()));
 println!("Nikon migration corpus: {}",json!({"old_groups":migration["old_groups"],"new_groups":migration["new_groups"],"unchanged_membership_groups":migration["unchanged_membership_groups"],"split_old_groups":migration["split_old_groups"],"merged_new_groups":migration["merged_new_groups"],"same_group_pairs":migration["same_group_pairs"],"near_pairs":migration["near_pairs"],"mean_absolute_delta":migration["mean_absolute_delta"],"mean_signed_delta":migration["mean_signed_delta"],"threshold_sweep":migration["threshold_sweep"]}));
 }

 #[test]#[ignore="requires pinned Nikon-Recipes corpus"]fn pinned_style_analysis(){
 let root=PathBuf::from(std::env::var("NIKON_CORPUS").unwrap());let s=Store::init(Connection::open_in_memory().unwrap()).unwrap();
 let files=folder_files(&root).unwrap();assert_eq!(files.len(),282);assert_eq!(s.import(&files).unwrap()["added"],282);
 let r=s.style_analysis(0.03).unwrap();assert_eq!(r["count"],282);assert_eq!(r["library_count"],282);assert_eq!(r["failures"].as_array().unwrap().len(),0);
 let m=r["matrix"].as_array().unwrap();let entries=r["entries"].as_array().unwrap();
 let mut pairs=0;let mut cross=0;
 for i in 0..282{assert_eq!(m[i][i],0.);for j in i+1..282{assert_eq!(m[i][j],m[j][i]);if entries[i]["mode"]==entries[j]["mode"]{assert!((0.0..=1.0).contains(&m[i][j].as_f64().unwrap()));pairs+=1;}else{assert!(m[i][j].is_null());cross+=1;}}}
 assert_eq!(r["comparable_pairs"],pairs);assert_eq!(r["cross_mode_pairs"],cross);
 let mut members=BTreeSet::new();for group in r["clusters"].as_array().unwrap(){assert!(group["diameter"].as_f64().unwrap()<=0.03);for id in group["members"].as_array().unwrap(){assert!(members.insert(id.as_str().unwrap()));}}assert_eq!(members.len(),282);
 let again=s.style_analysis(0.03).unwrap();assert_eq!(again["cache_hits"],282);assert_eq!(again["matrix"],r["matrix"]);assert_eq!(again["clusters"],r["clusters"]);assert_eq!(r["suggestions"].as_array().unwrap().len(),0);
 let evidence=s.classic_evidence().unwrap();assert_eq!(evidence["classic_count"],18);assert_eq!(evidence["unknown_base_count"],10);
 for row in evidence["rows"].as_array().unwrap(){println!("Nikon base evidence: {}",json!({"name":row["name"],"base_code":row["base_code"],"base_name":row["base_name"],"filter":row["filter"],"toning":row["toning"],"toning_strength":row["toning_strength"],"unknown_base_with_filter":row["unknown_base_with_filter"]}));}
 println!("Nikon base evidence corpus: {}",json!({"classic_count":evidence["classic_count"],"base_histogram":evidence["base_histogram"],"unknown_base_count":evidence["unknown_base_count"],"unknown_base_with_filter_count":evidence["unknown_base_with_filter_count"]}));
 println!("Nikon style corpus: 282 entries comparable_pairs={pairs} cross_mode_pairs={cross} zero_pairs={} near_pairs={} clusters={} cache_hits=282",r["zero_distance_pairs"],r["near_pairs"],r["clusters"].as_array().unwrap().len());
 let audit=s.audit_zero_pairs(&r).unwrap();assert_eq!(audit["zero_pairs"],12);assert_eq!(audit["rows"].as_array().unwrap().len(),12);
 for row in audit["rows"].as_array().unwrap(){assert_eq!(row["detail"]["byte_identical"],false);
  println!("Nikon collision pair: {}",json!({"left":row["left"]["name"],"right":row["right"]["name"],"class":row["detail"]["classification"],"fields":row["semantic_field_names"],"changed_tags":row["detail"]["changed_tags"].as_array().unwrap().iter().map(|t|t["tag"].clone()).collect::<Vec<_>>(),"lut17_different":row["detail"]["lut17"]["different_samples"],"lut33_different":row["detail"]["lut33"]["different_samples"]}));
 }
 println!("Nikon collision corpus: 12 pairs classes={}",audit["classes"]);
 }
 #[test]#[ignore="requires pinned Nikon-Recipes corpus"]fn pinned_corpus(){
  let root=PathBuf::from(std::env::var("NIKON_CORPUS").unwrap());let s=Store::init(Connection::open_in_memory().unwrap()).unwrap();let files=folder_files(&root).unwrap();assert_eq!(files.len(),282);let first=s.import(&files).unwrap();assert_eq!(first["failed"],0);let added=first["added"].as_u64().unwrap();assert_eq!(added+first["duplicates"].as_u64().unwrap(),282);assert!(added>0);let second=s.import(&files).unwrap();assert_eq!(second["duplicates"],282);assert_eq!(second["added"],0);
  let mut ids=Vec::new();let mut offset=0;loop{let page=s.search("","",false,offset).unwrap();let rows=page["rows"].as_array().unwrap();if rows.is_empty(){break}for row in rows{ids.push(row["sha256"].as_str().unwrap().to_string());}offset+=rows.len() as u32;}assert_eq!(ids.len()as u64,added);
  let folder=std::env::temp_dir().join(format!("nikon-library-corpus-{}",std::process::id()));fs::create_dir(&folder).unwrap();let report=s.export_xmp(&ids,&folder,true).unwrap();assert_eq!(report["failed"],0);assert_eq!(report["written"],added);let repeated=s.export_xmp(&ids,&folder,true).unwrap();assert_eq!(repeated["written"],0);assert_eq!(repeated["failed"],added);fs::remove_dir_all(folder).unwrap();println!("Nikon library corpus: selected=282 unique={added} duplicates={} XMP={added} overwrite_rejected={added}",282-added);
 }
}

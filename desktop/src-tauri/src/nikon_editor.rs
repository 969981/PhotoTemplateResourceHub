//! Independent, non-destructive Nikon preset session.
use crate::{Result,err};
use nikon_core::{Container,EditRequest};
use serde_json::{Value,json};
use std::{fs,io::{Read,Write},path::Path,sync::Mutex};
const MAX:u64=2_000_000;
#[derive(Default)]pub struct NikonState(pub Mutex<Option<Draft>>);
#[derive(Clone)]pub struct Draft{original:Container,current:Container,name:String,undo:Vec<Container>,redo:Vec<Container>}
impl Draft{
 pub fn open(path:&Path)->Result<Self>{
  let mut bytes=Vec::new();fs::File::open(path).map_err(err)?.take(MAX+1).read_to_end(&mut bytes).map_err(err)?;
  if bytes.len() as u64>MAX{return Err("预设超过 2 MB".into());}
  Self::from_bytes(path.file_name().unwrap_or_default().to_string_lossy().into_owned(),&bytes)
 }
 pub fn from_bytes(name:String,bytes:&[u8])->Result<Self>{
  if bytes.len() as u64>MAX{return Err("预设超过 2 MB".into());}let c=Container::parse(bytes)?;c.recipe_json()?;
  Ok(Self{original:c.clone(),current:c,name,undo:vec![],redo:vec![]})
 }
 pub fn review(&self)->Result<Value>{
  let info=self.current.recipe_json()?;let original=self.original.recipe_json()?;
  Ok(json!({"file_name":self.name,"token":info["sha256"],"dirty":info["sha256"]!=original["sha256"],"recipe":info,"original_curve":original["curve"],"can_undo":!self.undo.is_empty(),"can_redo":!self.redo.is_empty()}))
 }
 pub fn require(&self,token:&str)->Result<()>{if self.current.recipe_json()?["sha256"].as_str()!=Some(token){return Err("预设草稿已变化，请重新读取".into());}Ok(())}
 pub fn edit(&mut self,token:&str,request:&EditRequest)->Result<Value>{self.require(token)?;let next=self.current.edited(request)?;self.replace_current(next);self.review()}
 pub fn curve_preview(&self,token:&str,request:&nikon_core::curve::CurveRequest)->Result<Value>{
  self.require(token)?;let candidate=self.current.curve_edited(request,true)?;
  Ok(json!({"curve":candidate.recipe_json()?["curve"],"token":token}))
 }
 pub fn curve_apply(&mut self,token:&str,request:&nikon_core::curve::CurveRequest,confirmed:bool)->Result<Value>{
  self.require(token)?;let next=self.current.curve_edited(request,confirmed)?;self.replace_current(next);self.review()
 }
 pub fn import_xmp(&mut self,token:&str,xml:&str,strict:bool,experimental:bool,apply:bool)->Result<Value>{
  self.require(token)?;let(next,report)=self.current.apply_xmp(xml,strict,experimental)?;
  if apply{self.replace_current(next);}
  Ok(json!({"review":self.review()?,"report":report,"applied":apply}))
 }
 fn replace_current(&mut self,next:Container){
  if next==self.current{return;}
  if self.undo.len()>=32{self.undo.remove(0);}
  self.undo.push(std::mem::replace(&mut self.current,next));self.redo.clear();
 }
 pub fn history(&mut self,token:&str,redo:bool)->Result<Value>{
  self.require(token)?;
  if redo{let next=self.redo.pop().ok_or("没有可重做的操作")?;self.undo.push(std::mem::replace(&mut self.current,next));}
  else{let next=self.undo.pop().ok_or("没有可撤销的操作")?;self.redo.push(std::mem::replace(&mut self.current,next));}
  self.review()
 }
 pub fn snapshot(&self,token:&str)->Result<(String,Vec<u8>,String)>{
  self.require(token)?;let source=self.original.recipe_json()?["sha256"].as_str().ok_or("missing source hash")?.to_string();
  let info=self.current.recipe_json()?;let ext=info["format"].as_str().unwrap_or("").to_ascii_lowercase();
  if !["np3","ncp"].contains(&ext.as_str()){return Err("不支持的格式".into());}
  Ok((format!("edited-{}.{}", &token[..12],ext),self.current.serialize()?,source))
 }
 pub fn reset(&mut self,token:&str)->Result<Value>{self.require(token)?;self.replace_current(self.original.clone());self.review()}
 pub fn output(&self,token:&str,format:&str,bake:bool)->Result<Vec<u8>>{
  self.require(token)?;
  match format{
   "np3" if self.current.inspect()?["format"]=="NP3"=>self.current.serialize(),
   "ncp" if self.current.inspect()?["format"]=="NCP"=>self.current.serialize(),
   "json"=>serde_json::to_vec_pretty(&self.current.recipe_json()?).map_err(err),
   "xmp"=>{let info=self.current.inspect()?;if info["semantic_status"]=="flexible_color"{Ok(self.current.export_xmp(bake)?.into_bytes())}else{Ok(self.current.export_classic_xmp()?.into_bytes())}},
   _=>Err("输出格式与预设不兼容".into())
  }
 }
}
pub fn save_new(path:&Path,bytes:&[u8])->Result<()>{
 let mut f=fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(err)?;
 if let Err(e)=f.write_all(bytes).and_then(|_|f.flush()){drop(f);let _=fs::remove_file(path);return Err(err(e));}Ok(())
}
#[cfg(test)]mod tests{
 use super::*;use nikon_core::Record;
 #[test]fn curve_session_and_xmp(){
 let mut records=vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x200,payload:b"Test".to_vec()},Record{tag:0x300,payload:vec![0,32]}];
 for tag in [0x1900,0x1a00,0x1b00,0x1c00,0x1d00,0x1e00]{records.push(Record{tag,payload:vec![128,1]});}
 records.push(Record{tag:0x2000,payload:vec![128;20]});
 let c=Container{records};let mut d=Draft{original:c.clone(),current:c.clone(),name:"test.NP3".into(),undo:vec![],redo:vec![]};
 let token=d.review().unwrap()["token"].as_str().unwrap().to_string();
 let req=nikon_core::curve::CurveRequest::Add{points:vec![[0,0],[128,120],[255,255]]};
 assert_eq!(d.curve_preview(&token,&req).unwrap()["curve"]["point_count"],3);assert_eq!(d.current,c);
 assert!(d.curve_apply(&token,&req,false).is_err());
 let r=d.curve_apply(&token,&req,true).unwrap();assert_eq!(r["recipe"]["curve"]["point_count"],3);assert!(d.curve_preview(&token,&req).is_err());
 let t=r["token"].as_str().unwrap();let xml=r#"<rdf:Description xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:Saturation="20" crs:Exposure2012="1"/>"#;
 assert!(d.import_xmp(t,xml,true,false,true).is_err());
 let before=d.current.clone();let p=d.import_xmp(t,xml,false,false,false).unwrap();assert_eq!(p["applied"],false);assert_eq!(d.current,before);assert!(p["report"]["skipped"]["Exposure2012"].is_string());
 let p=d.import_xmp(t,xml,false,false,true).unwrap();assert_eq!(p["review"]["recipe"]["parameters"]["saturation"].as_f64(),Some(20.));assert_ne!(d.current,before);
 }
 #[test]fn history_and_snapshot(){
 let c=Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1900,payload:vec![128,1]}]};
 let mut d=Draft::from_bytes("base.NP3".into(),&c.serialize().unwrap()).unwrap();
 let t=d.review().unwrap()["token"].as_str().unwrap().to_string();
 let mut req=EditRequest::default();req.parameters.insert("contrast".into(),25.);
 let changed=d.edit(&t,&req).unwrap();let t2=changed["token"].as_str().unwrap();
 assert_eq!(changed["can_undo"],true);assert_eq!(d.snapshot(t2).unwrap().2,t);
 let undone=d.history(t2,false).unwrap();assert_eq!(undone["token"],t);assert_eq!(undone["can_redo"],true);
 let redone=d.history(&t,true).unwrap();assert_eq!(redone["token"],t2);
 d.history(t2,false).unwrap();req.parameters.insert("contrast".into(),30.);
 assert_eq!(d.edit(&t,&req).unwrap()["can_redo"],false);
 }
 #[test]fn session(){let c=Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x200,payload:b"Sample".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1900,payload:vec![128,1]},Record{tag:0x123456,payload:vec![9]}]};
 let mut d=Draft{original:c.clone(),current:c.clone(),name:"sample.NP3".into(),undo:vec![],redo:vec![]};let t=d.review().unwrap()["token"].as_str().unwrap().to_string();
 let mut r=EditRequest::default();r.parameters.insert("contrast".into(),20.);let review=d.edit(&t,&r).unwrap();assert_eq!(review["recipe"]["parameters"]["contrast"].as_f64(),Some(20.));assert_eq!(review["dirty"],true);assert!(d.edit(&t,&r).is_err());let t2=review["token"].as_str().unwrap();assert!(d.output(t2,"json",false).is_ok());assert!(d.output(t2,"ncp",false).is_err());d.reset(t2).unwrap();assert_eq!(d.current,c);
 let p=std::env::temp_dir().join(format!("nikon-editor-{}.NP3",std::process::id()));let _=fs::remove_file(&p);save_new(&p,&c.serialize().unwrap()).unwrap();assert!(save_new(&p,b"wrong").is_err());assert_eq!(Draft::open(&p).unwrap().current,c);fs::remove_file(p).unwrap();
 }
}

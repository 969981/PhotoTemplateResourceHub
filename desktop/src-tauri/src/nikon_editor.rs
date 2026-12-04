//! Independent, non-destructive Nikon preset session.
use crate::{Result,err};
use nikon_core::{Container,EditRequest};
use serde_json::{Value,json};
use std::{fs,io::{Read,Write},path::Path,sync::Mutex};
const MAX:u64=2_000_000;
#[derive(Default)]pub struct NikonState(pub Mutex<Option<Draft>>);
#[derive(Clone)]pub struct Draft{original:Container,current:Container,name:String}
impl Draft{
 pub fn open(path:&Path)->Result<Self>{
  let mut bytes=Vec::new();fs::File::open(path).map_err(err)?.take(MAX+1).read_to_end(&mut bytes).map_err(err)?;
  if bytes.len() as u64>MAX{return Err("预设超过 2 MB".into());}
  let c=Container::parse(&bytes)?;c.recipe_json()?;
  Ok(Self{original:c.clone(),current:c,name:path.file_name().unwrap_or_default().to_string_lossy().into_owned()})
 }
 pub fn review(&self)->Result<Value>{
  let info=self.current.recipe_json()?;let original=self.original.recipe_json()?;
  Ok(json!({"file_name":self.name,"token":info["sha256"],"dirty":info["sha256"]!=original["sha256"],"recipe":info}))
 }
 pub fn require(&self,token:&str)->Result<()>{if self.current.recipe_json()?["sha256"].as_str()!=Some(token){return Err("预设草稿已变化，请重新读取".into());}Ok(())}
 pub fn edit(&mut self,token:&str,request:&EditRequest)->Result<Value>{self.require(token)?;let next=self.current.edited(request)?;self.current=next;self.review()}
 pub fn reset(&mut self,token:&str)->Result<Value>{self.require(token)?;self.current=self.original.clone();self.review()}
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
 #[test]fn session(){let c=Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x200,payload:b"Sample".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1900,payload:vec![128,1]},Record{tag:0x123456,payload:vec![9]}]};
 let mut d=Draft{original:c.clone(),current:c.clone(),name:"sample.NP3".into()};let t=d.review().unwrap()["token"].as_str().unwrap().to_string();
 let mut r=EditRequest::default();r.parameters.insert("contrast".into(),20.);let review=d.edit(&t,&r).unwrap();assert_eq!(review["recipe"]["parameters"]["contrast"].as_f64(),Some(20.));assert_eq!(review["dirty"],true);assert!(d.edit(&t,&r).is_err());let t2=review["token"].as_str().unwrap();assert!(d.output(t2,"json",false).is_ok());assert!(d.output(t2,"ncp",false).is_err());d.reset(t2).unwrap();assert_eq!(d.current,c);
 let p=std::env::temp_dir().join(format!("nikon-editor-{}.NP3",std::process::id()));let _=fs::remove_file(&p);save_new(&p,&c.serialize().unwrap()).unwrap();assert!(save_new(&p,b"wrong").is_err());assert_eq!(Draft::open(&p).unwrap().current,c);fs::remove_file(p).unwrap();
 }
}

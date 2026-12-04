//! Independent authored recipe drafts, not Adobe XMP settings.
use crate::{Result,err};
use recipe_core::Parameters;
use serde::{Serialize,Deserialize};
use sha2::{Sha256,Digest};
use std::{collections::BTreeMap,fmt::Write,path::Path,io::Write as IoWrite};
pub const ALGORITHM:&str="display-rgb-recipe-v08-lut33";
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft{pub source:String,pub parameters:Parameters}
#[derive(Serialize)]
pub struct Field{pub key:String,pub name_zh:String,pub value:f64,pub min:f64,pub max:f64,pub step:f64}
#[derive(Serialize)]
pub struct Review{pub source:String,pub token:String,pub fields:Vec<Field>,pub parameters:Parameters}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shape{pub hsl:Vec<recipe_core::Band>,pub curves:recipe_core::Curves}
#[derive(Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Portable{pub schema_version:String,pub algorithm:String,pub name:String,pub input_color_space:String,pub output_color_space:String,pub recipe_sha256:String,pub draft:Draft}
const SCALARS:[(&str,&str,f64,f64);5]=[("exposure","曝光（EV）",-2.,2.),("contrast","对比度倍率",0.2,2.),("saturation","饱和度倍率",0.,2.),("lift","黑场抬升",0.,0.25),("skin_protection","肤色色相保护",0.,1.)];
const VECTORS:[(&str,&str,f64,f64);3]=[("gain","增益",0.5,1.5),("shadows","阴影",-0.2,0.2),("highlights","高光",-0.2,0.2)];
#[derive(Clone,Debug,Serialize)]
pub struct HistoryParent{pub local_id:String,pub recipe_sha256:String,pub name:String}
impl Draft{
 pub fn restore_history(id:&str,report:&serde_json::Value)->Result<(String,Self,HistoryParent)>{
  if report["schema_version"]!="1.0"||report["algorithm"]!=ALGORITHM||report["local_id"].as_str()!=Some(id){return Err("历史配方版本不兼容".into());}
  let name=validate_name(report["name"].as_str().ok_or("missing name")?)?;
  let draft:Draft=serde_json::from_value(report["draft"].clone()).map_err(err)?;
  draft.parameters.validate()?;
  let fingerprint=draft.token()?;
  if report["recipe_sha256"].as_str()!=Some(fingerprint.as_str())||format!("local:{:x}",Sha256::digest(draft.cube()?))!=id{return Err("历史配方与 LUT 哈希不一致".into());}
  Ok((name.clone(),draft,HistoryParent{local_id:id.into(),recipe_sha256:fingerprint,name}))
 }
 pub fn new(source:&str)->Result<Self>{
  let parameters=if source=="neutral"{Parameters{exposure:0.,contrast:1.,saturation:1.,lift:0.,gain:[1.;3],shadows:[0.;3],highlights:[0.;3],curves:Default::default(),hsl:vec![],skin_protection:0.}}
  else{recipe_core::catalog().map_err(err)?.recipes.into_iter().find(|r|r.id==source).ok_or("unknown built-in recipe")?.parameters};
  Ok(Self{source:source.into(),parameters})
 }
 pub fn token(&self)->Result<String>{Ok(format!("{:x}",Sha256::digest(serde_json::to_vec(&(ALGORITHM,self)).map_err(err)?)))}
 pub fn fields(&self)->Result<Vec<Field>>{
  let p=serde_json::to_value(&self.parameters).map_err(err)?;let mut out=Vec::new();
  for (key,name,min,max) in SCALARS{out.push(Field{key:key.into(),name_zh:name.into(),value:p[key].as_f64().ok_or("invalid scalar")?,min,max,step:0.01});}
  for (key,name,min,max) in VECTORS{for (i,c) in ["红","绿","蓝"].iter().enumerate(){out.push(Field{key:format!("{key}.{i}"),name_zh:format!("{name} · {c}"),value:p[key][i].as_f64().ok_or("invalid vector")?,min,max,step:0.005});}}
  Ok(out)
 }
 pub fn review(&self)->Result<Review>{Ok(Review{source:self.source.clone(),token:self.token()?,fields:self.fields()?,parameters:self.parameters.clone()})}
 pub fn edited(&self,changes:&BTreeMap<String,f64>)->Result<Self>{
  self.edited_full(changes,None)
 }
 pub fn edited_full(&self,changes:&BTreeMap<String,f64>,shape:Option<&Shape>)->Result<Self>{
  if changes.len()>14{return Err("too many changes".into());}
  let mut p=serde_json::to_value(&self.parameters).map_err(err)?;let fields=self.fields()?;
  for (key,v) in changes{
   let f=fields.iter().find(|f|&f.key==key).ok_or("unknown authored parameter")?;
   if !v.is_finite()||!(f.min..=f.max).contains(v){return Err(format!("参数超出范围：{}",f.name_zh));}
   if let Some((k,i))=key.split_once('.') {p[k][i.parse::<usize>().map_err(err)?]=serde_json::json!(v);}
   else{p[key.as_str()]=serde_json::json!(v);}
  }
  let mut parameters:Parameters=serde_json::from_value(p).map_err(err)?;if let Some(s)=shape{parameters.hsl=s.hsl.clone();parameters.curves=s.curves.clone();}parameters.validate()?;
  Ok(Self{source:self.source.clone(),parameters})
 }
 pub fn cube(&self)->Result<Vec<u8>>{
  self.cube_size(33)
 }
 pub fn cube_size(&self,n:usize)->Result<Vec<u8>>{
  let lut=self.parameters.generate(n)?;let mut out=format!("LUT_3D_SIZE {n}\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n");
  for [r,g,b] in lut.samples(){writeln!(&mut out,"{r:.6} {g:.6} {b:.6}").map_err(err)?;}Ok(out.into_bytes())
 }
}
impl Portable{
 pub fn new(d:&Draft,name:&str)->Result<Self>{
  d.parameters.validate()?;Ok(Self{schema_version:"1.0".into(),algorithm:ALGORITHM.into(),name:validate_name(name)?,input_color_space:"sRGB".into(),output_color_space:"sRGB".into(),recipe_sha256:d.token()?,draft:d.clone()})
 }
 pub fn decode(bytes:&[u8])->Result<Self>{
  if bytes.len()>256*1024{return Err("recipe JSON too large".into());}
  let p:Self=serde_json::from_slice(bytes).map_err(err)?;
  if p.schema_version!="1.0"||p.algorithm!=ALGORITHM||p.input_color_space!="sRGB"||p.output_color_space!="sRGB"||validate_name(&p.name)?!=p.name||p.draft.source.chars().count()>128||p.draft.source.chars().any(char::is_control){return Err("unsupported recipe document".into());}
  p.draft.parameters.validate()?;if p.draft.token()?!=p.recipe_sha256{return Err("recipe fingerprint mismatch".into());}Ok(p)
 }
}
pub fn write_new(path:&Path,data:&[u8])->Result<()>{
 let mut file=std::fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(err)?;
 let result=file.write_all(data).and_then(|_|file.sync_all());drop(file);
 if let Err(e)=result{let _=std::fs::remove_file(path);return Err(err(e));}Ok(())
}
pub fn validate_name(name:&str)->Result<String>{
 let s=name.trim();if s.is_empty()||s.chars().count()>80||s.chars().any(char::is_control){return Err("名称须为1–80个非控制字符".into());}Ok(s.into())
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn authored_shape_and_portable(){
  let d=Draft::new("neutral").unwrap();
  let shape=Shape{hsl:vec![recipe_core::Band{center:60.,width:40.,hue:-12.,saturation:0.2,lightness:0.04}],curves:recipe_core::Curves{all:Some(vec![[0.,0.],[0.5,0.6],[1.,1.]]),..Default::default()}};
  let edited=d.edited_full(&BTreeMap::new(),Some(&shape)).unwrap();
  assert_ne!(d.cube().unwrap(),edited.cube().unwrap());assert!(d.parameters.hsl.is_empty());
  let p=Portable::new(&edited,"银杏").unwrap();let data=serde_json::to_vec_pretty(&p).unwrap();let q=Portable::decode(&data).unwrap();assert_eq!(q.draft.cube().unwrap(),edited.cube().unwrap());
  for n in [17,33,65]{let bytes=edited.cube_size(n).unwrap();let text=std::str::from_utf8(&bytes).unwrap();assert_eq!(text.lines().count(),n*n*n+3);assert_eq!(lut_core::Lut::parse_cube(text).unwrap().size(),n);}
  let mut bad=shape.clone();bad.curves.all=Some(vec![[0.,0.],[0.,0.5],[1.,1.]]);assert!(d.edited_full(&BTreeMap::new(),Some(&bad)).is_err());
  let mut v:serde_json::Value=serde_json::from_slice(&data).unwrap();v["draft"]["parameters"]["exposure"]=serde_json::json!(1.);assert!(Portable::decode(&serde_json::to_vec(&v).unwrap()).is_err());
  let dir=std::env::temp_dir().join(format!("ptr-portable-{}",std::process::id()));std::fs::create_dir_all(&dir).unwrap();let file=dir.join("recipe.json");let _=std::fs::remove_file(&file);
  write_new(&file,&data).unwrap();assert!(write_new(&file,b"bad").is_err());assert_eq!(std::fs::read(&file).unwrap(),data);std::fs::remove_dir_all(dir).unwrap();
 }
 #[test]fn neutral_and_builtin(){
  let d=Draft::new("neutral").unwrap();assert_eq!(d.fields().unwrap().len(),14);
  let lut=d.parameters.generate(33).unwrap();assert_eq!(lut.sample([0.25,0.5,0.75]).unwrap(),[0.25,0.5,0.75]);
  let b=Draft::new("korean-cream-v2").unwrap();let e=b.edited(&BTreeMap::from([("exposure".into(),0.6),("gain.2".into(),1.1)])).unwrap();
  assert_ne!(b.cube().unwrap(),e.cube().unwrap());assert_eq!(serde_json::to_value(&b.parameters.curves).unwrap(),serde_json::to_value(&e.parameters.curves).unwrap());assert_eq!(serde_json::to_value(&b.parameters.hsl).unwrap(),serde_json::to_value(&e.parameters.hsl).unwrap());
  assert!(b.edited(&BTreeMap::from([("gain.3".into(),1.)])).is_err());assert!(b.edited(&BTreeMap::from([("exposure".into(),3.)])).is_err());assert!(Draft::new("unknown").is_err());
 }
}

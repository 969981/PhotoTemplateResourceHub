//! Independent authored recipe drafts, not Adobe XMP settings.
use crate::{Result,err};
use recipe_core::Parameters;
use serde::{Serialize,Deserialize};
use sha2::{Sha256,Digest};
use std::{collections::BTreeMap,fmt::Write};
pub const ALGORITHM:&str="display-rgb-recipe-v08-lut33";
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft{pub source:String,pub parameters:Parameters}
#[derive(Serialize)]
pub struct Field{pub key:String,pub name_zh:String,pub value:f64,pub min:f64,pub max:f64,pub step:f64}
#[derive(Serialize)]
pub struct Review{pub source:String,pub token:String,pub fields:Vec<Field>,pub parameters:Parameters}
const SCALARS:[(&str,&str,f64,f64);5]=[("exposure","曝光（EV）",-2.,2.),("contrast","对比度倍率",0.2,2.),("saturation","饱和度倍率",0.,2.),("lift","黑场抬升",0.,0.25),("skin_protection","肤色色相保护",0.,1.)];
const VECTORS:[(&str,&str,f64,f64);3]=[("gain","增益",0.5,1.5),("shadows","阴影",-0.2,0.2),("highlights","高光",-0.2,0.2)];
impl Draft{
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
  if changes.len()>14{return Err("too many changes".into());}
  let mut p=serde_json::to_value(&self.parameters).map_err(err)?;let fields=self.fields()?;
  for (key,v) in changes{
   let f=fields.iter().find(|f|&f.key==key).ok_or("unknown authored parameter")?;
   if !v.is_finite()||!(f.min..=f.max).contains(v){return Err(format!("参数超出范围：{}",f.name_zh));}
   if let Some((k,i))=key.split_once('.') {p[k][i.parse::<usize>().map_err(err)?]=serde_json::json!(v);}
   else{p[key.as_str()]=serde_json::json!(v);}
  }
  let parameters:Parameters=serde_json::from_value(p).map_err(err)?;parameters.validate()?;
  Ok(Self{source:self.source.clone(),parameters})
 }
 pub fn cube(&self)->Result<Vec<u8>>{
  let lut=self.parameters.generate(33)?;let mut out=String::from("LUT_3D_SIZE 33\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n");
  for [r,g,b] in lut.samples(){writeln!(&mut out,"{r:.6} {g:.6} {b:.6}").map_err(err)?;}Ok(out.into_bytes())
 }
}
pub fn validate_name(name:&str)->Result<String>{
 let s=name.trim();if s.is_empty()||s.chars().count()>80||s.chars().any(char::is_control){return Err("名称须为1–80个非控制字符".into());}Ok(s.into())
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn neutral_and_builtin(){
  let d=Draft::new("neutral").unwrap();assert_eq!(d.fields().unwrap().len(),14);
  let lut=d.parameters.generate(33).unwrap();assert_eq!(lut.sample([0.25,0.5,0.75]).unwrap(),[0.25,0.5,0.75]);
  let b=Draft::new("korean-cream-v2").unwrap();let e=b.edited(&BTreeMap::from([("exposure".into(),0.6),("gain.2".into(),1.1)])).unwrap();
  assert_ne!(b.cube().unwrap(),e.cube().unwrap());assert_eq!(serde_json::to_value(&b.parameters.curves).unwrap(),serde_json::to_value(&e.parameters.curves).unwrap());assert_eq!(serde_json::to_value(&b.parameters.hsl).unwrap(),serde_json::to_value(&e.parameters.hsl).unwrap());
  assert!(b.edited(&BTreeMap::from([("gain.3".into(),1.)])).is_err());assert!(b.edited(&BTreeMap::from([("exposure".into(),3.)])).is_err());assert!(Draft::new("unknown").is_err());
 }
}

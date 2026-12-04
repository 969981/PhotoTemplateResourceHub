//! Response characterization of our experimental renderer, not Nikon calibration.
use crate::{Result,nikon_direct,nikon_similarity};
use nikon_core::{Container,Record,EditRequest};
use serde_json::{Value,json};
use std::collections::BTreeMap;
const BASE:[(&str,u32);6]=[("contrast",0x1900),("highlights",0x1a00),("shadows",0x1b00),("whites",0x1c00),("blacks",0x1d00),("saturation",0x1e00)];
const DETAIL:[(&str,u32);3]=[("sharpening",0x600),("mid_range_sharpening",0x1600),("clarity",0x700)];
const CHANNELS:[&str;8]=["red","orange","yellow","green","cyan","blue","purple","magenta"];
const ZONES:[&str;3]=["highlights","midtones","shadows"];
fn fixture(grade:bool)->Container{
 let mut records=vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x200,payload:b"Sensitivity".to_vec()},Record{tag:0x300,payload:vec![0,32]}];
 for (_,tag) in BASE{records.push(Record{tag,payload:vec![128,1]});}
 for (_,tag) in DETAIL{records.push(Record{tag,payload:vec![128,4]});}
 records.push(Record{tag:0x1f00,payload:vec![128;28]});
 let mut g=vec![128;20];
 for (i,h) in [40u16,150,250].into_iter().enumerate(){g[i*4]=(h>>8)as u8;g[i*4+1]=h as u8;g[i*4+2]=if grade{158}else{128};}
 g[16]=178;records.push(Record{tag:0x2000,payload:g});
 Container{records}
}
fn rgb(c:&Container)->Result<Vec<f32>>{
 let(cube,_)=nikon_direct::prepare(&c.serialize()?,17)?;
 let local=crate::catalog::parse_local(&cube,"sensitivity","cube")?;
 Ok(local.lut.samples().iter().flatten().copied().collect())
}
fn detail(c:&Container)->Result<Vec<f32>>{nikon_similarity::spatial_response(&c.serialize()?)}
fn metrics(a:&[f32],b:&[f32])->Result<Value>{
 if a.len()!=b.len()||a.is_empty(){return Err("invalid response vectors".into());}
 let mut sum=0.;let mut max=0.0f64;let mut changed=0;
 for(&x,&y)in a.iter().zip(b){if !x.is_finite()||!y.is_finite(){return Err("invalid response sample".into());}let d=(f64::from(x)-f64::from(y)).abs();sum+=d*d;max=max.max(d);changed+=usize::from(d>0.);}
 Ok(json!({"rms":(sum/a.len()as f64).sqrt(),"max_abs":max,"changed_values":changed,"values":a.len()}))
}
fn perturb(c:&Container,key:&str,value:f64,color:bool)->Result<Container>{
 let mut req=EditRequest::default();
 if color{req.colors.insert(key.into(),value as i32);}else{req.parameters.insert(key.into(),value);}
 c.edited(&req)
}
fn case(c:&Container,baseline:&[f32],key:&str,block:&str,center:f64,lo:f64,hi:f64,color:bool,space:bool)->Result<Value>{
 let a=perturb(c,key,lo,color)?;let b=perturb(c,key,hi,color)?;
 let response=if space{detail}else{rgb};
 let x=response(&a)?;let y=response(&b)?;
 Ok(json!({"field":key,"block":block,"center":center,"low":lo,"high":hi,"low_vs_baseline":metrics(baseline,&x)?,"high_vs_baseline":metrics(baseline,&y)?,"low_vs_high":metrics(&x,&y)?,"baseline_context":if block=="grading"{"three zones chroma 30, hues 40/150/250, blending 50"}else{"neutral fixture"},"response_units":if space{"V2 encoded spatial probes"}else{"normalized display RGB channel values"}}))
}
/// 44 decoded controls, one changed at a time, through the actual edit API.
/// Grade hue/blending/balance require nonzero chroma context to be observable.
pub fn sensitivity()->Result<Value>{
 let neutral=fixture(false);let graded=fixture(true);
 let rgb0=rgb(&neutral)?;let rgb1=rgb(&graded)?;let spatial0=detail(&neutral)?;
 let mut rows=Vec::new();
 for (key,_)in BASE{rows.push(case(&neutral,&rgb0,key,"global",0.,-30.,30.,false,false)?);}
 for channel in CHANNELS{for field in ["hue","chroma","brightness"]{rows.push(case(&neutral,&rgb0,&format!("blender.{channel}.{field}"),"hsl",0.,-30.,30.,true,false)?);}}
 for (i,zone)in ZONES.into_iter().enumerate(){
  let hue=[40.,150.,250.][i];
  rows.push(case(&graded,&rgb1,&format!("grading.{zone}.hue"),"grading",hue,hue-30.,hue+30.,true,false)?);
  rows.push(case(&graded,&rgb1,&format!("grading.{zone}.chroma"),"grading",30.,0.,60.,true,false)?);
  rows.push(case(&graded,&rgb1,&format!("grading.{zone}.brightness"),"grading",0.,-30.,30.,true,false)?);
 }
 rows.push(case(&graded,&rgb1,"grading.blending","grading",50.,20.,80.,true,false)?);
 rows.push(case(&graded,&rgb1,"grading.balance","grading",0.,-30.,30.,true,false)?);
 for (key,_)in DETAIL{rows.push(case(&neutral,&spatial0,key,"spatial",0.,-2.,2.,false,true)?);}
 let responsive=rows.iter().filter(|r|r["low_vs_high"]["rms"].as_f64().unwrap_or(0.)>0.).count();
 Ok(json!({"algorithm":"nikon-response-characterization-v1","renderer":nikon_direct::ALGORITHM,"fields":rows.len(),"responsive_fields":responsive,"rgb_grid":17,"rgb_values_per_case":14739,"spatial_values_per_case":48,"rows":rows,"warning":"Synthetic one-factor-at-a-time tests of this renderer only. Spatial and RGB units differ; RMS is not a camera error or perceptual score. No camera measurements."}))
}
/// A read-only raw evidence inventory. A valid filter enum alone is not
/// proof that an unknown classic base is an actual monochrome profile.
pub fn classic_evidence(items:&[(String,Vec<u8>)])->Result<Value>{
 let mut counts=BTreeMap::<String,usize>::new();let mut rows=Vec::new();let mut unknown=0;let mut ambiguous=0;
 for (file,bytes) in items{
  let info=Container::parse(bytes)?.recipe_json()?;
  if !matches!(info["semantic_status"].as_str(),Some("classic_np3_candidate"|"legacy_ncp_candidate")){continue;}
  let classic=&info["classic"];let code=classic["base_code"].as_str().unwrap_or("missing");
  *counts.entry(code.into()).or_default()+=1;
  let filter=&classic["fields"]["filter_effect"];let tone=&classic["fields"]["toning_type"];
  let strength=&classic["fields"]["toning_strength"];
  let valid_filter=filter["state"]=="numeric"&&filter["raw"].as_u64().is_some_and(|v|(128..=132).contains(&v));
  let known=classic["base_name"].is_string();
  if !known{unknown+=1;}
  let risk=!known&&valid_filter;if risk{ambiguous+=1;}
  rows.push(json!({"sha256":info["sha256"],"file_name":file,"name":info["name"],"base_code":code,"base_name":classic["base_name"],"filter":filter,"toning":tone,"toning_strength":strength,"valid_filter_candidate":valid_filter,"unknown_base_with_filter":risk,"confidence":if known{"existing decoded base name"}else{"unknown base; no asserted profile name"}}));
 }
 Ok(json!({"classic_count":rows.len(),"base_histogram":counts,"unknown_base_count":unknown,"unknown_base_with_filter_count":ambiguous,"rows":rows,"warning":"Raw evidence only. Unknown base names and filter semantics are not established by this report; existing experimental renderer and cached index unchanged."}))
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn all_controls_response(){
  let r=sensitivity().unwrap();assert_eq!(r["fields"],44);assert_eq!(r["responsive_fields"],44);
  for row in r["rows"].as_array().unwrap(){
   assert!(row["low_vs_baseline"]["rms"].as_f64().unwrap()>0.,"no low response: {}",row["field"]);
   assert!(row["high_vs_baseline"]["rms"].as_f64().unwrap()>0.,"no high response: {}",row["field"]);
   println!("Nikon sensitivity: {}",json!({"field":row["field"],"block":row["block"],"low_rms":row["low_vs_baseline"]["rms"],"high_rms":row["high_vs_baseline"]["rms"],"span_rms":row["low_vs_high"]["rms"]}));
  }
  println!("Nikon sensitivity corpus: fields=44 responsive=44");
 }
 #[test]fn unknown_base_not_renamed(){
  let c=Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x300,payload:vec![8,15]},Record{tag:0xc00,payload:vec![132,0]}]};
  let r=classic_evidence(&[("test".into(),c.serialize().unwrap())]).unwrap();
  assert_eq!(r["unknown_base_count"],1);assert_eq!(r["unknown_base_with_filter_count"],1);assert!(r["rows"][0]["base_name"].is_null());
 }
}

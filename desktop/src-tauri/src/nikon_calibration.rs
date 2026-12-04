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

#[derive(Clone,Copy)]
struct Factor{key:&'static str,low:f64,high:f64,color:bool}
const fn factor(key:&'static str,low:f64,high:f64,color:bool)->Factor{Factor{key,low,high,color}}
/// Mixed finite difference, with both controls varied at two levels.
/// No claim of statistical independence or perceptual calibration.
fn interaction_case(c:&Container,a:Factor,b:Factor,space:bool)->Result<Value>{
 let response=if space{detail}else{rgb};
 let ca=perturb(c,a.key,a.low,a.color)?;
 let cb=perturb(c,a.key,a.high,a.color)?;
 let x00=response(&perturb(&ca,b.key,b.low,b.color)?)?;
 let x01=response(&perturb(&ca,b.key,b.high,b.color)?)?;
 let x10=response(&perturb(&cb,b.key,b.low,b.color)?)?;
 let x11=response(&perturb(&cb,b.key,b.high,b.color)?)?;
 let n=x00.len();
 if n==0||[x01.len(),x10.len(),x11.len()].iter().any(|&m|m!=n){return Err("interaction response length mismatch".into());}
 let mut sum=0.;let mut max=0.0f64;let mut over=0usize;
 for i in 0..n{
  let residual=f64::from(x11[i])-f64::from(x10[i])-f64::from(x01[i])+f64::from(x00[i]);
  if !residual.is_finite(){return Err("nonfinite interaction residual".into());}
  sum+=residual*residual;max=max.max(residual.abs());over+=usize::from(residual.abs()>0.0001);
 }
 Ok(json!({"factor_a":{"field":a.key,"low":a.low,"high":a.high},"factor_b":{"field":b.key,"low":b.low,"high":b.high},"response_units":if space{"V2 encoded spatial probes"}else{"normalized display RGB channel values"},"samples":n,"interaction_rms":(sum/n as f64).sqrt(),"max_abs_residual":max,"values_above_0_0001":over,"a_at_b_low":metrics(&x00,&x10)?,"a_at_b_high":metrics(&x01,&x11)?,"b_at_a_low":metrics(&x00,&x01)?,"b_at_a_high":metrics(&x10,&x11)?}))
}
pub fn interactions()->Result<Value>{
 let neutral=fixture(false);let graded=fixture(true);
 let pairs=[
 (factor("contrast",-30.,30.,false),factor("saturation",-30.,30.,false),false,false),
 (factor("highlights",-30.,30.,false),factor("whites",-30.,30.,false),false,false),
 (factor("shadows",-30.,30.,false),factor("blacks",-30.,30.,false),false,false),
 (factor("contrast",-30.,30.,false),factor("blender.red.brightness",-30.,30.,true),false,false),
 (factor("saturation",-30.,30.,false),factor("blender.red.chroma",-30.,30.,true),false,false),
 (factor("blender.red.hue",-30.,30.,true),factor("blender.orange.hue",-30.,30.,true),false,false),
 (factor("blender.blue.hue",-30.,30.,true),factor("blender.blue.chroma",-30.,30.,true),false,false),
 (factor("grading.highlights.hue",10.,70.,true),factor("grading.highlights.chroma",0.,60.,true),true,false),
 (factor("grading.blending",20.,80.,true),factor("grading.balance",-30.,30.,true),true,false),
 (factor("grading.shadows.brightness",-30.,30.,true),factor("grading.midtones.brightness",-30.,30.,true),true,false),
 (factor("contrast",-30.,30.,false),factor("grading.balance",-30.,30.,true),true,false),
 (factor("sharpening",-2.,2.,false),factor("mid_range_sharpening",-2.,2.,false),false,true),
 (factor("sharpening",-2.,2.,false),factor("clarity",-2.,2.,false),false,true),
 (factor("mid_range_sharpening",-2.,2.,false),factor("clarity",-2.,2.,false),false,true),
 ];
 let mut rows=Vec::new();
 for (a,b,grade,space) in pairs{
  let mut r=interaction_case(if grade{&graded}else{&neutral},a,b,space)?;
  r["baseline_context"]=json!(if grade{"three zones chroma 30, hues 40/150/250, blending 50"}else{"neutral fixture"});rows.push(r);
 }
 let above=rows.iter().filter(|r|r["values_above_0_0001"].as_u64().unwrap_or(0)>0).count();
 Ok(json!({"algorithm":"nikon-factorial-response-v1","pairs":rows.len(),"evaluations":rows.len()*4,"rgb_pairs":11,"spatial_pairs":3,"residual_threshold":0.0001,"pairs_with_residual_above_threshold":above,"rows":rows,"warning":"Four-corner synthetic response tests. Residual = f(high,high) - f(high,low) - f(low,high) + f(low,low). Nonzero may reflect clipping, quantization, or nonlinear stages. RGB and spatial units are not comparable; this is not Nikon camera calibration."}))
}


const SIGNED:[f64;9]=[-100.,-75.,-50.,-25.,0.,25.,50.,75.,100.];
const HUE:[f64;9]=[0.,45.,90.,135.,180.,225.,270.,315.,360.];
const BLEND:[f64;9]=[0.,12.,25.,38.,50.,62.,75.,88.,100.];
const SHARP:[f64;9]=[-3.,-1.5,0.,1.5,3.,4.5,6.,7.5,9.];
const DETAIL_RANGE:[f64;9]=[-5.,-3.75,-2.5,-1.25,0.,1.25,2.5,3.75,5.];
/// Nine samples including each declared endpoint. Not an exhaustive scan of
/// every integer or quarter-step. Measure output boundary occupancy, not
/// whether a specific internal clipping stage was triggered.
fn scan_case(c:&Container,baseline:&[f32],key:&str,block:&str,levels:&[f64;9],color:bool,space:bool,center:f64)->Result<Value>{
 let response=if space{detail}else{rgb};
 let mut vectors=Vec::with_capacity(levels.len());
 for &v in levels{vectors.push(response(&perturb(c,key,v,color)?)?);}
 let mut points=Vec::new();let mut max_residual=0.0f64;let mut max_rms=0.0f64;let mut flat=0usize;
 let first=&vectors[0];let last=&vectors[8];let span=levels[8]-levels[0];
 for (i,values) in vectors.iter().enumerate(){
  let from_baseline=metrics(baseline,values)?;
  let rms=from_baseline["rms"].as_f64().ok_or("missing RMS")?;
  max_rms=max_rms.max(rms);
  let fraction=(levels[i]-levels[0])/span;
  let residual=(values.iter().zip(first).zip(last).map(|((&v,&a),&b)|{
   let expected=f64::from(a)+(f64::from(b)-f64::from(a))*fraction;
   (f64::from(v)-expected).powi(2)
  }).sum::<f64>()/values.len()as f64).sqrt();
  max_residual=max_residual.max(residual);
  let adjacent=if i==0{None}else{Some(metrics(&vectors[i-1],values)?)};
  let step_rms=adjacent.as_ref().and_then(|x|x["rms"].as_f64());
  if step_rms==Some(0.){flat+=1;}
  let low=values.iter().filter(|&&v|v<=0.000001).count();
  let high=values.iter().filter(|&&v|v>=0.999999).count();
  points.push(json!({"value":levels[i],"baseline_rms":rms,"adjacent_rms":step_rms,"adjacent_rms_per_unit":step_rms.map(|v|v/(levels[i]-levels[i-1])),"endpoint_chord_residual_rms":residual,"low_boundary_channels":if space{None}else{Some(low)},"high_boundary_channels":if space{None}else{Some(high)},"channel_count":values.len()}));
 }
 Ok(json!({"field":key,"block":block,"baseline_value":center,"range":[levels[0],levels[8]],"points":points,"max_baseline_rms":max_rms,"max_chord_residual_rms":max_residual,"flat_intervals":flat,"endpoint_rms":metrics(first,last)?["rms"],"cyclic_hue":block=="grading"&&key.ends_with(".hue"),"units":if space{"V2 encoded spatial probes"}else{"normalized display RGB channel values"},"baseline_context":if block=="grading"{"three zones chroma 30, hues 40/150/250, blending 50"}else{"neutral fixture"}}))
}
pub fn response_scan()->Result<Value>{
 let neutral=fixture(false);let graded=fixture(true);
 let rgb0=rgb(&neutral)?;let rgb1=rgb(&graded)?;let spatial0=detail(&neutral)?;
 let mut rows=Vec::new();
 for (key,_)in BASE{rows.push(scan_case(&neutral,&rgb0,key,"global",&SIGNED,false,false,0.)?);}
 for channel in CHANNELS{for field in ["hue","chroma","brightness"]{rows.push(scan_case(&neutral,&rgb0,&format!("blender.{channel}.{field}"),"hsl",&SIGNED,true,false,0.)?);}}
 for (i,zone)in ZONES.into_iter().enumerate(){
  rows.push(scan_case(&graded,&rgb1,&format!("grading.{zone}.hue"),"grading",&HUE,true,false,[40.,150.,250.][i])?);
  rows.push(scan_case(&graded,&rgb1,&format!("grading.{zone}.chroma"),"grading",&SIGNED,true,false,30.)?);
  rows.push(scan_case(&graded,&rgb1,&format!("grading.{zone}.brightness"),"grading",&SIGNED,true,false,0.)?);
 }
 rows.push(scan_case(&graded,&rgb1,"grading.blending","grading",&BLEND,true,false,50.)?);
 rows.push(scan_case(&graded,&rgb1,"grading.balance","grading",&SIGNED,true,false,0.)?);
 for (key,_)in DETAIL{rows.push(scan_case(&neutral,&spatial0,key,"spatial",if key=="sharpening"{&SHARP}else{&DETAIL_RANGE},false,true,0.)?);}
 let responsive=rows.iter().filter(|r|r["max_baseline_rms"].as_f64().unwrap_or(0.)>0.).count();
 let flat=rows.iter().map(|r|r["flat_intervals"].as_u64().unwrap_or(0)).sum::<u64>();
 Ok(json!({"algorithm":"nikon-nine-level-response-v1","fields":rows.len(),"levels_per_field":9,"evaluations":rows.len()*9,"responsive_fields":responsive,"flat_intervals":flat,"rows":rows,"warning":"Nine-level sampled range, not every allowed step. Chord residual measures deviation from linear interpolation of endpoint vectors; cyclic hue is periodic, not a scalar linearity claim. Boundary occupancy is not proof of clipping. RGB and spatial units differ. Synthetic renderer only; not Nikon camera calibration."}))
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
 #[test]fn factorial_responses(){
 let r=interactions().unwrap();assert_eq!(r["pairs"],14);assert_eq!(r["evaluations"],56);
 let rows=r["rows"].as_array().unwrap();assert_eq!(rows.len(),14);
 for row in rows{
  assert!(row["interaction_rms"].as_f64().unwrap().is_finite());
  assert!(row["max_abs_residual"].as_f64().unwrap()>=row["interaction_rms"].as_f64().unwrap());
  assert!(row["samples"]==14739||row["samples"]==48);
  println!("Nikon factorial response: {}",json!({"a":row["factor_a"]["field"],"b":row["factor_b"]["field"],"rms":row["interaction_rms"],"max":row["max_abs_residual"],"over_threshold":row["values_above_0_0001"],"units":row["response_units"]}));
 }
 assert!(r["pairs_with_residual_above_threshold"].as_u64().unwrap()>0);
 println!("Nikon factorial corpus: pairs=14 evaluations=56 above_threshold={}",r["pairs_with_residual_above_threshold"]);
 }
 #[test]#[ignore="explicit nine-level response sweep"]fn full_response_scan(){
 let r=response_scan().unwrap();assert_eq!(r["fields"],44);assert_eq!(r["evaluations"],396);assert_eq!(r["responsive_fields"],44);
 for row in r["rows"].as_array().unwrap(){
  let points=row["points"].as_array().unwrap();assert_eq!(points.len(),9);
  assert_eq!(points[0]["value"],row["range"][0]);assert_eq!(points[8]["value"],row["range"][1]);
  assert!(points.windows(2).all(|p|p[0]["value"].as_f64()<p[1]["value"].as_f64()));
  assert!(points[0]["adjacent_rms"].is_null());assert!(points.iter().all(|p|p["baseline_rms"].as_f64().unwrap().is_finite()&&p["endpoint_chord_residual_rms"].as_f64().unwrap().is_finite()));
  assert!(points[0]["endpoint_chord_residual_rms"].as_f64().unwrap()<1e-10);assert!(points[8]["endpoint_chord_residual_rms"].as_f64().unwrap()<1e-10);
  if row["block"]=="spatial"{assert!(points.iter().all(|p|p["low_boundary_channels"].is_null()));}else{assert!(points.iter().all(|p|p["low_boundary_channels"].as_u64().unwrap()+p["high_boundary_channels"].as_u64().unwrap()<=14739));}
  println!("Nikon response scan: {}",json!({"field":row["field"],"block":row["block"],"max_rms":row["max_baseline_rms"],"max_chord_residual":row["max_chord_residual_rms"],"flat_intervals":row["flat_intervals"],"endpoint_rms":row["endpoint_rms"]}));
 }
 println!("Nikon response scan corpus: fields=44 evaluations=396 responsive=44 flat_intervals={}",r["flat_intervals"]);
 }
 #[test]fn unknown_base_not_renamed(){
  let c=Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x300,payload:vec![8,15]},Record{tag:0xc00,payload:vec![132,0]}]};
  let r=classic_evidence(&[("test".into(),c.serialize().unwrap())]).unwrap();
  assert_eq!(r["unknown_base_count"],1);assert_eq!(r["unknown_base_with_filter_count"],1);assert!(r["rows"][0]["base_name"].is_null());
 }
}

//! Aligned reference-image measurements. No camera data is bundled.
use crate::{Result,err};
use serde::{Deserialize,Serialize};
use serde_json::{Value,json};
use std::{path::{Path,Component},fs,io::Read,collections::BTreeSet};
use sha2::{Digest,Sha256};
use image::DynamicImage;
const MAX_PIXELS:u64=60_000_000;
#[derive(Debug,Clone,Deserialize,Serialize)]
#[serde(deny_unknown_fields)]
pub struct Asset{pub file:String,pub sha256:String}
#[derive(Debug,Clone,Deserialize,Serialize)]
#[serde(deny_unknown_fields)]
pub struct Region{pub id:String,pub x:u32,pub y:u32,pub width:u32,pub height:u32}
#[derive(Debug,Clone,Deserialize,Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest{
 pub schema_version:String,pub dataset_id:String,pub reference_origin:String,pub camera:String,pub firmware:String,pub reference_software:String,pub capture_notes:String,
 pub source:Asset,pub reference:Asset,pub preset:Asset,pub width:u32,pub height:u32,pub assume_srgb_if_missing:bool,pub alignment_confirmed:bool,pub regions:Vec<Region>
}
fn sha(s:&str)->bool{s.len()==64&&s.bytes().all(|v|v.is_ascii_digit()||(b'a'..=b'f').contains(&v))}
fn basename(s:&str)->bool{
 !s.is_empty()&&!s.chars().any(|c|matches!(c,'/'|'\\'|':'))&&matches!(Path::new(s).components().next(),Some(Component::Normal(_)))&&Path::new(s).components().count()==1
}
impl Manifest{
 fn validate(&self)->Result<()>{
  if self.schema_version!="nikon-reference-v1"||!["nikon_camera","nx_studio","synthetic_test"].contains(&self.reference_origin.as_str())||!self.alignment_confirmed{return Err("invalid schema, reference origin, or alignment not confirmed".into());}
  if [&self.dataset_id,&self.camera,&self.firmware,&self.reference_software,&self.capture_notes].iter().any(|s|s.trim().is_empty()||s.len()>4096){return Err("missing or oversized capture metadata".into());}
  let n=u64::from(self.width)*u64::from(self.height);
  if n==0||n>MAX_PIXELS||self.regions.is_empty()||self.regions.len()>128{return Err("invalid dimensions or region count".into());}
  for a in [&self.source,&self.reference,&self.preset]{if !basename(&a.file)||!sha(&a.sha256){return Err("asset requires local basename and lowercase SHA-256".into());}}
  let mut ids=BTreeSet::new();let mut area=0u64;
  for r in &self.regions{
   if r.id.trim().is_empty()||r.id.len()>128||!ids.insert(&r.id)||r.width==0||r.height==0||r.x.checked_add(r.width).is_none_or(|v|v>self.width)||r.y.checked_add(r.height).is_none_or(|v|v>self.height){return Err("invalid ROI identity or bounds".into());}
   area+=u64::from(r.width)*u64::from(r.height);
   if area>MAX_PIXELS{return Err("total ROI area exceeds 60 million pixels".into());}
  }
  Ok(())
 }
}
fn asset_path(root:&Path,a:&Asset,max:u64)->Result<std::path::PathBuf>{
 let p=root.join(&a.file);let m=fs::symlink_metadata(&p).map_err(err)?;
 if !m.file_type().is_file()||m.len()>max{return Err("asset must be a regular bounded file, no symlinks".into());}
 if crate::hash_file(&p)?!=a.sha256{return Err(format!("asset SHA-256 mismatch: {}",a.file));}Ok(p)
}
fn decode(root:&Path,a:&Asset,m:&Manifest)->Result<color_core::Managed>{
 let p=asset_path(root,a,250_000_000)?;
 // Check declared image dimensions before decode; orientation may swap axes.
 let (w,h)=image::ImageReader::open(&p).map_err(err)?.with_guessed_format().map_err(err)?.into_dimensions().map_err(err)?;
 if u64::from(w)*u64::from(h)>MAX_PIXELS{return Err("image pixel limit exceeded".into());}
 let policy=if m.assume_srgb_if_missing{color_core::Policy::AssumeSrgbIfMissing}else{color_core::Policy::RequireEmbedded};
 let out=color_core::open(&p,policy).map_err(err)?;
 if crate::hash_file(&p)?!=a.sha256{return Err("asset changed during decode".into());}
 if out.image.width()!=m.width||out.image.height()!=m.height{return Err("oriented image dimensions do not match manifest; no automatic resampling".into());}Ok(out)
}
fn lab(v:[f64;3])->[f64;3]{
 let linear=v.map(|x|if x<=0.04045{x/12.92}else{((x+0.055)/1.055).powf(2.4)});
 let [r,g,b]=linear;
 let xyz=[(0.4124564*r+0.3575761*g+0.1804375*b)/0.95047,0.2126729*r+0.7151522*g+0.0721750*b,(0.0193339*r+0.1191920*g+0.9503041*b)/1.08883];
 let [x,y,z]=xyz.map(|v|if v>216./24389.{v.cbrt()}else{(24389./27.*v+16.)/116.});
 [116.*y-16.,500.*(x-y),200.*(y-z)]
}

/// CIEDE2000 with kL=kC=kH=1; input Lab must share a reference white.
/// Formula and supplementary validation: Sharma, Wu, Dalal (2005).
fn delta_e00(a:[f64;3],b:[f64;3])->f64{
 let [l1,a1,b1]=a;let [l2,a2,b2]=b;
 let c1=a1.hypot(b1);let c2=a2.hypot(b2);let c=(c1+c2)/2.;
 let p=c.powi(7);let g=0.5*(1.-(p/(p+25_f64.powi(7))).sqrt());
 let ap1=(1.+g)*a1;let ap2=(1.+g)*a2;
 let cp1=ap1.hypot(b1);let cp2=ap2.hypot(b2);
 let hue=|x:f64,y:f64|if x==0.&&y==0.{0.}else{y.atan2(x).to_degrees().rem_euclid(360.)};
 let h1=hue(ap1,b1);let h2=hue(ap2,b2);
 let dl=l2-l1;let dc=cp2-cp1;
 let diff=h2-h1;
 let dh=if cp1*cp2==0.{0.}else if diff.abs()<=180.{diff}else if diff>180.{diff-360.}else{diff+360.};
 let d_h=2.*(cp1*cp2).sqrt()*(dh/2.).to_radians().sin();
 let lm=(l1+l2)/2.;let cm=(cp1+cp2)/2.;
 let hm=if cp1*cp2==0.{h1+h2}else if (h1-h2).abs()<=180.{(h1+h2)/2.}else if h1+h2<360.{(h1+h2+360.)/2.}else{(h1+h2-360.)/2.};
 let cos=|d:f64|d.to_radians().cos();
 let t=1.-0.17*cos(hm-30.)+0.24*cos(2.*hm)+0.32*cos(3.*hm+6.)-0.20*cos(4.*hm-63.);
 let sl=1.+0.015*(lm-50.).powi(2)/(20.+(lm-50.).powi(2)).sqrt();
 let sc=1.+0.045*cm;let sh=1.+0.015*cm*t;
 let rotation=30.*(-((hm-275.)/25.).powi(2)).exp();
 let p=cm.powi(7);let rc=2.*(p/(p+25_f64.powi(7))).sqrt();
 let rt=-rc*(2.*rotation).to_radians().sin();
 let x=dl/sl;let y=dc/sc;let z=d_h/sh;
 (x*x+y*y+z*z+rt*y*z).max(0.).sqrt()
}

fn measure(a:&DynamicImage,b:&DynamicImage,roi:&Region)->Result<Value>{
 let a=a.as_rgba16().ok_or("expected normalized RGBA16")?;let b=b.as_rgba16().ok_or("expected normalized RGBA16")?;
 if a.dimensions()!=b.dimensions()||roi.width==0||roi.height==0||roi.x.checked_add(roi.width).is_none_or(|v|v>a.width())||roi.y.checked_add(roi.height).is_none_or(|v|v>a.height()){return Err("ROI geometry mismatch".into());}
 let mut av=[0.;3];let mut bv=[0.;3];let mut sq=[0.;3];let mut absolute=[0.;3];let mut max=0.0f64;
 let n=u64::from(roi.width)*u64::from(roi.height);
 for y in roi.y..roi.y+roi.height{for x in roi.x..roi.x+roi.width{
  let p=a.get_pixel(x,y);let q=b.get_pixel(x,y);
  if p[3]!=65535||q[3]!=65535{return Err("ROI contains nonopaque alpha".into());}
  for c in 0..3{let u=f64::from(p[c])/65535.;let v=f64::from(q[c])/65535.;let d=u-v;av[c]+=u;bv[c]+=v;sq[c]+=d*d;absolute[c]+=d.abs();max=max.max(d.abs());}
 }}
 let n_f=n as f64;let am=av.map(|v|v/n_f);let bm=bv.map(|v|v/n_f);
 let al=lab(am);let bl=lab(bm);let de=al.iter().zip(bl).map(|(x,y)|(x-y).powi(2)).sum::<f64>().sqrt();
 Ok(json!({"id":roi.id,"pixels":n,"rect":roi,"predicted_mean_srgb":am,"reference_mean_srgb":bm,"signed_mean_delta":std::array::from_fn::<_,3,_>(|i|am[i]-bm[i]),"channel_rmse":sq.map(|v|(v/n_f).sqrt()),"channel_mae":absolute.map(|v|v/n_f),"rgb_rmse":(sq.iter().sum::<f64>()/(3.*n_f)).sqrt(),"max_abs":max,"patch_mean_delta_e76_d65":de,"patch_mean_delta_e00_d65":delta_e00(al,bl)}))
}

const MODES:[&str;5]=["xmp","stored_curve","direct_color","direct_spatial","direct_full"];
struct Loaded{manifest:Manifest,manifest_sha:String,source:color_core::Managed,reference:color_core::Managed,preset:Vec<u8>}
fn load(path:&Path)->Result<Loaded>{load_bounded(path,MAX_PIXELS)}
fn load_bounded(path:&Path,max_pixels:u64)->Result<Loaded>{
 let mut bytes=Vec::new();fs::File::open(path).map_err(err)?.take(262145).read_to_end(&mut bytes).map_err(err)?;
 if bytes.len()>262144{return Err("manifest exceeds 256 KiB".into());}
 let m:Manifest=serde_json::from_slice(&bytes).map_err(err)?;m.validate()?;
 if u64::from(m.width)*u64::from(m.height)>max_pixels{return Err("fit dataset pixel budget exceeded".into());}
 let root=path.parent().ok_or("missing dataset directory")?;
 let source=decode(root,&m.source,&m)?;let reference=decode(root,&m.reference,&m)?;
 let p=asset_path(root,&m.preset,2_000_000)?;let preset=fs::read(p).map_err(err)?;
 if format!("{:x}",Sha256::digest(&preset))!=m.preset.sha256{return Err("preset changed during read".into());}
 Ok(Loaded{manifest:m,manifest_sha:format!("{:x}",Sha256::digest(&bytes)),source,reference,preset})
}
fn stats(rows:&[Value],key:&str)->Result<(f64,f64,f64)>{
 let mut v=rows.iter().map(|r|r[key].as_f64().filter(|x|x.is_finite()).ok_or("missing finite region metric")).collect::<std::result::Result<Vec<_>,_>>()?;
 v.sort_by(f64::total_cmp);let n=v.len();if n==0{return Err("no regions".into());}
 let median=if n%2==1{v[n/2]}else{(v[n/2-1]+v[n/2])/2.};
 Ok((v.iter().sum::<f64>()/n as f64,median,v[n-1]))
}
fn evaluate_loaded(d:&Loaded,mode:&str)->Result<Value>{
 if !MODES.contains(&mode){return Err("unknown Nikon render mode".into());}
 let m=&d.manifest;
 let (rendered,report)=crate::nikon_preview::render_image_mode(d.source.image.clone(),&m.preset.file,&d.preset,1.,mode)?;
 let rows=m.regions.iter().map(|r|measure(&rendered,&d.reference.image,r)).collect::<Result<Vec<_>>>()?;
 let (mean,median,max)=stats(&rows,"patch_mean_delta_e76_d65")?;
 let (mean00,median00,max00)=stats(&rows,"patch_mean_delta_e00_d65")?;
 let (rmse,_,_)=stats(&rows,"rgb_rmse")?;
 Ok(json!({"schema_version":"nikon-reference-report-v2","manifest_sha256":d.manifest_sha,"manifest":m,"mode":mode,"source_color_policy":d.source.source,"reference_color_policy":d.reference.source,"render_report":report,"regions":rows,"summary":{"region_count":rows.len(),"mean_region_rgb_rmse":rmse,"mean_patch_delta_e76_d65":mean,"median_patch_delta_e76_d65":median,"max_patch_delta_e76_d65":max,"mean_patch_delta_e00_d65":mean00,"median_patch_delta_e00_d65":median00,"max_patch_delta_e00_d65":max00},"warning":"Same-capture provenance and alignment are user assertions. Both Delta E metrics use encoded sRGB patch means converted to Lab D65, not per-pixel Delta E or D50. Region means are equally weighted. Pixel errors include all processing differences; no camera equivalence claim."}))
}
pub fn evaluate(path:&Path,mode:&str)->Result<Value>{evaluate_loaded(&load(path)?,mode)}
/// Decode and hash each asset once, then evaluate all five modes sequentially.
/// Preserve errors per mode and report all ties; never rank incomplete runs.
pub fn evaluate_all(path:&Path)->Result<Value>{
 let d=load(path)?;let mut results=Vec::new();let mut failures=Vec::new();
 for mode in MODES{match evaluate_loaded(&d,mode){Ok(r)=>results.push(r),Err(e)=>failures.push(json!({"mode":mode,"error":e}))}}
 let mut best=Vec::<String>::new();
 if failures.is_empty(){
  let min=results.iter().filter_map(|r|r["summary"]["mean_patch_delta_e00_d65"].as_f64()).min_by(f64::total_cmp).ok_or("missing metric")?;
  for r in &results{if r["summary"]["mean_patch_delta_e00_d65"].as_f64().is_some_and(|x|(x-min).abs()<=1e-9){best.push(r["mode"].as_str().unwrap_or("").into());}}
 }
 let baseline=results.iter().find(|r|r["mode"]=="xmp").and_then(|r|r["summary"]["mean_patch_delta_e00_d65"].as_f64());
 let summaries:Vec<_>=results.iter().map(|r|json!({"mode":r["mode"],"summary":r["summary"],"delta_e00_change_vs_xmp":baseline.zip(r["summary"]["mean_patch_delta_e00_d65"].as_f64()).map(|(x,y)|y-x)})).collect();
 Ok(json!({"schema_version":"nikon-reference-comparison-v1","manifest_sha256":d.manifest_sha,"manifest":d.manifest,"requested_modes":MODES,"completed":results.len(),"failures":failures,"best_mean_patch_delta_e00_modes":best,"summaries":summaries,"results":results,"warning":"Ranking only for this complete dataset by equally weighted mean patch Delta E00; ties retained. Synthetic provenance is not Nikon data. No coefficient fitting, no independent validation, no universal best mode."}))
}

use crate::nikon_direct::Coefficients;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FitManifest{schema_version:String,training:Vec<String>,holdout:Vec<String>}
fn fit_load(path:&Path)->Result<(Vec<Loaded>,Vec<Loaded>,String)>{
 let mut bytes=Vec::new();fs::File::open(path).map_err(err)?.take(65537).read_to_end(&mut bytes).map_err(err)?;
 if bytes.len()>65536{return Err("fit manifest too large".into());}
 let m:FitManifest=serde_json::from_slice(&bytes).map_err(err)?;
 if m.schema_version!="nikon-fit-v1"||!(1..=4).contains(&m.training.len())||!(1..=4).contains(&m.holdout.len()){return Err("require 1–4 training and 1–4 holdout manifests".into());}
 let root=path.parent().ok_or("missing fit folder")?;
 let mut ids=BTreeSet::new();let mut files=BTreeSet::new();let mut train_images=BTreeSet::new();let mut hold_images=BTreeSet::new();
 let mut groups=[Vec::new(),Vec::new()];
 for (split,names) in [m.training,m.holdout].into_iter().enumerate(){
  let mut remaining=2_000_000u64;
  for name in names{
   if !basename(&name)||!files.insert(name.clone()){return Err("duplicate or invalid manifest basename".into());}
   let d=load_bounded(&root.join(name),remaining)?;
   remaining-=u64::from(d.manifest.width)*u64::from(d.manifest.height);
   if !ids.insert(d.manifest.dataset_id.clone()){return Err("duplicate dataset identity".into());}
   if nikon_core::Container::parse(&d.preset)?.recipe_json()?["semantic_status"]!="flexible_color"{return Err("fit supports Flexible Color only".into());}
   let set=if split==0{&mut train_images}else{&mut hold_images};
   set.insert(d.manifest.source.sha256.clone());set.insert(d.manifest.reference.sha256.clone());
   groups[split].push(d);
  }
 }
 if !train_images.is_disjoint(&hold_images){return Err("training/holdout image hash overlap".into());}
 let [train,hold]=groups;
 Ok((train,hold,format!("{:x}",Sha256::digest(&bytes))))
}
fn configured_image(d:&Loaded,cfg:Coefficients)->Result<DynamicImage>{
 let(cube,_)=crate::nikon_direct::prepare_configured(&d.preset,33,cfg)?;
 let local=crate::catalog::parse_local(&cube,"fit","cube")?;
 let edit=crate::Edit{recipe_id:local.info.id.clone(),strength:1.,interpolation:"tetrahedral".into()};
 crate::apply_selected(d.source.image.clone(),&edit,Some(&local))
}
fn objective(data:&[Loaded],cfg:Coefficients)->Result<f64>{
 if data.is_empty(){return Err("empty objective dataset".into());}
 let mut sum=0.;
 for d in data{
  let im=configured_image(d,cfg)?;
  let rows=d.manifest.regions.iter().map(|r|measure(&im,&d.reference.image,r)).collect::<Result<Vec<_>>>()?;
  sum+=stats(&rows,"patch_mean_delta_e00_d65")?.0;
 }
 Ok(sum/data.len()as f64)
}
/// Deterministic bounded coordinate search. Only the training objective is
/// evaluated during search. The holdout is not passed to this function.
fn search(mut score:impl FnMut(Coefficients)->Result<f64>)->Result<(Coefficients,f64,f64,Vec<Value>)>{
 let mut best=Coefficients::default();let initial=score(best)?;
 if !initial.is_finite(){return Err("nonfinite objective".into());}
 let mut loss=initial;let mut trace=vec![json!({"coefficients":best,"train_loss":loss,"accepted":true})];
 for round in 0..2{
  for i in 0..4{
   let start=best.values();let (lo,hi)=Coefficients::BOUNDS[i];
   let step=(hi-lo)/4./2_f64.powi(round);
   for sign in [-1.,1.]{
    let mut v=start;v[i]=(v[i]+sign*step).clamp(lo,hi);
    if v[i]==start[i]{continue;}
    let cfg=Coefficients::from_values(v)?;let candidate=score(cfg)?;
    if !candidate.is_finite(){return Err("nonfinite candidate objective".into());}
    let accepted=candidate+1e-12<loss;
    if accepted{best=cfg;loss=candidate;}
    trace.push(json!({"round":round+1,"coordinate":i,"coefficients":cfg,"train_loss":candidate,"accepted":accepted}));
   }
  }
 }
 Ok((best,initial,loss,trace))
}

/// Continue a coarse search without consulting holdout data. Four smaller
/// passes, deterministic candidate ordering and a hard 49-evaluation ceiling.
fn refine(mut best:Coefficients,mut loss:f64,mut trace:Vec<Value>,mut score:impl FnMut(Coefficients)->Result<f64>)->Result<(Coefficients,f64,Vec<Value>)>{
 for round in 2..6{
  for i in 0..4{
   let start=best.values();let (lo,hi)=Coefficients::BOUNDS[i];
   let step=(hi-lo)/4./2_f64.powi(round);
   for sign in [-1.,1.]{
    let mut v=start;v[i]=(v[i]+sign*step).clamp(lo,hi);
    if v[i]==start[i]{continue;}
    if trace.len()>=49{return Ok((best,loss,trace));}
    let cfg=Coefficients::from_values(v)?;let candidate=score(cfg)?;
    if !candidate.is_finite(){return Err("nonfinite candidate objective".into());}
    let accepted=candidate+1e-12<loss;
    if accepted{best=cfg;loss=candidate;}
    trace.push(json!({"round":round+1,"coordinate":i,"coefficients":cfg,"train_loss":candidate,"accepted":accepted}));
   }
  }
 }
 Ok((best,loss,trace))
}
/// Local finite difference of encoded RGB patch means with respect to
/// normalized coefficient coordinates. Not a global uniqueness proof.
fn patch_vector(data:&[Loaded],cfg:Coefficients)->Result<Vec<f64>>{
 let mut values=Vec::new();
 for d in data{
  let im=configured_image(d,cfg)?;
  for roi in &d.manifest.regions{
   let m=measure(&im,&d.reference.image,roi)?;
   let channels=m["predicted_mean_srgb"].as_array().ok_or("missing patch mean")?;
   for v in channels{values.push(v.as_f64().ok_or("invalid patch mean")?);}
  }
 }
 if values.is_empty(){return Err("no patch samples".into());}Ok(values)
}
fn local_identifiability(data:&[Loaded],cfg:Coefficients)->Result<Value>{
 let mut columns=Vec::new();
 for i in 0..4{
  let (lo,hi)=Coefficients::BOUNDS[i];let span=hi-lo;
  let mut a=cfg.values();let mut b=a;
  a[i]=(a[i]-span*0.01).max(lo);b[i]=(b[i]+span*0.01).min(hi);
  let width=(b[i]-a[i])/span;
  let x=patch_vector(data,Coefficients::from_values(a)?)?;
  let y=patch_vector(data,Coefficients::from_values(b)?)?;
  if x.len()!=y.len()||width<=0.{return Err("invalid finite difference".into());}
  columns.push(x.into_iter().zip(y).map(|(x,y)|(y-x)/width).collect::<Vec<_>>());
 }
 let n=columns[0].len();let mut gram=[[0.;4];4];
 for i in 0..4{for j in 0..4{gram[i][j]=columns[i].iter().zip(&columns[j]).map(|(a,b)|a*b).sum::<f64>()/n as f64;}}
 let rms=std::array::from_fn::<_,4,_>(|i|gram[i][i].sqrt());
 let correlations:Vec<Vec<Option<f64>>>=(0..4).map(|i|(0..4).map(|j|if rms[i]>1e-12&&rms[j]>1e-12{Some((gram[i][j]/(rms[i]*rms[j])).clamp(-1.,1.))}else{None}).collect()).collect();
 // Modified Gram-Schmidt with a second orthogonalization pass. Rank depends
 // on the explicit relative residual tolerance and the tested scenes.
 let max=rms.iter().copied().fold(0.0f64,f64::max)*(n as f64).sqrt();
 let tol=max*1e-6;let mut basis:Vec<Vec<f64>>=Vec::new();let mut residuals=Vec::new();
 for col in &columns{
  let mut v=col.clone();
  for _ in 0..2{for q in &basis{let dot=v.iter().zip(q).map(|(a,b)|a*b).sum::<f64>();for (a,b) in v.iter_mut().zip(q){*a-=dot*b;}}}
  let norm=v.iter().map(|x|x*x).sum::<f64>().sqrt();residuals.push(norm);
  if norm>tol&&norm>0.{for x in &mut v{*x/=norm;}basis.push(v);}
 }
 Ok(json!({"method":"normalized-coordinate finite difference; twice reorthogonalized Gram-Schmidt","fields":["contrast","saturation","hsl_hue","grade_chroma"],"patch_channel_samples":n,"normalized_coordinate_step":0.01,"response_rms":rms,"gram":gram,"correlations":correlations,"rank":basis.len(),"rank_tolerance":tol,"orthogonal_residual_norms":residuals,"additional_evaluations":8,"warning":"Local numerical rank on the synthetic training data only; depends on probes, quantization, parameter point and tolerance; not global uniqueness or a camera result."}))
}

pub fn fit(path:&Path)->Result<Value>{
 let(train,hold,manifest_sha)=fit_load(path)?;
 let (candidate,train_before,train_after,trace)=search(|c|objective(&train,c))?;
 let hold_before=objective(&hold,Coefficients::default())?;
 let hold_after=objective(&hold,candidate)?;
 let ids=|v:&[Loaded]|v.iter().map(|d|json!({"dataset_id":d.manifest.dataset_id,"manifest_sha256":d.manifest_sha,"source_sha256":d.manifest.source.sha256,"reference_sha256":d.manifest.reference.sha256,"preset_sha256":d.manifest.preset.sha256,"reference_origin":d.manifest.reference_origin})).collect::<Vec<_>>();
 let cfg_hash=format!("{:x}",Sha256::digest(serde_json::to_vec(&candidate).map_err(err)?));
 Ok(json!({"schema_version":"nikon-fit-report-v1","fit_manifest_sha256":manifest_sha,"algorithm":"bounded-coordinate-search-v1","renderer":"nikon-direct-display-configured-v1","objective":"equal dataset mean of equally weighted region patch Delta E00 D65","training":ids(&train),"holdout":ids(&hold),"default_coefficients":Coefficients::default(),"candidate_coefficients":candidate,"candidate_sha256":cfg_hash,"bounds":Coefficients::BOUNDS,"training_evaluations":trace.len(),"training_before":train_before,"training_after":train_after,"holdout_before":hold_before,"holdout_after":hold_after,"holdout_improved":hold_after+1e-12<hold_before,"trace":trace,"applied":false,"warning":"Four-coefficient exploratory fit of display-referred Flexible Color only, 33-grid global color. Holdout evaluated only after search; distinct hashes do not prove independent scenes. No spatial/RAW/profile optimization, no camera equivalence, no automatic activation."}))
}


/// Generated self-model benchmark, not a Nikon image or independent camera test.
/// Two separate synthetic scenes, four one-factor presets; each coefficient
/// is identifiable without parameter interactions in this benchmark.
pub fn synthetic_fit_benchmark()->Result<Value>{synthetic_fit_case(false)}
pub fn synthetic_mixed_fit_benchmark()->Result<Value>{synthetic_fit_case(true)}
fn synthetic_fit_case(mixed:bool)->Result<Value>{synthetic_fit_run(mixed,false)}
pub fn synthetic_adaptive_fit()->Result<Value>{synthetic_fit_run(true,true)}
fn synthetic_fit_run(mixed:bool,adaptive:bool)->Result<Value>{synthetic_fit_disturbed(mixed,adaptive,Disturbance::Clean)}
fn synthetic_fit_disturbed(mixed:bool,adaptive:bool,disturbance:Disturbance)->Result<Value>{
 use nikon_core::{Container,Record};
 use image::{ImageBuffer,Rgba};
 let target=if adaptive{Coefficients{contrast:0.00693,saturation:0.00731,hsl_hue:0.367,grade_chroma:0.00263}}else{Coefficients{contrast:0.0075,saturation:0.00775,hsl_hue:0.34375,grade_chroma:0.002875}};
 let mut data=[Vec::new(),Vec::new()];let mut clean_holdout=Vec::new();
 for split in 0..2{
  for field in 0..4{
   let controls=if mixed{[[60,25,30,40],[-45,55,-25,55],[35,-50,50,-35],[-60,-35,-45,30]][field]}else{std::array::from_fn(|i|if i==field{if i==2{40}else{60}}else{0})};
   let raw=|v:i32|(128+v)as u8;
   let mut records=vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x200,payload:b"Fit benchmark".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1900,payload:vec![raw(controls[0]),1]},Record{tag:0x1e00,payload:vec![raw(controls[1]),1]}];
   let mut h=vec![128;28];for i in 0..8{h[i*3]=raw(controls[2]);}
   records.push(Record{tag:0x1f00,payload:h});
   let mut g=vec![128;20];
   for (i,hue) in [40u16,150,250].into_iter().enumerate(){g[4*i]=(hue>>8)as u8;g[4*i+1]=hue as u8;g[4*i+2]=raw(controls[3]);}
   g[16]=178;records.push(Record{tag:0x2000,payload:g});
   let preset=Container{records}.serialize()?;
   // 64 distinct 4x4 flat patches, different RGB sampling grid per split.
   let im=DynamicImage::ImageRgba16(ImageBuffer::from_fn(32,32,|x,y|{
    let i=x/4+8*(y/4);let q=if split==0{[9000u32,24000,39500,54500]}else{[13000u32,28000,43500,59000]};
    let r=q[(i%4)as usize];let g=q[((i/4)%4)as usize];let b=q[((i/16)%4)as usize];
    Rgba([r as u16,g as u16,b as u16,65535])
   }));
   let source=color_core::normalize(im,None,color_core::Policy::AssumeSrgbIfMissing).map_err(err)?;
   let source_sha=format!("{:x}",Sha256::digest(source.image.as_bytes()));
   let mut regions=Vec::new();for i in 0..64{regions.push(Region{id:format!("patch-{i:02}"),x:(i%8)*4,y:(i/8)*4,width:4,height:4});}
   let asset=|file:&str,sha256:String|Asset{file:file.into(),sha256};
   let manifest=Manifest{schema_version:"nikon-reference-v1".into(),dataset_id:format!("synthetic-{split}-{field}"),reference_origin:"synthetic_test".into(),camera:"synthetic".into(),firmware:"none".into(),reference_software:"configured renderer".into(),capture_notes:"generated self-model benchmark".into(),source:asset("input.png",source_sha),reference:asset("reference.png","0".repeat(64)),preset:asset("preset.NP3",format!("{:x}",Sha256::digest(&preset))),width:32,height:32,assume_srgb_if_missing:true,alignment_confirmed:true,regions};
   let mut d=Loaded{manifest,manifest_sha:String::new(),reference:color_core::Managed{image:source.image.clone(),output_icc:source.output_icc.clone(),source:"synthetic".into()},source,preset};
   d.reference.image=configured_image(&d,target)?;
   let clean_reference=d.reference.image.clone();
   d.reference.image=disturb_reference(d.reference.image,disturbance,0x4e494b4fu32.wrapping_add((split*4+field)as u32))?;
   if adaptive{d.manifest.capture_notes=format!("synthetic self-model, reference only perturbation: {}",disturbance.name());}
   d.manifest.reference.sha256=format!("{:x}",Sha256::digest(d.reference.image.as_bytes()));
   d.manifest_sha=format!("{:x}",Sha256::digest(serde_json::to_vec(&d.manifest).map_err(err)?));
   if split==1{clean_holdout.push(clean_reference);}
   data[split].push(d);
  }
 }
 let [train,hold]=data;
 let (coarse,before,coarse_loss,coarse_trace)=search(|c|objective(&train,c))?;
 let (candidate,after,trace)=if adaptive{refine(coarse,coarse_loss,coarse_trace,|c|objective(&train,c))?}else{(coarse,coarse_loss,coarse_trace)};
 let identifiability=if adaptive{Some(local_identifiability(&train,candidate)?)}else{None};
 let hold_before=objective(&hold,Coefficients::default())?;let hold_after=objective(&hold,candidate)?;
 let clean_holdout_before=clean_objective(&hold,&clean_holdout,Coefficients::default())?;
 let clean_holdout_after=clean_objective(&hold,&clean_holdout,candidate)?;
 let truth=target.values();let found=candidate.values();let initial=Coefficients::default().values();
 let rows:Vec<_>=["contrast","saturation","hsl_hue","grade_chroma"].into_iter().enumerate().map(|(i,key)|{
  let span=Coefficients::BOUNDS[i].1-Coefficients::BOUNDS[i].0;
  json!({"field":key,"target":truth[i],"initial":initial[i],"fitted":found[i],"absolute_error":(found[i]-truth[i]).abs(),"normalized_range_error":(found[i]-truth[i]).abs()/span})
 }).collect();
 Ok(json!({"schema_version":"nikon-synthetic-fit-v1","disturbance":disturbance.name(),"clean_holdout_before":clean_holdout_before,"clean_holdout_after":clean_holdout_after,"benchmark":if adaptive{"off_grid_adaptive"}else if mixed{"mixed_factors"}else{"isolated_factors"},"coarse_training_after":coarse_loss,"coarse_coefficients":coarse,"identifiability":identifiability,"reference_origin":"synthetic_test","training_scenes":1,"holdout_scenes":1,"training_presets":4,"holdout_presets":4,"patches_per_image":64,"target_coefficients":target,"candidate_coefficients":candidate,"coefficients":rows,"training_before":before,"training_after":after,"holdout_before":hold_before,"holdout_after":hold_after,"training_evaluations":trace.len(),"trace":trace,"applied":false,"warning":"Generated by the same model with known coefficients and distinct synthetic RGB grids. Mixed-factor benchmark activates all four controls simultaneously. No Nikon measurements or proof of real-world generalization."}))
}



#[derive(Clone,Copy,Debug)]
enum Disturbance{Clean,Quantized8,Noise8,PatchBias8}
impl Disturbance{
 fn name(self)->&'static str{match self{Self::Clean=>"clean16",Self::Quantized8=>"quantized8",Self::Noise8=>"noise8_uniform_plusminus2",Self::PatchBias8=>"patch_bias8_uniform_plusminus3"}}
}
fn random_signed(state:&mut u32,amplitude:i32)->i32{
 *state=state.wrapping_mul(1664525).wrapping_add(1013904223);
 ((*state>>16)%((amplitude*2+1)as u32))as i32-amplitude
}
/// Perturb only the generated reference, preserve input/ROI/alpha. Noise in
/// encoded sRGB 8-bit levels is synthetic, not a physical sensor noise model.
fn disturb_reference(im:DynamicImage,mode:Disturbance,mut seed:u32)->Result<DynamicImage>{
 if matches!(mode,Disturbance::Clean){return Ok(im);}
 let mut pixels=im.into_rgba16();
 let mut patch_bias=[[0i32;3];64];
 if matches!(mode,Disturbance::PatchBias8){for p in &mut patch_bias{for c in p{*c=random_signed(&mut seed,3);}}}
 for (x,y,p) in pixels.enumerate_pixels_mut(){
  for c in 0..3{
   let value=(i32::from(p[c])+128)/257;
   let noise=match mode{Disturbance::Noise8=>random_signed(&mut seed,2),Disturbance::PatchBias8=>patch_bias[((x/4+8*(y/4))%64)as usize][c],_=>0};
   p[c]=((value+noise).clamp(0,255)*257)as u16;
  }
 }
 Ok(DynamicImage::ImageRgba16(pixels))
}
fn clean_objective(data:&[Loaded],clean:&[DynamicImage],cfg:Coefficients)->Result<f64>{
 if data.is_empty()||data.len()!=clean.len(){return Err("invalid clean holdout".into());}
 let mut sum=0.;
 for (d,reference) in data.iter().zip(clean){
  let im=configured_image(d,cfg)?;
  let rows=d.manifest.regions.iter().map(|r|measure(&im,reference,r)).collect::<Result<Vec<_>>>()?;
  sum+=stats(&rows,"patch_mean_delta_e00_d65")?.0;
 }
 Ok(sum/data.len()as f64)
}
pub fn synthetic_robustness()->Result<Value>{
 let mut cases=Vec::new();
 for disturbance in [Disturbance::Quantized8,Disturbance::Noise8,Disturbance::PatchBias8]{
  let r=synthetic_fit_disturbed(true,true,disturbance)?;
  let max_error=r["coefficients"].as_array().ok_or("missing coefficients")?.iter().map(|v|v["normalized_range_error"].as_f64().unwrap_or(f64::INFINITY)).fold(0.0f64,f64::max);
  cases.push(json!({"disturbance":disturbance.name(),"training_before":r["training_before"],"training_after":r["training_after"],"observed_holdout_before":r["holdout_before"],"observed_holdout_after":r["holdout_after"],"clean_holdout_before":r["clean_holdout_before"],"clean_holdout_after":r["clean_holdout_after"],"max_normalized_coefficient_error":max_error,"training_evaluations":r["training_evaluations"],"coefficients":r["coefficients"],"rank":r["identifiability"]["rank"],"report":r}));
 }
 Ok(json!({"schema_version":"nikon-synthetic-robustness-v1","cases":cases,"case_count":3,"noise_units":"encoded sRGB 8-bit code values","seed_policy":"0x4e494b4f + split*4 + preset index; deterministic LCG","applied":false,"warning":"Synthetic quantization and uniform disturbances, not Nikon sensor noise, JPEG artifacts or actual camera calibration. Each case fits disturbed training references only. Both observed and untouched clean holdout are evaluated after search."}))
}


use crate::nikon_direct::ExtendedCoefficients;
/// A loss alternative for regional outliers. This is Huber on nonnegative
/// patch Delta E00, not a different color-difference formula.
fn region_loss(values:&[f64],huber:Option<f64>)->Result<f64>{
 if values.is_empty()||values.iter().any(|x|!x.is_finite()||*x<0.)||huber.is_some_and(|k|!k.is_finite()||k<=0.){return Err("invalid region loss".into());}
 Ok(values.iter().map(|&x|match huber{None=>x,Some(k) if x<=k=>0.5*x*x/k,Some(k)=>x-0.5*k}).sum::<f64>()/values.len()as f64)
}
fn extended_image(d:&Loaded,cfg:ExtendedCoefficients)->Result<DynamicImage>{
 let(cube,_)=crate::nikon_direct::prepare_extended(&d.preset,33,cfg)?;
 let local=crate::catalog::parse_local(&cube,"extended","cube")?;
 let edit=crate::Edit{recipe_id:local.info.id.clone(),strength:1.,interpolation:"tetrahedral".into()};
 crate::apply_selected(d.source.image.clone(),&edit,Some(&local))
}
fn extended_objective(data:&[Loaded],cfg:ExtendedCoefficients,huber:Option<f64>)->Result<f64>{
 if data.is_empty(){return Err("empty extended dataset".into());}
 let mut sum=0.;
 for d in data{
  let im=extended_image(d,cfg)?;
  let values=d.manifest.regions.iter().map(|roi|measure(&im,&d.reference.image,roi)?.get("patch_mean_delta_e00_d65").and_then(Value::as_f64).ok_or("missing patch delta E00".into())).collect::<Result<Vec<_>>>()?;
  sum+=region_loss(&values,huber)?;
 }
 Ok(sum/data.len()as f64)
}
fn extended_search(mut score:impl FnMut(ExtendedCoefficients)->Result<f64>)->Result<(ExtendedCoefficients,f64,f64,Vec<Value>)>{
 let mut best=ExtendedCoefficients::default();let initial=score(best)?;
 if !initial.is_finite(){return Err("nonfinite extended objective".into());}
 let mut loss=initial;let mut trace=vec![json!({"coefficients":best,"loss":loss,"accepted":true})];
 for round in 0..3{for i in 0..13{
  let start=best.values();let(lo,hi)=ExtendedCoefficients::BOUNDS[i];let step=(hi-lo)/4./2_f64.powi(round);
  for sign in [-1.,1.]{let mut v=start;v[i]=(v[i]+sign*step).clamp(lo,hi);
   if v[i]==start[i]{continue;}
   let cfg=ExtendedCoefficients::from_values(v)?;let candidate=score(cfg)?;
   if !candidate.is_finite(){return Err("nonfinite extended candidate".into());}
   let accepted=candidate+1e-12<loss;if accepted{best=cfg;loss=candidate;}
   trace.push(json!({"round":round+1,"field":ExtendedCoefficients::NAMES[i],"coefficients":cfg,"loss":candidate,"accepted":accepted}));
  }
 }}
 Ok((best,initial,loss,trace))
}
/// Separate V2 experimental fitter. Never activate the candidate or mutate V1.
pub fn fit_extended(path:&Path,huber:bool)->Result<Value>{
 let(train,hold,manifest_sha)=fit_load(path)?;
 let k=if huber{Some(1.)}else{None};
 let(candidate,loss_before,loss_after,trace)=extended_search(|c|extended_objective(&train,c,k))?;
 let default=ExtendedCoefficients::default();
 let train_before=extended_objective(&train,default,None)?;let train_after=extended_objective(&train,candidate,None)?;
 let hold_before=extended_objective(&hold,default,None)?;let hold_after=extended_objective(&hold,candidate,None)?;
 let ids=|v:&[Loaded]|v.iter().map(|d|json!({"dataset_id":d.manifest.dataset_id,"manifest_sha256":d.manifest_sha,"source_sha256":d.manifest.source.sha256,"reference_sha256":d.manifest.reference.sha256,"preset_sha256":d.manifest.preset.sha256,"reference_origin":d.manifest.reference_origin})).collect::<Vec<_>>();
 Ok(json!({"schema_version":"nikon-extended-fit-report-v1","renderer":"nikon-direct-display-configured-v2","fit_manifest_sha256":manifest_sha,"training":ids(&train),"holdout":ids(&hold),"objective":if huber{"equal dataset mean of scaled Huber patch Delta E00 (k=1)"}else{"equal dataset mean patch Delta E00"},"huber_k":k,"loss_before":loss_before,"loss_after":loss_after,"training_before":train_before,"training_after":train_after,"holdout_before":hold_before,"holdout_after":hold_after,"fields":ExtendedCoefficients::NAMES,"bounds":ExtendedCoefficients::BOUNDS,"candidate_coefficients":candidate,"candidate_sha256":format!("{:x}",Sha256::digest(serde_json::to_vec(&candidate).map_err(err)?)),"training_evaluations":trace.len(),"trace":trace,"applied":false,"warning":"Experimental 13-coefficient global display model, holdout excluded from search. Huber minimizes a different loss; compare candidates using common untransformed mean Delta E00. No Nikon calibration or automatic activation."}))
}
pub fn extended_coefficient_audit()->Result<Value>{
 use nikon_core::{Container,Record};
 let mut rows=Vec::new();let defaults=ExtendedCoefficients::default().values();
 for i in 0..13{
  let mut records=vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x200,payload:b"Extended test".to_vec()},Record{tag:0x300,payload:vec![0,32]}];
  for tag in [0x1900,0x1a00,0x1b00,0x1c00,0x1d00,0x1e00]{records.push(Record{tag,payload:vec![168,1]});}
  let mut h=vec![128;28];for k in 0..24{h[k]=if k%3==0{158}else{168};}records.push(Record{tag:0x1f00,payload:h});
  let mut g=vec![128;20];for (j,hue) in [40u16,150,250].into_iter().enumerate(){g[j*4]=(hue>>8)as u8;g[j*4+1]=hue as u8;g[j*4+2]=168;g[j*4+3]=158;}g[16]=188;g[18]=158;records.push(Record{tag:0x2000,payload:g});
  let preset=Container{records}.serialize()?;
  let mut a=defaults;let mut b=defaults;a[i]=ExtendedCoefficients::BOUNDS[i].0;b[i]=ExtendedCoefficients::BOUNDS[i].1;
  let(ca,_)=crate::nikon_direct::prepare_extended(&preset,17,ExtendedCoefficients::from_values(a)?)?;
  let(cb,_)=crate::nikon_direct::prepare_extended(&preset,17,ExtendedCoefficients::from_values(b)?)?;
  let la=crate::catalog::parse_local(&ca,"low","cube")?.lut;let lb=crate::catalog::parse_local(&cb,"high","cube")?.lut;
  let mut sq=0.;let mut n=0usize;for (x,y) in la.samples().iter().zip(lb.samples()){for j in 0..3{sq+=(f64::from(x[j])-f64::from(y[j])).powi(2);n+=1;}}
  rows.push(json!({"field":ExtendedCoefficients::NAMES[i],"default":defaults[i],"bounds":ExtendedCoefficients::BOUNDS[i],"endpoint_rms":(sq/n as f64).sqrt(),"samples":n}));
 }
 Ok(json!({"schema_version":"nikon-extended-response-v1","fields":13,"evaluations":26,"responsive":rows.iter().filter(|x|x["endpoint_rms"].as_f64().unwrap_or(0.)>0.).count(),"rows":rows,"warning":"Synthetic endpoint response, not independent identifiability or real calibration."}))
}


/// A deliberately diverse set of four mixed presets with distinct color
/// grading zones, signs and tonal controls. Both synthetic scenes use the same
/// presets and different RGB probe grids, never the same source pixels.
fn extended_synthetic_data(target:ExtendedCoefficients)->Result<[Vec<Loaded>;2]>{
 use nikon_core::{Container,Record};
 use image::{ImageBuffer,Rgba};
 let mut data=[Vec::new(),Vec::new()];
 let global=[[42,35,-25,32,-18,25],[-38,-25,45,-20,38,-30],[25,50,15,-42,28,-35],[-25,18,-42,48,-30,42]];
 let color=[[35,-25,20],[-28,40,-35],[45,20,-25],[-35,-32,30]];
 let grade=[[45,-30,20],[-35,40,-20],[30,25,-42],[-25,-40,45]];
 let raw=|v:i32|(128+v)as u8;
 for split in 0..2{for field in 0..4{
  let mut records=vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x200,payload:b"Extended benchmark".to_vec()},Record{tag:0x300,payload:vec![0,32]}];
  for (tag,v) in [0x1900,0x1e00,0x1b00,0x1a00,0x1d00,0x1c00].into_iter().zip(global[field]){records.push(Record{tag,payload:vec![raw(v),1]});}
  let mut h=vec![128;28];for j in 0..8{for k in 0..3{h[j*3+k]=raw(color[field][k]*if (j+field)%3==0{-1}else{1});}}records.push(Record{tag:0x1f00,payload:h});
  let mut g=vec![128;20];for j in 0..3{let hue=([40u16,150,250][j]+field as u16*23)%360;g[j*4]=(hue>>8)as u8;g[j*4+1]=hue as u8;g[j*4+2]=raw(grade[field][j]);g[j*4+3]=raw(grade[field][(j+1)%3]);}g[16]=raw([20,75,38,90][field]);g[18]=raw([35,-45,60,-25][field]);records.push(Record{tag:0x2000,payload:g});
  let preset=Container{records}.serialize()?;
  let im=DynamicImage::ImageRgba16(ImageBuffer::from_fn(32,32,|x,y|{
   let i=x/4+8*(y/4);let q=if split==0{[3500u32,20000,43500,62000]}else{[8500u32,26000,38000,57000]};
   Rgba([q[(i%4)as usize]as u16,q[((i/4)%4)as usize]as u16,q[((i/16)%4)as usize]as u16,65535])
  }));
  let source=color_core::normalize(im,None,color_core::Policy::AssumeSrgbIfMissing).map_err(err)?;
  let asset=|file:&str,sha256:String|Asset{file:file.into(),sha256};
  let regions=(0..64).map(|i|Region{id:format!("patch-{i:02}"),x:(i%8)*4,y:(i/8)*4,width:4,height:4}).collect();
  let manifest=Manifest{schema_version:"nikon-reference-v1".into(),dataset_id:format!("extended-{split}-{field}"),reference_origin:"synthetic_test".into(),camera:"synthetic".into(),firmware:"none".into(),reference_software:"configured-v2 renderer".into(),capture_notes:"synthetic mixed 13-coefficient benchmark".into(),source:asset("input.png",format!("{:x}",Sha256::digest(source.image.as_bytes()))),reference:asset("reference.png","0".repeat(64)),preset:asset("preset.NP3",format!("{:x}",Sha256::digest(&preset))),width:32,height:32,assume_srgb_if_missing:true,alignment_confirmed:true,regions};
  let mut d=Loaded{manifest,manifest_sha:String::new(),reference:color_core::Managed{image:source.image.clone(),output_icc:source.output_icc.clone(),source:"synthetic".into()},source,preset};
  d.reference.image=extended_image(&d,target)?;
  d.manifest.reference.sha256=format!("{:x}",Sha256::digest(d.reference.image.as_bytes()));
  d.manifest_sha=format!("{:x}",Sha256::digest(serde_json::to_vec(&d.manifest).map_err(err)?));data[split].push(d);
 }}
 Ok(data)
}
fn extended_patch_vector(data:&[Loaded],cfg:ExtendedCoefficients)->Result<Vec<f64>>{
 let mut values=Vec::new();
 for d in data{let im=extended_image(d,cfg)?;for roi in &d.manifest.regions{
  let m=measure(&im,&d.reference.image,roi)?;
  for v in m["predicted_mean_srgb"].as_array().ok_or("missing patch means")?{values.push(v.as_f64().ok_or("invalid mean")?);}
 }}
 if values.is_empty(){return Err("empty patch vector".into());}Ok(values)
}
fn matrix_diagnostics(columns:&[Vec<f64>])->Result<Value>{
 let n=columns.first().ok_or("missing columns")?.len();let m=columns.len();
 if n==0||columns.iter().any(|v|v.len()!=n||v.iter().any(|x|!x.is_finite())){return Err("invalid response matrix".into());}
 let gram:Vec<Vec<f64>>=(0..m).map(|i|(0..m).map(|j|columns[i].iter().zip(&columns[j]).map(|(a,b)|a*b).sum::<f64>()/n as f64).collect()).collect();
 let rms:Vec<f64>=(0..m).map(|i|gram[i][i].sqrt()).collect();
 let correlations:Vec<Vec<Option<f64>>>=(0..m).map(|i|(0..m).map(|j|if rms[i]>1e-12&&rms[j]>1e-12{Some((gram[i][j]/(rms[i]*rms[j])).clamp(-1.,1.))}else{None}).collect()).collect();
 // Pivoted, twice-reorthogonalized Gram-Schmidt. Record the relative
 // threshold and pivot sequence rather than equating rank with certainty.
 let max=rms.iter().copied().fold(0.0f64,f64::max)*(n as f64).sqrt();let tol=max*1e-6;
 let mut residual=columns.to_vec();let mut used=vec![false;m];let mut pivots=Vec::new();let mut norms=Vec::new();
 for _ in 0..m{
  let Some((index,norm))=residual.iter().enumerate().filter(|(i,_)|!used[*i]).map(|(i,v)|(i,v.iter().map(|x|x*x).sum::<f64>().sqrt())).max_by(|a,b|a.1.total_cmp(&b.1))else{break};
  if norm<=tol||norm==0.{break;}
  used[index]=true;pivots.push(index);norms.push(norm);
  let q:Vec<_>=residual[index].iter().map(|x|x/norm).collect();
  for (i,v) in residual.iter_mut().enumerate(){if used[i]{continue;}for _ in 0..2{let dot=v.iter().zip(&q).map(|(a,b)|a*b).sum::<f64>();for (a,b) in v.iter_mut().zip(&q){*a-=dot*b;}}}
 }
 let mut strongest=None;let mut max_abs=-1.;
 for i in 0..m{for j in i+1..m{if let Some(v)=correlations[i][j]{if v.abs()>max_abs{max_abs=v.abs();strongest=Some(json!({"a":i,"b":j,"correlation":v}));}}}}
 Ok(json!({"rank":pivots.len(),"columns":m,"patch_channel_samples":n,"relative_rank_tolerance":1e-6,"absolute_rank_tolerance":tol,"pivot_order":pivots,"pivot_norms":norms,"response_rms":rms,"gram":gram,"correlations":correlations,"strongest_pair":strongest}))
}
fn extended_identifiability(data:&[Loaded],cfg:ExtendedCoefficients)->Result<Value>{
 let mut columns=Vec::new();
 for i in 0..13{
  let(lo,hi)=ExtendedCoefficients::BOUNDS[i];let span=hi-lo;
  let mut a=cfg.values();let mut b=a;a[i]=(a[i]-span*0.01).max(lo);b[i]=(b[i]+span*0.01).min(hi);
  let width=(b[i]-a[i])/span;if width<=0.{return Err("invalid difference width".into());}
  let x=extended_patch_vector(data,ExtendedCoefficients::from_values(a)?)?;let y=extended_patch_vector(data,ExtendedCoefficients::from_values(b)?)?;
  if x.len()!=y.len(){return Err("response length mismatch".into());}
  columns.push(x.into_iter().zip(y).map(|(x,y)|(y-x)/width).collect());
 }
 let mut result=matrix_diagnostics(&columns)?;
 result["fields"]=json!(ExtendedCoefficients::NAMES);result["additional_evaluations"]=json!(26);result["normalized_coordinate_step"]=json!(0.01);
 Ok(result)
}
pub fn extended_synthetic_benchmark()->Result<Value>{
 let default=ExtendedCoefficients::default();
 let target=ExtendedCoefficients::from_values([0.0068,0.0079,0.352,0.00272,0.00121,0.00178,0.00192,0.00114,0.0076,0.0023,0.00159,0.00264,0.00413])?;
 let [train,hold]=extended_synthetic_data(target)?;
 let(candidate,before,after,trace)=extended_search(|c|extended_objective(&train,c,None))?;
 let hold_before=extended_objective(&hold,default,None)?;let hold_after=extended_objective(&hold,candidate,None)?;
 let diagnostics=extended_identifiability(&train,candidate)?;
 let t=target.values();let c=candidate.values();let d=default.values();
 let rows:Vec<_>=(0..13).map(|i|json!({"field":ExtendedCoefficients::NAMES[i],"default":d[i],"target":t[i],"fitted":c[i],"absolute_error":(c[i]-t[i]).abs(),"normalized_range_error":(c[i]-t[i]).abs()/(ExtendedCoefficients::BOUNDS[i].1-ExtendedCoefficients::BOUNDS[i].0)})).collect();
 Ok(json!({"schema_version":"nikon-extended-synthetic-v1","reference_origin":"synthetic_test","training_presets":4,"holdout_presets":4,"patches_per_image":64,"training_before":before,"training_after":after,"holdout_before":hold_before,"holdout_after":hold_after,"training_evaluations":trace.len(),"coefficients":rows,"candidate_coefficients":candidate,"target_coefficients":target,"identifiability":diagnostics,"trace":trace,"applied":false,"warning":"Same-model synthetic mixed presets, not actual camera references. Local rank is tolerance- and design-dependent. No exact recovery guarantee; holdout excluded from search."}))
}


/// Refine the strongest previously measured pairs. Each group uses a common
/// starting vector and all four sign combinations, so one accepted candidate
/// cannot silently change the remaining candidates in that group.
fn coupled_refine(mut best:ExtendedCoefficients,mut loss:f64,mut score:impl FnMut(ExtendedCoefficients)->Result<f64>)->Result<(ExtendedCoefficients,f64,Vec<Value>)>{
 let mut trace=Vec::new();
 for round in 0..2{
  let scale=0.0625/2_f64.powi(round);
  for (i,j) in [(5usize,7usize),(4,6),(1,8)]{
   let start=best.values();
   for (a,b) in [(-1.,-1.),(-1.,1.),(1.,-1.),(1.,1.)]{
    let mut v=start;
    for (k,sign) in [(i,a),(j,b)]{let(lo,hi)=ExtendedCoefficients::BOUNDS[k];v[k]=(v[k]+sign*(hi-lo)*scale).clamp(lo,hi);}
    if v==start{continue;}
    let c=ExtendedCoefficients::from_values(v)?;let candidate=score(c)?;
    if !candidate.is_finite(){return Err("nonfinite coupled objective".into());}
    let accepted=candidate+1e-12<loss;if accepted{best=c;loss=candidate;}
    trace.push(json!({"round":round+1,"fields":[ExtendedCoefficients::NAMES[i],ExtendedCoefficients::NAMES[j]],"signs":[a,b],"normalized_step":scale,"coefficients":c,"loss":candidate,"accepted":accepted}));
   }
  }
  // Independent small moves for all 13 fields after each pair sweep.
  for i in 0..13{
   let start=best.values();let(lo,hi)=ExtendedCoefficients::BOUNDS[i];
   for sign in [-1.,1.]{
    let mut v=start;v[i]=(v[i]+sign*(hi-lo)*scale).clamp(lo,hi);if v==start{continue;}
    let c=ExtendedCoefficients::from_values(v)?;let candidate=score(c)?;
    if !candidate.is_finite(){return Err("nonfinite refinement objective".into());}
    let accepted=candidate+1e-12<loss;if accepted{best=c;loss=candidate;}
    trace.push(json!({"round":round+1,"fields":[ExtendedCoefficients::NAMES[i]],"normalized_step":scale,"coefficients":c,"loss":candidate,"accepted":accepted}));
   }
  }
 }
 Ok((best,loss,trace))
}
fn extended_errors(cfg:ExtendedCoefficients,target:ExtendedCoefficients)->Vec<Value>{
 let c=cfg.values();let t=target.values();
 (0..13).map(|i|json!({"field":ExtendedCoefficients::NAMES[i],"target":t[i],"fitted":c[i],"normalized_range_error":(c[i]-t[i]).abs()/(ExtendedCoefficients::BOUNDS[i].1-ExtendedCoefficients::BOUNDS[i].0)})).collect()
}
fn extended_target()->Result<ExtendedCoefficients>{ExtendedCoefficients::from_values([0.0068,0.0079,0.352,0.00272,0.00121,0.00178,0.00192,0.00114,0.0076,0.0023,0.00159,0.00264,0.00413])}
pub fn extended_coupled_benchmark()->Result<Value>{
 let target=extended_target()?;let [train,hold]=extended_synthetic_data(target)?;
 let (coarse,before,coarse_loss,coarse_trace)=extended_search(|c|extended_objective(&train,c,None))?;
 let (candidate,after,refinement_trace)=coupled_refine(coarse,coarse_loss,|c|extended_objective(&train,c,None))?;
 let hold_before=extended_objective(&hold,ExtendedCoefficients::default(),None)?;
 let hold_coarse=extended_objective(&hold,coarse,None)?;let hold_after=extended_objective(&hold,candidate,None)?;
 Ok(json!({"schema_version":"nikon-extended-coupled-v1","reference_origin":"synthetic_test","training_before":before,"coarse_training_after":coarse_loss,"training_after":after,"holdout_before":hold_before,"coarse_holdout_after":hold_coarse,"holdout_after":hold_after,"coarse_evaluations":coarse_trace.len(),"refinement_evaluations":refinement_trace.len(),"training_evaluations":coarse_trace.len()+refinement_trace.len(),"coarse_coefficients":coarse,"candidate_coefficients":candidate,"coarse_errors":extended_errors(coarse,target),"coefficients":extended_errors(candidate,target),"coarse_trace":coarse_trace,"refinement_trace":refinement_trace,"applied":false,"warning":"Pair selection comes from the previous synthetic local response experiment. This is a same-model benchmark and local search, not a proof of unique or globally optimal recovery. Holdout evaluated only after search."}))
}
/// Exactly four distinct patches per training image are contaminated, with
/// deterministic offset patterns. Clean holdout is never mutated.
fn sparse_outliers(im:DynamicImage,field:usize)->Result<DynamicImage>{
 let mut p=im.into_rgba16();if p.dimensions()!=(32,32){return Err("unexpected synthetic dimensions".into());}
 for (j,patch) in [5usize,19,37,58].into_iter().enumerate(){
  let patch=(patch+field*7)%64;let x=(patch%8)as u32*4;let y=(patch/8)as u32*4;
  for yy in y..y+4{for xx in x..x+4{let q=p.get_pixel_mut(xx,yy);
   for c in 0..3{let sign=if (j+c+field)%2==0{1}else{-1};q[c]=(i32::from(q[c])+sign*20*257).clamp(0,65535)as u16;}
  }}
 }
 Ok(DynamicImage::ImageRgba16(p))
}
pub fn extended_loss_comparison()->Result<Value>{
 let target=extended_target()?;let [mut train,hold]=extended_synthetic_data(target)?;
 for (i,d) in train.iter_mut().enumerate(){
  d.reference.image=sparse_outliers(d.reference.image.clone(),i)?;
  d.manifest.reference.sha256=format!("{:x}",Sha256::digest(d.reference.image.as_bytes()));
  d.manifest.capture_notes="synthetic sparse patch corruption, ±20 encoded 8-bit code levels".into();
  d.manifest_sha=format!("{:x}",Sha256::digest(serde_json::to_vec(&d.manifest).map_err(err)?));
 }
 let default=ExtendedCoefficients::default();
 let train_before=extended_objective(&train,default,None)?;let hold_before=extended_objective(&hold,default,None)?;
 let mut cases=Vec::new();
 for (name,k) in [("mean_delta_e00",None),("scaled_huber_k1",Some(1.))]{
  let (c,loss_before,loss_after,trace)=extended_search(|c|extended_objective(&train,c,k))?;
  let train_after=extended_objective(&train,c,None)?;let hold_after=extended_objective(&hold,c,None)?;
  cases.push(json!({"objective":name,"huber_k":k,"objective_before":loss_before,"objective_after":loss_after,"training_before":train_before,"training_after":train_after,"clean_holdout_before":hold_before,"clean_holdout_after":hold_after,"training_evaluations":trace.len(),"candidate_coefficients":c,"coefficients":extended_errors(c,target),"trace":trace}));
 }
 Ok(json!({"schema_version":"nikon-extended-loss-comparison-v1","reference_origin":"synthetic_test","training_presets":4,"holdout_presets":4,"training_patches":256,"corrupted_patches":16,"corruption":"±20 encoded 8-bit levels, clipped at channel boundaries; training only","training_reference_sha256":train.iter().map(|d|&d.manifest.reference.sha256).collect::<Vec<_>>(),"holdout_reference_sha256":hold.iter().map(|d|&d.manifest.reference.sha256).collect::<Vec<_>>(),"cases":cases,"applied":false,"warning":"Same training images, default values, bounds, search order and evaluation ceiling, different loss functions. The observed number of evaluations may differ at bounds. Compare untransformed mean Delta E00 on untouched holdout, not the two incompatible objective values. No expectation that Huber must win; synthetic model only."}))
}

/// Standalone candidate configuration; digest binds exactly the serialized
/// typed coefficients, not a claim that the source report is authentic.
#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalibrationConfig{
 pub schema_version:String,pub renderer:String,pub coefficients:Coefficients,pub coefficients_sha256:String,pub provenance_report_sha256:Option<String>
}
fn coefficient_hash(c:Coefficients)->Result<String>{Ok(format!("{:x}",Sha256::digest(serde_json::to_vec(&c).map_err(err)?)))}
impl CalibrationConfig{
 fn validate(&self)->Result<()>{
  if self.schema_version!="nikon-calibration-config-v1"||self.renderer!="nikon-direct-display-configured-v1"{return Err("unsupported calibration configuration".into());}
  Coefficients::from_values(self.coefficients.values())?;
  if coefficient_hash(self.coefficients)?!=self.coefficients_sha256{return Err("coefficient SHA-256 mismatch".into());}
  if self.provenance_report_sha256.as_ref().is_some_and(|s|!sha(s)){return Err("invalid provenance hash".into());}
  Ok(())
 }
}
fn read_config(path:&Path)->Result<CalibrationConfig>{
 let mut bytes=Vec::new();fs::File::open(path).map_err(err)?.take(262145).read_to_end(&mut bytes).map_err(err)?;
 if bytes.len()>262144{return Err("configuration/report exceeds 256 KiB".into());}
 let v:Value=serde_json::from_slice(&bytes).map_err(err)?;
 let cfg=if v["schema_version"]=="nikon-fit-report-v1"{
  let coefficients:Coefficients=serde_json::from_value(v["candidate_coefficients"].clone()).map_err(err)?;
  CalibrationConfig{schema_version:"nikon-calibration-config-v1".into(),renderer:v["renderer"].as_str().ok_or("missing renderer")?.into(),coefficients,coefficients_sha256:v["candidate_sha256"].as_str().ok_or("missing candidate hash")?.into(),provenance_report_sha256:Some(format!("{:x}",Sha256::digest(&bytes)))}
 }else{serde_json::from_value(v).map_err(err)?};
 cfg.validate()?;Ok(cfg)
}
pub fn import_config(path:&Path)->Result<CalibrationConfig>{read_config(path)}
/// Candidate comparison on a local reference dataset. It does not change
/// current editor mode, default renderer, presets, or similarity caches.
pub fn compare_config(manifest:&Path,config:&CalibrationConfig)->Result<Value>{
 config.validate()?;
 let d=load(manifest)?;
 if nikon_core::Container::parse(&d.preset)?.recipe_json()?["semantic_status"]!="flexible_color"{return Err("configured evaluation supports Flexible Color only".into());}
 let mut modes=Vec::new();
 for (name,coeff) in [("default",Coefficients::default()),("candidate",config.coefficients)]{
  let rendered=configured_image(&d,coeff)?;
  let rows=d.manifest.regions.iter().map(|roi|measure(&rendered,&d.reference.image,roi)).collect::<Result<Vec<_>>>()?;
  let (mean,median,max)=stats(&rows,"patch_mean_delta_e00_d65")?;
  modes.push(json!({"mode":name,"coefficients":coeff,"summary":{"mean_patch_delta_e00_d65":mean,"median_patch_delta_e00_d65":median,"max_patch_delta_e00_d65":max,"mean_region_rgb_rmse":stats(&rows,"rgb_rmse")?.0},"regions":rows}));
 }
 let before=modes[0]["summary"]["mean_patch_delta_e00_d65"].as_f64().ok_or("missing metric")?;
 let after=modes[1]["summary"]["mean_patch_delta_e00_d65"].as_f64().ok_or("missing metric")?;
 Ok(json!({"schema_version":"nikon-config-comparison-v1","manifest_sha256":d.manifest_sha,"manifest":d.manifest,"configuration":config,"results":modes,"delta_e00_change":after-before,"applied":false,"warning":"Read-only candidate comparison on this dataset. Provenance hash is not a signature. Dataset independence and Nikon equivalence are not established."}))
}

#[cfg(test)]mod tests{
 use super::*;use image::{Rgba,ImageBuffer};
 #[test]fn synthetic_fit_pixel_closed_loop(){
 let report=synthetic_fit_benchmark().unwrap();
 assert!(report["training_after"].as_f64().unwrap()<report["training_before"].as_f64().unwrap());
 assert!(report["holdout_after"].as_f64().unwrap()<report["holdout_before"].as_f64().unwrap());
 assert!(report["training_evaluations"].as_u64().unwrap()<=17);
 for row in report["coefficients"].as_array().unwrap(){assert!(row["normalized_range_error"].as_f64().unwrap()<=0.1250001,"coefficient not recovered within search resolution: {row}");}
 println!("Nikon synthetic fit benchmark: {}",json!({"training_before":report["training_before"],"training_after":report["training_after"],"holdout_before":report["holdout_before"],"holdout_after":report["holdout_after"],"training_evaluations":report["training_evaluations"],"coefficients":report["coefficients"]}));
 }
 #[test]fn synthetic_mixed_pixel_closed_loop(){
 let report=synthetic_mixed_fit_benchmark().unwrap();
 assert_eq!(report["benchmark"],"mixed_factors");
 assert!(report["training_after"].as_f64().unwrap()<report["training_before"].as_f64().unwrap());
 assert!(report["holdout_after"].as_f64().unwrap()<report["holdout_before"].as_f64().unwrap());
 assert!(report["training_evaluations"].as_u64().unwrap()<=17);
 assert!(report["coefficients"].as_array().unwrap().iter().all(|v|v["normalized_range_error"].as_f64().unwrap().is_finite()));
 println!("Nikon mixed fit benchmark: {}",json!({"training_before":report["training_before"],"training_after":report["training_after"],"holdout_before":report["holdout_before"],"holdout_after":report["holdout_after"],"training_evaluations":report["training_evaluations"],"coefficients":report["coefficients"]}));
 }
 #[test]#[ignore="explicit adaptive synthetic benchmark"]fn synthetic_adaptive_off_grid(){
 let r=synthetic_adaptive_fit().unwrap();
 assert_eq!(r["benchmark"],"off_grid_adaptive");assert!(r["training_after"].as_f64().unwrap()<r["coarse_training_after"].as_f64().unwrap());
 assert!(r["holdout_after"].as_f64().unwrap()<r["holdout_before"].as_f64().unwrap());
 assert!(r["training_evaluations"].as_u64().unwrap()<=49);
 assert_eq!(r["identifiability"]["rank"],4);assert_eq!(r["identifiability"]["patch_channel_samples"],768);
 for row in r["coefficients"].as_array().unwrap(){assert!(row["normalized_range_error"].as_f64().unwrap()<0.05,"off-grid residual: {row}");}
 println!("Nikon adaptive fit benchmark: {}",json!({"training_before":r["training_before"],"coarse_training_after":r["coarse_training_after"],"training_after":r["training_after"],"holdout_before":r["holdout_before"],"holdout_after":r["holdout_after"],"training_evaluations":r["training_evaluations"],"coefficients":r["coefficients"],"identifiability":r["identifiability"]}));
 }
 #[test]fn disturbance_reproducibility(){
 let im=DynamicImage::ImageRgba16(ImageBuffer::from_pixel(32,32,Rgba([12345u16,32768,65000,65535])));
 let a=disturb_reference(im.clone(),Disturbance::Noise8,17).unwrap();let b=disturb_reference(im.clone(),Disturbance::Noise8,17).unwrap();let c=disturb_reference(im.clone(),Disturbance::Noise8,18).unwrap();
 assert_eq!(a.as_bytes(),b.as_bytes());assert_ne!(a.as_bytes(),c.as_bytes());
 let q=disturb_reference(im,Disturbance::Quantized8,0).unwrap();
 for p in q.as_rgba16().unwrap().pixels(){assert_eq!(p[3],65535);for i in 0..3{assert_eq!(p[i]%257,0);}}
 }
 #[test]#[ignore="explicit synthetic robustness suite"]fn synthetic_robustness_suite(){
 let r=synthetic_robustness().unwrap();assert_eq!(r["case_count"],3);
 for c in r["cases"].as_array().unwrap(){
  assert!(c["training_after"].as_f64().unwrap()<c["training_before"].as_f64().unwrap());
  assert!(c["observed_holdout_after"].as_f64().unwrap()<c["observed_holdout_before"].as_f64().unwrap());
  assert!(c["clean_holdout_after"].as_f64().unwrap()<c["clean_holdout_before"].as_f64().unwrap());
  assert!(c["max_normalized_coefficient_error"].as_f64().unwrap()<0.15);
  assert!(c["training_evaluations"].as_u64().unwrap()<=49);
  println!("Nikon robustness case: {}",json!({"disturbance":c["disturbance"],"training_before":c["training_before"],"training_after":c["training_after"],"observed_holdout_before":c["observed_holdout_before"],"observed_holdout_after":c["observed_holdout_after"],"clean_holdout_before":c["clean_holdout_before"],"clean_holdout_after":c["clean_holdout_after"],"max_normalized_coefficient_error":c["max_normalized_coefficient_error"],"training_evaluations":c["training_evaluations"],"coefficients":c["coefficients"],"rank":c["rank"]}));
 }
 }
 #[test]fn extended_search_and_huber_math(){
 let target=ExtendedCoefficients{shadows:0.001125,grade_brightness:0.0017,..ExtendedCoefficients::default()};
 let(_,before,after,trace)=extended_search(|x|Ok(x.values().iter().zip(target.values()).map(|(a,b)|(a-b).powi(2)).sum())).unwrap();
 assert!(after<before);assert!(trace.len()<=79);
 assert_eq!(region_loss(&[0.,1.,10.],None).unwrap(),11./3.);
 assert!((region_loss(&[0.,1.,10.],Some(1.)).unwrap()-10./3.).abs()<1e-12);
 assert!(region_loss(&[1.],Some(0.)).is_err());
 }
 #[test]fn extended_endpoint_response(){
 let r=extended_coefficient_audit().unwrap();assert_eq!(r["fields"],13);assert_eq!(r["responsive"],13);assert_eq!(r["evaluations"],26);
 println!("Nikon extended endpoint response: {}",r);
 }
 #[test]fn extended_rank_diagnostic(){
 let r=matrix_diagnostics(&[vec![1.,0.,0.],vec![0.,1.,0.],vec![2.,0.,0.],vec![0.,0.,0.]]).unwrap();
 assert_eq!(r["rank"],2);assert_eq!(r["columns"],4);assert!(r["correlations"][3][3].is_null());assert_eq!(r["strongest_pair"]["correlation"],1.);
 }
 #[test]#[ignore="explicit 13-coefficient mixed pixel benchmark"]fn extended_synthetic_pixel_fit(){
 let r=extended_synthetic_benchmark().unwrap();
 assert!(r["training_after"].as_f64().unwrap()<r["training_before"].as_f64().unwrap());
 assert!(r["holdout_after"].as_f64().unwrap()<r["holdout_before"].as_f64().unwrap());
 assert!(r["training_evaluations"].as_u64().unwrap()<=79);
 assert_eq!(r["identifiability"]["columns"],13);assert_eq!(r["identifiability"]["patch_channel_samples"],768);
 assert!(r["identifiability"]["rank"].as_u64().unwrap()>0);assert_eq!(r["coefficients"].as_array().unwrap().len(),13);
 println!("Nikon extended pixel fit: {}",json!({"training_before":r["training_before"],"training_after":r["training_after"],"holdout_before":r["holdout_before"],"holdout_after":r["holdout_after"],"training_evaluations":r["training_evaluations"],"coefficients":r["coefficients"],"identifiability":r["identifiability"]}));
 }
 #[test]fn coupled_search_math_and_sparse_outliers(){
 let target=ExtendedCoefficients::from_values([0.006,0.01,0.3,0.002,0.0015,0.00159375,0.0015,0.00134375,0.01,0.003,0.0012,0.002,0.0035]).unwrap();
 let loss=|c:ExtendedCoefficients|Ok(c.values().iter().zip(target.values()).map(|(a,b)|(a-b).powi(2)).sum());
 let initial=ExtendedCoefficients::default();let before=loss(initial).unwrap();let(_,after,trace)=coupled_refine(initial,before,loss).unwrap();assert!(after<before);assert!(trace.len()<=76);
 let im=DynamicImage::ImageRgba16(ImageBuffer::from_pixel(32,32,Rgba([32768u16,32768,32768,65535])));
 let noisy=sparse_outliers(im.clone(),0).unwrap();assert_eq!(noisy.as_rgba16().unwrap().pixels().zip(im.as_rgba16().unwrap().pixels()).filter(|(a,b)|a!=b).count(),64);
 }
 #[test]#[ignore="explicit coupled refinement benchmark"]fn extended_coupled_pixel_fit(){
 let r=extended_coupled_benchmark().unwrap();assert!(r["training_after"].as_f64().unwrap()<r["coarse_training_after"].as_f64().unwrap());assert!(r["holdout_after"].as_f64().unwrap()<r["holdout_before"].as_f64().unwrap());assert!(r["refinement_evaluations"].as_u64().unwrap()<=76);
 println!("Nikon coupled pixel fit: {}",json!({"training_before":r["training_before"],"coarse_training_after":r["coarse_training_after"],"training_after":r["training_after"],"holdout_before":r["holdout_before"],"coarse_holdout_after":r["coarse_holdout_after"],"holdout_after":r["holdout_after"],"training_evaluations":r["training_evaluations"],"coefficients":r["coefficients"]}));
 }
 #[test]#[ignore="explicit mean vs Huber pixel benchmark"]fn extended_loss_pixel_comparison(){
 let r=extended_loss_comparison().unwrap();assert_eq!(r["corrupted_patches"],16);let cases=r["cases"].as_array().unwrap();assert_eq!(cases.len(),2);
 for c in cases{assert!(c["objective_after"].as_f64().unwrap()<c["objective_before"].as_f64().unwrap());assert!(c["clean_holdout_after"].as_f64().unwrap()<c["clean_holdout_before"].as_f64().unwrap());assert!(c["training_evaluations"].as_u64().unwrap()<=79);
 println!("Nikon loss comparison: {}",json!({"objective":c["objective"],"training_before":c["training_before"],"training_after":c["training_after"],"clean_holdout_before":c["clean_holdout_before"],"clean_holdout_after":c["clean_holdout_after"],"training_evaluations":c["training_evaluations"],"coefficients":c["coefficients"]}));}
 }
 #[test]fn configuration_digest_and_bounds(){
 let coeff=Coefficients::default();
 let mut cfg=CalibrationConfig{schema_version:"nikon-calibration-config-v1".into(),renderer:"nikon-direct-display-configured-v1".into(),coefficients:coeff,coefficients_sha256:coefficient_hash(coeff).unwrap(),provenance_report_sha256:None};
 assert!(cfg.validate().is_ok());cfg.coefficients.contrast=0.007;assert!(cfg.validate().is_err());cfg.coefficients_sha256=coefficient_hash(cfg.coefficients).unwrap();assert!(cfg.validate().is_ok());cfg.coefficients.saturation=1.;cfg.coefficients_sha256=coefficient_hash(cfg.coefficients).unwrap();assert!(cfg.validate().is_err());
 }
 #[test]fn bounded_search_and_holdout_isolation(){
 let target=Coefficients{contrast:0.0075,saturation:0.007,..Coefficients::default()};
 let mut calls=0;let (c,before,after,trace)=search(|cfg|{calls+=1;Ok(cfg.values().iter().zip(target.values()).map(|(a,b)|(a-b).powi(2)).sum())}).unwrap();
 assert!(after<before);assert_eq!(calls,trace.len());assert!(calls<=17);assert!(Coefficients::from_values(c.values()).is_ok());
 assert!(search(|_|Ok(f64::NAN)).is_err());
 }
 #[test]fn ciede2000_reference_pairs(){
 // Sharma et al. 2005, supplementary test data, representative cases.
 let cases=[
 ([50.,2.6772,-79.7751],[50.,0.,-82.7485],2.0425),
 ([50.,3.1571,-77.2803],[50.,0.,-82.7485],2.8615),
 ([50.,2.8361,-74.0200],[50.,0.,-82.7485],3.4412),
 ([50.,-1.3802,-84.2814],[50.,0.,-82.7485],1.0000),
 ([50.,0.,0.],[50.,-1.,2.],2.3669),
 ([50.,-1.,2.],[50.,0.,0.],2.3669),
 ([50.,2.5,0.],[50.,0.,-2.5],4.3065),
 ([60.2574,-34.0099,36.2677],[60.4626,-34.1751,39.4387],1.2644),
 ([63.0109,-31.0961,-5.8663],[62.8187,-29.7946,-4.0864],1.2630),
 ([35.0831,-44.1164,3.7933],[35.0232,-40.0716,1.5901],1.8645),
 ];
 for (a,b,expected) in cases{let v=delta_e00(a,b);assert!((v-expected).abs()<0.00006,"expected {expected}, actual {v}");assert!((v-delta_e00(b,a)).abs()<1e-12);assert_eq!(delta_e00(a,a),0.);}
 println!("Nikon CIEDE2000 references: 10/10");
 }
 #[test]fn patch_metrics_known(){
  let a=DynamicImage::ImageRgba16(ImageBuffer::from_pixel(4,4,Rgba([16384u16,32768,49152,65535])));
  let b=DynamicImage::ImageRgba16(ImageBuffer::from_pixel(4,4,Rgba([32768u16,32768,49152,65535])));
  let roi=Region{id:"patch".into(),x:1,y:1,width:2,height:2};
  let same=measure(&a,&a,&roi).unwrap();assert_eq!(same["rgb_rmse"],0.);assert_eq!(same["patch_mean_delta_e76_d65"],0.);assert_eq!(same["patch_mean_delta_e00_d65"],0.);
  let diff=measure(&a,&b,&roi).unwrap();let expected=16384./65535./3.0f64.sqrt();
  assert!((diff["rgb_rmse"].as_f64().unwrap()-expected).abs()<1e-12);assert!(diff["patch_mean_delta_e76_d65"].as_f64().unwrap()>0.);
  let bad=Region{x:4,..roi};assert!(measure(&a,&b,&bad).is_err());
 }
 #[test]fn lab_endpoints(){
  let white=lab([1.;3]);let black=lab([0.;3]);assert!((white[0]-100.).abs()<0.0001);assert!(white[1].abs()<0.0001&&white[2].abs()<0.0001);assert_eq!(black,[0.;3]);
  assert!(!basename("../test.png"));assert!(!basename("C:\\test.png"));assert!(basename("test.png"));
 }
 #[test]fn synthetic_dataset_roundtrip(){
  use nikon_core::{Container,Record};
  let folder=std::env::temp_dir().join(format!("nikon-reference-test-{}",std::process::id()));fs::create_dir(&folder).unwrap();
  let run=(||->Result<()>{
   let image=DynamicImage::ImageRgba16(ImageBuffer::from_fn(8,8,|x,y|Rgba([(x*7000)as u16,(y*7000)as u16,25000,65535])));
   let managed=color_core::normalize(image,None,color_core::Policy::AssumeSrgbIfMissing).map_err(err)?;
   let preset=Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x200,payload:b"Reference".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1e00,payload:vec![128,1]}]}.serialize()?;
   let (output,_)=crate::nikon_preview::render_image_mode(managed.image.clone(),"test",&preset,1.,"direct_full")?;
   for (name,im) in [("input.png",&managed.image),("reference.png",&output)]{color_core::write_png(fs::File::create(folder.join(name)).map_err(err)?,im,managed.output_icc.clone()).map_err(err)?;}
   fs::write(folder.join("preset.NP3"),preset).map_err(err)?;
   let asset=|name:&str|->Result<Asset>{Ok(Asset{file:name.into(),sha256:crate::hash_file(&folder.join(name))?})};
   let mut m=Manifest{schema_version:"nikon-reference-v1".into(),dataset_id:"test".into(),reference_origin:"synthetic_test".into(),camera:"synthetic".into(),firmware:"none".into(),reference_software:"self-rendered fixture".into(),capture_notes:"test only, not Nikon data".into(),source:asset("input.png")?,reference:asset("reference.png")?,preset:asset("preset.NP3")?,width:8,height:8,assume_srgb_if_missing:false,alignment_confirmed:true,regions:vec![Region{id:"all".into(),x:0,y:0,width:8,height:8}]};
   let path=folder.join("manifest.json");fs::write(&path,serde_json::to_vec(&m).map_err(err)?).map_err(err)?;
   let report=evaluate(&path,"direct_full")?;assert_eq!(report["regions"][0]["rgb_rmse"],0.);assert_eq!(report["summary"]["mean_patch_delta_e76_d65"],0.);
   let cfg=CalibrationConfig{schema_version:"nikon-calibration-config-v1".into(),renderer:"nikon-direct-display-configured-v1".into(),coefficients:Coefficients::default(),coefficients_sha256:coefficient_hash(Coefficients::default())?,provenance_report_sha256:None};
   let cfg_path=folder.join("config.json");fs::write(&cfg_path,serde_json::to_vec(&cfg).map_err(err)?).map_err(err)?;
   let read=import_config(&cfg_path)?;let comparison=compare_config(&path,&read)?;
   assert_eq!(comparison["delta_e00_change"],0.);assert_eq!(comparison["applied"],false);
   let all=evaluate_all(&path)?;assert_eq!(all["completed"],5);assert!(all["failures"].as_array().unwrap().is_empty());assert!(all["best_mean_patch_delta_e00_modes"].as_array().unwrap().contains(&json!("direct_full")));assert_eq!(all["manifest_sha256"],report["manifest_sha256"]);
   for row in all["results"].as_array().unwrap(){assert_eq!(row["manifest_sha256"],report["manifest_sha256"]);assert_eq!(row["regions"].as_array().unwrap().len(),1);}
   println!("Nikon reference comparison: synthetic 5/5 modes");
   m.reference.sha256="0".repeat(64);fs::write(&path,serde_json::to_vec(&m).map_err(err)?).map_err(err)?;assert!(evaluate(&path,"direct_full").is_err());
   Ok(())
  })();
  fs::remove_dir_all(folder).unwrap();run.unwrap();
 }
}

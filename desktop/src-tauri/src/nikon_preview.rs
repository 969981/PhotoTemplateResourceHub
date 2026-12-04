//! Nikon -> XMP -> display RGB 33^3 LUT. Not Nikon or Adobe rendering.
use crate::{Result,Session,Edit,xmp_import::Pending};
use nikon_core::Container;
use serde_json::{Value,json};
pub const ALGORITHM:&str="nikon-xmp-display-approx-v1";
pub fn prepare(name:&str,bytes:&[u8])->Result<(Vec<u8>,Value)>{prepare_size(name,bytes,33)}
pub fn prepare_size(name:&str,bytes:&[u8],size:usize)->Result<(Vec<u8>,Value)>{
 let c=Container::parse(bytes)?;let info=c.recipe_json()?;
 let classic=info["semantic_status"]!="flexible_color";
 let xml=if classic{c.export_classic_xmp()?}else{c.export_xmp(true)?};
 let p=Pending::from_bytes(name.into(),xml.as_bytes())?;
 let mut losses=vec!["Nikon camera profile and RAW development not reproduced","Adobe rendering not reproduced","Sharpening, mid-range sharpening and clarity not applied"];
 if classic{losses.push("Classic preset only partially mapped; monochrome conversion may be unsupported by the LUT engine");}
 if !info["curve"].is_null(){losses.push("Stored 257-entry LUT sampled to 16 curve points");}
 let report=json!({"algorithm":ALGORITHM,"source_sha256":info["sha256"],"classic_partial":classic,"mapped":p.report.mapped,"unsupported":p.report.unsupported,"rejected":p.report.rejected,"losses":losses,"grid_size":size,"nikon_equivalence_validated":false,"adobe_equivalence_validated":false});
 Ok((p.cube_size(size)?,report))
}
pub const DIRECT_CURVE:&str="nikon-stored-curve-hybrid-v1";
/// Keep all non-curve mappings and stage order identical to the baseline.
/// Only the master curve bypasses the intermediate 16-point XMP sampling.
pub fn prepare_mode(name:&str,bytes:&[u8],size:usize,mode:&str)->Result<(Vec<u8>,Value)>{
 if mode=="xmp"{return prepare_size(name,bytes,size);}
 if mode=="direct_spatial"||mode=="direct_full"{
  let(cube,mut report)=if mode=="direct_full"{crate::nikon_classic::prepare(name,bytes,size)?}else{prepare_mode(name,bytes,size,"direct_color")?};
  let(_,spatial)=spatial_parameters(bytes)?;
  report["requested_algorithm"]=json!(if mode=="direct_full"{"nikon-direct-full-experiment-v1"}else{"nikon-direct-spatial-v1"});
  report["spatial"]=spatial;report["spatial_applied"]=json!(false);
  report["spatial_note"]=json!("CUBE contains global color only; spatial filters cannot be encoded in LUT");
  return Ok((cube,report));
 }
 if mode=="direct_color"{
  let info=Container::parse(bytes)?.recipe_json()?;
  if info["semantic_status"]=="flexible_color"{
   let(cube,mut report)=crate::nikon_direct::prepare(bytes,size)?;report["direct_color_applied"]=json!(true);return Ok((cube,report));
  }
  let(cube,mut report)=prepare_mode(name,bytes,size,"stored_curve")?;
  report["requested_algorithm"]=json!(crate::nikon_direct::ALGORITHM);report["direct_color_applied"]=json!(false);report["direct_color_reason"]=json!("classic mode: fallback to stored curve hybrid");return Ok((cube,report));
 }
 if mode!="stored_curve"{return Err("unknown Nikon render mode".into());}
 let (baseline,mut report)=prepare_size(name,bytes,size)?;
 let c=Container::parse(bytes)?;let info=c.recipe_json()?;
 report["requested_algorithm"]=json!(DIRECT_CURVE);
 if info["curve"].is_null(){report["direct_curve_applied"]=json!(false);report["direct_curve_reason"]=json!("no stored curve; unchanged baseline");return Ok((baseline,report));}
 let master:Vec<u16>=serde_json::from_value(info["curve"]["lut_u16_be"].clone()).map_err(crate::err)?;
 if master.len()!=257||master.iter().any(|&v|v>32767){return Err("invalid stored 257-node LUT".into());}
 let classic=info["semantic_status"]!="flexible_color";
 let xml=if classic{c.export_classic_xmp()?}else{c.export_xmp(true)?};
 let p=Pending::from_bytes(name.into(),xml.as_bytes())?;
 let lut=p.report.generate_lut_with_master(size,&master)?;
 use std::fmt::Write;
 let mut cube=format!("LUT_3D_SIZE {size}\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n");
 for [r,g,b] in lut.samples(){writeln!(&mut cube,"{r:.6} {g:.6} {b:.6}").map_err(crate::err)?;}
 report["algorithm"]=json!(DIRECT_CURVE);report["direct_curve_applied"]=json!(true);
 report["curve_samples"]=json!(257);report["curve_interpolation"]=json!("linear 15-bit stored master LUT; RGB application stage is approximate");
 if let Some(losses)=report["losses"].as_array_mut(){losses.retain(|v|v.as_str()!=Some("Stored 257-entry LUT sampled to 16 curve points"));losses.push(json!("3D lattice resampling and assumed display RGB master-curve stage; other parameters still use XMP approximation"));}
 Ok((cube.into_bytes(),report))
}
pub(crate) fn spatial_parameters(bytes:&[u8])->Result<(image_core::spatial::Spatial,Value)>{
 let info=Container::parse(bytes)?.recipe_json()?;let flex=info["semantic_status"]=="flexible_color";
 let mut active=Vec::new();let mut skipped=Vec::new();
 let mut read=|key:&str,lo:f64,hi:f64|{
  let v=if flex{&info["parameters"][key]}else{&info["classic"]["fields"][key]["value"]};
  if !flex&&info["classic"]["fields"][key]["state"]!="numeric"{skipped.push(key.to_string());return 0.;}
  if let Some(n)=v.as_f64().filter(|n|n.is_finite()&&(lo..=hi).contains(n)){active.push(key.to_string());n as f32}else{skipped.push(key.to_string());0.}
 };
 let p=image_core::spatial::Spatial{sharpening:read("sharpening",-3.,9.),mid_range:read("mid_range_sharpening",-5.,5.),clarity:read("clarity",-5.,5.)};p.validate()?;
 Ok((p,json!({"algorithm":"nikon-multiscale-box-detail-v1","sharpening":p.sharpening,"mid_range_sharpening":p.mid_range,"clarity":p.clarity,"decoded":active,"skipped":skipped,"classic_candidate":!flex,"filter_effect_applied":false,"nikon_equivalence_validated":false})))
}
fn spatial_image(im:image::DynamicImage,bytes:&[u8],strength:f32,report:&mut Value)->Result<image::DynamicImage>{
 let(p,details)=spatial_parameters(bytes)?;let radii=image_core::spatial::radii(im.width(),im.height());
 let out=image_core::spatial::apply(im,p,strength)?;
 report["spatial"]=details;report["spatial_applied"]=json!(!p.neutral()&&strength!=0.);
 report["spatial_radii_px"]=json!(radii);report["spatial_note"]=json!("experimental post-color multiscale luma detail; camera algorithms not restored; classic filter status in color report");
 if let Some(losses)=report["losses"].as_array_mut(){losses.push(json!("spatial settings now approximated separately; not original Nikon algorithms"));}
 Ok(out)
}
pub fn render(s:&Session,name:&str,bytes:&[u8],strength:f32)->Result<Value>{
 render_mode(s,name,bytes,strength,"xmp")
}
pub fn render_mode(s:&Session,name:&str,bytes:&[u8],strength:f32,mode:&str)->Result<Value>{
 let(cube,mut report)=prepare_mode(name,bytes,33,mode)?;
 let local=crate::catalog::parse_local(&cube,name,"cube")?;
 let edit=Edit{recipe_id:local.info.id.clone(),strength,interpolation:"tetrahedral".into()};
 let rendered=if mode=="direct_spatial"||mode=="direct_full"{let im=crate::apply_selected(s.preview.clone(),&edit,Some(&local))?;let im=spatial_image(im,bytes,strength,&mut report)?;crate::preview_image(&im,&s.icc)?}else{crate::preview_selected(s,&edit,Some(&local))?};
 Ok(json!({"name":name,"image":rendered,"report":report,"strength":strength}))
}
pub fn export_full(s:&Session,name:&str,bytes:&[u8],strength:f32,path:&std::path::Path)->Result<Value>{
 export_full_mode(s,name,bytes,strength,path,"xmp")
}
pub fn export_full_mode(s:&Session,name:&str,bytes:&[u8],strength:f32,path:&std::path::Path,mode:&str)->Result<Value>{
 let(cube,mut report)=prepare_mode(name,bytes,33,mode)?;
 let local=crate::catalog::parse_local(&cube,name,"cube")?;
 let edit=Edit{recipe_id:local.info.id.clone(),strength,interpolation:"tetrahedral".into()};
 if mode=="direct_spatial"||mode=="direct_full"{let im=crate::apply_selected(s.full.clone(),&edit,Some(&local))?;let im=spatial_image(im,bytes,strength,&mut report)?;crate::export_image(&im,&s.icc,path)?;}else{crate::export_selected(s,&edit,path,Some(&local))?;}
 Ok(json!({"report":report,"strength":strength,"source_identity":s.identity,"width":s.full.width(),"height":s.full.height()}))
}
pub fn batch(s:&Session,items:Vec<(String,Vec<u8>)>,strength:f32)->Result<Value>{
 batch_mode(s,items,strength,"xmp")
}
pub fn batch_mode(s:&Session,items:Vec<(String,Vec<u8>)>,strength:f32,mode:&str)->Result<Value>{
 if mode!="xmp"&&mode!="stored_curve"&&mode!="direct_color"&&mode!="direct_spatial"&&mode!="direct_full"{return Err("unknown Nikon render mode".into());}
 if items.is_empty()||items.len()>4||!strength.is_finite()||!(0. ..=1.).contains(&strength){return Err("请选择1–4个预设，强度须为0–100%".into());}
 let before=crate::opened(s)?;
 let results:Vec<_>=items.into_iter().map(|(name,bytes)|match render_mode(s,&name,&bytes,strength,mode){Ok(v)=>v,Err(e)=>json!({"name":name,"error":e})}).collect();
 Ok(json!({"source":before,"source_identity":s.identity,"results":results}))
}
#[cfg(test)]mod tests{
 use super::*;use nikon_core::Record;
 fn sample(sat:u8)->Vec<u8>{Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x200,payload:b"Sample".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1e00,payload:vec![sat,1]}]}.serialize().unwrap()}
 #[test]fn lut_and_report(){
 let(a,r)=prepare("neutral",&sample(128)).unwrap();let(b,_)=prepare("muted",&sample(78)).unwrap();assert_ne!(a,b);assert_eq!(r["grid_size"],33);assert_eq!(r["nikon_equivalence_validated"],false);assert!(r["mapped"].as_array().unwrap().iter().any(|v|v=="Saturation"));assert!(crate::catalog::parse_local(&b,"muted","cube").is_ok());
 }
 #[test]#[ignore="requires pinned Nikon-Recipes corpus"]fn pinned_lut_corpus(){
 let root=std::path::PathBuf::from(std::env::var("NIKON_CORPUS").unwrap());
 let files=crate::nikon_library::folder_files(&root).unwrap();assert_eq!(files.len(),282);
 let mut flexible=0;let mut classic=0;let mut classic_partial=0;let mut classic_unmapped=0;
 for f in files{
  let bytes=std::fs::read(&f).unwrap();let c=Container::parse(&bytes).unwrap();let info=c.recipe_json().unwrap();
  let is_classic=info["semantic_status"]!="flexible_color";
  if is_classic{classic+=1;}else{flexible+=1;}
  let name=info["name"].as_str().unwrap_or("Nikon");
  match prepare(name,&bytes){
   Ok((cube,report))=>{
    let local=crate::catalog::parse_local(&cube,name,"cube").unwrap();
    assert_eq!(local.lut.size(),33);assert_eq!(local.lut.samples().len(),35937);
    assert!(local.lut.samples().iter().flatten().all(|v|v.is_finite()&&(0. ..=1.).contains(v)));
    assert_eq!(report["source_sha256"],info["sha256"]);assert_eq!(report["nikon_equivalence_validated"],false);
    if is_classic{classic_partial+=1;}
   },
   Err(e) if is_classic&&e=="没有可映射的全局 XMP 参数"=>{classic_unmapped+=1;},
   Err(e)=>panic!("LUT conversion failed for {}: {e}",f.display()),
  }
 }
 assert_eq!(flexible,264);assert_eq!(classic,18);assert_eq!(classic_partial+classic_unmapped,18);
 println!("Nikon LUT corpus: flexible={flexible} classic_partial={classic_partial} classic_unmapped={classic_unmapped} grid=33");
 }
 #[test]fn no_curve_baseline_unchanged(){
 let a=sample(128);let(x,_)=prepare_size("a",&a,17).unwrap();let(y,r)=prepare_mode("a",&a,17,"stored_curve").unwrap();
 assert_eq!(x,y);assert_eq!(r["direct_curve_applied"],false);assert!(prepare_mode("a",&a,17,"bad").is_err());
 }
 #[test]#[ignore="requires pinned Nikon-Recipes corpus"]fn pinned_direct_curves(){
 let root=std::path::PathBuf::from(std::env::var("NIKON_CORPUS").unwrap());let mut curves=0;let mut changed=0;let mut unchanged=0;let mut max_rms=0.0f64;
 for path in crate::nikon_library::folder_files(&root).unwrap(){
  let bytes=std::fs::read(&path).unwrap();let info=Container::parse(&bytes).unwrap().recipe_json().unwrap();
  let name=info["name"].as_str().unwrap_or("Nikon");let(a,_)=prepare_size(name,&bytes,17).unwrap();let(b,r)=prepare_mode(name,&bytes,17,"stored_curve").unwrap();
  if info["curve"].is_null(){assert_eq!(a,b);assert_eq!(r["direct_curve_applied"],false);unchanged+=1;continue}
  curves+=1;assert_eq!(r["direct_curve_applied"],true);assert_eq!(r["curve_samples"],257);
  let al=crate::catalog::parse_local(&a,name,"cube").unwrap().lut;let bl=crate::catalog::parse_local(&b,name,"cube").unwrap().lut;
  assert!(bl.samples().iter().flatten().all(|v|v.is_finite()&&(0. ..=1.).contains(v)));
  let rms=(al.samples().iter().zip(bl.samples()).flat_map(|(x,y)|x.iter().zip(y)).map(|(x,y)|(f64::from(*x)-f64::from(*y)).powi(2)).sum::<f64>()/(4913.*3.)).sqrt();
  max_rms=max_rms.max(rms);if a!=b{changed+=1;}
 }
 assert_eq!(curves,154);assert_eq!(unchanged,128);assert!(changed>0);
 println!("Nikon direct curve corpus: curves={curves} no_curve_unchanged={unchanged} changed={changed} max_rgb_rms={max_rms:.8}");
 }
 #[test]fn spatial_distinguishes_clarity(){
 let mut a=Container::parse(&sample(128)).unwrap();a.records.push(Record{tag:0x700,payload:vec![128,4]});let mut b=a.clone();b.records.last_mut().unwrap().payload[0]=148;
 let a=a.serialize().unwrap();let b=b.serialize().unwrap();
 let(x,_)=prepare_mode("a",&a,17,"direct_spatial").unwrap();let(y,r)=prepare_mode("b",&b,17,"direct_spatial").unwrap();assert_eq!(x,y);assert_eq!(r["spatial_applied"],false);
 let im=image::DynamicImage::ImageRgb16(image::ImageBuffer::from_fn(32,16,|x,_|{let v=if x<16{22000}else{42000};image::Rgb([v,v,v])}));
 let s=Session{full:im.clone(),preview:im,icc:vec![],name:"edge".into(),source:"test".into(),identity:"edge".into()};
 let ra=render_mode(&s,"a",&a,1.,"direct_spatial").unwrap();let rb=render_mode(&s,"b",&b,1.,"direct_spatial").unwrap();
 assert_ne!(ra["image"]["url"],rb["image"]["url"]);assert_eq!(rb["report"]["spatial_applied"],true);
 let zero=render_mode(&s,"b",&b,0.,"direct_spatial").unwrap();assert_eq!(zero["image"]["url"],crate::opened(&s).unwrap().preview);
 }
 #[test]#[ignore="requires pinned Nikon-Recipes corpus"]fn pinned_spatial(){
 let root=std::path::PathBuf::from(std::env::var("NIKON_CORPUS").unwrap());let mut total=0;let mut active=0;
 for path in crate::nikon_library::folder_files(&root).unwrap(){let bytes=std::fs::read(path).unwrap();let(p,_)=spatial_parameters(&bytes).unwrap();total+=1;if !p.neutral(){active+=1;}
 let im=image::DynamicImage::ImageRgb16(image::ImageBuffer::from_fn(32,16,|x,y|image::Rgb([(x*1000+y*500)as u16,20000,30000])));
 let out=image_core::spatial::apply(im.clone(),p,1.).unwrap();assert_eq!(out.color(),im.color());assert_eq!(out.width(),32);assert_eq!(out.height(),16);
 }assert_eq!(total,282);println!("Nikon spatial corpus: total={total} non_neutral={active}");
 }
 #[test]fn actual_image_preview(){
 let im=image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(8,6,image::Rgba([180,80,30,255])));
 let s=Session{full:im.clone(),preview:im,icc:vec![],name:"synthetic.png".into(),source:"test sRGB".into(),identity:"synthetic".into()};
 let original=crate::opened(&s).unwrap().preview;
 let zero=render(&s,"muted",&sample(78),0.).unwrap();assert_eq!(zero["image"]["url"],original);
 let out=batch(&s,vec![("neutral".into(),sample(128)),("muted".into(),sample(78))],1.).unwrap();
 assert_eq!(out["results"].as_array().unwrap().len(),2);
 assert_ne!(out["results"][1]["image"]["url"],original);
 assert_eq!(crate::opened(&s).unwrap().preview,original);
 }
}

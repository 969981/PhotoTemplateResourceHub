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
pub fn render(s:&Session,name:&str,bytes:&[u8],strength:f32)->Result<Value>{
 render_mode(s,name,bytes,strength,"xmp")
}
pub fn render_mode(s:&Session,name:&str,bytes:&[u8],strength:f32,mode:&str)->Result<Value>{
 let(cube,report)=prepare_mode(name,bytes,33,mode)?;
 let local=crate::catalog::parse_local(&cube,name,"cube")?;
 let edit=Edit{recipe_id:local.info.id.clone(),strength,interpolation:"tetrahedral".into()};
 let rendered=crate::preview_selected(s,&edit,Some(&local))?;
 Ok(json!({"name":name,"image":rendered,"report":report,"strength":strength}))
}
pub fn export_full(s:&Session,name:&str,bytes:&[u8],strength:f32,path:&std::path::Path)->Result<Value>{
 export_full_mode(s,name,bytes,strength,path,"xmp")
}
pub fn export_full_mode(s:&Session,name:&str,bytes:&[u8],strength:f32,path:&std::path::Path,mode:&str)->Result<Value>{
 let(cube,report)=prepare_mode(name,bytes,33,mode)?;
 let local=crate::catalog::parse_local(&cube,name,"cube")?;
 let edit=Edit{recipe_id:local.info.id.clone(),strength,interpolation:"tetrahedral".into()};
 crate::export_selected(s,&edit,path,Some(&local))?;
 Ok(json!({"report":report,"strength":strength,"source_identity":s.identity,"width":s.full.width(),"height":s.full.height()}))
}
pub fn batch(s:&Session,items:Vec<(String,Vec<u8>)>,strength:f32)->Result<Value>{
 batch_mode(s,items,strength,"xmp")
}
pub fn batch_mode(s:&Session,items:Vec<(String,Vec<u8>)>,strength:f32,mode:&str)->Result<Value>{
 if mode!="xmp"&&mode!="stored_curve"&&mode!="direct_color"{return Err("unknown Nikon render mode".into());}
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

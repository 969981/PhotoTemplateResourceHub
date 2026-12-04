//! Experimental monochrome filter and toning, not Nikon camera processing.
//! Enum candidates: ExifTool Nikon PictureControl tags; cross-check pinned NP3s.
use crate::{Result,err};
use nikon_core::Container;
use serde_json::{Value,json};
use std::fmt::Write;
pub const ALGORITHM:&str="nikon-classic-mono-experiment-v1";
fn enum_raw(info:&Value,key:&str)->Option<u8>{
 let f=&info["classic"]["fields"][key];
 if f["state"]!="numeric"{return None}
 f["raw"].as_u64().and_then(|v|u8::try_from(v).ok())
}
fn filter(code:u8)->Option<(&'static str,[f32;3])>{
 Some(match code{
  0x80=>("Off",[0.2126,0.7152,0.0722]),
  0x81=>("Yellow",[0.36,0.61,0.03]),
  0x82=>("Orange",[0.55,0.43,0.02]),
  0x83=>("Red",[0.75,0.24,0.01]),
  0x84=>("Green",[0.15,0.80,0.05]),
  _=>return None
 })
}
fn tint(code:u8)->Option<(&'static str,[f64;3])>{
 Some(match code{
  0x80=>("B&W",[0.;3]),0x81=>("Sepia",[1.,0.66,0.32]),
  0x82=>("Cyanotype",[0.12,0.54,1.]),0x83=>("Red",[1.,0.,0.]),
  0x84=>("Yellow",[1.,1.,0.]),0x85=>("Green",[0.,1.,0.]),
  0x86=>("Blue-green",[0.,1.,0.75]),0x87=>("Blue",[0.,0.,1.]),
  0x88=>("Purple-blue",[0.40,0.,1.]),0x89=>("Red-purple",[1.,0.,0.55]),
  _=>return None
 })
}
fn luminance(v:[f32;3],weights:[f32;3])->f32{
 v.into_iter().zip(weights).map(|(v,w)|v*w).sum::<f32>().clamp(0.,1.)
}
/// Opt in only for known monochrome base or classic NP3s with supported
/// filter/toning enums. Other base codes are not assigned invented names.
pub fn prepare(name:&str,bytes:&[u8],size:usize)->Result<(Vec<u8>,Value)>{
 let info=Container::parse(bytes)?.recipe_json()?;
 let (baseline,mut report)=crate::nikon_preview::prepare_mode(name,bytes,size,"direct_color")?;
 let classic=matches!(info["semantic_status"].as_str(),Some("classic_np3_candidate"|"legacy_ncp_candidate"));
 let raw_filter=enum_raw(&info,"filter_effect");
 let raw_tone=enum_raw(&info,"toning_type");
 let known_base=info["classic"]["base_name"]=="Monochrome";
 // Unknown classic bases may expose the candidate filter field. Restrict
 // the experimental grayscale path to known monochrome or explicit valid filter.
 let mono=classic&&(known_base||raw_filter.and_then(filter).is_some());
 report["classic_mono_requested"]=json!(true);
 report["classic_mono_applied"]=json!(mono);
 report["filter_raw"]=json!(raw_filter);
 report["toning_raw"]=json!(raw_tone);
 if !mono{report["classic_mono_reason"]=json!("not a classic monochrome candidate; unchanged direct color");return Ok((baseline,report))}
 let (filter_name,weights)=raw_filter.and_then(filter).unwrap_or(("Off",[0.2126,0.7152,0.0722]));
 let tone=raw_tone.and_then(tint);
 // Candidate strength scale, apply only an explicitly numeric 1..7.
 let strength=info["classic"]["fields"]["toning_strength"]["value"].as_f64().filter(|v|(1. ..=7.).contains(v));
 let use_tone=tone.is_some()&&raw_tone!=Some(0x80)&&strength.is_some();
 let local=crate::catalog::parse_local(&baseline,name,"cube")?;
 let mut cube=format!("LUT_3D_SIZE {size}\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n");
 let d=(size-1)as f32;
 for b in 0..size{for g in 0..size{for r in 0..size{
  let y=luminance([r as f32/d,g as f32/d,b as f32/d],weights);
  let mapped=local.lut.sample_tetrahedral([y;3])?;
  let gray=luminance(mapped,[0.2126,0.7152,0.0722])as f64;
  let mut out=[gray;3];
  if use_tone{
   let (_,color)=tone.unwrap();let mean=0.2126*color[0]+0.7152*color[1]+0.0722*color[2];
   let amount=strength.unwrap()/7.*0.24*4.*gray*(1.-gray);
   for c in 0..3{out[c]=(gray+amount*(color[c]-mean)).clamp(0.,1.);}
  }
  writeln!(&mut cube,"{:.6} {:.6} {:.6}",out[0],out[1],out[2]).map_err(err)?;
 }}}
 report["algorithm"]=json!(ALGORITHM);report["monochrome_basis"]=json!(if known_base{"known Monochrome base"}else{"classic valid filter enum; candidate monochrome"});
 report["filter_name"]=json!(filter_name);report["filter_weights"]=json!(weights);report["filter_effect_applied"]=json!(raw_filter.and_then(filter).is_some());
 report["toning_name"]=json!(tone.map(|t|t.0));report["toning_strength_candidate"]=json!(strength);report["toning_applied"]=json!(use_tone);
 report["monochrome_warning"]=json!("heuristic RGB weights and tint; unknown base profile and deep tone built-in filter not reproduced; not Nikon calibrated");
 Ok((cube.into_bytes(),report))
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn candidate_enums_and_weights(){
  assert_eq!(filter(0x83).unwrap().0,"Red");assert_eq!(filter(0x84).unwrap().0,"Green");assert!(filter(0xff).is_none());
  assert!(luminance([1.,0.,0.],filter(0x83).unwrap().1)>luminance([1.,0.,0.],filter(0x81).unwrap().1));
  assert!(luminance([0.,1.,0.],filter(0x84).unwrap().1)>luminance([0.,1.,0.],filter(0x83).unwrap().1));
  assert_eq!(tint(0x81).unwrap().0,"Sepia");assert!(tint(0xff).is_none());
 }
 #[test]#[ignore="requires pinned Nikon-Recipes corpus"]fn pinned_classic_collisions(){
  use crate::{Session,nikon_preview};
  use std::collections::BTreeMap;
  let root=std::path::PathBuf::from(std::env::var("NIKON_CORPUS").unwrap());
  let names=["Scott's Leiter","Scott's Leiter CLR","Onipan HC","Onipan HC +R","Premium Dreamy Mono","Premium Dreamy Peep"];
  let mut found=BTreeMap::new();let mut classic=0;let mut applied=0;let mut tone_applied=0;
  for p in crate::nikon_library::folder_files(&root).unwrap(){
   let bytes=std::fs::read(p).unwrap();let info=Container::parse(&bytes).unwrap().recipe_json().unwrap();let name=info["name"].as_str().unwrap_or("");
   if info["semantic_status"]!="flexible_color"{
    classic+=1;let (cube,r)=prepare(name,&bytes,17).unwrap();let l=crate::catalog::parse_local(&cube,name,"cube").unwrap().lut;
    assert_eq!(l.samples().len(),4913);assert!(l.samples().iter().flatten().all(|x|x.is_finite()&&(0. ..=1.).contains(x)));
    if r["classic_mono_applied"]==true{applied+=1;}
    if r["toning_applied"]==true{tone_applied+=1;}
    println!("Nikon classic enum: {}",json!({"name":name,"base":info["classic"]["base_code"],"filter_raw":r["filter_raw"],"filter_name":r["filter_name"],"toning_raw":r["toning_raw"],"toning_strength":info["classic"]["fields"]["toning_strength"],"applied":r["classic_mono_applied"]}));
   }
   if names.contains(&name){found.insert(name.to_string(),bytes);}
  }
  assert_eq!(classic,18);assert_eq!(found.len(),6);
  let im=image::DynamicImage::ImageRgb16(image::ImageBuffer::from_fn(96,64,|x,y|{
   let a=if (x/12+y/8)%2==0{18000}else{45000};
   image::Rgb([a,(x*650)as u16,(y*850)as u16])
  }));
  let s=Session{full:im.clone(),preview:im,icc:vec![],name:"synthetic collision target".into(),source:"test".into(),identity:"collision-v1".into()};
  let mut separated=0;
  for (a,b) in [(names[0],names[1]),(names[2],names[3]),(names[4],names[5])]{
   let x=nikon_preview::render_mode(&s,a,&found[a],1.,"direct_full").unwrap();
   let y=nikon_preview::render_mode(&s,b,&found[b],1.,"direct_full").unwrap();
   let distinct=x["image"]["url"]!=y["image"]["url"];assert!(distinct,"collision remained: {a} / {b}");separated+=1;
   println!("Nikon collision image: {}",json!({"left":a,"right":b,"separated":distinct,"left_filter":x["report"]["filter_name"],"right_filter":y["report"]["filter_name"]}));
  }
  println!("Nikon classic corpus: classic={classic} mono_applied={applied} toning_applied={tone_applied} collision_separated={separated}");
 }
}

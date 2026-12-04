//! Display-referred approximation driven by decoded Nikon parameters, not camera processing.
use crate::{Result,err};
use nikon_core::Container;
use recipe_core::{Parameters,Band,Curves,hsl_to_rgb};
use serde_json::{Value,json};
use std::fmt::Write;
pub const ALGORITHM:&str="nikon-direct-display-v1";

/// Four independently bounded coefficients; all other stages unchanged.
/// Default reproduces the existing direct-display renderer.
#[derive(Clone,Copy,Debug,PartialEq,serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Coefficients{pub contrast:f64,pub saturation:f64,pub hsl_hue:f64,pub grade_chroma:f64}
impl Default for Coefficients{
 fn default()->Self{Self{contrast:0.006,saturation:0.01,hsl_hue:0.30,grade_chroma:0.002}}
}
impl Coefficients{
 pub const BOUNDS:[(f64,f64);4]=[(0.002,0.008),(0.004,0.01),(0.10,0.45),(0.0005,0.004)];
 pub fn values(self)->[f64;4]{[self.contrast,self.saturation,self.hsl_hue,self.grade_chroma]}
 pub fn from_values(v:[f64;4])->Result<Self>{
  if !v.iter().zip(Self::BOUNDS).all(|(&v,(lo,hi))|v.is_finite()&&(lo..=hi).contains(&v)){return Err("coefficient outside bounded search range".into());}
  Ok(Self{contrast:v[0],saturation:v[1],hsl_hue:v[2],grade_chroma:v[3]})
 }
}


/// V2 candidate configuration. Keep V1 serialization and digest unchanged.
#[derive(Clone,Copy,Debug,PartialEq,serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtendedCoefficients{pub base:Coefficients,pub shadows:f64,pub highlights:f64,pub blacks:f64,pub whites:f64,pub hsl_chroma:f64,pub hsl_brightness:f64,pub grade_brightness:f64,pub grade_balance:f64,pub grade_blend_width:f64}
impl Default for ExtendedCoefficients{
 fn default()->Self{Self{base:Coefficients::default(),shadows:0.0015,highlights:0.0015,blacks:0.0015,whites:0.0015,hsl_chroma:0.01,hsl_brightness:0.003,grade_brightness:0.0012,grade_balance:0.002,grade_blend_width:0.0035}}
}
impl ExtendedCoefficients{
 pub const NAMES:[&'static str;13]=["contrast","saturation","hsl_hue","grade_chroma","shadows","highlights","blacks","whites","hsl_chroma","hsl_brightness","grade_brightness","grade_balance","grade_blend_width"];
 pub const BOUNDS:[(f64,f64);13]=[(0.002,0.008),(0.004,0.01),(0.10,0.45),(0.0005,0.004),(0.0005,0.002),(0.0005,0.002),(0.0005,0.003),(0.0005,0.003),(0.003,0.01),(0.001,0.003),(0.0004,0.0024),(0.0005,0.004),(0.001,0.005)];
 pub fn values(self)->[f64;13]{let a=self.base.values();[a[0],a[1],a[2],a[3],self.shadows,self.highlights,self.blacks,self.whites,self.hsl_chroma,self.hsl_brightness,self.grade_brightness,self.grade_balance,self.grade_blend_width]}
 pub fn from_values(v:[f64;13])->Result<Self>{
  if !v.iter().zip(Self::BOUNDS).all(|(&x,(lo,hi))|x.is_finite()&&(lo..=hi).contains(&x)){return Err("extended coefficient outside bounded range".into());}
  Ok(Self{base:Coefficients::from_values([v[0],v[1],v[2],v[3]])?,shadows:v[4],highlights:v[5],blacks:v[6],whites:v[7],hsl_chroma:v[8],hsl_brightness:v[9],grade_brightness:v[10],grade_balance:v[11],grade_blend_width:v[12]})
 }
}

const CHANNELS:[(&str,f64,f64);8]=[("red",0.,35.),("orange",30.,35.),("yellow",60.,40.),("green",120.,55.),("cyan",180.,40.),("blue",240.,50.),("purple",285.,40.),("magenta",330.,35.)];
#[derive(Clone,Copy,Debug,Default)]
struct Zone{hue:f64,chroma:f64,brightness:f64}
#[derive(Clone,Debug)]
struct Grade{zones:[Zone;3],blending:f64,balance:f64}
fn clamp(x:f64)->f64{x.clamp(0.,1.)}
fn smooth(x:f64)->f64{let t=clamp(x);t*t*(3.-2.*t)}
fn luma(v:[f64;3])->f64{0.2126*v[0]+0.7152*v[1]+0.0722*v[2]}
impl Grade{
 fn apply(&self,v:[f64;3])->[f64;3]{self.apply_configured(v,ExtendedCoefficients::default())}
 fn apply_configured(&self,mut v:[f64;3],cfg:ExtendedCoefficients)->[f64;3]{
  let pos=clamp(luma(v)+self.balance*cfg.grade_balance);
  let width=0.30+cfg.grade_blend_width*self.blending;
  let weights=[smooth((pos-0.5+width)/(2.*width)),smooth(1.-(pos-0.5).abs()/width),smooth((0.5+width-pos)/(2.*width))];
  let mut delta=[0.;3];
  for (z,w) in self.zones.iter().zip(weights){
   if z.chroma!=0.{let tint=hsl_to_rgb([z.hue,1.,0.5]);let mean=luma(tint);for c in 0..3{delta[c]+=w*z.chroma*cfg.base.grade_chroma*(tint[c]-mean);}}
   for d in &mut delta{*d+=w*z.brightness*cfg.grade_brightness;}
  }
  if delta.iter().any(|&x|x!=0.){v=std::array::from_fn(|i|clamp(v[i]+delta[i]));}v
 }
}
fn read(v:&Value,key:&str,lo:f64,hi:f64,default:f64,mapped:&mut Vec<String>,skipped:&mut Vec<Value>)->f64{
 if v.is_null(){return default}
 match v.as_f64(){
  Some(n) if n.is_finite()&&(lo..=hi).contains(&n)=>{mapped.push(key.into());n},
  _=>{skipped.push(json!({"field":key,"reason":"outside experimental range","value":v}));default}
 }
}
pub fn prepare(bytes:&[u8],size:usize)->Result<(Vec<u8>,Value)>{prepare_configured(bytes,size,Coefficients::default())}
pub fn prepare_configured(bytes:&[u8],size:usize,cfg:Coefficients)->Result<(Vec<u8>,Value)>{
 prepare_extended(bytes,size,ExtendedCoefficients{base:cfg,..ExtendedCoefficients::default()})
}
pub fn prepare_extended(bytes:&[u8],size:usize,cfg:ExtendedCoefficients)->Result<(Vec<u8>,Value)>{
 ExtendedCoefficients::from_values(cfg.values())?;
 if ![17,33,65].contains(&size){return Err("unsupported LUT size".into());}
 let info=Container::parse(bytes)?.recipe_json()?;
 if info["semantic_status"]!="flexible_color"{return Err("direct color supports Flexible Color only".into());}
 let mut mapped=Vec::new();let mut skipped=Vec::new();let p=&info["parameters"];
 let mut base=Parameters{exposure:0.,contrast:1.,saturation:1.,lift:0.,gain:[1.;3],shadows:[0.;3],highlights:[0.;3],curves:Curves::default(),hsl:vec![],skin_protection:0.};
 let mut scalar=|key:&str|read(&p[key],&format!("parameters.{key}"),-100.,100.,0.,&mut mapped,&mut skipped);
 base.contrast=1.+cfg.base.contrast*scalar("contrast");base.saturation=1.+cfg.base.saturation*scalar("saturation");
 base.shadows=[cfg.shadows*scalar("shadows");3];base.highlights=[cfg.highlights*scalar("highlights");3];
 let white=scalar("whites");let black=scalar("blacks");
 for (name,center,width) in CHANNELS{
  let v=&info["color_blender"][name];
  let mut field=|key:&str|read(&v[key],&format!("color_blender.{name}.{key}"),-100.,100.,0.,&mut mapped,&mut skipped);
  let h=field("hue");let c=field("chroma");let l=field("brightness");
  if h!=0.||c!=0.||l!=0.{base.hsl.push(Band{center,width,hue:h*cfg.base.hsl_hue,saturation:c*cfg.hsl_chroma,lightness:l*cfg.hsl_brightness});}
 }
 let g=&info["color_grading"];let mut grade=Grade{zones:[Zone::default();3],blending:50.,balance:0.};
 let mut negative=0usize;
 for (i,name) in ["highlights","midtones","shadows"].into_iter().enumerate(){
  let v=&g[name];
  let mut field=|key:&str,lo:f64,hi:f64|read(&v[key],&format!("color_grading.{name}.{key}"),lo,hi,0.,&mut mapped,&mut skipped);
  let hue=field("hue",0.,360.);let chroma=field("chroma",-100.,100.);let brightness=field("brightness",-100.,100.);
  if chroma<0.{negative+=1;}
  grade.zones[i]=Zone{hue,chroma,brightness};
 }
 grade.blending=read(&g["blending"],"color_grading.blending",0.,100.,50.,&mut mapped,&mut skipped);
 grade.balance=read(&g["balance"],"color_grading.balance",-100.,100.,0.,&mut mapped,&mut skipped);
 let curve_present=!info["curve"].is_null();
 let lut=if curve_present{
  let master:Vec<u16>=serde_json::from_value(info["curve"]["lut_u16_be"].clone()).map_err(err)?;
  mapped.push("curve.lut_u16_be".into());base.generate_with_master_lut(size,&master)?
 }else{base.generate(size)?};
 let mut cube=format!("LUT_3D_SIZE {size}\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n");
 for rgb in lut.samples(){
  let mut v=rgb.map(f64::from);let y=luma(v);
  let tone=black*cfg.blacks*(1.-y).powi(4)+white*cfg.whites*y.powi(4);
  if tone!=0.{v=v.map(|x|clamp(x+tone));}v=grade.apply_configured(v,cfg);
  if v.iter().any(|x|!x.is_finite()||!(0. ..=1.).contains(x)){return Err("invalid direct RGB result".into());}
  writeln!(&mut cube,"{:.6} {:.6} {:.6}",v[0],v[1],v[2]).map_err(err)?;
 }
 Ok((cube.into_bytes(),json!({"algorithm":if cfg==ExtendedCoefficients::default(){ALGORITHM}else if cfg== (ExtendedCoefficients{base:cfg.base,..ExtendedCoefficients::default()}){"nikon-direct-display-configured-v1"}else{"nikon-direct-display-configured-v2"},"coefficients":cfg.base,"extended_coefficients":cfg,"source_sha256":info["sha256"],"grid_size":size,"classic_partial":false,"mapped":mapped,"skipped":skipped,"negative_grade_zones":negative,"direct_curve_applied":curve_present,"curve_samples":if curve_present{257}else{0},"losses":["heuristic display RGB tone, hue bands and signed tint; coefficients and operation order not Nikon-calibrated","camera profile and RAW processing not reproduced","sharpening, mid-range sharpening, clarity and unknown flags not applied","3D lattice resampling"],"nikon_equivalence_validated":false,"adobe_equivalence_validated":false})))
}
#[cfg(test)]mod tests{
 use super::*;use nikon_core::Record;
 fn sample(chroma:u8,hsl:u8)->Vec<u8>{
  let mut g=vec![128;20];for i in [0,4,8]{g[i]=0;g[i+1]=0;}g[10]=chroma;g[16]=178;
  let mut h=vec![128;28];h[1]=hsl;
  Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x200,payload:b"Direct".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1e00,payload:vec![128,1]},Record{tag:0x1f00,payload:h},Record{tag:0x2000,payload:g}]}.serialize().unwrap()
 }
 #[test]fn extended_bounds_and_legacy_equivalence(){
 let b=sample(158,148);let old=Coefficients{grade_chroma:0.003,..Coefficients::default()};
 assert_eq!(prepare_configured(&b,17,old).unwrap().0,prepare_extended(&b,17,ExtendedCoefficients{base:old,..ExtendedCoefficients::default()}).unwrap().0);
 let v=ExtendedCoefficients::default().values();assert_eq!(ExtendedCoefficients::from_values(v).unwrap(),ExtendedCoefficients::default());
 for i in 0..13{let mut a=v;let mut z=v;a[i]=ExtendedCoefficients::BOUNDS[i].0;z[i]=ExtendedCoefficients::BOUNDS[i].1;assert!(ExtendedCoefficients::from_values(a).is_ok());assert!(ExtendedCoefficients::from_values(z).is_ok());a[i]=f64::NAN;assert!(ExtendedCoefficients::from_values(a).is_err());}
 }
 #[test]fn configurable_default_and_bounds(){
 let bytes=sample(158,148);let(a,_)=prepare(&bytes,17).unwrap();let(b,_)=prepare_configured(&bytes,17,Coefficients::default()).unwrap();assert_eq!(a,b);
 let c=Coefficients{grade_chroma:0.003,..Coefficients::default()};assert_ne!(a,prepare_configured(&bytes,17,c).unwrap().0);
 assert!(Coefficients::from_values([0.006,0.02,0.3,0.002]).is_err());
 }
 #[test]fn signed_grade_and_hsl(){
  let(a,r)=prepare(&sample(128,128),17).unwrap();let(b,n)=prepare(&sample(78,128),17).unwrap();let(c,_)=prepare(&sample(178,128),17).unwrap();let(d,_)=prepare(&sample(128,78),17).unwrap();
  assert_ne!(a,b);assert_ne!(a,c);assert_ne!(b,c);assert_ne!(a,d);assert_eq!(n["negative_grade_zones"],1);assert_eq!(r["negative_grade_zones"],0);
  let l=crate::catalog::parse_local(&b,"direct","cube").unwrap().lut;assert_eq!(l.samples().len(),4913);
  let v=Grade{zones:[Zone::default(),Zone::default(),Zone{hue:0.,chroma:-50.,brightness:0.}],blending:50.,balance:0.}.apply([0.25;3]);assert!(v[0]<v[1]);
 }
 #[test]#[ignore="requires pinned Nikon-Recipes corpus"]fn pinned_direct_color(){
  let root=std::path::PathBuf::from(std::env::var("NIKON_CORPUS").unwrap());let mut flex=0;let mut classic=0;let mut negative_files=0;let mut negative_zones=0;let mut skipped=0;let mut changed=0;
  for path in crate::nikon_library::folder_files(&root).unwrap(){
   let bytes=std::fs::read(path).unwrap();let info=Container::parse(&bytes).unwrap().recipe_json().unwrap();let name=info["name"].as_str().unwrap_or("Nikon");
   let(a,_)=crate::nikon_preview::prepare_mode(name,&bytes,17,"stored_curve").unwrap();
   let(b,r)=crate::nikon_preview::prepare_mode(name,&bytes,17,"direct_color").unwrap();
   if info["semantic_status"]!="flexible_color"{classic+=1;assert_eq!(a,b);assert_eq!(r["direct_color_applied"],false);continue}
   flex+=1;assert_eq!(r["algorithm"],ALGORITHM);assert_eq!(r["direct_color_applied"],true);
   let n=r["negative_grade_zones"].as_u64().unwrap();negative_zones+=n;if n>0{negative_files+=1;}
   skipped+=r["skipped"].as_array().unwrap().len();
   let l=crate::catalog::parse_local(&b,name,"cube").unwrap().lut;assert_eq!(l.samples().len(),4913);assert!(l.samples().iter().flatten().all(|x|x.is_finite()&&(0. ..=1.).contains(x)));
   if a!=b{changed+=1;}
  }
  assert_eq!(flex,264);assert_eq!(classic,18);
  println!("Nikon direct color corpus: flexible={flex} classic_fallback={classic} negative_files={negative_files} negative_zones={negative_zones} skipped_values={skipped} changed_vs_hybrid={changed}");
 }
}

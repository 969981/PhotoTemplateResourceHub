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
 Ok(json!({"id":roi.id,"pixels":n,"rect":roi,"predicted_mean_srgb":am,"reference_mean_srgb":bm,"signed_mean_delta":std::array::from_fn::<_,3,_>(|i|am[i]-bm[i]),"channel_rmse":sq.map(|v|(v/n_f).sqrt()),"channel_mae":absolute.map(|v|v/n_f),"rgb_rmse":(sq.iter().sum::<f64>()/(3.*n_f)).sqrt(),"max_abs":max,"patch_mean_delta_e76_d65":de}))
}
pub fn evaluate(path:&Path,mode:&str)->Result<Value>{
 let mut bytes=Vec::new();fs::File::open(path).map_err(err)?.take(262145).read_to_end(&mut bytes).map_err(err)?;
 if bytes.len()>262144{return Err("manifest exceeds 256 KiB".into());}
 let m:Manifest=serde_json::from_slice(&bytes).map_err(err)?;m.validate()?;
 let root=path.parent().ok_or("missing dataset directory")?;
 let source=decode(root,&m.source,&m)?;let reference=decode(root,&m.reference,&m)?;
 let p=asset_path(root,&m.preset,2_000_000)?;let preset=fs::read(p).map_err(err)?;
 if format!("{:x}",Sha256::digest(&preset))!=m.preset.sha256{return Err("preset changed during read".into());}
 let (rendered,report)=crate::nikon_preview::render_image_mode(source.image,&m.preset.file,&preset,1.,mode)?;
 let rows=m.regions.iter().map(|r|measure(&rendered,&reference.image,r)).collect::<Result<Vec<_>>>()?;
 let mut de:Vec<f64>=rows.iter().filter_map(|r|r["patch_mean_delta_e76_d65"].as_f64()).collect();de.sort_by(f64::total_cmp);
 let n=de.len();let median=if n%2==1{de[n/2]}else{(de[n/2-1]+de[n/2])/2.};
 Ok(json!({"schema_version":"nikon-reference-report-v1","manifest_sha256":format!("{:x}",Sha256::digest(&bytes)),"manifest":m,"mode":mode,"source_color_policy":source.source,"reference_color_policy":reference.source,"render_report":report,"regions":rows,"summary":{"region_count":n,"mean_patch_delta_e76_d65":de.iter().sum::<f64>()/n as f64,"median_patch_delta_e76_d65":median,"max_patch_delta_e76_d65":de[n-1]},"warning":"Alignment and same-capture provenance are user assertions, not independently verified. Patch Delta E76 is calculated from encoded sRGB patch means converted to Lab D65 (not mean per-pixel Delta E or D50). Pixel RMSE includes all processing differences. No fitted coefficients or camera equivalence claim."}))
}
#[cfg(test)]mod tests{
 use super::*;use image::{Rgba,ImageBuffer};
 #[test]fn patch_metrics_known(){
  let a=DynamicImage::ImageRgba16(ImageBuffer::from_pixel(4,4,Rgba([16384u16,32768,49152,65535])));
  let b=DynamicImage::ImageRgba16(ImageBuffer::from_pixel(4,4,Rgba([32768u16,32768,49152,65535])));
  let roi=Region{id:"patch".into(),x:1,y:1,width:2,height:2};
  let same=measure(&a,&a,&roi).unwrap();assert_eq!(same["rgb_rmse"],0.);assert_eq!(same["patch_mean_delta_e76_d65"],0.);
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
   m.reference.sha256="0".repeat(64);fs::write(&path,serde_json::to_vec(&m).map_err(err)?).map_err(err)?;assert!(evaluate(&path,"direct_full").is_err());
   Ok(())
  })();
  fs::remove_dir_all(folder).unwrap();run.unwrap();
 }
}

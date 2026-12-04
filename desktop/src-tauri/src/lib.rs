//! Non-destructive, color-managed desktop session. Files selected by native dialogs.
use std::{path::Path,fs,io::{BufWriter,Write,Read},sync::{Arc,Mutex}};
use base64::{Engine as _,engine::general_purpose::STANDARD};
use image::DynamicImage;
use serde::{Serialize,Deserialize};
use sha2::{Sha256,Digest};
use image_core::{Options,Interpolation};
pub mod catalog;
pub mod local_store;
pub mod asset_library;
pub mod xmp_import;
pub mod recipe_editor;
pub mod template_adapter;
pub mod nikon_batch;
pub mod lut_conversion;
pub type Result<T> = std::result::Result<T,String>;
fn err(e:impl std::fmt::Display)->String{e.to_string()}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Edit {pub recipe_id:String,pub strength:f32,pub interpolation:String}
impl Edit{
 fn options(&self)->Result<Options>{
  if !(0. ..=1.).contains(&self.strength){return Err("强度必须在0到1之间".into());}
  let interpolation=match self.interpolation.as_str(){"trilinear"=>Interpolation::Trilinear,"tetrahedral"=>Interpolation::Tetrahedral,_=>return Err("未知插值".into())};
  Ok(Options{strength:self.strength,interpolation,parallel:true})
 }
}
pub struct Session{pub full:DynamicImage,pub preview:DynamicImage,pub icc:Vec<u8>,pub name:String,pub source:String,pub identity:String}
#[derive(Serialize)]
pub struct Opened{pub name:String,pub width:u32,pub height:u32,pub source:String,pub preview:String}
#[derive(Serialize)]
pub struct RecipeItem{pub id:String,pub name_zh:String}
pub fn recipes()->Result<Vec<RecipeItem>>{Ok(recipe_core::catalog().map_err(err)?.recipes.into_iter().map(|r|RecipeItem{id:r.id,name_zh:r.name_zh}).collect())}
fn encode(im:&DynamicImage,icc:&[u8])->Result<String>{
 let mut bytes=Vec::new();
 color_core::write_png(&mut bytes,&DynamicImage::ImageRgba8(im.to_rgba8()),icc.to_vec()).map_err(err)?;
 Ok(format!("data:image/png;base64,{}",STANDARD.encode(bytes)))
}
fn hash_file(path:&Path)->Result<String>{
 let mut file=fs::File::open(path).map_err(err)?;let mut h=Sha256::new();let mut buf=[0;65536];
 loop{let n=file.read(&mut buf).map_err(err)?;if n==0{break;}h.update(&buf[..n]);}Ok(format!("{:x}",h.finalize()))
}
const CURRENT_CATALOG:&str=include_str!("../../../recipes/chinese-styles.json");
const HISTORY:[&str;2]=[include_str!("../../../recipes/history/v018.json"),include_str!("../../../recipes/history/v019.json")];
fn catalog_hash()->String{format!("{:x}",Sha256::digest(CURRENT_CATALOG.as_bytes()))}
fn recipe_fingerprint(catalog:&str,id:&str)->Result<String>{
 let d:serde_json::Value=serde_json::from_str(catalog).map_err(err)?;
 let r=d["recipes"].as_array().ok_or("invalid catalog")?.iter().find(|r|r["id"].as_str()==Some(id)).ok_or("unknown recipe")?;
 let identity=serde_json::json!({"algorithm":"display-rgb-recipe-v08-lut33","parameters":r["parameters"],"input":r["input_color_space"],"output":r["output_color_space"]});
 Ok(format!("{:x}",Sha256::digest(serde_json::to_vec(&identity).map_err(err)?)))
}
fn legacy_recipe_valid(hash:&str,id:&str)->Result<bool>{
 let current=recipe_fingerprint(CURRENT_CATALOG,id)?;
 for text in std::iter::once(CURRENT_CATALOG).chain(HISTORY){
  if format!("{:x}",Sha256::digest(text.as_bytes()))==hash{
   return Ok(recipe_fingerprint(text,id)?==current)
  }
 }
 Ok(false)
}
#[derive(Serialize,Deserialize,Clone,Debug)]
#[serde(deny_unknown_fields)]
pub struct RawOptions{pub white_balance:String,pub brightness:f32,pub highlight:u8,pub quality:u8,pub half_size:bool}
pub fn open_raw(path:&Path,exe:&Path,options:RawOptions)->Result<Session>{
 use raw_core::develop::{DevelopOptions,WhiteBalance};
 let wb=match options.white_balance.as_str(){"camera"=>WhiteBalance::Camera,"auto"=>WhiteBalance::Auto,"daylight"=>WhiteBalance::Daylight,_=>return Err("unknown white balance".into())};
 let d=DevelopOptions{white_balance:wb,brightness:options.brightness,highlight:options.highlight,quality:options.quality,half_size:options.half_size};
 d.arguments()?;let source=hash_file(path)?;let backend=hash_file(exe)?;
 let im=raw_core::develop::develop_with_options(exe,path,d)?;
 if hash_file(path)?!=source||hash_file(exe)?!=backend{return Err("source or backend changed".into());}
 let m=color_core::normalize(im,None,color_core::Policy::AssumeSrgbIfMissing).map_err(err)?;
 let name=path.file_name().ok_or("invalid filename")?.to_string_lossy().into_owned();
 let identity=format!("{:x}",Sha256::digest(serde_json::to_vec(&(source,backend,&options)).map_err(err)?));
 let preview=if m.image.width()>1024||m.image.height()>1024{m.image.thumbnail(1024,1024)}else{m.image.clone()};
 Ok(Session{full:m.image,preview,icc:m.output_icc,name,source:"libraw_srgb".into(),identity})
}
pub fn open(path:&Path,assume_srgb:bool)->Result<Session>{
 let policy=if assume_srgb{color_core::Policy::AssumeSrgbIfMissing}else{color_core::Policy::RequireEmbedded};
 let identity=hash_file(path)?;
 let m=color_core::open(path,policy).map_err(err)?;
 if hash_file(path)?!=identity{return Err("source changed during import".into());}
 let name=path.file_name().ok_or("invalid filename")?.to_string_lossy().into_owned();
 let preview=if m.image.width()>1024||m.image.height()>1024{m.image.thumbnail(1024,1024)}else{m.image.clone()};
 Ok(Session{full:m.image,preview,icc:m.output_icc,name,source:m.source,identity})
}
pub fn opened(s:&Session)->Result<Opened>{Ok(Opened{name:s.name.clone(),width:s.full.width(),height:s.full.height(),source:s.source.clone(),preview:encode(&s.preview,&s.icc)?})}
fn apply(im:DynamicImage,edit:&Edit)->Result<DynamicImage>{apply_selected(im,edit,None)}
fn apply_selected(im:DynamicImage,edit:&Edit,local:Option<&catalog::Local>)->Result<DynamicImage>{
 let options=edit.options()?;
 if let Some(l)=local{if edit.recipe_id!=l.info.id{return Err("本地 LUT 已变化".into());}return image_core::apply(im,&l.lut,options);}
 let cat=recipe_core::catalog().map_err(err)?;
 let r=cat.recipes.iter().find(|r|r.id==edit.recipe_id).ok_or("未知配方")?;
 image_core::apply(im,&r.parameters.generate(33)?,options)
}
pub fn preview(s:&Session,edit:&Edit)->Result<String>{encode(&apply(s.preview.clone(),edit)?,&s.icc)}
#[derive(Serialize)]
pub struct StyleThumb{pub id:String,pub url:String,pub width:u32,pub height:u32}
/// Small, bounded, actual renders of the current color-managed photograph.
pub fn style_thumbnails(s:&Session,ids:&[String],strength:f32,interpolation:&str)->Result<Vec<StyleThumb>>{
 if ids.len()>12{return Err("每批最多12款".into());}
 let cat=recipe_core::catalog().map_err(err)?;
 let base=if s.preview.width()>160||s.preview.height()>160{s.preview.thumbnail(160,160)}else{s.preview.clone()};
 let mut out=Vec::with_capacity(ids.len());
 let mut seen=std::collections::HashSet::new();
 for id in ids{
  if !seen.insert(id){return Err("duplicate recipe".into());}
  let r=cat.recipes.iter().find(|r|&r.id==id).ok_or("unknown recipe")?;
  let edit=Edit{recipe_id:id.clone(),strength,interpolation:interpolation.into()};
  let im=image_core::apply(base.clone(),&r.parameters.generate(33)?,edit.options()?)?;
  out.push(StyleThumb{id:id.clone(),url:encode(&im,&s.icc)?,width:im.width(),height:im.height()});
 }
 Ok(out)
}
#[derive(Serialize)]
pub struct ComparisonFrame{pub id:String,pub url:String,pub width:u32,pub height:u32}
#[derive(Serialize)]
pub struct ComparisonFailure{pub id:String,pub reason:String}
#[derive(Serialize)]
pub struct ComparisonBatch{pub original:ComparisonFrame,pub frames:Vec<ComparisonFrame>,pub failures:Vec<ComparisonFailure>,pub strength:f32,pub interpolation:String}
/// Render against a single downsampled color-managed source. Both local and
/// built-in templates use the normal image application path, not synthetic swatches.
pub fn compare_photos(s:&Session,entries:Vec<(String,Result<Option<Arc<catalog::Local>>>)>,strength:f32,interpolation:&str,edge:u32)->Result<ComparisonBatch>{
 let limit=match edge{160=>12,640=>6,_=>return Err("unsupported preview size".into())};
 if entries.is_empty()||entries.len()>limit{return Err("invalid comparison batch size".into());}
 let mut seen=std::collections::HashSet::new();
 for (id,_) in &entries{if !seen.insert(id){return Err("duplicate comparison id".into());}}
 Edit{recipe_id:String::new(),strength,interpolation:interpolation.into()}.options()?;
 let base=if s.preview.width()>edge||s.preview.height()>edge{s.preview.thumbnail(edge,edge)}else{s.preview.clone()};
 let original=ComparisonFrame{id:"original".into(),url:encode(&base,&s.icc)?,width:base.width(),height:base.height()};
 let mut batch=ComparisonBatch{original,frames:vec![],failures:vec![],strength,interpolation:interpolation.into()};
 for (id,local) in entries{
  let outcome=(||->Result<ComparisonFrame>{
   let local=local?;
   if id.starts_with("local:")&&local.is_none(){return Err("missing local LUT".into());}
   let im=apply_selected(base.clone(),&Edit{recipe_id:id.clone(),strength,interpolation:interpolation.into()},local.as_deref())?;
   Ok(ComparisonFrame{id:id.clone(),url:encode(&im,&s.icc)?,width:im.width(),height:im.height()})
  })();
  match outcome{Ok(frame)=>batch.frames.push(frame),Err(reason)=>batch.failures.push(ComparisonFailure{id,reason})}
 }
 Ok(batch)
}
#[derive(Serialize)]
pub struct PreviewResult{pub url:String,pub histogram:Vec<Vec<u32>>,pub visible_pixels:u32}
pub fn preview_stats(s:&Session,edit:&Edit)->Result<PreviewResult>{
 preview_selected(s,edit,None)
}
pub fn preview_selected(s:&Session,edit:&Edit,local:Option<&catalog::Local>)->Result<PreviewResult>{
 let im=apply_selected(s.preview.clone(),edit,local)?;let mut bins=vec![vec![0u32;256];3];let mut count=0;
 for p in im.to_rgba8().pixels(){if p[3]==0{continue;}for c in 0..3{bins[c][p[c]as usize]+=1;}count+=1;}
 Ok(PreviewResult{url:encode(&im,&s.icc)?,histogram:bins,visible_pixels:count})
}
#[derive(Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Sidecar{schema_version:String,identity:String,catalog_sha256:String,#[serde(default,skip_serializing_if="Option::is_none")] recipe_sha256:Option<String>,source_name:String,source_width:u32,source_height:u32,color_policy:String,edit:Edit}
pub fn load_edit(s:&Session,path:&Path)->Result<Edit>{
 let mut data=Vec::new();fs::File::open(path).map_err(err)?.take(65537).read_to_end(&mut data).map_err(err)?;
 if data.len()>65536{return Err("sidecar exceeds 64KiB".into());}
 let r:Sidecar=serde_json::from_slice(&data).map_err(err)?;
 if r.identity!=s.identity||r.source_name!=s.name||r.source_width!=s.full.width()||r.source_height!=s.full.height()||r.color_policy!=s.source{return Err("sidecar source or catalog mismatch".into());}
 r.edit.options()?;
 let valid=match r.schema_version.as_str(){
 "1.1"=>r.recipe_sha256.is_none()&&legacy_recipe_valid(&r.catalog_sha256,&r.edit.recipe_id)?,
 "1.2"=>r.recipe_sha256.as_deref()==Some(recipe_fingerprint(CURRENT_CATALOG,&r.edit.recipe_id)?.as_str()),
 _=>false};
 if !valid{return Err("配方版本不匹配或历史目录未知".into());}Ok(r.edit)
}
pub fn export(s:&Session,edit:&Edit,path:&Path)->Result<()>{
 export_selected(s,edit,path,None)
}
pub fn export_selected(s:&Session,edit:&Edit,path:&Path,local:Option<&catalog::Local>)->Result<()>{
 let image=apply_selected(s.full.clone(),edit,local)?;
 let file=fs::OpenOptions::new().create_new(true).write(true).open(path).map_err(err)?;
 let result=(||{let mut w=BufWriter::new(file);color_core::write_png(&mut w,&image,s.icc.clone()).map_err(err)?;w.flush().map_err(err)})();
 if result.is_err(){let _=fs::remove_file(path);}
 result
}
pub fn save_edit(s:&Session,edit:&Edit,path:&Path)->Result<()>{
 edit.options()?;
 if !recipes()?.iter().any(|r|r.id==edit.recipe_id){return Err("未知配方".into());}
 let data=serde_json::to_vec_pretty(&Sidecar{schema_version:"1.2".into(),identity:s.identity.clone(),catalog_sha256:catalog_hash(),recipe_sha256:Some(recipe_fingerprint(CURRENT_CATALOG,&edit.recipe_id)?),source_name:s.name.clone(),source_width:s.full.width(),source_height:s.full.height(),color_policy:s.source.clone(),edit:edit.clone()}).map_err(err)?;
 let mut file=fs::OpenOptions::new().create_new(true).write(true).open(path).map_err(err)?;
 if let Err(e)=file.write_all(&data).and_then(|_|file.flush()){drop(file);let _=fs::remove_file(path);return Err(err(e));}Ok(())
}
#[derive(Default)]
pub struct AppState(pub Mutex<Option<Arc<Session>>>);
impl AppState{pub fn current(&self)->Result<Arc<Session>>{self.0.lock().map_err(err)?.clone().ok_or("请先导入照片".into())}}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn session_preview_and_no_overwrite(){
  let dir=std::env::temp_dir().join(format!("photo-studio-test-{}",std::process::id()));fs::create_dir_all(&dir).unwrap();
  let input=dir.join("input.png");let out=dir.join("out.png");let side=dir.join("edit.json");
  for p in [&input,&out,&side]{let _=fs::remove_file(p);}
  let im=DynamicImage::ImageRgb16(image::ImageBuffer::from_pixel(6,4,image::Rgb([21001u16,15003,9007])));
  im.save(&input).unwrap();let original=fs::read(&input).unwrap();
  assert!(open(&input,false).is_err());let s=open(&input,true).unwrap();
  let e=Edit{recipe_id:"korean-cream-v2".into(),strength:0.,interpolation:"tetrahedral".into()};
  assert_eq!(opened(&s).unwrap().preview,preview(&s,&e).unwrap());
  let e=Edit{strength:0.7,..e};assert_ne!(opened(&s).unwrap().preview,preview(&s,&e).unwrap());
  export(&s,&e,&out).unwrap();let bytes=fs::read(&out).unwrap();assert_eq!(bytes[24],16);assert_eq!(bytes[25],6);
  assert!(export(&s,&e,&out).is_err());assert_eq!(fs::read(&out).unwrap(),bytes);assert_eq!(fs::read(&input).unwrap(),original);
  save_edit(&s,&e,&side).unwrap();assert!(save_edit(&s,&e,&side).is_err());assert_eq!(load_edit(&s,&side).unwrap(),e);
  let original_sidecar=fs::read(&side).unwrap();
  let mut record:Sidecar=serde_json::from_slice(&original_sidecar).unwrap();
  for old in HISTORY{
   record.schema_version="1.1".into();record.recipe_sha256=None;record.catalog_sha256=format!("{:x}",Sha256::digest(old.as_bytes()));
   fs::write(&side,serde_json::to_vec(&record).unwrap()).unwrap();assert_eq!(load_edit(&s,&side).unwrap(),e);
  }
  record.catalog_sha256="0".repeat(64);fs::write(&side,serde_json::to_vec(&record).unwrap()).unwrap();assert!(load_edit(&s,&side).is_err());
  record.schema_version="1.2".into();record.recipe_sha256=Some("0".repeat(64));fs::write(&side,serde_json::to_vec(&record).unwrap()).unwrap();assert!(load_edit(&s,&side).is_err());
  fs::write(&side,&original_sidecar).unwrap();
  let h=preview_stats(&s,&e).unwrap();assert_eq!(h.visible_pixels,24);for b in h.histogram{assert_eq!(b.iter().sum::<u32>(),24);}
  let ids=vec!["japanese-campus".to_string(),"cinematic-noir".to_string()];
  let thumbs=style_thumbnails(&s,&ids,0.7,"tetrahedral").unwrap();assert_eq!(thumbs.len(),2);assert_eq!((thumbs[0].width,thumbs[0].height),(6,4));assert_ne!(thumbs[0].url,thumbs[1].url);
  let neutral=style_thumbnails(&s,&ids,0.,"tetrahedral").unwrap();assert_eq!(neutral[0].url,neutral[1].url);
  assert!(style_thumbnails(&s,&vec!["japanese-campus".into();13],0.7,"tetrahedral").is_err());
  assert!(style_thumbnails(&s,&["missing".into()],0.7,"tetrahedral").is_err());
  let local=Arc::new(catalog::parse_local(&crate::recipe_editor::Draft::new("neutral").unwrap().cube().unwrap(),"neutral","cube").unwrap());
  let entries=||vec![(local.info.id.clone(),Ok(Some(local.clone()))),("cinematic-noir".into(),Ok(None)),("missing".into(),Ok(None))];
  let batch=compare_photos(&s,entries(),0.7,"tetrahedral",640).unwrap();assert_eq!(batch.frames.len(),2);assert_eq!(batch.failures.len(),1);
  assert_eq!((batch.original.width,batch.original.height),(6,4));assert_eq!(batch.frames[0].id,local.info.id);assert_ne!(batch.frames[0].url,batch.frames[1].url);
  let neutral=compare_photos(&s,entries(),0.,"trilinear",160).unwrap();assert!(neutral.frames.iter().all(|f|f.url==neutral.original.url));
  assert!(compare_photos(&s,entries(),0.7,"bad",640).is_err());assert!(compare_photos(&s,entries(),0.7,"trilinear",641).is_err());
  assert!(compare_photos(&s,vec![("cinematic-noir".into(),Ok(None)),("cinematic-noir".into(),Ok(None))],0.7,"trilinear",640).is_err());
  assert!(compare_photos(&s,(0..7).map(|i|(i.to_string(),Ok(None))).collect(),0.7,"trilinear",640).is_err());
  assert_eq!(fs::read(&input).unwrap(),original);
  let other=dir.join("other.png");im.save(&other).unwrap();assert!(load_edit(&open(&other,true).unwrap(),&side).is_err());
  fs::remove_dir_all(dir).unwrap();
 }
}

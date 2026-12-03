//! Non-destructive, color-managed desktop session. Files selected by native dialogs.
use std::{path::Path,fs,io::{BufWriter,Write},sync::{Arc,Mutex}};
use base64::{Engine as _,engine::general_purpose::STANDARD};
use image::DynamicImage;
use serde::{Serialize,Deserialize};
use image_core::{Options,Interpolation};
pub type Result<T> = std::result::Result<T,String>;
fn err(e:impl std::fmt::Display)->String{e.to_string()}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {pub recipe_id:String,pub strength:f32,pub interpolation:String}
impl Edit{
 fn options(&self)->Result<Options>{
  if !(0. ..=1.).contains(&self.strength){return Err("强度必须在0到1之间".into());}
  let interpolation=match self.interpolation.as_str(){"trilinear"=>Interpolation::Trilinear,"tetrahedral"=>Interpolation::Tetrahedral,_=>return Err("未知插值".into())};
  Ok(Options{strength:self.strength,interpolation,parallel:true})
 }
}
pub struct Session{pub full:DynamicImage,pub preview:DynamicImage,pub icc:Vec<u8>,pub name:String,pub source:String}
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
pub fn open(path:&Path,assume_srgb:bool)->Result<Session>{
 let policy=if assume_srgb{color_core::Policy::AssumeSrgbIfMissing}else{color_core::Policy::RequireEmbedded};
 let m=color_core::open(path,policy).map_err(err)?;
 let name=path.file_name().ok_or("invalid filename")?.to_string_lossy().into_owned();
 let preview=m.image.thumbnail(1024,1024);
 Ok(Session{full:m.image,preview,icc:m.output_icc,name,source:m.source})
}
pub fn opened(s:&Session)->Result<Opened>{Ok(Opened{name:s.name.clone(),width:s.full.width(),height:s.full.height(),source:s.source.clone(),preview:encode(&s.preview,&s.icc)?})}
fn apply(im:DynamicImage,edit:&Edit)->Result<DynamicImage>{
 let options=edit.options()?;
 let cat=recipe_core::catalog().map_err(err)?;
 let r=cat.recipes.iter().find(|r|r.id==edit.recipe_id).ok_or("未知配方")?;
 image_core::apply(im,&r.parameters.generate(33)?,options)
}
pub fn preview(s:&Session,edit:&Edit)->Result<String>{encode(&apply(s.preview.clone(),edit)?,&s.icc)}
pub fn export(s:&Session,edit:&Edit,path:&Path)->Result<()>{
 let image=apply(s.full.clone(),edit)?;
 let file=fs::OpenOptions::new().create_new(true).write(true).open(path).map_err(err)?;
 let result=(||{let mut w=BufWriter::new(file);color_core::write_png(&mut w,&image,s.icc.clone()).map_err(err)?;w.flush().map_err(err)})();
 if result.is_err(){let _=fs::remove_file(path);}
 result
}
pub fn save_edit(s:&Session,edit:&Edit,path:&Path)->Result<()>{
 edit.options()?;
 if !recipes()?.iter().any(|r|r.id==edit.recipe_id){return Err("未知配方".into());}
 let data=serde_json::to_vec_pretty(&serde_json::json!({"schema_version":"1.0","source_name":s.name,"source_width":s.full.width(),"source_height":s.full.height(),"color_policy":s.source,"edit":edit})).map_err(err)?;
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
  save_edit(&s,&e,&side).unwrap();assert!(save_edit(&s,&e,&side).is_err());
  fs::remove_dir_all(dir).unwrap();
 }
}

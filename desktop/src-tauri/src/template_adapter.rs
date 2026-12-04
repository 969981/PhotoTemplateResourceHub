//! Read-only adapter for user-selected parametric templates. Nikon conversion is
//! explicitly experimental; no vendor renderer, third-party sample, or network.
use crate::{Result,err,recipe_editor};
use serde::Serialize;
use serde_json::{Value,json};
use sha2::{Digest,Sha256};
use std::{path::Path,io::Read,fmt::Write};
const VERSION:&str="photo-template-adapter-v1";
pub const NIKON_REVISION:&str="a7876cf5c5d6dfaf0199627fcf68ea39a242f01d";
#[derive(Clone)]
enum Engine{Xmp(xmp_core::Report),Recipe(recipe_editor::Draft)}
#[derive(Clone)]
pub struct Adapter{pub name:String,pub source_sha256:String,pub source_format:String,engine:Engine,pub detail:Value,pub losses:Vec<String>,nikon_xml:Option<String>}
#[derive(Serialize)]
pub struct Review<'a>{pub version:&'static str,pub name:&'a str,pub source_sha256:&'a str,pub source_format:&'a str,pub detail:&'a Value,pub losses:&'a [String],pub vendor_equivalence_validated:bool,pub can_export_xmp:bool,pub input_color_space:&'static str,pub output_color_space:&'static str}
impl Adapter{
 pub fn read(path:&Path)->Result<Self>{
  let ext=path.extension().and_then(|x|x.to_str()).unwrap_or("").to_ascii_lowercase();
  let max=match ext.as_str(){"np3"|"ncp"=>2_000_000,"xmp"=>8*1024*1024,"json"=>256*1024,_=>return Err("unsupported template extension".into())};
  let mut data=Vec::new();std::fs::File::open(path).map_err(err)?.take(max as u64+1).read_to_end(&mut data).map_err(err)?;
  if data.len()>max{return Err("template exceeds size limit".into());}
  Self::from_bytes(path.file_name().ok_or("invalid filename")?.to_string_lossy().into_owned(),&ext,&data)
 }
 pub fn from_bytes(name:String,kind:&str,data:&[u8])->Result<Self>{
  let source_sha256=format!("{:x}",Sha256::digest(data));
  let mut losses=vec![];let mut nikon_xml=None;
  let (source_format,engine,detail)=match kind{
   "np3"|"ncp"=>{
    if data.len()>2_000_000{return Err("Nikon preset exceeds 2 MB".into());}
    let container=nikon_core::Container::parse(data)?;let info=container.recipe_json()?;
    let format=info["format"].as_str().ok_or("unknown Nikon format")?;
    if !matches!((kind,format),("np3","NP3")|("ncp","NCP")){return Err("Nikon extension/container mismatch".into());}
    let classic=info["semantic_status"]!="flexible_color";
    let xml=if classic{container.export_classic_xmp()?}else{container.export_xmp(true)?};
    let p=crate::xmp_import::Pending::from_bytes(name.clone(),xml.as_bytes())?;
    if p.report.observed.iter().any(|k|k=="ConvertToGrayscale"){return Err("该 Nikon 黑白预设需要尚未实现的黑白转换，拒绝生成彩色 LUT".into());}
    if p.report.mapped.is_empty(){return Err("no supported Nikon color mapping".into());}
    losses.extend(["Nikon 原厂 RAW 解码、相机配置及色彩渲染未复现","锐化、清晰度、中间范围锐化不参与三维 LUT","色彩分级负色度可能截断，参数比例为实验映射"].map(str::to_owned));
    if classic{losses.push("经典 Picture Control 仅部分映射".into());}
    if !info["curve"].is_null(){losses.push("原始257项曲线采样为16个 Adobe 曲线控制点，非无损".into());}
    losses.push("生成 XMP 再经项目显示 RGB 近似算法，不是 Adobe 原版渲染".into());
    let detail=json!({"nikon_revision":NIKON_REVISION,"semantic_status":info["semantic_status"],"classic_partial":classic,"nikon_info":info,"xmp_algorithm":p.report.algorithm,"mapped":p.report.mapped,"unsupported":p.report.unsupported,"rejected":p.report.rejected,"generated_xmp_sha256":p.sha256});
    nikon_xml=Some(xml);(format.to_owned(),Engine::Xmp(p.report),detail)
   },
   "xmp"=>{
    let p=crate::xmp_import::Pending::from_bytes(name.clone(),data)?;
    if p.report.mapped.is_empty(){return Err("no supported XMP mapping".into());}
    if p.report.observed.iter().any(|k|k=="ConvertToGrayscale"){return Err("XMP 灰度处理尚未支持；拒绝转换".into());}
    losses.push("仅映射支持的全局色彩参数；未支持和拒绝属性见报告，不复现 Adobe 原版效果".into());
    ("XMP".into(),Engine::Xmp(p.report.clone()),json!({"xmp_algorithm":p.report.algorithm,"mapped":p.report.mapped,"unsupported":p.report.unsupported,"rejected":p.report.rejected}))
   },
   "json"=>{
    let p=recipe_editor::Portable::decode(data)?;
    let detail=json!({"algorithm":p.algorithm,"name":p.name,"recipe_sha256":p.recipe_sha256,"parameters":p.draft.parameters});
    ("PhotoRecipe JSON".into(),Engine::Recipe(p.draft),detail)
   },
   _=>return Err("unsupported adapter format".into())
  };
  losses.push("CUBE 仅表达显示 RGB 三维颜色映射，不包含可编辑参数、局部蒙版或空间处理".into());
  Ok(Self{name,source_sha256,source_format,engine,detail,losses,nikon_xml})
 }
 pub fn review(&self)->Review<'_>{Review{version:VERSION,name:&self.name,source_sha256:&self.source_sha256,source_format:&self.source_format,detail:&self.detail,losses:&self.losses,vendor_equivalence_validated:false,can_export_xmp:self.nikon_xml.is_some(),input_color_space:"sRGB",output_color_space:"sRGB"}}
 pub fn cube(&self,n:usize)->Result<Vec<u8>>{
  if ![17,33,65].contains(&n){return Err("unsupported grid size".into());}
  match &self.engine{
   Engine::Recipe(d)=>d.cube_size(n),
   Engine::Xmp(r)=>{
    let l=r.generate_lut(n)?;let mut text=format!("LUT_3D_SIZE {n}\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n");
    for [r,g,b] in l.samples(){writeln!(&mut text,"{r:.6} {g:.6} {b:.6}").map_err(err)?;}Ok(text.into_bytes())
   }
  }
 }
 pub fn export_bytes(&self,format:&str,size:usize)->Result<Vec<u8>>{
  match format{"cube"=>self.cube(size),"xmp"=>self.nikon_xml.as_ref().map(|s|s.as_bytes().to_vec()).ok_or("only Nikon-derived XMP supported".into()),"json"=>serde_json::to_vec_pretty(&self.review()).map_err(err),_=>Err("unknown export format".into())}
 }
}
#[cfg(test)]mod tests{
 use super::*;use nikon_core::{Container,Record};
 #[test]fn nikon_adapter_and_xmp_roundtrip(){
  let sample=Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x200,payload:b"Sample".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1e00,payload:vec![78,1]}]}.serialize().unwrap();
  let a=Adapter::from_bytes("sample.NP3".into(),"np3",&sample).unwrap();
  assert_eq!(a.source_format,"NP3");assert_eq!(a.source_sha256,format!("{:x}",Sha256::digest(&sample)));assert!(a.review().can_export_xmp);
  let xml=a.export_bytes("xmp",33).unwrap();let x=Adapter::from_bytes("derived.xmp".into(),"xmp",&xml).unwrap();
  for n in [17,33,65]{let c=a.cube(n).unwrap();assert_eq!(c,x.cube(n).unwrap());assert_eq!(lut_core::Lut::parse_cube(std::str::from_utf8(&c).unwrap()).unwrap().size(),n);}
  assert!(Adapter::from_bytes("wrong.ncp".into(),"ncp",&sample).is_err());assert!(Adapter::from_bytes("bad.np3".into(),"np3",b"bad").is_err());
  let v:Value=serde_json::from_slice(&a.export_bytes("json",33).unwrap()).unwrap();assert_eq!(v["vendor_equivalence_validated"],false);
 }
 #[test]fn authored_adapter_and_grayscale_guard(){
  let d=recipe_editor::Draft::new("neutral").unwrap();let p=recipe_editor::Portable::new(&d,"neutral").unwrap();
  let a=Adapter::from_bytes("recipe.json".into(),"json",&serde_json::to_vec(&p).unwrap()).unwrap();assert_eq!(a.cube(33).unwrap(),d.cube().unwrap());assert!(a.export_bytes("xmp",33).is_err());
  let gray=br#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:c="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:Description c:Exposure2012="0.4" c:ConvertToGrayscale="True"/></rdf:RDF>"#;
  assert!(Adapter::from_bytes("gray.xmp".into(),"xmp",gray).is_err());
 }
}

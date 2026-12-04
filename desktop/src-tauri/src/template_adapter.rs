//! Read-only adapter for user-selected parametric templates. Nikon conversion is
//! explicitly experimental; no vendor renderer, third-party sample, or network.
use crate::{Result,err,recipe_editor};
use serde::Serialize;
use serde_json::{Value,json};
use sha2::{Digest,Sha256};
use std::{path::Path,io::Read,fmt::Write};
pub const VERSION:&str="photo-template-adapter-v2";
pub const NIKON_REVISION:&str="a7876cf5c5d6dfaf0199627fcf68ea39a242f01d";
#[derive(Clone)]
enum Engine{Xmp(xmp_core::Report),Recipe(recipe_editor::Draft),Lut(std::sync::Arc<lut_core::Lut>)}
#[derive(Clone)]
pub struct Adapter{pub name:String,pub source_sha256:String,pub source_format:String,engine:Engine,pub detail:Value,pub losses:Vec<String>,nikon_xml:Option<String>}
#[derive(Serialize)]
pub struct Review<'a>{pub version:&'static str,pub name:&'a str,pub source_sha256:&'a str,pub source_format:&'a str,pub detail:&'a Value,pub losses:&'a [String],pub vendor_equivalence_validated:bool,pub can_export_xmp:bool,pub input_color_space:&'static str,pub output_color_space:&'static str}
impl Adapter{
 pub fn read(path:&Path)->Result<Self>{
  let ext=path.extension().and_then(|x|x.to_str()).unwrap_or("").to_ascii_lowercase();
  let max=match ext.as_str(){"np3"|"ncp"|""=>2_000_000,"xmp"=>8*1024*1024,"json"=>256*1024,"cube"|"png"|"tiff"|"tif"=>32*1024*1024,_=>return Err("unsupported template extension".into())};
  let mut data=Vec::new();std::fs::File::open(path).map_err(err)?.take(max as u64+1).read_to_end(&mut data).map_err(err)?;
  if data.len()>max{return Err("template exceeds size limit".into());}
  Self::from_bytes(path.file_name().ok_or("invalid filename")?.to_string_lossy().into_owned(),&ext,&data)
 }
 pub fn from_bytes(name:String,kind:&str,data:&[u8])->Result<Self>{
  let source_sha256=format!("{:x}",Sha256::digest(data));
  let mut losses=vec![];let mut nikon_xml=None;
  let (source_format,engine,detail)=match kind{
   "np3"|"ncp"|""=>{
    if data.len()>2_000_000{return Err("Nikon preset exceeds 2 MB".into());}
    let container=nikon_core::Container::parse(data)?;let info=container.recipe_json()?;
    let format=info["format"].as_str().ok_or("unknown Nikon format")?;
    if !matches!((kind,format),("np3","NP3")|("ncp","NCP")|("","NP3"|"NCP")){return Err("Nikon extension/container mismatch".into());}
    let classic=info["semantic_status"]!="flexible_color";
    let xml=if classic{container.export_classic_xmp()?}else{container.export_xmp(true)?};
    let p=crate::xmp_import::Pending::from_bytes(name.clone(),xml.as_bytes())?;
    if p.report.observed.iter().any(|k|k=="ConvertToGrayscale")&&p.report.monochrome.is_none(){return Err("unresolved Nikon grayscale flag".into());}
    if p.report.mapped.is_empty(){return Err("no supported Nikon color mapping".into());}
    losses.extend(["Nikon 原厂 RAW 解码、相机配置及色彩渲染未复现","锐化、清晰度、中间范围锐化不参与三维 LUT","色彩分级负色度可能截断，参数比例为实验映射"].map(str::to_owned));
    if classic{losses.push("经典 Picture Control 仅部分映射".into());}
    if p.report.monochrome.is_some(){losses.push("黑白采用独立显示RGB混色近似，尼康滤镜及色调未映射".into());}
    if !info["curve"].is_null(){losses.push("原始257项曲线采样为16个 Adobe 曲线控制点，非无损".into());}
    losses.push("生成 XMP 再经项目显示 RGB 近似算法，不是 Adobe 原版渲染".into());
    let detail=json!({"nikon_revision":NIKON_REVISION,"semantic_status":info["semantic_status"],"classic_partial":classic,"nikon_info":info,"xmp_algorithm":p.report.algorithm,"mapped":p.report.mapped,"unsupported":p.report.unsupported,"rejected":p.report.rejected,"generated_xmp_sha256":p.sha256});
    nikon_xml=Some(xml);(format.to_owned(),Engine::Xmp(p.report),detail)
   },
   "xmp"=>{
    let p=crate::xmp_import::Pending::from_bytes(name.clone(),data)?;
    if p.report.mapped.is_empty(){return Err("no supported XMP mapping".into());}
    if p.report.monochrome.is_some(){losses.push("黑白使用独立显示RGB混色近似，非Adobe原版灰度算法".into());}
    losses.push("仅映射支持的全局色彩参数；未支持和拒绝属性见报告，不复现 Adobe 原版效果".into());
    ("XMP".into(),Engine::Xmp(p.report.clone()),json!({"xmp_algorithm":p.report.algorithm,"mapped":p.report.mapped,"unsupported":p.report.unsupported,"rejected":p.report.rejected}))
   },
   "cube"|"png"|"tiff"|"tif"=>{
    let fmt=if kind=="cube"{"cube"}else{"hald"};
    let l=crate::catalog::parse_local(data,&name,fmt)?.lut;
    let(min,max)=l.domain();
    losses.push("LUT 只保存数值颜色映射，不推断原始摄影参数或色彩配置；Hald 输入按数值像素读取".into());
    losses.push("重采样及 Hald 16位量化存在误差；Hald 不支持非标准域及越界输出".into());
    let detail=json!({"source_grid":l.size(),"domain_min":min,"domain_max":max,"color_space_assumption":"display RGB; source profile not inferred"});
    (if fmt=="cube"{"CUBE".into()}else{"Hald".into()},Engine::Lut(std::sync::Arc::new(l)),detail)
   },
   "json"=>{
    let p=recipe_editor::Portable::decode(data)?;
    let (xml,audit)=xmp_core::recipe_export::export(&p.draft.parameters,&p.name,&source_sha256[..32])?;
    losses.push("派生 XMP 为反向参数近似，误差及未映射项见 xmp_export；原生 CUBE 仍按完整配方计算".into());
    let detail=json!({"algorithm":p.algorithm,"name":p.name,"recipe_sha256":p.recipe_sha256,"parameters":p.draft.parameters,"xmp_export":audit,"generated_xmp_sha256":format!("{:x}",Sha256::digest(xml.as_bytes()))});nikon_xml=Some(xml);
    ("PhotoRecipe JSON".into(),Engine::Recipe(p.draft),detail)
   },
   _=>return Err("unsupported adapter format".into())
  };
  losses.push("CUBE 仅表达显示 RGB 三维颜色映射，不包含可编辑参数、局部蒙版或空间处理".into());
  Ok(Self{name,source_sha256,source_format,engine,detail,losses,nikon_xml})
 }
 /// The raw ordered records, not editable semantic JSON, are authoritative.
 pub fn native_bytes(&self)->Result<Vec<u8>>{
  Self::restore_native(&self.detail,&self.source_sha256,&self.source_format)
 }
 pub fn restore_native(detail:&Value,sha:&str,format:&str)->Result<Vec<u8>>{
  if !matches!(format,"NP3"|"NCP"){return Err("not a Nikon source".into());}
  let info=&detail["nikon_info"];
  if info["sha256"].as_str()!=Some(sha)||info["format"].as_str()!=Some(format){return Err("Nikon source identity mismatch".into());}
  let bytes=nikon_core::Container::restore_json(info)?.serialize()?;
  if bytes.len()>2_000_000||format!("{:x}",Sha256::digest(&bytes))!=sha{return Err("Nikon raw bytes hash mismatch".into());}
  Ok(bytes)
 }
 pub fn reopen_history(id:&str,report:&Value)->Result<Self>{
  let r=&report["review"];if report["local_id"].as_str()!=Some(id)||report["grid_size"]!=33||!matches!(r["version"].as_str(),Some("photo-template-adapter-v1"|"photo-template-adapter-v2")){return Err("unsupported adapter history".into());}
  let sha=r["source_sha256"].as_str().ok_or("missing source hash")?;let format=r["source_format"].as_str().ok_or("missing format")?;
  let bytes=Self::restore_native(&r["detail"],sha,format)?;
  let mut a=Self::from_bytes(r["name"].as_str().ok_or("missing source name")?.into(),&format.to_ascii_lowercase(),&bytes)?;
  if format!("local:{:x}",Sha256::digest(a.cube(33)?))!=id{return Err("历史转换与现有 LUT 不一致，拒绝重新编辑".into());}
  a.detail["reopened_from"]=json!({"local_id":id,"source_sha256":sha,"version":r["version"]});
  Ok(a)
 }
 pub fn edited_nikon(&self,request:&nikon_core::EditRequest)->Result<Self>{
  if request.parameters.len()>9||request.colors.len()>35{return Err("too many Nikon edits".into());}
  let original=self.native_bytes()?;let c=nikon_core::Container::parse(&original)?;
  let edited=c.edited(request)?;let bytes=edited.serialize()?;
  if bytes==original{return Ok(self.clone());}
  let mut a=Self::from_bytes(self.name.clone(),&self.source_format.to_ascii_lowercase(),&bytes)?;
  a.detail["parent_source_sha256"]=json!(self.source_sha256);
  if let Some(parent)=self.detail.get("reopened_from"){a.detail["reopened_from"]=parent.clone();}
  Ok(a)
 }
 pub fn curve_nikon(&self,points:Vec<[u8;2]>,confirmed:bool)->Result<Self>{
  if !confirmed{return Err("experimental curve opt-in required".into());}
  let c=nikon_core::Container::parse(&self.native_bytes()?)?;
  let edited=c.curve_edited(&nikon_core::curve::CurveRequest::Edit{points,resize:false},true)?;
  let bytes=edited.serialize()?;if bytes==self.native_bytes()?{return Ok(self.clone());}
  let mut next=Self::from_bytes(self.name.clone(),"np3",&bytes)?;
  next.detail["parent_source_sha256"]=json!(self.source_sha256);
  next.detail["experimental_curve_edit"]=json!(true);
  next.losses.push("原生曲线 LUT 为实验自然三次样条重建，尚未验证相机渲染".into());
  if let Some(v)=self.detail.get("reopened_from"){next.detail["reopened_from"]=v.clone();}
  Ok(next)
 }
 pub fn apply_nikon_xmp(&self,xml:&str,strict:bool)->Result<Self>{
  if xml.len()>8*1024*1024{return Err("XMP exceeds 8MiB".into());}
  let c=nikon_core::Container::parse(&self.native_bytes()?)?;
  let (edited,report)=c.apply_xmp(xml,strict,false)?;
  let mut next=Self::from_bytes(self.name.clone(),"np3",&edited.serialize()?)?;
  next.detail["parent_source_sha256"]=json!(self.source_sha256);
  next.detail["xmp_reverse_mapping"]=report;
  next.detail["xmp_input_sha256"]=json!(format!("{:x}",Sha256::digest(xml.as_bytes())));
  next.detail["xmp_reverse_strict"]=json!(strict);
  next.losses.push("XMP 反向写入仅应用兼容字段；未经验证的曲线变更禁用，跳过项见报告".into());
  if let Some(v)=self.detail.get("reopened_from"){next.detail["reopened_from"]=v.clone();}
  Ok(next)
 }
 pub fn review(&self)->Review<'_>{Review{version:VERSION,name:&self.name,source_sha256:&self.source_sha256,source_format:&self.source_format,detail:&self.detail,losses:&self.losses,vendor_equivalence_validated:false,can_export_xmp:self.nikon_xml.is_some(),input_color_space:"sRGB",output_color_space:"sRGB"}}
 pub fn cube(&self,n:usize)->Result<Vec<u8>>{
  if ![17,33,65].contains(&n){return Err("unsupported grid size".into());}
  match &self.engine{
   Engine::Recipe(d)=>d.cube_size(n),
   Engine::Lut(l)=>crate::lut_conversion::convert(l,"cube",n).map(|(bytes,_)|bytes),
   Engine::Xmp(r)=>{
    let l=r.generate_lut(n)?;let mut text=format!("LUT_3D_SIZE {n}\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n");
    for [r,g,b] in l.samples(){writeln!(&mut text,"{r:.6} {g:.6} {b:.6}").map_err(err)?;}Ok(text.into_bytes())
   }
  }
 }
 pub fn convert_lut(&self,target:&str,size:usize)->Result<(Vec<u8>,crate::lut_conversion::Audit)>{
  match &self.engine{
   Engine::Lut(l)=>crate::lut_conversion::convert(l,target,size),
   _=>{let bytes=self.cube(33)?;let l=lut_core::Lut::parse_cube(std::str::from_utf8(&bytes).map_err(err)?)?;crate::lut_conversion::convert(&l,target,size)}
  }
 }
 pub fn export_bytes(&self,format:&str,size:usize)->Result<Vec<u8>>{
  match format{"np3"|"ncp" if format.eq_ignore_ascii_case(&self.source_format)=>self.native_bytes(),"cube"=>self.cube(size),"xmp"=>self.nikon_xml.as_ref().map(|s|s.as_bytes().to_vec()).ok_or("no derived XMP available".into()),"json"=>serde_json::to_vec_pretty(&self.review()).map_err(err),_=>Err("unknown export format".into())}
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
 #[test]fn native_restore_edit_and_history(){
  let sample=Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x200,payload:b"Sample".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1e00,payload:vec![78,1]},Record{tag:0xabcdef,payload:vec![9,7,255]}]}.serialize().unwrap();
  let a=Adapter::from_bytes("sample.NP3".into(),"np3",&sample).unwrap();
  assert_eq!(a.export_bytes("np3",33).unwrap(),sample);assert!(a.export_bytes("ncp",33).is_err());
  let id=format!("local:{:x}",Sha256::digest(a.cube(33).unwrap()));
  let row=json!({"local_id":id,"grid_size":33,"review":a.review()});let reopened=Adapter::reopen_history(&id,&row).unwrap();
  assert_eq!(reopened.native_bytes().unwrap(),sample);
  let mut request=nikon_core::EditRequest::default();request.parameters.insert("saturation".into(),20.);
  let child=reopened.edited_nikon(&request).unwrap();assert_ne!(child.source_sha256,a.source_sha256);assert_eq!(child.detail["parent_source_sha256"],a.source_sha256);
  let b=Container::parse(&child.native_bytes().unwrap()).unwrap();assert_eq!(b.records.last().unwrap().payload,vec![9,7,255]);assert_eq!(b.inspect().unwrap()["parameters"]["saturation"],20.);
  assert_eq!(a.native_bytes().unwrap(),sample);
  request.parameters.insert("saturation".into(),101.);assert!(a.edited_nikon(&request).is_err());
  let mut tampered=row.clone();tampered["review"]["detail"]["nikon_info"]["records"][4]["hex"]=json!("000000");assert!(Adapter::reopen_history(&id,&tampered).is_err());
  assert!(Adapter::reopen_history("local:bad",&row).is_err());
 }
 #[test]fn reverse_mapping_strict_and_curve_guard(){
  let sample=Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1900,payload:vec![128,1]},Record{tag:0x1e00,payload:vec![128,1]},Record{tag:0xabcdef,payload:vec![9,7,255]}]}.serialize().unwrap();
  let a=Adapter::from_bytes("sample.np3".into(),"np3",&sample).unwrap();
  let xml=r#"<rdf:Description xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:c="http://ns.adobe.com/camera-raw-settings/1.0/" c:Contrast2012="20" c:Exposure2012="1"/>"#;
  assert!(a.apply_nikon_xmp(xml,true).is_err());
  let b=a.apply_nikon_xmp(xml,false).unwrap();
  assert_eq!(b.detail["nikon_info"]["parameters"]["contrast"],20.);
  assert!(b.detail["xmp_reverse_mapping"]["skipped"]["Exposure2012"].is_string());
  assert_eq!(Container::parse(&b.native_bytes().unwrap()).unwrap().records.last().unwrap().payload,vec![9,7,255]);
  assert_eq!(a.native_bytes().unwrap(),sample);
  assert!(a.curve_nikon(vec![[0,0],[255,255]],false).is_err());
  assert!(a.curve_nikon(vec![[0,0],[255,255]],true).is_err());
 }
 #[test]fn extensionless_container(){
  let sample=Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x200,payload:b"Sample".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1e00,payload:vec![78,1]}]}.serialize().unwrap();
  assert_eq!(Adapter::from_bytes("no extension".into(),"",&sample).unwrap().source_format,"NP3");
  assert!(Adapter::from_bytes("unknown".into(),"",b"bad").is_err());
 }
 #[test]
 #[ignore="requires fixed Nikon-Recipes checkout"]
 fn pinned_nikon_adapter_corpus(){
  use std::{collections::{BTreeMap,BTreeSet},fs,path::PathBuf};
  let root=PathBuf::from(std::env::var("NIKON_CORPUS").unwrap());let output=PathBuf::from(std::env::var("NIKON_AUDIT").unwrap());
  let mut stack=vec![root.clone()];let mut files=vec![];
  while let Some(dir)=stack.pop(){for e in fs::read_dir(dir).unwrap(){let e=e.unwrap();let t=e.file_type().unwrap();let p=e.path();if t.is_symlink(){continue;}if t.is_dir(){if e.file_name()!=".git"{stack.push(p);}continue;}if !t.is_file(){continue;}let ext=p.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase();if ["np3","ncp"].contains(&ext.as_str())||(ext.is_empty()&&fs::read(&p).is_ok_and(|b|b.starts_with(b"NCP\0"))){files.push(p);}}}
  files.sort();let mut parsed=0;let mut roundtrips=0;let mut converted=0;let mut flexible=0;let mut classic=0;let mut flex_converted=0;let mut classic_converted=0;let mut extensionless=0;let mut unique=BTreeSet::new();let mut failures=BTreeMap::<String,usize>::new();let mut unexpected=0;let mut mapped=BTreeSet::new();let mut native_restored=0;
  for p in &files{
   let ext=p.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase();if ext.is_empty(){extensionless+=1;}
   let bytes=fs::read(p).unwrap();let c=match Container::parse(&bytes){Ok(c)=>c,Err(_)=>{unexpected+=1;*failures.entry("parse".into()).or_default()+=1;continue;}};
   parsed+=1;if c.serialize().ok().as_deref()==Some(bytes.as_slice()){roundtrips+=1;}
   let info=c.recipe_json().unwrap();let flex=info["semantic_status"]=="flexible_color";if flex{flexible+=1;}else{classic+=1;}
   match Adapter::from_bytes("corpus".into(),&ext,&bytes){
    Ok(a)=>{
     if a.native_bytes().ok().as_deref()==Some(bytes.as_slice()){native_restored+=1;}else{unexpected+=1;*failures.entry("native_restore".into()).or_default()+=1;}
     let result=(||->Result<String>{let cube=a.cube(33)?;let l=lut_core::Lut::parse_cube(std::str::from_utf8(&cube).map_err(err)?)?;if l.size()!=33||l.samples().len()!=35937||l.samples().iter().flatten().any(|v|!v.is_finite()||!(0. ..=1.).contains(v)){return Err("invalid CUBE".into());}let x=Adapter::from_bytes("derived.xmp".into(),"xmp",&a.export_bytes("xmp",33)?)?;if x.cube(33)?!=cube{return Err("derived XMP mismatch".into());}Ok(format!("{:x}",Sha256::digest(cube)))})();
     match result{Ok(hash)=>{converted+=1;unique.insert(hash);if flex{flex_converted+=1}else{classic_converted+=1}if let Some(keys)=a.detail["mapped"].as_array(){for k in keys.iter().filter_map(Value::as_str){mapped.insert(k.to_owned());}}},Err(_)=>{unexpected+=1;*failures.entry("cube_or_xmp_validation".into()).or_default()+=1;}}
    },
    Err(e)=>{let reason=if e.contains("黑白")||e.contains("灰度"){"unsupported_grayscale"}else if e.contains("no supported Nikon color mapping")||e.contains("no supported classic")||e.contains("no mappable")||e.contains("no mapped"){"unmapped_classic"}else{"adapter_rejected_other"};if flex||reason=="adapter_rejected_other"{unexpected+=1;}*failures.entry(reason.into()).or_default()+=1;}
   }
  }
  let report=json!({"revision":"5b5b2d6d5fc55a5b9b039ebcb1dbaecbad468697","count":files.len(),"extensionless":extensionless,"native_restored":native_restored,"parsed":parsed,"byte_roundtrip":roundtrips,"flexible":flexible,"classic":classic,"converted":converted,"flexible_converted":flex_converted,"classic_converted":classic_converted,"distinct_cube_hashes":unique.len(),"mapped_keys":mapped,"rejections":failures,"unexpected":unexpected,"vendor_equivalence_validated":false});
  fs::create_dir_all(output.parent().unwrap()).unwrap();fs::write(&output,serde_json::to_vec_pretty(&report).unwrap()).unwrap();println!("Nikon adapter corpus: {report}");
  assert_eq!(files.len(),282);assert_eq!(extensionless,3);assert_eq!(parsed,282);assert_eq!(roundtrips,282);assert_eq!(flexible,264);assert_eq!(classic,18);assert_eq!(flex_converted,264);assert_eq!(classic_converted,18);assert_eq!(converted,282);assert_eq!(native_restored,282);assert_eq!(unexpected,0);
 }
 #[test]fn authored_adapter_and_grayscale_guard(){
  let d=recipe_editor::Draft::new("neutral").unwrap();let p=recipe_editor::Portable::new(&d,"neutral").unwrap();
  let a=Adapter::from_bytes("recipe.json".into(),"json",&serde_json::to_vec(&p).unwrap()).unwrap();assert_eq!(a.cube(33).unwrap(),d.cube().unwrap());assert!(a.export_bytes("xmp",33).is_ok());
  let gray=br#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:c="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:Description c:Exposure2012="0.4" c:ConvertToGrayscale="True"/></rdf:RDF>"#;
  let g=Adapter::from_bytes("gray.xmp".into(),"xmp",gray).unwrap();let c=g.cube(17).unwrap();let l=lut_core::Lut::parse_cube(std::str::from_utf8(&c).unwrap()).unwrap();assert!(l.samples().iter().all(|p|p[0]==p[1]&&p[1]==p[2]));
 }
}

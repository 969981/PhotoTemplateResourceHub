//! Conservative inverse of the project's own XMP scalar mapping.
use recipe_core::Parameters;
use serde::Serialize;
use std::{collections::BTreeMap,fmt::Write};
#[derive(Clone,Debug,Serialize)]
pub struct ExportAudit{pub algorithm:&'static str,pub mapped:Vec<String>,pub losses:Vec<String>,pub grid_size:usize,pub channel_values:usize,pub max_abs:f64,pub rmse:f64,pub adobe_equivalence_validated:bool}
fn esc(s:&str)->String{s.replace('&',"&amp;").replace('<',"&lt;").replace('>',"&gt;").replace('"',"&quot;").replace('\'',"&apos;")}
fn scalar(a:&mut BTreeMap<String,String>,loss:&mut Vec<String>,key:&str,v:f64,lo:f64,hi:f64){
 if !(lo..=hi).contains(&v){loss.push(format!("{key}: 超出支持范围，未映射"));return;}
 let n=v.round();if (n-v).abs()>1e-8{loss.push(format!("{key}: 数值取整"));}
 a.insert(key.into(),format!("{n:.0}"));
}
pub fn export(p:&Parameters,name:&str,uuid:&str)->Result<(String,ExportAudit),String>{
 p.validate()?;if name.is_empty()||name.chars().count()>80||name.chars().any(char::is_control)||uuid.len()!=32||!uuid.bytes().all(|b|b.is_ascii_hexdigit()){return Err("invalid preset metadata".into());}
 let mut a=BTreeMap::new();let mut losses=Vec::new();
 // Exposure retains decimal precision; other Camera Raw integer controls use rounded values.
 a.insert("Exposure2012".into(),format!("{:.8}",p.exposure));
 scalar(&mut a,&mut losses,"Contrast2012",(p.contrast-1.)/0.006,-100.,100.);
 scalar(&mut a,&mut losses,"Saturation",(p.saturation-1.)/0.01,-100.,100.);
 for (k,v) in [("Shadows2012",p.shadows),("Highlights2012",p.highlights)]{
  if v[0]==v[1]&&v[1]==v[2]{scalar(&mut a,&mut losses,k,v[0]/0.0015,-100.,100.);}else{losses.push(format!("{k}: RGB 独立通道无法映射"));}
 }
 if p.lift!=0.{losses.push("黑场抬升 lift 未映射".into());}
 if p.gain!=[1.;3]{losses.push("RGB 独立增益 gain 未映射".into());}
 if p.skin_protection!=0.{losses.push("肤色保护未映射".into());}
 let colors=[("Red",0.,35.),("Orange",30.,35.),("Yellow",60.,40.),("Green",120.,55.),("Aqua",180.,40.),("Blue",240.,50.),("Purple",285.,40.),("Magenta",330.,35.)];
 for (i,b) in p.hsl.iter().enumerate(){
  if b.hue==0.&&b.saturation==0.&&b.lightness==0.{continue;}
  let Some((color,_,_))=colors.iter().find(|(_,c,w)|b.center==*c&&b.width==*w)else{losses.push(format!("HSL #{i}: 自定义中心或宽度未映射"));continue;};
  if p.hsl.iter().filter(|x|x.center==b.center&&x.width==b.width).count()!=1{losses.push(format!("HSL #{i}: 重复色相分区未映射"));continue;}
  for (prefix,v) in [("HueAdjustment",b.hue/0.30),("SaturationAdjustment",b.saturation/0.01),("LuminanceAdjustment",b.lightness/0.003)]{scalar(&mut a,&mut losses,&format!("{prefix}{color}"),v,-100.,100.);}
 }
 let mut curve_xml=String::new();let mut mapped:Vec<String>=a.keys().cloned().collect();
 for (k,points) in [("ToneCurvePV2012",&p.curves.all),("ToneCurvePV2012Red",&p.curves.r),("ToneCurvePV2012Green",&p.curves.g),("ToneCurvePV2012Blue",&p.curves.b)]{
  if let Some(points)=points{
   let q:Vec<_>=points.iter().map(|[x,y]|[(x*255.).round() as u32,(y*255.).round() as u32]).collect();
   if q.windows(2).any(|w|w[0][0]>=w[1][0]){losses.push(format!("{k}: 8位量化导致重复横坐标，未映射"));continue;}
   if points.iter().zip(&q).any(|(a,b)|(a[0]*255.-b[0]as f64).abs()>1e-8||(a[1]*255.-b[1]as f64).abs()>1e-8){losses.push(format!("{k}: 控制点量化至0–255"));}
   write!(&mut curve_xml,"<crs:{k}><rdf:Seq>").map_err(|e|e.to_string())?;for [x,y] in q{write!(&mut curve_xml,"<rdf:li>{x}, {y}</rdf:li>").map_err(|e|e.to_string())?;}write!(&mut curve_xml,"</rdf:Seq></crs:{k}>").map_err(|e|e.to_string())?;mapped.push(k.into());
  }
 }
 let mut xml=format!(r#"<?xml version="1.0" encoding="UTF-8"?><x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:RDF><rdf:Description rdf:about="" crs:PresetType="Normal" crs:HasSettings="True" crs:UUID="{}""#,uuid.to_uppercase());
 for(k,v)in a{write!(&mut xml," crs:{k}=\"{v}\"").map_err(|e|e.to_string())?;}
 write!(&mut xml,"><crs:Name><rdf:Alt><rdf:li xml:lang=\"x-default\">{} (APPROX)</rdf:li></rdf:Alt></crs:Name>{curve_xml}</rdf:Description></rdf:RDF></x:xmpmeta>",esc(name)).map_err(|e|e.to_string())?;
 let back=super::inspect(&xml)?;if !back.rejected.is_empty(){return Err("generated XMP rejected by own parser".into());}
 let original=p.generate(17)?;let converted=back.generate_lut(17)?;let mut sum=0.;let mut max_abs=0f64;let mut count=0;
 for(a,b)in original.samples().iter().flatten().zip(converted.samples().iter().flatten()){let d=(*a as f64-*b as f64).abs();max_abs=max_abs.max(d);sum+=d*d;count+=1;}
 Ok((xml,ExportAudit{algorithm:"recipe-to-xmp-approx-v1",mapped,losses,grid_size:17,channel_values:count,max_abs,rmse:(sum/count as f64).sqrt(),adobe_equivalence_validated:false}))
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn inverse_and_loss_audit(){
  let mut p=super::super::inspect(r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:c="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:Description c:Exposure2012="0.5" c:Contrast2012="20" c:Saturation="-30" c:HueAdjustmentRed="10"/></rdf:RDF>"#).unwrap().parameters().unwrap();
  let (xml,r)=export(&p,"A & B",&"a".repeat(32)).unwrap();assert!(xml.contains("A &amp; B"));assert!(r.max_abs<1e-6);assert_eq!(r.channel_values,14739);
  p.gain=[1.1,1.,1.];p.skin_protection=0.4;let (_,r)=export(&p,"custom",&"b".repeat(32)).unwrap();assert!(r.losses.len()>=2);assert!(r.max_abs>0.);
 }
}

//! Approximate display-RGB translation, never Adobe process-version equivalence.
use std::{collections::{BTreeMap,BTreeSet},io::Read,path::Path};
use roxmltree::{Document,Node};
use recipe_core::Parameters;
use serde::{Serialize,Deserialize};
use serde_json::{json,Value};
pub mod advanced;
pub mod editor;
pub mod monochrome;
pub mod recipe_export;
pub mod inverse_export;
pub mod rgb_table;
pub mod table_color;
pub mod native_archive;
pub mod linked_asset;
const CRS:&str="http://ns.adobe.com/camera-raw-settings/1.0/";
const RDF:&str="http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const MAX:usize=8*1024*1024;
#[derive(Serialize,Debug,Clone)]
pub struct Report{
 pub algorithm:&'static str,pub observed:Vec<String>,pub mapped:Vec<String>,
 pub unsupported:Vec<String>,pub rejected:BTreeMap<String,String>,pub metadata:Vec<String>,
 pub parameters:Value,pub advanced:advanced::Advanced,pub adobe_equivalence_validated:bool,
 #[serde(skip_serializing_if="Option::is_none")] pub monochrome:Option<monochrome::Mixer>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedReport{
 algorithm:String,observed:Vec<String>,mapped:Vec<String>,unsupported:Vec<String>,
 rejected:BTreeMap<String,String>,metadata:Vec<String>,parameters:Value,
 advanced:advanced::Advanced,adobe_equivalence_validated:bool,
}
impl Report{
 /// Only restore the currently implemented algorithm. The caller must additionally
 /// verify the regenerated serialized LUT against the stored content identity.
 pub fn restore_v3(value:Value)->Result<Self,String>{
  let s:SavedReport=serde_json::from_value(value).map_err(|e|e.to_string())?;
  if s.algorithm!="xmp-display-approx-v3"||s.adobe_equivalence_validated{return Err("unsupported historical XMP algorithm".into());}
  if s.mapped.is_empty()||s.mapped.len()>71||s.mapped.iter().any(|k|!s.observed.contains(k)||s.rejected.contains_key(k)){return Err("invalid historical mapping".into());}
  let r=Self{algorithm:"xmp-display-approx-v3",observed:s.observed,mapped:s.mapped,unsupported:s.unsupported,rejected:s.rejected,metadata:s.metadata,parameters:s.parameters,advanced:s.advanced,adobe_equivalence_validated:false,monochrome:None};
  r.parameters()?;r.advanced.validate()?;
  let keys: BTreeSet<String>=editor::fields(&r).into_iter().map(|f|f.key).chain(editor::curve_fields(&r).into_iter().map(|f|f.key)).collect();
  if r.mapped.iter().any(|k|!keys.contains(k))||keys.len()!=r.mapped.len(){return Err("unrecognized or duplicate mapped field".into());}
  Ok(r)
 }
 pub fn generate_lut(&self,n:usize)->Result<lut_core::Lut,String>{
  self.advanced.validate()?;let base=self.parameters()?.generate(n)?;
  let data=if let Some(m)=&self.monochrome{
   m.validate()?;base.samples().iter().enumerate().map(|(i,v)|{
    let input=[i%n,(i/n)%n,i/(n*n)].map(|k|k as f64/(n-1)as f64);
    let rendered=self.advanced.apply(v.map(|x|x as f64));m.apply(input,rendered).map(|x|x as f32)
   }).collect()
  }else{base.samples().iter().map(|v|self.advanced.apply(v.map(|x|x as f64)).map(|x|x as f32)).collect()};
  lut_core::Lut::new(n,[0.;3],[1.;3],data)
 }
 pub fn parameters(&self)->Result<Parameters,String>{
  let p:Parameters=serde_json::from_value(self.parameters.clone()).map_err(|e|e.to_string())?;p.validate()?;Ok(p)
 }
}
pub fn inspect_file(path:&Path)->Result<Report,String>{
 let mut bytes=Vec::new();std::fs::File::open(path).map_err(|e|e.to_string())?.take(MAX as u64+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
 if bytes.len()>MAX{return Err("XMP exceeds 8MiB".into());}
 inspect(std::str::from_utf8(&bytes).map_err(|e|e.to_string())?)
}
fn scalar(vals:&BTreeMap<String,Vec<String>>,key:&str,min:f64,max:f64,rejected:&mut BTreeMap<String,String>)->Option<f64>{
 let v=vals.get(key)?;let mut value=None;
 for x in v{
  let n=match x.trim().parse::<f64>(){Ok(n) if n.is_finite()&&(min..=max).contains(&n)=>n,_=>{rejected.insert(key.into(),"invalid or outside supported range".into());return None;}};
  if value.is_some_and(|old|old!=n){rejected.insert(key.into(),"conflicting global values".into());return None;}value=Some(n);
 }
 value
}
fn curve(n:Node<'_,'_>)->Result<Vec<[f64;2]>,String>{
 let seq:Vec<_>=n.children().filter(|x|x.is_element()&&x.tag_name().namespace()==Some(RDF)&&x.tag_name().name()=="Seq").collect();
 if seq.len()!=1{return Err("expected one rdf:Seq".into());}
 let mut out=Vec::new();
 for x in seq[0].children().filter(|n|n.is_element()){
  if x.tag_name().namespace()!=Some(RDF)||x.tag_name().name()!="li"||x.children().any(|n|n.is_element()){return Err("invalid curve item".into());}
  let p:Vec<_>=x.text().unwrap_or("").split(',').map(|v|v.trim().parse::<f64>()).collect();
  if p.len()!=2{return Err("expected x,y".into());}
  let a=p[0].as_ref().map_err(|_|"invalid curve x")?/255.;let b=p[1].as_ref().map_err(|_|"invalid curve y")?/255.;
  if !(0. ..=1.).contains(&a)||!(0. ..=1.).contains(&b){return Err("invalid curve range".into());}out.push([a,b]);
 }
 if !(2..=32).contains(&out.len())||out[0][0]!=0.||out.last().unwrap()[0]!=1.||out.windows(2).any(|w|w[0][0]>=w[1][0]){return Err("unsupported curve endpoints or ordering".into());}
 Ok(out)
}
pub fn inspect(xml:&str)->Result<Report,String>{
 if xml.len()>MAX{return Err("XMP exceeds 8MiB".into());}
 let doc=Document::parse_with_options(xml,roxmltree::ParsingOptions{allow_dtd:false,nodes_limit:200_000,..Default::default()}).map_err(|e|e.to_string())?;
 let mut observed=BTreeSet::new();let mut global=BTreeMap::<String,Vec<String>>::new();let mut curves=BTreeMap::<String,Vec<Node>>::new();
 for n in doc.descendants().filter(|n|n.is_element()){
  if n.tag_name().namespace()==Some(CRS){observed.insert(n.tag_name().name().to_string());}
  for a in n.attributes(){if a.namespace()==Some(CRS){observed.insert(a.name().to_string());}}
  // Only direct global RDF descriptions. Never interpret nested masks or profiles as global.
  if n.tag_name().namespace()!=Some(RDF)||n.tag_name().name()!="Description"||!n.parent().is_some_and(|p|p.is_element()&&p.tag_name().namespace()==Some(RDF)&&p.tag_name().name()=="RDF"){continue;}
  for a in n.attributes().filter(|a|a.namespace()==Some(CRS)){global.entry(a.name().into()).or_default().push(a.value().into());}
  for x in n.children().filter(|x|x.is_element()&&x.tag_name().namespace()==Some(CRS)){
   let k=x.tag_name().name().to_string();
   if x.children().any(|z|z.is_element()){curves.entry(k).or_default().push(x);}
   else{global.entry(k).or_default().push(x.text().unwrap_or("").into());}
  }
 }
 if observed.is_empty(){return Err("no Camera Raw namespace properties".into());}
 let mut mapped=BTreeSet::new();let mut rejected=BTreeMap::new();
 let mut p=json!({"exposure":0.,"contrast":1.,"saturation":1.,"lift":0.,"gain":[1.,1.,1.],"shadows":[0.,0.,0.],"highlights":[0.,0.,0.],"curves":{},"hsl":[],"skin_protection":0.});
 for (key,field,min,max,scale,offset) in [
 ("Exposure2012","exposure",-2.,2.,1.,0.),
 ("Contrast2012","contrast",-100.,100.,0.006,1.),
 ("Saturation","saturation",-100.,100.,0.01,1.),
 ("Shadows2012","shadows",-100.,100.,0.0015,0.),
 ("Highlights2012","highlights",-100.,100.,0.0015,0.)]{
  if let Some(v)=scalar(&global,key,min,max,&mut rejected){let v=v*scale+offset;p[field]=if field=="shadows"||field=="highlights"{json!([v,v,v])}else{json!(v)};mapped.insert(key.to_string());}
 }
 for (key,channel) in [("ToneCurvePV2012","all"),("ToneCurvePV2012Red","r"),("ToneCurvePV2012Green","g"),("ToneCurvePV2012Blue","b")]{
  if let Some(v)=curves.get(key){
   if v.len()!=1||global.contains_key(key){rejected.insert(key.into(),"ambiguous curve".into());continue;}
   match curve(v[0]){Ok(points)=>{p["curves"][channel]=json!(points);mapped.insert(key.to_string());},Err(e)=>{rejected.insert(key.into(),e);}}
  }
 }
 let mut bands=Vec::new();
 for (color,center,width) in [("Red",0.,35.),("Orange",30.,35.),("Yellow",60.,40.),("Green",120.,55.),("Aqua",180.,40.),("Blue",240.,50.),("Purple",285.,40.),("Magenta",330.,35.)]{
  let mut v=[0.;3];let mut any=false;
  for (i,(prefix,factor)) in [("HueAdjustment",0.30),("SaturationAdjustment",0.01),("LuminanceAdjustment",0.003)].into_iter().enumerate(){
   let key=format!("{prefix}{color}");
   if let Some(n)=scalar(&global,&key,-100.,100.,&mut rejected){v[i]=n*factor;any=true;mapped.insert(key);}
  }
  if any&&v.iter().any(|x|*x!=0.){bands.push(json!({"center":center,"width":width,"hue":v[0],"saturation":v[1],"lightness":v[2]}));}
 }
 p["hsl"]=json!(bands);
 let mut advanced=advanced::Advanced::default();
 // Parse each scalar separately; conflicting aliases never double-apply.
 for &(key,min,max) in advanced::KEYS{
  if let Some(v)=scalar(&global,key,min,max,&mut rejected){advanced.controls.insert(key.into(),v);mapped.insert(key.to_string());}
 }
 for (modern,legacy) in [("ColorGradeShadowHue","SplitToningShadowHue"),("ColorGradeShadowSat","SplitToningShadowSaturation"),("ColorGradeHighlightHue","SplitToningHighlightHue"),("ColorGradeHighlightSat","SplitToningHighlightSaturation"),("ColorGradeBalance","SplitToningBalance")]{
  // If modern exists but is invalid, do not silently substitute legacy.
  if global.contains_key(modern)||curves.contains_key(modern){
   if advanced.controls.remove(legacy).is_some(){mapped.remove(legacy);rejected.insert(legacy.into(),format!("superseded by {modern}"));}
  }
 }
 let split_keys=["ParametricShadowSplit","ParametricMidtoneSplit","ParametricHighlightSplit"];
 let splits=[advanced.controls.get(split_keys[0]).copied().unwrap_or(25.),advanced.controls.get(split_keys[1]).copied().unwrap_or(50.),advanced.controls.get(split_keys[2]).copied().unwrap_or(75.)];
 if !(splits[0]<splits[1]&&splits[1]<splits[2])||split_keys.iter().any(|k|rejected.contains_key(*k)){
  for key in split_keys.into_iter().chain(["ParametricShadows","ParametricDarks","ParametricLights","ParametricHighlights"]){
   if advanced.controls.remove(key).is_some(){mapped.remove(key);rejected.insert(key.into(),"invalid parametric split group".into());}
  }
 }
 advanced.validate()?;
 let monochrome=if let Some(values)=global.get("ConvertToGrayscale"){
  let mut flag=None;
  for raw in values{
   let value=match raw.trim().to_ascii_lowercase().as_str(){"true"|"1"=>true,"false"|"0"=>false,_=>return Err("invalid grayscale flag".into())};
   if flag.is_some_and(|f|f!=value){return Err("conflicting grayscale flags".into());}flag=Some(value);
  }
  if flag==Some(true){
   mapped.insert("ConvertToGrayscale".into());let mut m=monochrome::Mixer::default();
   for &(key,_) in monochrome::COLORS{if let Some(v)=scalar(&global,key,-100.,100.,&mut rejected){m.controls.insert(key.into(),v);mapped.insert(key.into());}}
   m.validate()?;Some(m)
  }else{None}
 }else{None};
 let metadata:Vec<String>=observed.iter().filter(|k|matches!(k.as_str(),"Version"|"ProcessVersion"|"PresetType"|"UUID"|"Name"|"Group"|"Description"|"SortName"|"Cluster"|"HasSettings"|"HasCrop"|"SupportsAmount"|"SupportsColor"|"SupportsMonochrome")).cloned().collect();
 let unsupported=observed.iter().filter(|k|!mapped.contains(*k)&&!rejected.contains_key(*k)&&!metadata.contains(*k)).cloned().collect();
 let report=Report{algorithm:if monochrome.is_some(){"xmp-display-approx-v4-monochrome"}else{"xmp-display-approx-v3"},observed:observed.into_iter().collect(),mapped:mapped.into_iter().collect(),unsupported,rejected,metadata,parameters:p,advanced,adobe_equivalence_validated:false,monochrome};
 report.parameters()?;Ok(report)
}
#[cfg(test)]mod tests{
 use super::*;
 fn doc(s:&str)->String{format!(r#"<rdf:RDF xmlns:rdf="{RDF}" xmlns:c="{CRS}"><rdf:Description {s}/></rdf:RDF>"#)}
 #[test]fn gray_flag_and_mix(){
  let r=inspect(&doc(r#"c:ConvertToGrayscale="True" c:GrayMixerRed="60""#)).unwrap();assert_eq!(r.algorithm,"xmp-display-approx-v4-monochrome");assert!(r.mapped.contains(&"GrayMixerRed".into()));
  let l=r.generate_lut(17).unwrap();assert!(l.samples().iter().all(|p|p[0]==p[1]&&p[1]==p[2]));
  let neutral=inspect(&doc(r#"c:ConvertToGrayscale="True""#)).unwrap().generate_lut(17).unwrap();
  assert!(l.samples()[16][0]>neutral.samples()[16][0]);assert_eq!(l.samples()[0],neutral.samples()[0]);
  let color=inspect(&doc(r#"c:ConvertToGrayscale="False" c:Saturation="20""#)).unwrap();assert_eq!(color.algorithm,"xmp-display-approx-v3");assert!(color.monochrome.is_none());
  assert!(inspect(&doc(r#"c:ConvertToGrayscale="unknown""#)).is_err());
 }
 #[test]fn global_and_namespace(){
  let r=inspect(&doc(r#"c:Exposure2012="0.5" c:Contrast2012="20" c:Saturation="-30" c:Temperature="6000" c:HueAdjustmentRed="10""#)).unwrap();
  assert_eq!(r.mapped.len(),4);assert_eq!(r.parameters["exposure"],0.5);assert_eq!(r.parameters["contrast"],1.12);assert!(r.unsupported.contains(&"Temperature".into()));assert!(r.parameters().unwrap().generate(17).is_ok());
 }
 #[test]fn curves_and_nested(){
  let xml=format!(r#"<rdf:RDF xmlns:rdf="{RDF}" xmlns:c="{CRS}"><rdf:Description><c:ToneCurvePV2012><rdf:Seq><rdf:li>0, 0</rdf:li><rdf:li>128, 140</rdf:li><rdf:li>255, 255</rdf:li></rdf:Seq></c:ToneCurvePV2012><c:Mask><rdf:Description c:Exposure2012="1"/></c:Mask></rdf:Description></rdf:RDF>"#);
  let r=inspect(&xml).unwrap();assert_eq!(r.mapped,vec!["ToneCurvePV2012"]);assert!(r.unsupported.contains(&"Exposure2012".into()));assert_eq!(r.parameters["exposure"],0.);
 }
 #[test]fn rejects_bad_values_and_dtd(){
  let r=inspect(&doc(r#"c:Exposure2012="NaN" c:Saturation="101""#)).unwrap();assert_eq!(r.rejected.len(),2);
  assert!(inspect("<!DOCTYPE x [<!ENTITY y SYSTEM 'file:///etc/passwd'>]><x>&y;</x>").is_err());
  assert!(inspect("<x/>").is_err());
 }
 #[test]fn advanced_generation(){
  let r=inspect(&doc(r#"c:Whites2012="30" c:Blacks2012="-20" c:Vibrance="20" c:ColorGradeMidtoneHue="45" c:ColorGradeMidtoneSat="30" c:ParametricDarks="20""#)).unwrap();
  assert_eq!(r.mapped.len(),6);let lut=r.generate_lut(17).unwrap();
  assert_ne!(lut.samples(),r.parameters().unwrap().generate(17).unwrap().samples());
  assert!(lut.samples().iter().flatten().all(|x|x.is_finite()&&(0. ..=1.).contains(x)));
  let r=inspect(&doc(r#"c:ParametricDarks="20" c:ParametricShadowSplit="17""#)).unwrap();assert_eq!(r.mapped.len(),2);
  let r=inspect(&doc(r#"c:ParametricDarks="20" c:ParametricShadowSplit="70""#)).unwrap();assert!(r.rejected.contains_key("ParametricDarks"));assert!(r.mapped.is_empty());
 }
 #[test]fn aliases_and_relative_white_balance(){
  let r=inspect(&doc(r#"c:SplitToningShadowHue="40" c:ColorGradeShadowHue="220" c:ColorGradeShadowSat="60" c:Temperature="6500" c:IncrementalTemperature="25" c:RedHue="10""#)).unwrap();
  assert!(r.rejected.contains_key("SplitToningShadowHue"));assert!(r.unsupported.contains(&"Temperature".into()));assert_eq!(r.advanced.controls["ColorGradeShadowHue"],220.);assert!(r.generate_lut(17).is_ok());
 }
 #[test]fn neutral_identity(){
  let r=inspect(&doc(r#"c:Exposure2012="0" c:Saturation="0" c:Contrast2012="0""#)).unwrap();let v=r.parameters().unwrap().transform([0.2,0.4,0.6]).unwrap();
  for (a,b) in v.into_iter().zip([0.2,0.4,0.6]){assert!((a-b).abs()<1e-12);}
 }
}

//! Edit only properties actually mapped from this source.
use super::Report;
use std::collections::BTreeMap;
use serde::Serialize;
use serde_json::json;
#[derive(Serialize,Debug)]
pub struct Field{pub key:String,pub name_zh:String,pub group:&'static str,pub value:f64,pub min:f64,pub max:f64,pub step:f64}
const BASE:[(&str,&str,&str,f64,f64,f64,f64);5]=[
 ("Exposure2012","曝光","exposure",-2.,2.,1.,0.),
 ("Contrast2012","对比度","contrast",-100.,100.,0.006,1.),
 ("Saturation","饱和度","saturation",-100.,100.,0.01,1.),
 ("Shadows2012","阴影","shadows",-100.,100.,0.0015,0.),
 ("Highlights2012","高光","highlights",-100.,100.,0.0015,0.),
];
pub fn label(key:&str)->String{
 let direct=match key{
 "Whites2012"=>"白色色阶","Blacks2012"=>"黑色色阶","Vibrance"=>"自然饱和度",
 "SplitToningShadowHue"|"ColorGradeShadowHue"=>"阴影色相",
 "SplitToningShadowSaturation"|"ColorGradeShadowSat"=>"阴影饱和度",
 "SplitToningHighlightHue"|"ColorGradeHighlightHue"=>"高光色相",
 "SplitToningHighlightSaturation"|"ColorGradeHighlightSat"=>"高光饱和度",
 "SplitToningBalance"|"ColorGradeBalance"=>"色彩平衡",
 "ColorGradeShadowLum"=>"阴影明度","ColorGradeHighlightLum"=>"高光明度",
 "ColorGradeMidtoneHue"=>"中间调色相","ColorGradeMidtoneSat"=>"中间调饱和度","ColorGradeMidtoneLum"=>"中间调明度",
 "ColorGradeGlobalHue"=>"全局色相","ColorGradeGlobalSat"=>"全局饱和度","ColorGradeGlobalLum"=>"全局明度",
 "ColorGradeBlending"=>"色彩混合","ParametricShadowSplit"=>"阴影分割点","ParametricMidtoneSplit"=>"中间调分割点","ParametricHighlightSplit"=>"高光分割点",
 "ParametricShadows"=>"曲线阴影","ParametricDarks"=>"曲线暗调","ParametricLights"=>"曲线亮调","ParametricHighlights"=>"曲线高光",
 "RedHue"=>"红原色色相","RedSaturation"=>"红原色饱和度","GreenHue"=>"绿原色色相","GreenSaturation"=>"绿原色饱和度","BlueHue"=>"蓝原色色相","BlueSaturation"=>"蓝原色饱和度","ShadowTint"=>"阴影色调",
 "IncrementalTemperature"=>"相对色温","IncrementalTint"=>"相对色调",
 "ToneCurvePV2012"=>"RGB点曲线","ToneCurvePV2012Red"=>"红色点曲线","ToneCurvePV2012Green"=>"绿色点曲线","ToneCurvePV2012Blue"=>"蓝色点曲线",
 "Temperature"=>"绝对色温（未支持）","Tint"=>"绝对色调（未支持）","CameraProfile"=>"相机配置文件（未支持）",
 _=>""};
 if !direct.is_empty(){return direct.into();}
 if let Some((_,name,..))=BASE.iter().find(|x|x.0==key){return (*name).into();}
 for (prefix,part) in [("HueAdjustment","色相"),("SaturationAdjustment","饱和度"),("LuminanceAdjustment","明度")]{
  if let Some(suffix)=key.strip_prefix(prefix){if let Some((_,c))=[("Red","红色"),("Orange","橙色"),("Yellow","黄色"),("Green","绿色"),("Aqua","青色"),("Blue","蓝色"),("Purple","紫色"),("Magenta","洋红")].into_iter().find(|x|x.0==suffix){return format!("{c}{part}");}}
 }key.into()
}
fn group(k:&str)->&'static str{
 if k.starts_with("Parametric"){"参数化曲线"}else if k.starts_with("ColorGrade")||k.starts_with("SplitToning"){"色彩分级"}else if k.starts_with("Incremental"){"相对白平衡"}else if k.starts_with("Red")||k.starts_with("Green")||k.starts_with("Blue")||k=="ShadowTint"{"原色近似校准"}else{"基础调色"}
}
const COLORS:[(&str,f64,f64);8]=[("Red",0.,35.),("Orange",30.,35.),("Yellow",60.,40.),("Green",120.,55.),("Aqua",180.,40.),("Blue",240.,50.),("Purple",285.,40.),("Magenta",330.,35.)];
const HSL:[(&str,&str,f64);3]=[("HueAdjustment","hue",0.30),("SaturationAdjustment","saturation",0.01),("LuminanceAdjustment","lightness",0.003)];
const CURVES:[(&str,&str);4]=[("ToneCurvePV2012","all"),("ToneCurvePV2012Red","r"),("ToneCurvePV2012Green","g"),("ToneCurvePV2012Blue","b")];
pub type CurveChanges=BTreeMap<String,Vec<[f64;2]>>;
#[derive(Serialize,Debug)]
pub struct CurveField{pub key:String,pub name_zh:String,pub points:Vec<[f64;2]>}
pub fn curve_fields(r:&Report)->Vec<CurveField>{
 CURVES.iter().filter_map(|&(key,channel)|{
  if !r.mapped.iter().any(|k|k==key){return None;}
  let points:Vec<[f64;2]>=serde_json::from_value(r.parameters["curves"][channel].clone()).ok()?;
  Some(CurveField{key:key.into(),name_zh:label(key),points:points.into_iter().map(|[x,y]|[x*255.,y*255.]).collect()})
 }).collect()
}
pub fn fields(r:&Report)->Vec<Field>{
 let mut out=Vec::new();
 for (key,name,field,min,max,scale,offset) in BASE{
  if !r.mapped.iter().any(|x|x==key){continue;}
  let v=if field=="shadows"||field=="highlights"{r.parameters[field][0].as_f64()}else{r.parameters[field].as_f64()};
  if let Some(v)=v{out.push(Field{key:key.into(),name_zh:name.into(),group:"基础调色",value:((v-offset)/scale).clamp(min,max),min,max,step:if field=="exposure"{0.01}else{1.}});}
 }
 for &(key,min,max) in super::advanced::KEYS{
  if r.mapped.iter().any(|x|x==key){if let Some(v)=r.advanced.controls.get(key){out.push(Field{key:key.into(),name_zh:label(key),group:group(key),value:*v,min,max,step:1.});}}
 }
 for (color,center,_) in COLORS{
  let band=r.parameters["hsl"].as_array().and_then(|a|a.iter().find(|b|b["center"].as_f64()==Some(center)));
  for (prefix,component,scale) in HSL{
   let key=format!("{prefix}{color}");
   if !r.mapped.contains(&key){continue;}
   let value=band.and_then(|b|b[component].as_f64()).unwrap_or(0.)/scale;
   out.push(Field{name_zh:label(&key),key,group:"八色 HSL",value:value.clamp(-100.,100.),min:-100.,max:100.,step:1.});
  }
 }
 out
}
pub fn edited(r:&Report,changes:&BTreeMap<String,f64>)->Result<Report,String>{
 edited_full(r,changes,&CurveChanges::new())
}
pub fn edited_full(r:&Report,changes:&BTreeMap<String,f64>,curves:&CurveChanges)->Result<Report,String>{
 if changes.len()>67||curves.len()>4{return Err("too many edits".into());}
 let fields=fields(r);let mut result=r.clone();
 for (key,value) in changes{
  let field=fields.iter().find(|f|&f.key==key).ok_or("parameter not mapped or not editable")?;
  if !value.is_finite()||!(field.min..=field.max).contains(value){return Err(format!("invalid {key}"));}
  if let Some((_,_,name,_,_,scale,offset))=BASE.iter().find(|x|x.0==key.as_str()){
   let v=*value * *scale + *offset;
   result.parameters[*name]=if *name=="shadows"||*name=="highlights"{json!([v,v,v])}else{json!(v)};
  }else if let Some((_,center,width,component,scale))=COLORS.iter().find_map(|&(color,center,width)|HSL.iter().find_map(|&(prefix,component,scale)|if key==&format!("{prefix}{color}"){Some((color,center,width,component,scale))}else{None})){
   let bands=result.parameters["hsl"].as_array_mut().ok_or("invalid HSL")?;
   let i=match bands.iter().position(|b|b["center"].as_f64()==Some(center)){Some(i)=>i,None=>{bands.push(json!({"center":center,"width":width,"hue":0.,"saturation":0.,"lightness":0.}));bands.len()-1}};
   bands[i][component]=json!(*value*scale);
   // Preserve importer ordering; omit completely neutral regions as on import.
   bands.retain(|b|["hue","saturation","lightness"].iter().any(|k|b[*k].as_f64().unwrap_or(0.)!=0.));
   bands.sort_by(|a,b|a["center"].as_f64().unwrap_or(0.).total_cmp(&b["center"].as_f64().unwrap_or(0.)));
  }else{result.advanced.controls.insert(key.clone(),*value);}
 }
 for (key,points) in curves{
  let (_,channel)=CURVES.iter().find(|(k,_)|*k==key.as_str()).ok_or("unknown curve")?;
  if !r.mapped.contains(key){return Err("curve not mapped".into());}
  if !(2..=32).contains(&points.len())||points.iter().flatten().any(|x|!x.is_finite()||!(0. ..=255.).contains(x))||points[0][0]!=0.||points.last().unwrap()[0]!=255.||points.windows(2).any(|w|w[0][0]>=w[1][0]){return Err(format!("invalid curve {key}"));}
  result.parameters["curves"][*channel]=json!(points.iter().map(|[x,y]|[x/255.,y/255.]).collect::<Vec<_>>());
 }
 result.parameters()?;result.advanced.validate()?;Ok(result)
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn hsl_zero_band_and_curve_edits(){
 let r=super::super::inspect(r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:c="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:Description c:HueAdjustmentRed="0" c:SaturationAdjustmentGreen="20"><c:ToneCurvePV2012><rdf:Seq><rdf:li>0, 0</rdf:li><rdf:li>255, 255</rdf:li></rdf:Seq></c:ToneCurvePV2012></rdf:Description></rdf:RDF>"#).unwrap();
 assert_eq!(fields(&r).len(),2);assert_eq!(curve_fields(&r)[0].points,vec![[0.,0.],[255.,255.]]);
 let changes=BTreeMap::from([("HueAdjustmentRed".into(),30.)]);
 let curves=CurveChanges::from([("ToneCurvePV2012".into(),vec![[0.,10.],[128.,160.],[255.,250.]])]);
 let q=edited_full(&r,&changes,&curves).unwrap();assert_eq!(q.parameters["hsl"][0]["hue"],9.);assert_eq!(q.parameters["hsl"][1]["center"],120.);assert_eq!(r.parameters["hsl"].as_array().unwrap().len(),1);
 assert_ne!(q.generate_lut(17).unwrap().samples(),r.generate_lut(17).unwrap().samples());
 let back=edited(&q,&BTreeMap::from([("HueAdjustmentRed".into(),0.)])).unwrap();assert_eq!(back.parameters["hsl"],r.parameters["hsl"]);
 assert!(edited(&r,&BTreeMap::from([("HueAdjustmentBlue".into(),10.)])).is_err());
 assert!(edited_full(&r,&BTreeMap::new(),&CurveChanges::from([("ToneCurvePV2012".into(),vec![[0.,0.],[0.,1.],[255.,255.]])])).is_err());
 assert!(edited_full(&r,&BTreeMap::new(),&CurveChanges::from([("ToneCurvePV2012Blue".into(),vec![[0.,0.],[255.,255.]])])).is_err());
 }
 #[test]fn edits_are_bounded_and_preserve_original(){
 let r=super::super::inspect(r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:c="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:Description c:Exposure2012="0.4" c:Vibrance="20" c:Temperature="6000"/></rdf:RDF>"#).unwrap();
 let fields=fields(&r);assert_eq!(fields.len(),2);assert!(fields.iter().any(|f|f.name_zh=="曝光"));
 let e=edited(&r,&BTreeMap::from([("Exposure2012".into(),1.)])).unwrap();assert_eq!(r.parameters["exposure"],0.4);assert_eq!(e.parameters["exposure"],1.);
 assert_ne!(r.generate_lut(17).unwrap().samples(),e.generate_lut(17).unwrap().samples());
 assert!(edited(&r,&BTreeMap::from([("Temperature".into(),5500.)])).is_err());assert!(edited(&r,&BTreeMap::from([("Exposure2012".into(),5.)])).is_err());
 }
}

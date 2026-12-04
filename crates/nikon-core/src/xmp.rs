//! Approximate Adobe XMP export, matching the reference mapping (not a color profile).
use crate::{Container,CHANNELS,TONES};
use serde_json::Value;
use std::collections::BTreeMap;
use uuid::Uuid;
fn esc(s:&str)->String{s.replace('&',"&amp;").replace('<',"&lt;").replace('>',"&gt;").replace('"',"&quot;").replace('\'',"&apos;")}
fn val(v:&Value,lo:i64,hi:i64)->Option<i64>{v.as_i64().or_else(||v.as_f64().filter(|x|x.fract()==0.).map(|x|x as i64)).filter(|x|(lo..=hi).contains(x))}
pub fn points(cv:&Value,bake:bool)->Vec<[u8;2]>{
    let mut pts:Vec<[u8;2]>=serde_json::from_value(cv["points"].clone()).unwrap_or_default();
    if pts.len()<2||cv["points_strictly_increasing"]!=true{return vec![];}
    if bake{
        let lut:Vec<u16>=serde_json::from_value(cv["lut_u16_be"].clone()).unwrap_or_default();
        if lut.len()!=257{return vec![];}
        pts=(0..16).map(|i|{
            let x=(f64::from(i)*255./15.).round_ties_even();
            let t=x*256./255.;let j=(t as usize).min(255);let f=t-j as f64;
            let y=((f64::from(lut[j])*(1.-f)+f64::from(lut[j+1])*f)*255./32767.).round_ties_even().clamp(0.,255.);
            [x as u8,y as u8]
        }).collect();
    }
    if pts[0][0]>0{pts.insert(0,[0,pts[0][1]]);}
    if pts.last().unwrap()[0]<255{pts.push([255,pts.last().unwrap()[1]]);}pts
}
impl Container{
    pub fn export_xmp(&self,bake:bool)->Result<String,String>{
        let info=self.recipe_json()?;
        if info["semantic_status"]!="flexible_color"{return Err("Flexible Color only; classic partial mapping not yet ported".into());}
        let mut a=BTreeMap::<String,String>::new();
        for(k,attr)in [("contrast","Contrast2012"),("highlights","Highlights2012"),("shadows","Shadows2012"),("whites","Whites2012"),("blacks","Blacks2012"),("saturation","Saturation")]{
            if let Some(n)=val(&info["parameters"][k],-100,100){a.insert(attr.into(),n.to_string());}
        }
        for (i,key) in CHANNELS.iter().enumerate(){
            let name=["Red","Orange","Yellow","Green","Aqua","Blue","Purple","Magenta"][i];
            for (k,prefix) in [("hue","HueAdjustment"),("chroma","SaturationAdjustment"),("brightness","LuminanceAdjustment")]{
                if let Some(n)=val(&info["color_blender"][*key][k],-100,100){a.insert(format!("{prefix}{name}"),n.to_string());}
            }
        }
        let grade=&info["color_grading"];
        for (i,key) in TONES.iter().enumerate(){
            let name=["Highlight","Midtone","Shadow"][i];let v=&grade[*key];
            if let Some(n)=val(&v["hue"],0,360){a.insert(if i==1{"ColorGradeMidtoneHue".into()}else{format!("SplitToning{name}Hue")},(n%360).to_string());}
            if let Some(n)=val(&v["chroma"],-100,100){a.insert(if i==1{"ColorGradeMidtoneSat".into()}else{format!("SplitToning{name}Saturation")},n.max(0).to_string());}
            if let Some(n)=val(&v["brightness"],-100,100){a.insert(format!("ColorGrade{name}Lum"),n.to_string());}
        }
        for(k,attr,lo,hi)in [("blending","ColorGradeBlending",0,100),("balance","SplitToningBalance",-100,100)]{
            if let Some(n)=val(&grade[k],lo,hi){a.insert(attr.into(),n.to_string());}
        }
        a.insert("PresetType".into(),"Normal".into());a.insert("HasSettings".into(),"True".into());
        let id=Uuid::new_v5(&Uuid::NAMESPACE_URL,format!("nikon:{}",info["sha256"].as_str().unwrap()).as_bytes());
        a.insert("UUID".into(),id.simple().to_string().to_uppercase());
        let mut out=String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?><x:xmpmeta xmlns:x=\"adobe:ns:meta/\" xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:crs=\"http://ns.adobe.com/camera-raw-settings/1.0/\"><rdf:RDF><rdf:Description rdf:about=\"\"");
        for(k,v)in a{out.push_str(&format!(" crs:{k}=\"{}\"",esc(&v)));}
        out.push('>');
        let pts=points(&info["curve"],bake);
        if !pts.is_empty(){out.push_str("<crs:ToneCurvePV2012><rdf:Seq>");for [x,y] in pts{out.push_str(&format!("<rdf:li>{x}, {y}</rdf:li>"));}out.push_str("</rdf:Seq></crs:ToneCurvePV2012>");}
        out.push_str(&format!("<crs:Name><rdf:Alt><rdf:li xml:lang=\"x-default\">{} (Nikon approximate)</rdf:li></rdf:Alt></crs:Name></rdf:Description></rdf:RDF></x:xmpmeta>",esc(info["name"].as_str().unwrap_or(""))));
        Ok(out)
    }
}
#[cfg(test)]mod tests{use super::*;use crate::Record;
#[test]fn export(){let c=Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x200,payload:b"A&B".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1900,payload:vec![148,1]}]};let x=c.export_xmp(false).unwrap();assert!(x.contains("A&amp;B"));assert!(x.contains("Contrast2012=\"20\""));assert!(!x.contains("CameraProfile"));}}

const CRS:&str="http://ns.adobe.com/camera-raw-settings/1.0/";
const RDF:&str="http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const BASE:[(&str,&str);6]=[("contrast","Contrast2012"),("highlights","Highlights2012"),("shadows","Shadows2012"),("whites","Whites2012"),("blacks","Blacks2012"),("saturation","Saturation")];
type Attributes=BTreeMap<String,String>;
fn add_property(attrs:&mut Attributes,key:&str,value:&str)->Result<(),String>{
    if attrs.get(key).is_some_and(|old|old!=value){return Err(format!("conflicting XMP property {key}"));}
    attrs.insert(key.into(),value.into());Ok(())
}
pub fn read_xmp(xml:&str)->Result<(Attributes,Option<Vec<[u8;2]>>),String>{
    if xml.len()>2_000_000||xml.to_ascii_uppercase().contains("<!DOCTYPE")||xml.to_ascii_uppercase().contains("<!ENTITY"){return Err("unsupported XML document".into());}
    let doc=roxmltree::Document::parse(xml).map_err(|e|e.to_string())?;
    let mut attrs=Attributes::new();let mut curve=None;
    for desc in doc.descendants().filter(|n|n.has_tag_name((RDF,"Description"))){
        // Never promote a nested mask/profile description to global settings.
        let global=desc==doc.root_element()||desc.parent().is_some_and(|p|p.has_tag_name((RDF,"RDF")))&&!desc.ancestors().skip(1).any(|p|p.has_tag_name((RDF,"Description"))||p.tag_name().namespace()==Some(CRS));
        if !global{continue;}
        for attr in desc.attributes().filter(|a|a.namespace()==Some(CRS)){add_property(&mut attrs,attr.name(),attr.value())?;}
        for el in desc.children().filter(|n|n.is_element()&&n.tag_name().namespace()==Some(CRS)){
            let key=el.tag_name().name();
            if key=="ToneCurvePV2012"{
                let seq=el.children().find(|n|n.has_tag_name((RDF,"Seq"))).ok_or("invalid XMP curve")?;
                if curve.is_some(){return Err("duplicate XMP curve".into());}
                let mut pts=Vec::new();
                for li in seq.children().filter(|n|n.is_element()){
                    if !li.has_tag_name((RDF,"li")){return Err("invalid curve element".into());}
                    let (a,b)=li.text().unwrap_or("").split_once(',').ok_or("invalid curve pair")?;
                    pts.push([a.trim().parse::<u8>().map_err(|_|"invalid x")?,b.trim().parse::<u8>().map_err(|_|"invalid y")?]);
                }
                if !(2..=256).contains(&pts.len())||pts.windows(2).any(|w|w[0][0]>=w[1][0]){return Err("invalid curve points".into());}
                curve=Some(pts);
            }else if !el.children().any(|n|n.is_element())&&el.text().is_some(){
                add_property(&mut attrs,key,el.text().unwrap())?;
            }else{attrs.entry(key.into()).or_insert("[structured property]".into());}
        }
    }
    Ok((attrs,curve))
}
fn color_map()->BTreeMap<String,(String,i64,i64)>{
    let mut m=BTreeMap::new();
    for(i,key)in CHANNELS.iter().enumerate(){let name=["Red","Orange","Yellow","Green","Aqua","Blue","Purple","Magenta"][i];
        for(k,p)in [("hue","HueAdjustment"),("chroma","SaturationAdjustment"),("brightness","LuminanceAdjustment")]{m.insert(format!("{p}{name}"),(format!("blender.{key}.{k}"),-100,100));}
    }
    for(i,key)in TONES.iter().enumerate(){let name=["Highlight","Midtone","Shadow"][i];
        m.insert(if i==1{"ColorGradeMidtoneHue".into()}else{format!("SplitToning{name}Hue")},(format!("grading.{key}.hue"),0,360));
        m.insert(if i==1{"ColorGradeMidtoneSat".into()}else{format!("SplitToning{name}Saturation")},(format!("grading.{key}.chroma"),0,100));
        m.insert(format!("ColorGrade{name}Lum"),(format!("grading.{key}.brightness"),-100,100));
    }
    m.insert("ColorGradeBlending".into(),("grading.blending".into(),0,100));
    m.insert("SplitToningBalance".into(),("grading.balance".into(),-100,100));m
}
fn numeric(s:&str,lo:i64,hi:i64)->Option<i64>{let n=s.trim().parse::<f64>().ok()?;if n.is_finite()&&n.fract()==0.&&n>=lo as f64&&n<=hi as f64{Some(n as i64)}else{None}}
impl Container{
    pub fn apply_xmp(&self,xml:&str,strict:bool,experimental_curve:bool)->Result<(Self,Value),String>{
        use crate::{EditRequest,curve::CurveRequest,json_recipe::digest};
        use serde_json::json;
        let info=self.recipe_json()?;
        if info["semantic_status"]!="flexible_color"{return Err("Flexible Color template required".into());}
        let(attrs,pts)=read_xmp(xml)?;
        let mut req=EditRequest::default();let mut skipped=BTreeMap::<String,String>::new();let mut same=Vec::<String>::new();
        let cmap=color_map();
        let metadata=["UUID","Name","PresetType","HasSettings","Version","ProcessVersion","Group","Cluster","SupportsAmount","SupportsColor","SupportsMonochrome"];
        for (k,a)in BASE{
            if let Some(s)=attrs.get(a){
                match(numeric(s,-100,100),info["parameters"][k].as_f64()){
                    (Some(v),Some(old)) if old==v as f64=>same.push(a.into()),
                    (Some(v),Some(_))=>{req.parameters.insert(k.into(),v as f64);},
                    _=>{skipped.insert(a.into(),"invalid value or inactive template field".into());}
                }
            }
        }
        for(a,(k,lo,hi))in &cmap{
            if let Some(s)=attrs.get(a){
                let p:Vec<_>=k.split('.').collect();
                let old=match p.as_slice(){["blender",c,f]=>&info["color_blender"][*c][*f],["grading",t,f]=>&info["color_grading"][*t][*f],["grading",f]=>&info["color_grading"][*f],_=>&Value::Null};
                match(numeric(s,*lo,*hi),old.as_i64()){
                    (Some(v),Some(o)) if o==v||(k.starts_with("grading.")&&k.ends_with(".hue")&&o%360==v%360)=>same.push(a.clone()),
                    (Some(v),Some(_))=>{req.colors.insert(k.clone(),v as i32);},
                    _=>{skipped.insert(a.clone(),"invalid value or absent template field".into());}
                }
            }
        }
        for a in attrs.keys(){if !metadata.contains(&a.as_str())&&!cmap.contains_key(a)&&!BASE.iter().any(|(_,b)|*b==a.as_str()){skipped.insert(a.clone(),"unmapped Adobe property".into());}}
        let mut out=self.clone();let mut applied_curve=false;
        if let Some(pts)=pts{
            let cv=&info["curve"];
            if pts==points(cv,false)||pts==points(cv,true){same.push("ToneCurvePV2012".into());}
            else if experimental_curve{
                let result=if !(2..=20).contains(&pts.len()){Err("curve must contain 2..20 points".into())}
                else if cv.is_null(){self.curve_edited(&CurveRequest::Add{points:pts},true)}
                else if cv["levels"]!=json!({"input_black":0,"input_white":255,"output_min":0,"output_max":255,"gamma_candidate":1.0}){Err("non-default template levels; explicit normalization not yet supported".into())}
                else{self.curve_edited(&CurveRequest::Edit{points:pts,resize:true},true)};
                match result{Ok(c)=>{out=c;applied_curve=true;},Err(e)=>{skipped.insert("ToneCurvePV2012".into(),e);}}
            }else{skipped.insert("ToneCurvePV2012".into(),"modified or new curve requires experimental opt-in".into());}
        }
        if applied_curve{for(k,a)in BASE{if k!="saturation"&&req.parameters.remove(k).is_some(){skipped.insert(a.into(),"curve mode disables scalar changes".into());}}}
        if strict&&!skipped.is_empty(){return Err(format!("unmapped or incompatible fields: {}",serde_json::to_string(&skipped).unwrap()));}
        if !req.parameters.is_empty()||!req.colors.is_empty(){out=out.edited(&req)?;}
        same.sort();
        let report=json!({"applied_curve_experimental":applied_curve,"applied_base":req.parameters,"applied_color":req.colors,"unchanged":same,"skipped":skipped,"template_sha256":info["sha256"],"output_sha256":digest(&out.serialize()?)});
        Ok((out,report))
    }
    pub fn export_classic_xmp(&self)->Result<String,String>{
        let info=self.recipe_json()?;
        if !matches!(info["semantic_status"].as_str(),Some("classic_np3_candidate"|"legacy_ncp_candidate")){return Err("classic template required".into());}
        let mut a=Attributes::new();let classic=&info["classic"];
        for(k,attr)in [("contrast","Contrast2012"),("saturation","Saturation")]{
            if k=="contrast"&&!info["curve"].is_null(){continue;}
            if let Some(v)=classic["fields"][k]["value"].as_f64().filter(|v|(-3.0..=3.0).contains(v)){a.insert(attr.into(),((v*100./3.).round_ties_even() as i64).to_string());}
        }
        if classic["base_name"]=="Monochrome"{a.insert("ConvertToGrayscale".into(),"True".into());}
        let pts=points(&info["curve"],true);
        if a.is_empty()&&pts.is_empty(){return Err("no mapped classic properties".into());}
        a.insert("PresetType".into(),"Normal".into());a.insert("HasSettings".into(),"True".into());
        a.insert("UUID".into(),Uuid::new_v5(&Uuid::NAMESPACE_URL,format!("nikon-classic:{}",info["sha256"].as_str().unwrap()).as_bytes()).simple().to_string().to_uppercase());
        let mut out=format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><x:xmpmeta xmlns:x=\"adobe:ns:meta/\" xmlns:rdf=\"{RDF}\" xmlns:crs=\"{CRS}\"><rdf:RDF><rdf:Description rdf:about=\"\"");
        for(k,v)in a{out.push_str(&format!(" crs:{k}=\"{}\"",esc(&v)));}out.push('>');
        if !pts.is_empty(){out.push_str("<crs:ToneCurvePV2012><rdf:Seq>");for[x,y]in pts{out.push_str(&format!("<rdf:li>{x}, {y}</rdf:li>"));}out.push_str("</rdf:Seq></crs:ToneCurvePV2012>");}
        out.push_str(&format!("<crs:Name><rdf:Alt><rdf:li xml:lang=\"x-default\">{} (Nikon classic PARTIAL)</rdf:li></rdf:Alt></crs:Name></rdf:Description></rdf:RDF></x:xmpmeta>",esc(info["name"].as_str().unwrap_or(""))));
        Ok(out)
    }
}
#[cfg(test)]mod import_tests{
    use super::*;use crate::Record;
    fn sample()->Container{Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1900,payload:vec![128,1]},Record{tag:0x2000,payload:vec![128;20]}]}}
    #[test]fn strict_and_relaxed(){let c=sample();let xml=format!("<rdf:Description xmlns:rdf=\"{RDF}\" xmlns:c=\"{CRS}\" c:Contrast2012=\"20\" c:Exposure2012=\"1\"/>");assert!(c.apply_xmp(&xml,true,false).is_err());let (out,r)=c.apply_xmp(&xml,false,false).unwrap();assert_eq!(out.one(0x1900).unwrap().unwrap(),&[148,1]);assert!(r["skipped"]["Exposure2012"].is_string());}
    #[test]fn nested_masks_are_not_global(){
        let c=sample();let xml=format!("<rdf:RDF xmlns:rdf=\"{RDF}\" xmlns:c=\"{CRS}\"><rdf:Description c:Contrast2012=\"20\"><c:Mask><rdf:Description c:Contrast2012=\"90\" c:Saturation=\"70\"/></c:Mask></rdf:Description></rdf:RDF>");
        assert!(c.apply_xmp(&xml,true,false).is_err());let(out,r)=c.apply_xmp(&xml,false,false).unwrap();
        assert_eq!(out.one(0x1900).unwrap().unwrap(),&[148,1]);assert!(r["skipped"]["Mask"].is_string());assert!(r["applied_base"]["saturation"].is_null());
    }
    #[test]fn parser_guards(){assert!(read_xmp("<!DOCTYPE x><x/>").is_err());let xml=format!("<rdf:Description xmlns:rdf=\"{RDF}\" xmlns:c=\"{CRS}\" c:Contrast2012=\"1\"><c:Contrast2012>2</c:Contrast2012></rdf:Description>");assert!(read_xmp(&xml).is_err());}
}

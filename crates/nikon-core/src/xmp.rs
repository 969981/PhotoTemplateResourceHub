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

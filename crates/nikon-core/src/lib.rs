//! Lossless Nikon Picture Control container and independently decoded Flexible Color fields.
//! Semantic mappings follow the repository's Python research contract, not an official Nikon specification.
pub mod curve;
pub mod json_recipe;
pub mod xmp;
#[cfg(test)] mod corpus_audit;
#[cfg(test)] mod curve_research;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const MAGIC: &[u8; 4] = b"NCP\0";
const CHANNELS: [&str; 8] = ["red","orange","yellow","green","cyan","blue","purple","magenta"];
const TONES: [&str; 3] = ["highlights","midtones","shadows"];
const FIELDS: [(&str,u32,f64,f64,f64);9] = [
    ("sharpening",0x600,4.,-3.,9.),
    ("clarity",0x700,4.,-5.,5.),
    ("mid_range_sharpening",0x1600,4.,-5.,5.),
    ("contrast",0x1900,1.,-100.,100.),
    ("highlights",0x1a00,1.,-100.,100.),
    ("shadows",0x1b00,1.,-100.,100.),
    ("whites",0x1c00,1.,-100.,100.),
    ("blacks",0x1d00,1.,-100.,100.),
    ("saturation",0x1e00,1.,-100.,100.),
];

#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Record { pub tag:u32, pub payload:Vec<u8> }
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Container { pub records:Vec<Record> }

#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct RawRecord {pub tag:String,pub length:usize,pub hex:String}
fn hex(raw:&[u8])->String { raw.iter().map(|b|format!("{b:02x}")).collect() }
fn be32(raw:&[u8])->u32 { u32::from_be_bytes(raw.try_into().expect("four-byte slice")) }
fn text(raw:&[u8])->String { String::from_utf8_lossy(raw.split(|&b|b==0).next().unwrap_or_default()).into_owned() }


fn base_name(code:u16)->Option<&'static str>{match code{1=>Some("Standard"),0x03c2=>Some("Neutral"),0x00c3=>Some("Vivid"),0x0014=>Some("D2XMode1"),0x03d5=>Some("D2XMode2"),0x00d6=>Some("D2XMode3"),0x0486=>Some("Portrait"),0x04c7=>Some("Landscape"),0x064d=>Some("Monochrome"),0x0020=>Some("Flexible Color"),_=>None}}
fn scalar(raw:Option<u8>,scale:f64)->Value{
    let state=match raw{None=>"missing",Some(0)=>"auto_candidate",Some(1)=>"curve_or_special",Some(255)=>"not_applicable",_=>"numeric"};
    json!({"state":state,"value":if state=="numeric"{raw.map(|v|(f64::from(v)-128.)/scale)}else{None},"raw":raw})
}
const CLASSIC:[(&str,u32,f64);10]=[("sharpening",0x600,4.),("clarity",0x700,4.),("contrast",0x800,4.),("brightness",0x900,4.),("saturation",0xa00,4.),("hue",0xb00,4.),("filter_effect",0xc00,1.),("toning_type",0xd00,1.),("toning_strength",0xe00,4.),("mid_range_sharpening",0x1600,4.)];
#[derive(Clone,Debug,Default,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditRequest{
    pub name:Option<String>,
    #[serde(default)]pub parameters:BTreeMap<String,f64>,
    #[serde(default)]pub colors:BTreeMap<String,i32>,
    pub comment:Option<String>,
}
impl Container{
    fn replace(&mut self,tag:u32,payload:Vec<u8>)->Result<(),String>{
        self.one(tag)?.ok_or_else(||format!("missing tag {tag:#x}"))?;
        self.records.iter_mut().find(|r|r.tag==tag).unwrap().payload=payload;Ok(())
    }
    fn classic(&self,legacy:Option<&[u8]>)->Result<Value,String>{
        if let Some(raw)=legacy{
            if raw.len()!=36{return Ok(json!({}));}
            let code=u16::from_be_bytes([raw[24],raw[25]]);
            let fields=["sharpening","contrast","brightness","saturation","hue","filter_effect","toning_type","toning_strength"].into_iter().enumerate().map(|(i,k)|(k,scalar(Some(raw[28+i]),1.))).collect::<BTreeMap<_,_>>();
            return Ok(json!({"base_code":format!("0x{code:04x}"),"base_name":base_name(code),"modified_raw":raw[26],"reserved_raw":raw[27],"fields":fields}));
        }
        let code=self.one(0x300)?.filter(|v|v.len()==2).map(|v|u16::from_be_bytes([v[0],v[1]]));
        let mut fields=BTreeMap::new();
        for (key,tag,scale) in CLASSIC{
            let raw=self.one(tag)?;
            let mut item=scalar(raw.filter(|v|v.len()==2).map(|v|v[0]),scale);
            item["raw_hex"]=json!(raw.map(hex));item["tag"]=json!(format!("0x{tag:04x}"));
            if raw.is_some_and(|v|v.len()==2&&v[1]!=if scale==4.{4}else{0}){item["state"]=json!("unverified_encoding");item["value"]=Value::Null;}
            fields.insert(key,item);
        }
        Ok(json!({"base_code":code.map(|v|format!("0x{v:04x}")),"base_name":code.and_then(base_name),"fields":fields}))
    }
    pub fn edited(&self,request:&EditRequest)->Result<Self,String>{
        let info=self.inspect()?;
        if info["semantic_status"]!="flexible_color"{return Err("Flexible Color only".into());}
        let mut out=self.clone();
        if let Some(name)=&request.name{
            if !(1..=19).contains(&name.len())||!name.bytes().all(|b|(32..=126).contains(&b))||self.one(0x200)?.map(|v|v.len())!=Some(20){return Err("invalid name or template".into());}
            let mut v=name.as_bytes().to_vec();v.resize(20,0);out.replace(0x200,v)?;
        }
        for (key,&value) in &request.parameters{
            let (_,tag,scale,lo,hi)=FIELDS.into_iter().find(|(k,_,_,_,_)|*k==key.as_str()).ok_or_else(||format!("unknown parameter {key}"))?;
            if info["parameter_states"][key]!="numeric"||!value.is_finite()||value<lo||value>hi||(value*scale).fract()!=0.{return Err(format!("inactive, out of range or step: {key}"));}
            let raw=self.one(tag)?.ok_or("missing parameter")?;
            out.replace(tag,vec![(128.+value*scale) as u8,raw[1]])?;
        }
        for (key,&value) in &request.colors{
            let parts:Vec<_>=key.split('.').collect();
            let (tag,size,offset,hue,lo,hi)=match parts.as_slice(){
                ["blender",channel,field]=>{let i=CHANNELS.iter().position(|v|v==channel).ok_or("unknown channel")?;let j=["hue","chroma","brightness"].iter().position(|v|v==field).ok_or("unknown field")?;(0x1f00,28,i*3+j,false,-100,100)}
                ["grading",tone,field]=>{let i=TONES.iter().position(|v|v==tone).ok_or("unknown tone")?;let (j,hue)=match *field{"hue"=>(0,true),"chroma"=>(2,false),"brightness"=>(3,false),_=>return Err("unknown grading field".into())};(0x2000,20,i*4+j,hue,if hue{0}else{-100},if hue{360}else{100})}
                ["grading","blending"]=>(0x2000,20,16,false,0,100),
                ["grading","balance"]=>(0x2000,20,18,false,-100,100),
                _=>return Err("unknown color field".into())};
            if value<lo||value>hi{return Err("color out of range".into());}
            let mut raw=out.one(tag)?.filter(|v|v.len()==size).ok_or("unexpected color record")?.to_vec();
            if hue{raw[offset]=(raw[offset]&0xf0)|((value>>8) as u8);raw[offset+1]=(value&255) as u8;}else{raw[offset]=(value+128) as u8;}
            out.replace(tag,raw)?;
        }
        if let Some(comment)=&request.comment{
            let old=self.one(0x10100)?.ok_or("missing comment")?;
            let pos=old.iter().position(|&b|b==0).ok_or("missing comment terminator")?;
            if old[pos..].iter().any(|&b|b!=0)||comment.as_bytes().contains(&0)||comment.len()>=old.len(){return Err("comment must fit existing zero padded payload".into());}
            let mut raw=comment.as_bytes().to_vec();raw.resize(old.len(),0);out.replace(0x10100,raw)?;
        }
        Ok(out)
    }
}

impl Container {
    pub fn parse(data:&[u8])->Result<Self,String>{
        if !data.starts_with(MAGIC){return Err("bad magic".into());}
        let mut pos=4; let mut records=Vec::new();
        while pos<data.len(){
            if &data[pos..]==[0u8;4]{return Ok(Self{records});}
            if data.len()-pos<8{return Err("missing terminator or truncated header".into());}
            let tag=be32(&data[pos..pos+4]); let len=be32(&data[pos+4..pos+8]) as usize;
            if tag==0 || len>data.len()-pos-8{return Err("invalid tag or length".into());}
            records.push(Record{tag,payload:data[pos+8..pos+8+len].to_vec()});
            pos+=8+len;
        }
        Err("missing terminator".into())
    }
    pub fn serialize(&self)->Result<Vec<u8>,String>{
        let mut out=MAGIC.to_vec();
        for r in &self.records{
            if r.tag==0{return Err("zero record tag".into());}
            let len=u32::try_from(r.payload.len()).map_err(|_|"payload too large")?;
            out.extend_from_slice(&r.tag.to_be_bytes());
            out.extend_from_slice(&len.to_be_bytes());
            out.extend_from_slice(&r.payload);
        }
        out.extend_from_slice(&[0;4]); Ok(out)
    }
    pub fn one(&self,tag:u32)->Result<Option<&[u8]>,String>{
        let mut it=self.records.iter().filter(|r|r.tag==tag);
        let found=it.next().map(|r|r.payload.as_slice());
        if it.next().is_some(){return Err(format!("duplicate semantic tag {tag:#x}"));}
        Ok(found)
    }
    pub fn raw_records(&self)->Vec<RawRecord>{
        self.records.iter().map(|r|RawRecord{tag:format!("0x{:08x}",r.tag),length:r.payload.len(),hex:hex(&r.payload)}).collect()
    }
    pub fn inspect(&self)->Result<Value,String>{
        let version=self.one(0x100)?;
        let legacy=self.one(1)?;
        let mode=self.one(0x300)?;
        let (version,format,name,status)=if version==Some(b"0310".as_slice()){
            ("0310","NP3",text(self.one(0x200)?.unwrap_or_default()),if mode==Some(&[0,32]){"flexible_color"}else{"classic_np3_candidate"})
        } else if let Some(v)=legacy.filter(|v|v.starts_with(b"0100")){
            ("0100","NCP",text(&v[4..v.len().min(24)]),"legacy_ncp_candidate")
        } else {("unknown","unknown",String::new(),"raw_only")};
        let curve=self.one(2)?;
        let mut out=json!({"version":version,"format":format,"name":name,"semantic_status":status,"records":self.raw_records(),"bytes":self.serialize()?.len()});
        if version=="0310" {out["base_mode_hex"]=json!(hex(mode.unwrap_or_default()));}
        if let Some(c)=self.one(0x10100)?{out["comment"]=json!(text(c));}
        if let Some(raw)=curve{
            let mut cv=json!({"length":raw.len(),"raw_hex":hex(raw)});
            if raw.len()==578{
                let n=raw[8] as usize;
                if n<=20{cv["points"]=json!(raw[9..9+2*n].chunks_exact(2).map(|p|[p[0],p[1]]).collect::<Vec<_>>());}
                let lut=raw[64..].chunks_exact(2).map(|p|u16::from_be_bytes([p[0],p[1]])).collect::<Vec<_>>();
                cv["lut_u16_be"]=json!(lut);
                cv["header_hex"]=json!(hex(&raw[..8]));
                cv["point_count"]=json!(n);
                cv["levels"]=json!({"input_black":raw[2],"input_white":raw[3],"output_min":raw[4],"output_max":raw[5],"gamma_candidate":f64::from(raw[6])+f64::from(raw[7])/100.});
                cv["points_strictly_increasing"]=json!(n>20 || raw[9..9+2*n].chunks_exact(2).collect::<Vec<_>>().windows(2).all(|w|w[0][0]<w[1][0]));
            }
            out["curve"]=cv;
        }
        if status=="flexible_color"{
            let mut params=BTreeMap::new();let mut states=BTreeMap::new();
            for (key,tag,scale,lo,hi) in FIELDS{
                let value=self.one(tag)?.filter(|v|v.len()==2).map(|v|(f64::from(v[0])-128.)/scale);
                let state=if curve.is_some()&&matches!(key,"contrast"|"highlights"|"shadows"|"whites"|"blacks"){"curve_exclusive"}
                    else if !value.is_some_and(|v|v>=lo&&v<=hi){"missing_or_special"}else{"numeric"};
                params.insert(key,if state=="numeric"{value}else{None}); states.insert(key,state);
            }
            out["parameters"]=json!(params); out["parameter_states"]=json!(states);
            if let Some(v)=self.one(0x1f00)?.filter(|v|v.len()==28){
                let mut map=BTreeMap::new();
                for (i,key) in CHANNELS.into_iter().enumerate(){map.insert(key,json!({"hue":i16::from(v[i*3])-128,"chroma":i16::from(v[i*3+1])-128,"brightness":i16::from(v[i*3+2])-128}));}
                out["color_blender"]=json!(map);out["color_blender_tail_hex"]=json!(hex(&v[24..]));
            }
            if let Some(v)=self.one(0x2000)?.filter(|v|v.len()==20){
                let mut grade=serde_json::Map::new();
                for (i,key) in TONES.into_iter().enumerate(){let p=i*4;grade.insert(key.into(),json!({"hue":u16::from(v[p]&15)*256+u16::from(v[p+1]),"chroma":i16::from(v[p+2])-128,"brightness":i16::from(v[p+3])-128}));}
                grade.insert("blending".into(),json!(i16::from(v[16])-128));grade.insert("balance".into(),json!(i16::from(v[18])-128));
                out["color_grading"]=Value::Object(grade);
            }
        }
        if status=="legacy_ncp_candidate"{out["classic"]=self.classic(legacy)?;}else if status=="classic_np3_candidate"{out["classic"]=self.classic(None)?;}
        Ok(out)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn raw_roundtrip(){let c=Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0xabcdef,payload:vec![1,2,3]},Record{tag:0xabcdef,payload:vec![]}]};let b=c.serialize().unwrap();assert_eq!(Container::parse(&b).unwrap(),c);assert!(c.one(0xabcdef).is_err());}
    #[test]fn edit_atomic(){let c=Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1900,payload:vec![128,1]},Record{tag:0x2000,payload:vec![0xa0;20]}]};let mut req=EditRequest::default();req.parameters.insert("contrast".into(),40.);req.colors.insert("grading.shadows.hue".into(),245);let out=c.edited(&req).unwrap();assert_eq!(out.one(0x1900).unwrap().unwrap(),&[168,1]);assert_eq!(out.one(0x2000).unwrap().unwrap()[8],0xa0);assert_eq!(out.one(0x2000).unwrap().unwrap()[9],245);req.parameters.insert("contrast".into(),101.);assert!(c.edited(&req).is_err());assert_eq!(c.one(0x1900).unwrap().unwrap(),&[128,1]);}
    #[test]fn malformed(){for data in [b"".as_slice(),b"NCP\0",b"NCP\0\0\0\0\x01\xff\xff\xff\xff",b"NCP\0\0\0\0\0\0"]{assert!(Container::parse(data).is_err());}}
    #[test]fn flexible(){let c=Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1900,payload:vec![168,1]},Record{tag:0x1f00,payload:vec![128;28]},Record{tag:0x2000,payload:vec![128;20]}]};let v=c.inspect().unwrap();assert_eq!(v["semantic_status"],"flexible_color");assert_eq!(v["parameters"]["contrast"].as_f64(),Some(40.));assert_eq!(v["color_blender"]["red"]["hue"],0);}
}

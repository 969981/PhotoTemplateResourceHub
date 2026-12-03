//! Lossless Nikon Picture Control container and independently decoded Flexible Color fields.
//! Semantic mappings follow the repository's Python research contract, not an official Nikon specification.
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
        Ok(out)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn raw_roundtrip(){let c=Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0xabcdef,payload:vec![1,2,3]},Record{tag:0xabcdef,payload:vec![]}]};let b=c.serialize().unwrap();assert_eq!(Container::parse(&b).unwrap(),c);assert!(c.one(0xabcdef).is_err());}
    #[test]fn malformed(){for data in [b"".as_slice(),b"NCP\0",b"NCP\0\0\0\0\x01\xff\xff\xff\xff",b"NCP\0\0\0\0\0\0"]{assert!(Container::parse(data).is_err());}}
    #[test]fn flexible(){let c=Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1900,payload:vec![168,1]},Record{tag:0x1f00,payload:vec![128;28]},Record{tag:0x2000,payload:vec![128;20]}]};let v=c.inspect().unwrap();assert_eq!(v["semantic_status"],"flexible_color");assert_eq!(v["parameters"]["contrast"].as_f64(),Some(40.));assert_eq!(v["color_blender"]["red"]["hue"],0);}
}

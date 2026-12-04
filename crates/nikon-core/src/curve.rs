//! Experimental curve writer. Matches the Python candidate, not Nikon's proprietary rendering.
use crate::{Container,Record};
use serde::Deserialize;
use std::collections::BTreeMap;
const SCALARS:[(&str,u32);5]=[("contrast",0x1900),("highlights",0x1a00),("shadows",0x1b00),("whites",0x1c00),("blacks",0x1d00)];
const HEADER:[u8;8]=[0x49,0x30,0,255,0,255,1,0];
#[derive(Clone,Copy,Debug)]
pub struct Levels{pub input_black:u8,pub input_white:u8,pub output_min:u8,pub output_max:u8,pub gamma:f64}
impl Default for Levels{fn default()->Self{Self{input_black:0,input_white:255,output_min:0,output_max:255,gamma:1.}}}
fn validate(points:&[[u8;2]])->Result<(),String>{
    if !(2..=20).contains(&points.len())||points.windows(2).any(|w|w[0][0]>=w[1][0]){return Err("expected 2..20 strictly increasing control points".into());}Ok(())
}
pub fn generate_lut(points:&[[u8;2]],levels:Levels)->Result<Vec<u16>,String>{
    validate(points)?;
    if levels.input_white<=levels.input_black||levels.output_max<levels.output_min||!levels.gamma.is_finite()||levels.gamma<=0.{return Err("invalid curve levels".into());}
    let x:Vec<_>=points.iter().map(|p|f64::from(p[0])).collect();
    let y:Vec<_>=points.iter().map(|p|f64::from(p[1])).collect();
    let h:Vec<_>=x.windows(2).map(|w|w[1]-w[0]).collect();
    let mut m=vec![0.;x.len()];let mut c:Vec<f64>=vec![];let mut d:Vec<f64>=vec![];
    for i in 1..x.len()-1{
        let mut diag=2.*(h[i-1]+h[i]);let mut rhs=6.*((y[i+1]-y[i])/h[i]-(y[i]-y[i-1])/h[i-1]);
        if let (Some(&cp),Some(&dp))=(c.last(),d.last()){diag-=h[i-1]*cp;rhs-=h[i-1]*dp;}
        c.push(h[i]/diag);d.push(rhs/diag);
    }
    for i in (1..x.len()-1).rev(){m[i]=d[i-1]-c[i-1]*m[i+1];}
    let at=|v:f64|->f64{
        if v<x[0]{return y[0];}if v>x[x.len()-1]{return y[y.len()-1];}
        let i=(0..h.len()).find(|&i|x[i+1]>=v).unwrap();
        let a=(x[i+1]-v)/h[i];let b=1.-a;
        a*y[i]+b*y[i+1]+((a.powf(3.)-a)*m[i]+(b.powf(3.)-b)*m[i+1])*h[i].powf(2.)/6.
    };
    let lo=f64::from(levels.input_black);let hi=f64::from(levels.input_white);
    let omin=f64::from(levels.output_min);let omax=f64::from(levels.output_max);
    Ok((0..257).map(|i|{
        let v=((f64::from(i)*255./256.-lo)/(hi-lo)).clamp(0.,1.).powf(1./levels.gamma)*255.;
        let z=(omin+(omax-omin)*(at(v)/255.).clamp(0.,1.))/255.;
        (z.clamp(0.,1.)*32767.).round_ties_even() as u16
    }).collect())
}
fn put_lut(raw:&mut[u8],lut:&[u16]){for (i,v) in lut.iter().enumerate(){raw[64+i*2..66+i*2].copy_from_slice(&v.to_be_bytes());}}
fn block(points:&[[u8;2]])->Result<Vec<u8>,String>{
    let lut=generate_lut(points,Levels::default())?;let mut raw=vec![0;578];raw[..8].copy_from_slice(&HEADER);raw[8]=points.len() as u8;
    for(i,p)in points.iter().enumerate(){raw[9+i*2..11+i*2].copy_from_slice(p);}put_lut(&mut raw,&lut);Ok(raw)
}
#[derive(Debug,Deserialize)]
#[serde(tag="operation",rename_all="snake_case",deny_unknown_fields)]
pub enum CurveRequest{
    Edit{points:Vec<[u8;2]>,#[serde(default)]resize:bool},
    Add{points:Vec<[u8;2]>},
    Remove{restore:BTreeMap<String,i32>},
    Predict,
}
impl Container{
    pub fn predicted_lut(&self)->Result<Vec<u16>,String>{
        let raw=self.one(2)?.filter(|r|r.len()==578).ok_or("existing 578-byte curve required")?;
        let (points,levels)=decode(raw)?;generate_lut(&points,levels)
    }
    pub fn curve_edited(&self,request:&CurveRequest,experimental:bool)->Result<Self,String>{
        if !experimental{return Err("explicit experimental opt-in required".into());}
        let info=self.inspect()?;
        if info["semantic_status"]!="flexible_color"{return Err("Flexible Color only".into());}
        let mut out=self.clone();
        match request{
            CurveRequest::Edit{points,resize}=>{
                let old=self.one(2)?.filter(|v|v.len()==578).ok_or("existing curve required")?;
                let (old_points,levels)=decode(old)?;
                if *points==old_points{return Ok(out);}
                let lut=generate_lut(points,levels)?;let mut raw=old.to_vec();
                if points.len()!=old_points.len(){
                    if !resize{return Err("resize opt-in required".into());}
                    let pad=&old[9+2*old_points.len()..49];
                    let fill=*pad.first().ok_or("unverified point padding")?;
                    if ![0,255].contains(&fill)||pad.iter().any(|&v|v!=fill){return Err("unverified point padding".into());}
                    raw[8]=points.len() as u8;raw[9..49].fill(fill);
                }
                for(i,p)in points.iter().enumerate(){raw[9+i*2..11+i*2].copy_from_slice(p);}
                put_lut(&mut raw,&lut);out.replace(2,raw)?;
            }
            CurveRequest::Add{points}=>{
                if self.one(2)?.is_some(){return Err("curve already exists".into());}
                if !self.records.last().is_some_and(|r|matches!(r.tag,0x2000|0x10100)){return Err("unverified record ordering".into());}
                for(key,tag)in SCALARS{
                    let raw=self.one(tag)?.ok_or("missing scalar")?;
                    if raw.len()!=2||raw[1]!=1||info["parameter_states"][key]!="numeric"{return Err(format!("unverified scalar state: {key}"));}
                    out.replace(tag,vec![1,1])?;
                }
                out.records.push(Record{tag:2,payload:block(points)?});
            }
            CurveRequest::Remove{restore}=>{
                if self.one(2)?.is_none()||restore.len()!=5{return Err("existing curve and five explicit scalar values required".into());}
                for(key,tag)in SCALARS{
                    if self.one(tag)?!=Some(&[1,1]){return Err(format!("unverified curve marker: {key}"));}
                    let value=*restore.get(key).ok_or("missing restore value")?;
                    if !(-100..=100).contains(&value){return Err("restore out of range".into());}
                    out.replace(tag,vec![(128+value)as u8,1])?;
                }
                out.records.retain(|r|r.tag!=2);
            }
            CurveRequest::Predict=>return Err("predict is read-only".into()),
        }
        Ok(out)
    }
}
fn decode(raw:&[u8])->Result<(Vec<[u8;2]>,Levels),String>{
    let n=raw[8] as usize;if !(2..=20).contains(&n){return Err("unsupported point count".into());}
    let points:Vec<_>=raw[9..9+2*n].chunks_exact(2).map(|p|[p[0],p[1]]).collect();validate(&points)?;
    Ok((points,Levels{input_black:raw[2],input_white:raw[3],output_min:raw[4],output_max:raw[5],gamma:f64::from(raw[6])+f64::from(raw[7])/100.}))
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn identity(){let lut=generate_lut(&[[0,0],[128,128],[255,255]],Levels::default()).unwrap();assert_eq!(lut.len(),257);assert_eq!(lut[0],0);assert_eq!(lut[128],16384);assert_eq!(lut[256],32767);}
    #[test]fn invalid(){assert!(generate_lut(&[[0,0],[0,255]],Levels::default()).is_err());}
    #[test]fn transitions(){let mut records=vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x300,payload:vec![0,32]}];for(_,tag)in SCALARS{records.push(Record{tag,payload:vec![128,1]});}records.push(Record{tag:0x2000,payload:vec![128;20]});let c=Container{records};let req=CurveRequest::Add{points:vec![[0,0],[128,120],[255,255]]};assert!(c.curve_edited(&req,false).is_err());let added=c.curve_edited(&req,true).unwrap();assert_eq!(added.one(2).unwrap().unwrap().len(),578);let restored=added.curve_edited(&CurveRequest::Remove{restore:SCALARS.iter().map(|(k,_)|(k.to_string(),0)).collect()},true).unwrap();assert_eq!(restored,c);}
}

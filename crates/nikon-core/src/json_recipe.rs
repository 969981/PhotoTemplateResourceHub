//! Lossless JSON interchange. Raw ordered records are authoritative.
use crate::{Container,Record,hex};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
pub fn digest(data:&[u8])->String{hex(&Sha256::digest(data))}
fn unhex(s:&str)->Result<Vec<u8>,String>{
    if !s.is_ascii()||s.len()%2!=0{return Err("invalid hex".into());}
    (0..s.len()).step_by(2).map(|i|u8::from_str_radix(&s[i..i+2],16).map_err(|_|"invalid hex".into())).collect()
}
fn equivalent(a:&Value,b:&Value)->bool{
    match(a,b){
        (Value::Number(x),Value::Number(y))=>x==y||x.as_f64()==y.as_f64(),
        (Value::Array(x),Value::Array(y))=>x.len()==y.len()&&x.iter().zip(y).all(|(u,v)|equivalent(u,v)),
        (Value::Object(x),Value::Object(y))=>x.len()==y.len()&&x.iter().all(|(k,v)|y.get(k).is_some_and(|w|equivalent(v,w))),
        _=>a==b,
    }
}
impl Container{
    pub fn recipe_json(&self)->Result<Value,String>{
        let data=self.serialize()?;let mut v=self.inspect()?;
        v["sha256"]=json!(digest(&data));v["roundtrip"]=json!(true);
        if let Some(cv)=v.get_mut("curve"){
            if let Some(lut)=cv["lut_u16_be"].as_array(){
                let first=lut[0].clone();let all=lut.iter().all(|v|v.as_u64().is_some_and(|n|n<=32767));
                cv["lut_layout_evidence"]=json!({"offset":64,"count":257,"all_15bit":all,"alternative_offset":66,"alternative_count":256,"first_u16":first});
                cv["status"]=json!("candidate_layout_not_render_validated");
            }
        }
        Ok(v)
    }
    pub fn restore_json(info:&Value)->Result<Self,String>{
        let records=info["records"].as_array().ok_or("expected ordered records")?.iter().map(|r|{
            let tag=r["tag"].as_str().and_then(|s|s.strip_prefix("0x")).ok_or("invalid tag")?;
            let tag=u32::from_str_radix(tag,16).map_err(|_|"invalid tag")?;
            let payload=unhex(r["hex"].as_str().ok_or("missing payload")?)?;
            if tag==0||r["length"].as_u64()!=Some(payload.len() as u64){return Err("invalid record length".to_string());}
            Ok(Record{tag,payload})
        }).collect::<Result<Vec<_>,String>>()?;
        let c=Self{records};let data=c.serialize()?;
        if info["bytes"].as_u64()!=Some(data.len() as u64)||info["sha256"].as_str()!=Some(digest(&data).as_str())||Self::parse(&data)?!=c{return Err("JSON length or SHA-256 mismatch".into());}
        let decoded=c.recipe_json()?;
        for key in ["version","format","name","base_mode_hex","semantic_status","parameters","parameter_states","color_blender","color_blender_tail_hex","color_grading","classic","comment","roundtrip"]{
            if let Some(v)=info.get(key){if !decoded.get(key).is_some_and(|w|equivalent(v,w)){return Err(format!("semantic JSON differs from raw records: {key}"));}}
        }
        if let Some(cv)=info.get("curve"){
            let map=cv.as_object().ok_or("invalid curve object")?;
            for(k,v)in map{if k!="fit_candidates"&&!decoded["curve"].get(k).is_some_and(|w|equivalent(v,w)){return Err(format!("curve JSON differs: {k}"));}}
        }
        Ok(c)
    }
}
pub fn select_recipe<'a>(v:&'a Value,path:Option<&str>)->Result<&'a Value,String>{
    if v.is_object(){
        if let Some(p)=path{if v["path"].as_str()!=Some(p){return Err("recipe path mismatch".into());}}
        return Ok(v);
    }
    let path=path.ok_or("catalog JSON requires source path")?;
    let mut matches=v.as_array().ok_or("expected recipe array")?.iter().filter(|r|r["path"].as_str()==Some(path));
    let found=matches.next().ok_or("source path absent")?;
    if matches.next().is_some(){return Err("source path not unique".into());}Ok(found)
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn restore_and_tamper(){let c=Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x200,payload:b"Sample".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0xabcdef,payload:vec![0,255]}]};let mut v=c.recipe_json().unwrap();assert_eq!(Container::restore_json(&v).unwrap(),c);v["name"]=json!("wrong");assert!(Container::restore_json(&v).is_err());v=c.recipe_json().unwrap();v["records"][3]["hex"]=json!("00fe");assert!(Container::restore_json(&v).is_err());}
}

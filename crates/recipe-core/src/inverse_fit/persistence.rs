//! PTRFIT v1: unit display RGB, red-fast signed f32 LE, trilinear input-indexed residual.
//! Fixed magic implies semantics; not interchangeable with CUBE or Hald.
use super::super::Parameters;
use lut_core::Lut;
const MAGIC: &[u8;8]=b"PTRFIT01";
const MAX_JSON:usize=65536;
#[derive(Debug,Clone)]
pub struct EditableFit{
    pub parameters:Parameters,
    pub residual:Lut,
}
impl EditableFit{
    pub fn validate(&self)->Result<(),String>{
        self.parameters.validate()?;
        if ![17,33,65].contains(&self.residual.size()) ||
            self.residual.domain()!=([0.;3],[1.;3]) ||
            self.residual.samples().iter().flatten().any(|x|!(-1. ..=1.).contains(x)){
            return Err("invalid signed residual grid".into());
        }
        Ok(())
    }
    pub fn encode(&self)->Result<Vec<u8>,String>{
        self.validate()?;
        let json=serde_json::to_vec(&self.parameters).map_err(|e|e.to_string())?;
        if json.len()>MAX_JSON{return Err("parameter payload too large".into());}
        let mut out=Vec::with_capacity(16+json.len()+12*self.residual.samples().len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&(self.residual.size() as u32).to_le_bytes());
        out.extend_from_slice(&(json.len() as u32).to_le_bytes());
        out.extend_from_slice(&json);
        for v in self.residual.samples().iter().flatten(){out.extend_from_slice(&v.to_le_bytes());}
        Ok(out)
    }
    pub fn decode(bytes:&[u8])->Result<Self,String>{
        if bytes.len()<16 || &bytes[..8]!=MAGIC{return Err("invalid PTRFIT version/header".into());}
        let n=u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        let len=u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        if ![17,33,65].contains(&n) || len>MAX_JSON || bytes.len()!=16+len+12*n.pow(3){
            return Err("invalid PTRFIT length or resolution".into());
        }
        let parameters:Parameters=serde_json::from_slice(&bytes[16..16+len]).map_err(|e|e.to_string())?;
        let mut data=Vec::with_capacity(n.pow(3));
        for row in bytes[16+len..].chunks_exact(12){
            data.push(std::array::from_fn(|i|f32::from_le_bytes(row[4*i..4*i+4].try_into().unwrap())));
        }
        let residual=Lut::new(n,[0.;3],[1.;3],data)?;
        let result=Self{parameters,residual};
        result.validate()?;
        Ok(result)
    }
    pub fn apply(&self,x:[f64;3],strength:f64)->Result<[f64;3],String>{
        if !strength.is_finite() || !(0. ..=1.).contains(&strength){return Err("invalid strength".into());}
        let p=self.parameters.transform(x)?;
        let r=self.residual.sample(x.map(|v|v as f32))?;
        Ok(std::array::from_fn(|i|(p[i]+strength*r[i] as f64).clamp(0.,1.)))
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn roundtrip_and_reject_malformed(){
        let p=crate::catalog().unwrap().recipes[0].parameters.clone();
        let residual=Lut::new(17,[0.;3],[1.;3],vec![[-0.125,0.0625,0.];17usize.pow(3)]).unwrap();
        let original=EditableFit{parameters:p,residual};
        let bytes=original.encode().unwrap();
        let restored=EditableFit::decode(&bytes).unwrap();
        assert_eq!(restored.residual,original.residual);
        for x in [[0.,0.3,1.],[0.1,0.5,0.8]]{
            for a in [0.,0.4,1.]{
                let p=original.apply(x,a).unwrap();let q=restored.apply(x,a).unwrap();
                assert!((0..3).all(|i|(p[i]-q[i]).abs()<1e-12));
            }
        }
        assert!(EditableFit::decode(&bytes[..bytes.len()-1]).is_err());
        let mut extra=bytes.clone();extra.push(0);assert!(EditableFit::decode(&extra).is_err());
        let mut invalid=bytes.clone();invalid[0]=0;assert!(EditableFit::decode(&invalid).is_err());
        let mut nan=bytes.clone();let end=nan.len();nan[end-4..].copy_from_slice(&f32::NAN.to_le_bytes());assert!(EditableFit::decode(&nan).is_err());
        let mut outside=bytes.clone();outside[end-4..].copy_from_slice(&1.1f32.to_le_bytes());assert!(EditableFit::decode(&outside).is_err());
    }
}

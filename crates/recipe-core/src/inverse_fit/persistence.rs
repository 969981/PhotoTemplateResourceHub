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

/// Hash of canonical decoded LUT lattice, including size, domain and IEEE f32 samples.
/// Not a hash of the original file bytes or proof of authorship.
pub fn source_fingerprint(lut:&Lut)->[u8;32]{
    use sha2::{Digest,Sha256};
    let mut h=Sha256::new();
    h.update(b"PTR-SOURCE-LUT01");
    h.update((lut.size() as u32).to_le_bytes());
    let (lo,hi)=lut.domain();
    for x in lo.into_iter().chain(hi){h.update(x.to_le_bytes());}
    for x in lut.samples().iter().flatten(){h.update(x.to_le_bytes());}
    h.finalize().into()
}
/// PTRFIT02 wraps a v1 payload with a canonical source digest and checksum.
/// Explicit display-sRGB assumption is identified by the magic/version.
/// Digest detects accidental corruption; it is not a digital signature.
#[derive(Debug,Clone)]
pub struct VerifiedFit{
    pub editable:EditableFit,
    pub source_sha256:[u8;32],
}
impl VerifiedFit{
    pub fn from_source(source:&Lut,parameters:Parameters,n:usize)->Result<Self,String>{
        let residual=super::build_residual(source,&parameters,n)?;
        Ok(Self{editable:EditableFit{parameters,residual},source_sha256:source_fingerprint(source)})
    }
    pub fn matches_source(&self,source:&Lut)->bool{self.source_sha256==source_fingerprint(source)}
    pub fn encode(&self)->Result<Vec<u8>,String>{
        use sha2::{Digest,Sha256};
        let payload=self.editable.encode()?;
        let mut out=Vec::with_capacity(72+payload.len());
        out.extend_from_slice(b"PTRFIT02");
        out.extend_from_slice(&self.source_sha256);
        out.extend_from_slice(&payload);
        let checksum=Sha256::digest(&out);
        out.extend_from_slice(&checksum);
        Ok(out)
    }
    pub fn decode(bytes:&[u8])->Result<Self,String>{
        use sha2::{Digest,Sha256};
        if bytes.len()<88 || bytes.len()>72+16+MAX_JSON+12*65usize.pow(3) || &bytes[..8]!=b"PTRFIT02"{
            return Err("invalid PTRFIT02 size or version".into());
        }
        let end=bytes.len()-32;
        if Sha256::digest(&bytes[..end])[..]!=bytes[end..]{return Err("PTRFIT02 checksum mismatch".into());}
        Ok(Self{source_sha256:bytes[8..40].try_into().unwrap(),editable:EditableFit::decode(&bytes[40..end])?})
    }
    /// Bake the current editable transform plus optional residual into an ordinary bounded LUT.
    pub fn bake(&self,n:usize,strength:f64)->Result<Lut,String>{
        if ![17,33,65].contains(&n){return Err("unsupported bake resolution".into());}
        self.editable.validate()?;
        let mut samples=Vec::with_capacity(n.pow(3));
        for b in 0..n{for g in 0..n{for r in 0..n{
            let x=[r,g,b].map(|v|v as f64/(n-1) as f64);
            samples.push(self.editable.apply(x,strength)?.map(|v|v as f32));
        }}}
        Lut::new(n,[0.;3],[1.;3],samples)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn verified_package_and_bake(){
        let p=crate::catalog().unwrap().recipes[0].parameters.clone();
        let source=p.generate(17).unwrap();
        let original=VerifiedFit::from_source(&source,p,17).unwrap();
        let bytes=original.encode().unwrap();
        let restored=VerifiedFit::decode(&bytes).unwrap();
        assert!(restored.matches_source(&source));
        assert!(!restored.matches_source(&Lut::new(2,[0.;3],[1.;3],vec![[0.;3];8]).unwrap()));
        assert_eq!(original.editable.residual,restored.editable.residual);
        let baked=restored.bake(17,1.).unwrap();
        assert!(baked.samples().iter().zip(source.samples()).all(|(a,b)|(0..3).all(|i|(a[i]-b[i]).abs()<1e-6)));
        for pos in [8,40,bytes.len()-33,bytes.len()-1]{
            let mut corrupt=bytes.clone();corrupt[pos]^=1;
            assert!(VerifiedFit::decode(&corrupt).is_err());
        }
        assert!(VerifiedFit::decode(&bytes[..bytes.len()-1]).is_err());
        assert!(EditableFit::decode(&bytes).is_err());
    }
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

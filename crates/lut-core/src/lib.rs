//! Red-fast 3D LUT, trilinear sampling, and Hald layout conversion.
pub mod fingerprint;
pub mod resample;
#[derive(Debug, Clone, PartialEq)]
pub struct Lut {
    size: usize,
    min: [f32; 3],
    max: [f32; 3],
    data: Vec<[f32; 3]>,
}
fn triple(t: &[&str]) -> Result<[f32; 3], String> {
    if t.len()!=3 { return Err("expected RGB triple".into()); }
    let mut v=[0.;3];
    for i in 0..3 {
        v[i]=t[i].parse::<f32>().map_err(|_|"invalid number")?;
        if !v[i].is_finite() { return Err("non-finite number".into()); }
    }
    Ok(v)
}
impl Lut {
    pub fn new(size:usize,min:[f32;3],max:[f32;3],data:Vec<[f32;3]>)->Result<Self,String>{
        if !(2..=256).contains(&size) || data.len()!=size.pow(3) {return Err("invalid LUT size/count".into());}
        if (0..3).any(|i| !min[i].is_finite() || !max[i].is_finite() || max[i]<=min[i] || !(max[i]-min[i]).is_finite()) || data.iter().flatten().any(|v|!v.is_finite()) {return Err("invalid domain or samples".into());}
        Ok(Self{size,min,max,data})
    }
    pub fn size(&self)->usize {self.size}
    pub fn domain(&self)->([f32;3],[f32;3]){(self.min,self.max)}
    pub fn samples(&self)->&[[f32;3]] {&self.data}
    /// Pure 3D .cube subset; 1D shapers and nonstandard directives fail closed.
    pub fn parse_cube(input:&str)->Result<Self,String>{
        let mut n=None; let mut min=None; let mut max=None; let mut data=Vec::new();
        for line in input.trim_start_matches('\u{feff}').lines(){
            let line=line.trim(); if line.is_empty() || line.starts_with('#'){continue;}
            let line=if line.starts_with("TITLE ") {line} else {line.split('#').next().unwrap().trim()};
            let t:Vec<_>=line.split_whitespace().collect(); if t.is_empty(){continue;}
            match t[0]{
                "TITLE" if data.is_empty()=>{},
                "LUT_3D_SIZE" if t.len()==2 && n.is_none() && data.is_empty()=>{
                    let s=t[1].parse::<usize>().map_err(|_|"invalid size")?;
                    if !(2..=256).contains(&s){return Err("size out of range".into());} n=Some(s);
                },
                "DOMAIN_MIN" if min.is_none() && data.is_empty()=>min=Some(triple(&t[1..])?),
                "DOMAIN_MAX" if max.is_none() && data.is_empty()=>max=Some(triple(&t[1..])?),
                _=>{
                    let s=n.ok_or("missing 3D size")?;
                    if data.len()>=s.pow(3){return Err("excess samples".into());}
                    data.push(triple(&t)?);
                }
            }
        }
        Self::new(n.ok_or("missing LUT_3D_SIZE")?,min.unwrap_or([0.;3]),max.unwrap_or([1.;3]),data)
    }
    pub fn sample(&self,rgb:[f32;3])->Result<[f32;3],String>{
        if rgb.iter().any(|x|!x.is_finite()){return Err("non-finite input".into());}
        let mut lo=[0;3];let mut hi=[0;3];let mut f=[0.;3];
        for c in 0..3{
            let p=((rgb[c]-self.min[c])/(self.max[c]-self.min[c])).clamp(0.,1.)*(self.size-1) as f32;
            lo[c]=p.floor() as usize;hi[c]=(lo[c]+1).min(self.size-1);f[c]=p-lo[c] as f32;
        }
        let mut out=[0.;3];let n=self.size;
        for b in 0..2{for g in 0..2{for r in 0..2{
            let idx=[r,g,b];let mut xyz=[0;3];let mut weight=1.;
            for c in 0..3 {xyz[c]=if idx[c]==0{lo[c]}else{hi[c]};weight*=if idx[c]==0{1.-f[c]}else{f[c]};}
            let v=self.data[xyz[0]+n*(xyz[1]+n*xyz[2])];
            for c in 0..3{out[c]+=weight*v[c];}
        }}}
        Ok(out)
    }
    /// Tetrahedral interpolation over the same red-fast lattice.
    pub fn sample_tetrahedral(&self,rgb:[f32;3])->Result<[f32;3],String>{
        if rgb.iter().any(|x|!x.is_finite()){return Err("non-finite input".into());}
        let n=self.size;let mut lo=[0;3];let mut hi=[0;3];let mut f=[0.;3];
        for i in 0..3{
            let p=((rgb[i]-self.min[i])/(self.max[i]-self.min[i])).clamp(0.,1.)*(n-1)as f32;
            lo[i]=p.floor()as usize;hi[i]=(lo[i]+1).min(n-1);f[i]=p-lo[i]as f32;
        }
        let mut axes=[0usize,1,2];axes.sort_by(|&a,&b|f[b].total_cmp(&f[a]));
        let get=|p:[usize;3]|self.data[p[0]+n*(p[1]+n*p[2])];
        let mut p=lo;let a=get(p);p[axes[0]]=hi[axes[0]];let b=get(p);p[axes[1]]=hi[axes[1]];let c=get(p);p[axes[2]]=hi[axes[2]];let d=get(p);
        Ok(std::array::from_fn(|i|a[i]+f[axes[0]]*(b[i]-a[i])+f[axes[1]]*(c[i]-b[i])+f[axes[2]]*(d[i]-c[i])))
    }
    pub fn apply(&self,rgb:[f32;3],strength:f32)->Result<[f32;3],String>{
        if !strength.is_finite() || !(0. ..=1.).contains(&strength){return Err("strength outside 0..1".into());}
        let mapped=self.sample(rgb)?; Ok(std::array::from_fn(|i|rgb[i]*(1.-strength)+mapped[i]*strength))
    }
    /// Decoded RGB pixels in standard row-major Hald order; no color-profile conversion.
    pub fn from_hald(width:usize,height:usize,pixels:Vec<[f32;3]>)->Result<Self,String>{
        let level=(2usize..=16).find(|l|l.pow(3)==width && width==height).ok_or("invalid Hald dimensions")?;
        Self::new(level.pow(2),[0.;3],[1.;3],pixels)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    const ID:&str="LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n";
    #[test] fn identity_interpolation(){let l=Lut::parse_cube(ID).unwrap();let p=[0.2,0.4,0.8];for (x,y) in l.sample(p).unwrap().iter().zip(p){assert!((x-y).abs()<1e-6);}}
    #[test] fn axis_order_and_strength(){let l=Lut::new(2,[0.;3],[1.;3],vec![[0.8,0.4,0.2];8]).unwrap();let a=l.apply([0.;3],0.5).unwrap();assert_eq!(a,[0.4,0.2,0.1]);assert_eq!(Lut::parse_cube(ID).unwrap().sample([1.,0.,0.]).unwrap(),[1.,0.,0.]);}
    #[test] fn rejects_bad_data(){for s in ["LUT_3D_SIZE 1","LUT_1D_SIZE 2","LUT_3D_SIZE 2\nNaN 0 0","LUT_3D_SIZE 2\n0 0 0"]{assert!(Lut::parse_cube(s).is_err());} assert!(Lut::parse_cube(ID).unwrap().sample([f32::NAN,0.,0.]).is_err());}
    #[test] fn tetrahedral_affine(){let l=Lut::parse_cube(ID).unwrap();for p in [[0.2,0.4,0.8],[0.8,0.2,0.4],[1.,1.,1.],[0.,0.,0.]]{let q=l.sample_tetrahedral(p).unwrap();for i in 0..3{assert!((p[i]-q[i]).abs()<1e-6);}}}
    #[test] fn hald_identity(){let p=(0..64).map(|i|[(i%4)as f32/3.,((i/4)%4)as f32/3.,(i/16)as f32/3.]).collect();let l=Lut::from_hald(8,8,p).unwrap();assert_eq!(l.size(),4);assert!((l.sample([0.3,0.7,0.1]).unwrap()[1]-0.7).abs()<1e-6);assert!(Lut::from_hald(9,9,vec![]).is_err());}
}

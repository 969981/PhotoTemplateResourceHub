//! Independent display-referred recipe implementation, compatible with V0.8 JS.
use serde::{Deserialize,Serialize};
use lut_core::Lut;

#[derive(Debug,Clone,Deserialize,Serialize)]
pub struct Recipe { pub id:String, pub name_zh:String, pub parameters:Parameters }
#[derive(Debug,Clone,Deserialize,Serialize)]
pub struct Catalog { pub recipes:Vec<Recipe> }
#[derive(Debug,Clone,Deserialize,Serialize)]
#[serde(deny_unknown_fields)]
pub struct Parameters {
    pub exposure:f64, pub contrast:f64, pub saturation:f64, pub lift:f64,
    pub gain:[f64;3], pub shadows:[f64;3], pub highlights:[f64;3],
    #[serde(default)] pub curves:Curves,
    #[serde(default)] pub hsl:Vec<Band>,
    #[serde(default)] pub skin_protection:f64,
}
#[derive(Debug,Clone,Default,Deserialize,Serialize)]
#[serde(deny_unknown_fields)]
pub struct Curves {
    pub all:Option<Vec<[f64;2]>>,pub r:Option<Vec<[f64;2]>>,
    pub g:Option<Vec<[f64;2]>>,pub b:Option<Vec<[f64;2]>>,
}
#[derive(Debug,Clone,Deserialize,Serialize)]
#[serde(deny_unknown_fields)]
pub struct Band {pub center:f64,pub width:f64,pub hue:f64,pub saturation:f64,pub lightness:f64}
fn valid(x:f64,a:f64,b:f64)->bool{x.is_finite()&&(a..=b).contains(&x)}
fn clamp(x:f64)->f64{x.clamp(0.,1.)}
fn smooth(x:f64)->f64{let x=clamp(x);x*x*(3.-2.*x)}
fn luma(v:[f64;3])->f64{0.2126*v[0]+0.7152*v[1]+0.0722*v[2]}
fn distance(a:f64,b:f64)->f64{((a-b+540.).rem_euclid(360.)-180.).abs()}
fn curve(x:f64,points:Option<&[[f64;2]]>)->f64{
    if let Some(p)=points{for w in p.windows(2){let [a,z]=w[0];let [b,y]=w[1];if x<=b{return z+(y-z)*(x-a)/(b-a);}}return p[p.len()-1][1];}x
}
pub fn rgb_to_hsl(v:[f64;3])->[f64;3]{
    let max=v[0].max(v[1]).max(v[2]);let min=v[0].min(v[1]).min(v[2]);let d=max-min;let l=(max+min)/2.;
    if d<1e-12{return [0.,0.,l];}
    let h=if max==v[0]{(v[1]-v[2])/d}else if max==v[1]{2.+(v[2]-v[0])/d}else{4.+(v[0]-v[1])/d};
    [(h*60.+360.)%360.,d/(1.-(2.*l-1.).abs()),l]
}
pub fn hsl_to_rgb([h,s,l]:[f64;3])->[f64;3]{
    let c=(1.-(2.*l-1.).abs())*s;let hh=h.rem_euclid(360.)/60.;let x=c*(1.-(hh%2.-1.).abs());let m=l-c/2.;
    let a=if hh<1.{[c,x,0.]}else if hh<2.{[x,c,0.]}else if hh<3.{[0.,c,x]}else if hh<4.{[0.,x,c]}else if hh<5.{[x,0.,c]}else{[c,0.,x]};
    a.map(|v|clamp(v+m))
}
pub fn skin_weight(rgb:[f64;3])->f64{
    let [h,s,l]=rgb_to_hsl(rgb);
    smooth(1.-distance(h,28.)/35.)*smooth((s-0.08)/0.14)*smooth((0.85-s)/0.22)*smooth((l-0.08)/0.17)*smooth((0.98-l)/0.17)
}
/// Evaluate a 257-node, 15-bit master curve at normalized input.
/// The stored samples are authoritative; do not reconstruct levels or gamma.
pub fn master_lut_sample(lut:&[u16],x:f64)->Result<f64,String>{
 if lut.len()!=257||lut.iter().any(|&v|v>32767)||!valid(x,0.,1.){return Err("invalid master LUT or input".into());}
 Ok(master_sample_unchecked(lut,x))
}
fn master_sample_unchecked(lut:&[u16],x:f64)->f64{
 let t=clamp(x)*256.;let i=(t.floor()as usize).min(255);let f=t-i as f64;
 (f64::from(lut[i])*(1.-f)+f64::from(lut[i+1])*f)/32767.
}
impl Parameters{
    pub fn validate(&self)->Result<(),String>{
        if !valid(self.exposure,-2.,2.)||!valid(self.contrast,0.2,2.)||!valid(self.saturation,0.,2.)||!valid(self.lift,0.,0.25)||!valid(self.skin_protection,0.,1.){return Err("invalid scalar".into());}
        for (v,a,b) in [(&self.gain,0.5,1.5),(&self.shadows,-0.2,0.2),(&self.highlights,-0.2,0.2)]{if !v.iter().all(|&x|valid(x,a,b)){return Err("invalid vector".into());}}
        for p in [&self.curves.all,&self.curves.r,&self.curves.g,&self.curves.b].into_iter().flatten(){
            if !(2..=32).contains(&p.len())||p[0][0]!=0.||p[p.len()-1][0]!=1.||p.iter().flatten().any(|&x|!valid(x,0.,1.))||p.windows(2).any(|w|w[1][0]<=w[0][0]){return Err("invalid curve".into());}
        }
        if self.hsl.len()>12||self.hsl.iter().any(|b|!valid(b.center,0.,360.)||!valid(b.width,1.,180.)||!valid(b.hue,-45.,45.)||!valid(b.saturation,-1.,1.)||!valid(b.lightness,-0.3,0.3)){return Err("invalid band".into());}
        Ok(())
    }
    fn transform_unchecked(&self,rgb:[f64;3])->[f64;3]{self.transform_with_master(rgb,None)}
    fn transform_with_master(&self,rgb:[f64;3],master:Option<&[u16]>)->[f64;3]{
        let exposure=2f64.powf(self.exposure);
        let mut v=rgb.map(|x|clamp((x*exposure-0.5)*self.contrast+0.5));
        let y=luma(v);let shadow=(1.-y)*(1.-y);let highlight=y*y;
        v=std::array::from_fn(|i|clamp((y+(v[i]-y)*self.saturation)*(1.-self.lift)*self.gain[i]+self.lift+self.shadows[i]*shadow+self.highlights[i]*highlight));
        let channels=[&self.curves.r,&self.curves.g,&self.curves.b];
        v=std::array::from_fn(|i|curve(if let Some(lut)=master{master_sample_unchecked(lut,v[i])}else{curve(v[i],self.curves.all.as_deref())},channels[i].as_deref()));
        if !self.hsl.is_empty(){
            let [h,s,l]=rgb_to_hsl(v);
            if s>=1e-8{
                let (mut dh,mut ds,mut dl)=(0.,0.,0.);
                for b in &self.hsl{let w=smooth(1.-distance(h,b.center)/b.width);dh+=w*b.hue;ds+=w*b.saturation;dl+=w*b.lightness;}
                v=hsl_to_rgb([h+dh,clamp(s*(1.+ds)),clamp(l+dl)]);
            }
        }
        if self.skin_protection!=0.{let w=self.skin_protection*skin_weight(rgb);let delta=luma(v)-luma(rgb);v=std::array::from_fn(|i|clamp(v[i]*(1.-w)+clamp(rgb[i]+delta)*w));}
        v
    }
    pub fn transform(&self,rgb:[f64;3])->Result<[f64;3],String>{
        self.validate()?;if !rgb.iter().all(|&x|valid(x,0.,1.)){return Err("invalid RGB".into());}Ok(self.transform_unchecked(rgb))
    }
    pub fn generate_with_master_lut(&self,n:usize,master:&[u16])->Result<Lut,String>{
        self.validate()?;master_lut_sample(master,0.)?;
        if ![17,33,65].contains(&n){return Err("unsupported resolution".into());}
        let mut data=Vec::with_capacity(n.pow(3));let d=(n-1)as f64;
        for b in 0..n{for g in 0..n{for r in 0..n{data.push(self.transform_with_master([r as f64/d,g as f64/d,b as f64/d],Some(master)).map(|x|x as f32));}}}
        Lut::new(n,[0.;3],[1.;3],data)
    }
    pub fn generate(&self,n:usize)->Result<Lut,String>{
        self.validate()?;if ![17,33,65].contains(&n){return Err("unsupported resolution".into());}
        let mut data=Vec::with_capacity(n.pow(3));let d=(n-1)as f64;
        for b in 0..n{for g in 0..n{for r in 0..n{data.push(self.transform_unchecked([r as f64/d,g as f64/d,b as f64/d]).map(|x|x as f32));}}}
        Lut::new(n,[0.;3],[1.;3],data)
    }
}
pub fn catalog()->Result<Catalog,serde_json::Error>{serde_json::from_str(include_str!("../../../recipes/chinese-styles.json"))}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn exact_master_nodes(){
 let lut:Vec<u16>=(0..257).map(|i|((i as f64/256.).powi(2)*32767.).round()as u16).collect();
 for i in 0..257{assert!((master_lut_sample(&lut,i as f64/256.).unwrap()-f64::from(lut[i])/32767.).abs()<1e-12);}
 assert!((master_lut_sample(&lut,0.5/256.).unwrap()-f64::from(lut[1])/65534.).abs()<1e-12);
 assert!(master_lut_sample(&lut[..256],0.5).is_err());assert!(master_lut_sample(&lut,f64::NAN).is_err());
 let mut p:Parameters=serde_json::from_value(serde_json::json!({"exposure":0.,"contrast":1.,"saturation":1.,"lift":0.,"gain":[1.,1.,1.],"shadows":[0.,0.,0.],"highlights":[0.,0.,0.]})).unwrap();
 p.curves.all=Some(vec![[0.,1.],[1.,0.]]);
 let l=p.generate_with_master_lut(17,&lut).unwrap();assert!((l.samples()[0][0]).abs()<1e-6);assert!((l.samples()[8][0]-f32::from(lut[128])/32767.).abs()<1e-6);
 }
 #[test]fn all_recipes(){let c=catalog().unwrap();assert_eq!(c.recipes.len(),100);for r in c.recipes{let l=r.parameters.generate(17).unwrap();assert_eq!(l.samples().len(),4913);assert!(l.samples().iter().flatten().all(|&x|(0. ..=1.).contains(&x)));}}
 #[test]fn hsl_roundtrip(){for p in [[1.,0.,0.],[0.1,0.5,0.8],[0.3;3]]{let q=hsl_to_rgb(rgb_to_hsl(p));for i in 0..3{assert!((q[i]-p[i]).abs()<1e-12);}}}
 #[test]fn invalid(){let mut p=catalog().unwrap().recipes[0].parameters.clone();p.skin_protection=2.;assert!(p.generate(33).is_err());p.skin_protection=0.;assert!(p.transform([f64::NAN,0.,0.]).is_err());assert!(p.generate(32).is_err());}
}

//! Approximation to the project's XMP interpreter, not Adobe rendering equivalence.
use recipe_core::{Parameters,Band,inverse_fit::{persistence::VerifiedFit,perceptual::srgb_delta_e}};
use serde::Serialize;
use super::recipe_export::{export,ExportAudit};
const BANDS:[(f64,f64);8]=[(0.,35.),(30.,35.),(60.,40.),(120.,55.),(180.,40.),(240.,50.),(285.,40.),(330.,35.)];
type Sample=([f64;3],[f64;3]);
#[derive(Debug,Serialize)]
pub struct Metrics{pub points:usize,pub rgb_rmse:f64,pub delta_e_mean:f64,pub delta_e_p95:f64,pub delta_e_max:f64}
#[derive(Debug,Serialize)]
pub struct Audit{
 pub algorithm:&'static str,pub residual_strength:f64,pub source_sha256:String,
 pub direct:Metrics,pub projected:Metrics,pub selected:&'static str,pub export:ExportAudit,
 pub losses:Vec<String>,pub adobe_equivalence_validated:bool,
}
fn samples(f:&VerifiedFit,strength:f64,n:usize,offset:f64)->Result<Vec<Sample>,String>{
 let mut out=Vec::new();
 for b in 0..n{for g in 0..n{for r in 0..n{
  let x=[r,g,b].map(|i|(i as f64+offset)/if offset==0.{(n-1)as f64}else{n as f64});
  out.push((x,f.editable.apply(x,strength)?));
 }}}
 Ok(out)
}
fn loss(p:&Parameters,s:&[Sample])->Result<f64,String>{
 let mut sum=0.;for (x,y) in s{let q=p.transform(*x)?;sum+=(0..3).map(|i|(q[i]-y[i]).powi(2)).sum::<f64>();}
 Ok(sum/(3*s.len())as f64)
}
fn metrics(p:&Parameters,s:&[Sample])->Result<Metrics,String>{
 let mut de=Vec::with_capacity(s.len());
 for (x,y) in s{de.push(srgb_delta_e(p.transform(*x)?,*y)?);}
 de.sort_by(f64::total_cmp);let n=de.len();
 Ok(Metrics{points:n,rgb_rmse:loss(p,s)?.sqrt(),delta_e_mean:de.iter().sum::<f64>()/n as f64,
  delta_e_p95:de[(0.95*n as f64).ceil()as usize-1],delta_e_max:de[n-1]})
}
pub fn convert(f:&VerifiedFit,strength:f64,name:&str,uuid:&str)->Result<(String,Audit),String>{
 f.editable.validate()?;
 let train=samples(f,strength,7,0.)?;let holdout=samples(f,strength,11,0.37)?;
 let (direct_xml,direct_audit)=export(&f.editable.parameters,name,uuid)?;
 let direct=super::inspect(&direct_xml)?.parameters()?;
 // Start from quantized, representable scalars and curves, and add Adobe-shaped HSL bands.
 let mut p=direct.clone();
 p.hsl=BANDS.iter().map(|&(center,width)|{
  direct.hsl.iter().find(|h|h.center==center&&h.width==width).cloned()
   .unwrap_or(Band{center,width,hue:0.,saturation:0.,lightness:0.})
 }).collect();
 let mut best=loss(&p,&train)?;
 // Integer control coordinates, so search matches actual serialized XMP values.
 for step in [20.,10.,5.,2.,1.]{
  for _ in 0..2{
   let mut changed=false;
   for i in 0..8{for j in 0..3{
    let factor=[0.30,0.01,0.003][j];
    let get=|b:&Band|match j{0=>b.hue,1=>b.saturation,_=>b.lightness};
    let set=|b:&mut Band,v:f64|match j{0=>b.hue=v,1=>b.saturation=v,_=>b.lightness=v};
    let old=get(&p.hsl[i]);let mut chosen=old;
    for sign in [-1.,1.]{
     let v=((old/factor).round()+sign*step).clamp(-100.,100.)*factor;
     set(&mut p.hsl[i],v);
     let err=loss(&p,&train)?;
     if err+1e-15<best{best=err;chosen=v;changed=true;}
    }
    set(&mut p.hsl[i],chosen);
   }}
   if !changed{break;}
  }
 }
 let (projected_xml,projected_audit)=export(&p,name,uuid)?;
 let projected=super::inspect(&projected_xml)?.parameters()?;
 let use_projected=loss(&projected,&train)?<loss(&direct,&train)?;
 let direct_metrics=metrics(&direct,&holdout)?;let projected_metrics=metrics(&projected,&holdout)?;
 let (xml,export_audit,selected)=if use_projected{(projected_xml,projected_audit,"projected")}else{(direct_xml,direct_audit,"direct")};
 let losses=vec!["3D residual is not embedded in an ordinary XMP preset; only approximate HSL projection is fitted".into(),
 "RGB gain, lift, split toning, skin protection and other nonrepresentable behavior may be lost".into(),
 "XMP HSL band geometry and quantization differ from inverse-fit parameters".into(),
 "Adobe camera profile, process version, scene-referred behavior and actual Lightroom rendering unverified".into()];
 Ok((xml,Audit{algorithm:"inverse-fit-to-xmp-approx-v1",residual_strength:strength,
  source_sha256:f.source_sha256.iter().map(|b|format!("{b:02x}")).collect::<Vec<_>>().join(""),
  direct:direct_metrics,projected:projected_metrics,selected,export:export_audit,losses,adobe_equivalence_validated:false}))
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn projected_export_and_audit(){
  let p=recipe_core::catalog().unwrap().recipes[0].parameters.clone();
  let source=p.generate(17).unwrap();
  let f=VerifiedFit::from_source(&source,p,17).unwrap();
  let (xml,a)=convert(&f,1.,"Inverse test",&"a".repeat(32)).unwrap();
  assert_eq!(a.direct.points,1331);assert_eq!(a.projected.points,1331);
  assert!(!a.adobe_equivalence_validated);assert!(!a.losses.is_empty());
  assert!(a.direct.rgb_rmse.is_finite()&&a.projected.delta_e_mean.is_finite());
  assert!(super::super::inspect(&xml).unwrap().rejected.is_empty());
  assert!(convert(&f,1.1,"bad",&"a".repeat(32)).is_err());
 }
}

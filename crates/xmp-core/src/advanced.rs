//! Independent display-referred approximations. Not Adobe processing.
use std::collections::BTreeMap;
use recipe_core::{rgb_to_hsl,hsl_to_rgb};
use serde::Serialize;
#[derive(Debug,Clone,Default,Serialize)]
pub struct Advanced{pub controls:BTreeMap<String,f64>}
pub const KEYS:&[(&str,f64,f64)]=&[
 ("Whites2012",-100.,100.),("Blacks2012",-100.,100.),("Vibrance",-100.,100.),
 ("SplitToningShadowHue",0.,360.),("SplitToningShadowSaturation",0.,100.),
 ("SplitToningHighlightHue",0.,360.),("SplitToningHighlightSaturation",0.,100.),
 ("SplitToningBalance",-100.,100.),
 ("ColorGradeShadowLum",-100.,100.),("ColorGradeHighlightLum",-100.,100.),
 ("ColorGradeMidtoneHue",0.,360.),("ColorGradeMidtoneSat",0.,100.),("ColorGradeMidtoneLum",-100.,100.),
 ("ColorGradeGlobalHue",0.,360.),("ColorGradeGlobalSat",0.,100.),("ColorGradeGlobalLum",-100.,100.),
 ("ColorGradeBlending",0.,100.),
 ("ParametricShadows",-100.,100.),("ParametricDarks",-100.,100.),
 ("ParametricLights",-100.,100.),("ParametricHighlights",-100.,100.),
];
fn clamp(x:f64)->f64{x.clamp(0.,1.)}
fn smooth(x:f64)->f64{let t=clamp(x);t*t*(3.-2.*t)}
fn luma(v:[f64;3])->f64{0.2126*v[0]+0.7152*v[1]+0.0722*v[2]}
impl Advanced{
 fn val(&self,k:&str,default:f64)->f64{self.controls.get(k).copied().unwrap_or(default)}
 pub fn validate(&self)->Result<(),String>{
  for (k,v) in &self.controls{let (_,lo,hi)=KEYS.iter().find(|(key,_,_)|*key==k.as_str()).ok_or("unknown advanced control")?;
   if !v.is_finite()||!(*lo..=*hi).contains(v){return Err("invalid advanced control".into());}}
  Ok(())
 }
 pub fn apply(&self,mut v:[f64;3])->[f64;3]{
  let y=luma(v);
  // Endpoint weighting plus four fixed overlapping tonal regions.
  let tone=self.val("Blacks2012",0.)*0.0015*(1.-y).powi(4)+self.val("Whites2012",0.)*0.0015*y.powi(4)
   +["ParametricShadows","ParametricDarks","ParametricLights","ParametricHighlights"].iter().enumerate().map(|(i,k)|{
    let center=[0.08,0.35,0.65,0.92][i];self.val(k,0.)*0.0012*smooth(1.-(y-center).abs()/0.35)
   }).sum::<f64>();
  if tone!=0.{v=v.map(|x|clamp(x+tone));}
  let vibrance=self.val("Vibrance",0.)/100.;
  if vibrance!=0.{
   let [h,s,l]=rgb_to_hsl(v);
   if s>1e-8{let weight=if vibrance>0.{1.-s}else{1.};v=hsl_to_rgb([h,clamp(s*(1.+vibrance*0.7*weight)),l]);}
  }
  let y=luma(v);
  let balance=self.val("SplitToningBalance",0.)/100.;
  let position=clamp(y+balance*0.20);
  let width=0.30+0.35*self.val("ColorGradeBlending",50.)/100.;
  let sw=smooth((0.5+width-position)/(2.*width));
  let hw=smooth((position-0.5+width)/(2.*width));
  let mw=smooth(1.-(position-0.5).abs()/width);
  let zones=[
   (sw,"SplitToningShadowHue","SplitToningShadowSaturation","ColorGradeShadowLum"),
   (mw,"ColorGradeMidtoneHue","ColorGradeMidtoneSat","ColorGradeMidtoneLum"),
   (hw,"SplitToningHighlightHue","SplitToningHighlightSaturation","ColorGradeHighlightLum"),
   (1.,"ColorGradeGlobalHue","ColorGradeGlobalSat","ColorGradeGlobalLum"),
  ];
  let mut delta=[0.;3];
  for (w,h,s,l) in zones{
   let sat=self.val(s,0.)/100.;let lum=self.val(l,0.)/100.;
   if sat!=0.{let tint=hsl_to_rgb([self.val(h,0.),1.,0.5]);let mean=luma(tint);for c in 0..3{delta[c]+=w*sat*0.20*(tint[c]-mean);}}
   if lum!=0.{for x in &mut delta{*x+=w*lum*0.12;}}
  }
  if delta.iter().any(|x|*x!=0.){v=std::array::from_fn(|i|clamp(v[i]+delta[i]));}v
 }
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn neutral(){assert_eq!(Advanced::default().apply([0.2,0.4,0.6]),[0.2,0.4,0.6]);}
 #[test]fn tonal_regions(){let mut a=Advanced::default();a.controls.insert("Blacks2012".into(),80.);assert!(a.apply([0.1;3])[0]>0.1);assert!(a.apply([0.1;3])[0]-0.1>a.apply([0.9;3])[0]-0.9);}
 #[test]fn vibrance_and_grade(){let mut a=Advanced::default();a.controls.insert("Vibrance".into(),70.);let v=[0.3,0.4,0.5];assert!(rgb_to_hsl(a.apply(v))[1]>rgb_to_hsl(v)[1]);assert_eq!(a.apply([0.5;3]),[0.5;3]);a.controls.insert("SplitToningShadowHue".into(),240.);a.controls.insert("SplitToningShadowSaturation".into(),80.);let v=a.apply([0.2;3]);assert!(v[2]>v[0]);}
}

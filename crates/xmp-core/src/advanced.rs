//! Independent display-referred approximations. Not Adobe processing.
use std::collections::BTreeMap;
use recipe_core::{rgb_to_hsl,hsl_to_rgb};
use serde::{Serialize,Deserialize};
#[derive(Debug,Clone,Default,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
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
 ("ParametricShadowSplit",1.,99.),("ParametricMidtoneSplit",1.,99.),("ParametricHighlightSplit",1.,99.),
 ("ColorGradeShadowHue",0.,360.),("ColorGradeShadowSat",0.,100.),
 ("ColorGradeHighlightHue",0.,360.),("ColorGradeHighlightSat",0.,100.),("ColorGradeBalance",-100.,100.),
 ("RedHue",-100.,100.),("RedSaturation",-100.,100.),("GreenHue",-100.,100.),("GreenSaturation",-100.,100.),
 ("BlueHue",-100.,100.),("BlueSaturation",-100.,100.),("ShadowTint",-100.,100.),
 ("IncrementalTemperature",-100.,100.),("IncrementalTint",-100.,100.),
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
  let [a,b,c]=self.splits();if !(a<b&&b<c){return Err("invalid parametric split ordering".into());}
  Ok(())
 }
 fn splits(&self)->[f64;3]{[self.val("ParametricShadowSplit",25.)/100.,self.val("ParametricMidtoneSplit",50.)/100.,self.val("ParametricHighlightSplit",75.)/100.]}
 fn alias(&self,modern:&str,legacy:&str,default:f64)->f64{self.controls.get(modern).copied().unwrap_or_else(||self.val(legacy,default))}
 pub fn apply(&self,mut v:[f64;3])->[f64;3]{
  // Relative display-RGB white balance in linear-light RGB. Absolute RAW Kelvin
  // and camera-space tint cannot be recovered from a developed image.
  let temp=self.val("IncrementalTemperature",0.)/100.;
  let tint=self.val("IncrementalTint",0.)/100.;
  if temp!=0.||tint!=0.{
   let gain=[2f64.powf(0.30*temp+0.12*tint),2f64.powf(-0.20*tint),2f64.powf(-0.30*temp+0.12*tint)];
   v=std::array::from_fn(|i|{let x=v[i];let l=if x<=0.04045{x/12.92}else{((x+0.055)/1.055).powf(2.4)};let z=clamp(l*gain[i]);if z<=0.0031308{12.92*z}else{clamp(1.055*z.powf(1./2.4)-0.055)}});
  }
  // Primary-hue region approximation, not a sensor calibration matrix.
  if ["RedHue","RedSaturation","GreenHue","GreenSaturation","BlueHue","BlueSaturation"].iter().any(|k|self.val(k,0.)!=0.){
   let [h,s,l]=rgb_to_hsl(v);if s>1e-8{
    let mut dh=0.;let mut ds=0.;
    for (center,hk,sk) in [(0.,"RedHue","RedSaturation"),(120.,"GreenHue","GreenSaturation"),(240.,"BlueHue","BlueSaturation")]{
     let d=((h-center+540.).rem_euclid(360.)-180.).abs();let w=smooth(1.-d/120.);
     dh+=w*self.val(hk,0.)*0.20;ds+=w*self.val(sk,0.)*0.006;
    }v=hsl_to_rgb([h+dh,clamp(s*(1.+ds)),l]);
   }
  }
  let st=self.val("ShadowTint",0.)*0.0007*(1.-luma(v)).powi(2);
  if st!=0.{v=[clamp(v[0]+st),clamp(v[1]-st),clamp(v[2]+st)];}
  let y=luma(v);
  // Endpoint weighting plus four continuous regions derived from split coordinates.
  let tone=self.val("Blacks2012",0.)*0.0015*(1.-y).powi(4)+self.val("Whites2012",0.)*0.0015*y.powi(4)
   +["ParametricShadows","ParametricDarks","ParametricLights","ParametricHighlights"].iter().enumerate().map(|(i,k)|{
    let [a,b,c]=self.splits();
    let centers=[a*0.5,(a+b)*0.5,(b+c)*0.5,(c+1.)*0.5];
    let width=if y<centers[i]{if i==0{centers[0].max(0.01)}else{centers[i]-centers[i-1]}}else if i==3{(1.-centers[3]).max(0.01)}else{centers[i+1]-centers[i]};
    let w=if i==0&&y<=centers[0]||i==3&&y>=centers[3]{1.}else{smooth(1.-(y-centers[i]).abs()/width)};
    self.val(k,0.)*0.0012*w
   }).sum::<f64>();
  if tone!=0.{v=v.map(|x|clamp(x+tone));}
  let vibrance=self.val("Vibrance",0.)/100.;
  if vibrance!=0.{
   let [h,s,l]=rgb_to_hsl(v);
   if s>1e-8{let weight=if vibrance>0.{1.-s}else{1.};v=hsl_to_rgb([h,clamp(s*(1.+vibrance*0.7*weight)),l]);}
  }
  let y=luma(v);
  let balance=self.alias("ColorGradeBalance","SplitToningBalance",0.)/100.;
  let position=clamp(y+balance*0.20);
  let width=0.30+0.35*self.val("ColorGradeBlending",50.)/100.;
  let sw=smooth((0.5+width-position)/(2.*width));
  let hw=smooth((position-0.5+width)/(2.*width));
  let mw=smooth(1.-(position-0.5).abs()/width);
  let zones=[
   (sw,self.alias("ColorGradeShadowHue","SplitToningShadowHue",0.),self.alias("ColorGradeShadowSat","SplitToningShadowSaturation",0.),"ColorGradeShadowLum"),
   (mw,self.val("ColorGradeMidtoneHue",0.),self.val("ColorGradeMidtoneSat",0.),"ColorGradeMidtoneLum"),
   (hw,self.alias("ColorGradeHighlightHue","SplitToningHighlightHue",0.),self.alias("ColorGradeHighlightSat","SplitToningHighlightSaturation",0.),"ColorGradeHighlightLum"),
   (1.,self.val("ColorGradeGlobalHue",0.),self.val("ColorGradeGlobalSat",0.),"ColorGradeGlobalLum"),
  ];
  let mut delta=[0.;3];
  for (w,h,s,l) in zones{
   let sat=s/100.;let lum=self.val(l,0.)/100.;
   if sat!=0.{let tint=hsl_to_rgb([h,1.,0.5]);let mean=luma(tint);for c in 0..3{delta[c]+=w*sat*0.20*(tint[c]-mean);}}
   if lum!=0.{for x in &mut delta{*x+=w*lum*0.12;}}
  }
  if delta.iter().any(|x|*x!=0.){v=std::array::from_fn(|i|clamp(v[i]+delta[i]));}v
 }
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn neutral(){assert_eq!(Advanced::default().apply([0.2,0.4,0.6]),[0.2,0.4,0.6]);}
 #[test]fn relative_wb_and_calibration(){
 let mut a=Advanced::default();a.controls.insert("IncrementalTemperature".into(),70.);let v=a.apply([0.4;3]);assert!(v[0]>v[2]);
 a.controls.clear();a.controls.insert("RedHue".into(),80.);assert_ne!(a.apply([0.7,0.2,0.2]),[0.7,0.2,0.2]);assert_eq!(a.apply([0.4;3]),[0.4;3]);
 }
 #[test]fn split_positions(){
 let mut a=Advanced::default();a.controls.insert("ParametricDarks".into(),80.);let p=a.apply([0.35;3]);a.controls.insert("ParametricShadowSplit".into(),10.);assert_ne!(a.apply([0.35;3]),p);
 a.controls.insert("ParametricMidtoneSplit".into(),5.);assert!(a.validate().is_err());
 }
 #[test]fn tonal_regions(){let mut a=Advanced::default();a.controls.insert("Blacks2012".into(),80.);assert!(a.apply([0.1;3])[0]>0.1);assert!(a.apply([0.1;3])[0]-0.1>a.apply([0.9;3])[0]-0.9);}
 #[test]fn vibrance_and_grade(){let mut a=Advanced::default();a.controls.insert("Vibrance".into(),70.);let v=[0.3,0.4,0.5];assert!(rgb_to_hsl(a.apply(v))[1]>rgb_to_hsl(v)[1]);assert_eq!(a.apply([0.5;3]),[0.5;3]);a.controls.insert("SplitToningShadowHue".into(),240.);a.controls.insert("SplitToningShadowSaturation".into(),80.);let v=a.apply([0.2;3]);assert!(v[2]>v[0]);}
}

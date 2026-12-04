//! Display-RGB monochrome approximation, not camera/Adobe channel mixing.
use serde::{Serialize,Deserialize};
use std::collections::BTreeMap;
pub const COLORS:&[(&str,f64)]=&[("GrayMixerRed",0.),("GrayMixerOrange",30.),("GrayMixerYellow",60.),("GrayMixerGreen",120.),("GrayMixerAqua",180.),("GrayMixerBlue",240.),("GrayMixerPurple",285.),("GrayMixerMagenta",330.)];
#[derive(Clone,Debug,Default,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mixer{pub controls:BTreeMap<String,f64>}
impl Mixer{
 pub fn validate(&self)->Result<(),String>{for(k,v)in &self.controls{if !COLORS.iter().any(|(key,_)|*key==k.as_str())||!v.is_finite()||!(-100. ..=100.).contains(v){return Err("invalid gray mixer".into());}}Ok(())}
 pub fn apply(&self,input:[f64;3],rendered:[f64;3])->[f64;3]{
  let [h,s,_]=recipe_core::rgb_to_hsl(input);
  let mut delta=0.;let mut weight=0.;
  for &(key,center) in COLORS{
   let d=((h-center+540.).rem_euclid(360.)-180.).abs();let t=(1.-d/60.).clamp(0.,1.);let w=t*t*(3.-2.*t);
   weight+=w;delta+=w*self.controls.get(key).copied().unwrap_or(0.)/100.;
  }
  let y=0.2126*rendered[0]+0.7152*rendered[1]+0.0722*rendered[2];
  let y=(y+if weight>0.{0.25*s*delta/weight}else{0.}).clamp(0.,1.);[y;3]
 }
}

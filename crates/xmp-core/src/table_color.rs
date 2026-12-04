//! Display-referred approximation of an embedded RGBTable, not Adobe RAW rendering.
//! D50 PCS matrices and dark-toe parameters follow the DNG SDK dng_color_space.cpp.
use lut_core::Lut;
use super::rgb_table::TableMetadata;
type M=[[f64;3];3];
const PCS:[f64;3]=[0.9642,1.,0.8249];
const MATRICES:[M;5]=[
 [[0.4361,0.3851,0.1431],[0.2225,0.7169,0.0606],[0.0139,0.0971,0.7141]],
 [[0.6097,0.2053,0.1492],[0.3111,0.6257,0.0632],[0.0195,0.0609,0.7446]],
 [[0.7977,0.1352,0.0313],[0.2880,0.7119,0.0001],[0.,0.,0.8249]],
 [[0.5151,0.2920,0.1571],[0.2412,0.6922,0.0666],[-0.0010,0.0419,0.7843]],
 [[0.6735,0.1657,0.1251],[0.2791,0.6753,0.0456],[-0.0019,0.0300,0.7971]]
];
fn matrix(i:u32)->Result<M,String>{
 let mut m=*MATRICES.get(i as usize).ok_or("unsupported primaries")?;
 for j in 0..3{let s=PCS[j]/m[j].iter().sum::<f64>();for k in 0..3{m[j][k]*=s;}}
 Ok(m)
}
fn mul(m:M,v:[f64;3])->[f64;3]{m.map(|row|row.iter().zip(v).map(|(a,b)|a*b).sum())}
fn inv(m:M)->M{
 let [a,b,c]=m;let cross=|a:[f64;3],b:[f64;3]|[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
 let v=[cross(b,c),cross(c,a),cross(a,b)];let det=a.iter().zip(v[0]).map(|(a,b)|a*b).sum::<f64>();
 std::array::from_fn(|i|std::array::from_fn(|j|v[j][i]/det))
}
fn toe(x:f64,x1:f64,y1:f64,s1:f64)->f64{
 let t=x/x1;
 (t*t*t-2.*t*t+t)*x1*32.+(-2.*t*t*t+3.*t*t)*y1+(t*t*t-t*t)*x1*s1
}
fn curve(x:f64,g:u32)->f64{
 match g{
  0=>x,
  1=>if x<=0.0031308{12.92*x}else{1.055*x.powf(1./2.4)-0.055},
  2=>if x<=8.2118790552e-4{toe(x,8.2118790552e-4,0.019310851,13.064306598)}else{x.powf(1./1.8)},
  3=>if x<=0.0034800731{toe(x,0.0034800731,0.0763027458,9.9661890075)}else{x.powf(1./2.2)},
  // Continuous Rec.709/2020-style approximation (not a bit-exact SDK claim).
  4=>if x<=0.018053968510807{4.5*x}else{1.09929682680944*x.powf(0.45)-0.09929682680944},
  _=>unreachable!()
 }
}
fn inverse_curve(y:f64,g:u32)->f64{
 if g==0{return y;}
 if g==1{return if y<=0.0031308*12.92{y/12.92}else{((y+0.055)/1.055).powf(2.4)};}
 if y==0.||y==1.{return y;}
 // Bounded numerical inversion includes the SDK-style dark toe.
 let(mut lo,mut hi)=(0.,1.);
 for _ in 0..48{let m=(lo+hi)*0.5;if curve(m,g)<y{lo=m}else{hi=m}}
 (lo+hi)*0.5
}
pub fn encode_gamma(x:f64,g:u32)->Result<f64,String>{
 if g>4||!x.is_finite()||!(0. ..=1.).contains(&x){return Err("invalid gamma input".into());}Ok(curve(x,g).clamp(0.,1.))
}
pub fn decode_gamma(x:f64,g:u32)->Result<f64,String>{
 if g>4||!x.is_finite()||!(0. ..=1.).contains(&x){return Err("invalid gamma input".into());}Ok(inverse_curve(x,g))
}
#[derive(Debug,Default,Clone,serde::Serialize)]
pub struct GamutAudit{pub points:usize,pub input_clipped:usize,pub output_clipped:usize,pub max_input_excursion:f64,pub max_output_excursion:f64}
fn clip(v:[f64;3],count:&mut usize,max:&mut f64)->[f64;3]{
 let e=v.iter().map(|x|(-x).max(x-1.).max(0.)).fold(0.,f64::max);
 if e>1e-7{*count+=1;}*max=(*max).max(e);v.map(|x|x.clamp(0.,1.))
}
pub struct DisplayTransform<'a>{lut:&'a Lut,meta:&'a TableMetadata,to_native:M,to_srgb:M,srgb:M,native:M}
impl<'a> DisplayTransform<'a>{
 pub fn new(lut:&'a Lut,meta:&'a TableMetadata)->Result<Self,String>{
  if meta.dimensions!=3||meta.divisions!=lut.size()||meta.gamma>4||meta.gamut!=0||meta.flags.unwrap_or(0)!=0||
   lut.domain()!=([0.;3],[1.;3])||lut.samples().iter().flatten().any(|x|!(0. ..=1.).contains(x)){
   return Err("unsupported native table semantics".into());
  }
  let srgb=matrix(0)?;let native=matrix(meta.primaries)?;
  Ok(Self{lut,meta,to_native:inv(native),to_srgb:inv(srgb),srgb,native})
 }
 pub fn sample(&self,x:[f64;3],audit:&mut GamutAudit)->Result<[f64;3],String>{
  if x.iter().any(|x|!x.is_finite()||!(0. ..=1.).contains(x)){return Err("invalid display sRGB input".into());}
  audit.points+=1;
  let v=mul(self.to_native,mul(self.srgb,x.map(|x|inverse_curve(x,1))));
  let v=clip(v,&mut audit.input_clipped,&mut audit.max_input_excursion).map(|x|curve(x,self.meta.gamma).clamp(0.,1.));
  let q=self.lut.sample_tetrahedral(v.map(|x|x as f32))?.map(|x|inverse_curve((x as f64).clamp(0.,1.),self.meta.gamma));
  let q=mul(self.to_srgb,mul(self.native,q));
  Ok(clip(q,&mut audit.output_clipped,&mut audit.max_output_excursion).map(|x|curve(x,1).clamp(0.,1.)))
 }
}
/// Resample the native table on display-sRGB inputs, applying both input and output conversions.
pub fn bake_srgb(lut:&Lut,meta:&TableMetadata,n:usize)->Result<(Lut,GamutAudit),String>{
 if ![17,33,65].contains(&n){return Err("unsupported sRGB bake resolution".into());}
 let t=DisplayTransform::new(lut,meta)?;let mut audit=GamutAudit::default();let mut data=Vec::with_capacity(n.pow(3));
 for b in 0..n{for g in 0..n{for r in 0..n{
  data.push(t.sample([r,g,b].map(|v|v as f64/(n-1)as f64),&mut audit)?.map(|v|v as f32));
 }}}
 Ok((Lut::new(n,[0.;3],[1.;3],data)?,audit))
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn gamma_all_five_roundtrip(){
  for g in 0..5{for i in 0..=4096{let x=i as f64/4096.;let y=encode_gamma(x,g).unwrap();assert!((decode_gamma(y,g).unwrap()-x).abs()<1e-7);}}
  assert!(encode_gamma(1.1,1).is_err());assert!(decode_gamma(f64::NAN,1).is_err());
 }
 #[test]fn all_spaces_identity_and_gamut(){
  let n=2;let l=Lut::new(n,[0.;3],[1.;3],(0..8).map(|i|[(i%2)as f32,((i/2)%2)as f32,(i/4)as f32]).collect()).unwrap();
  for p in 0..5{for g in 0..5{
   let mut m=TableMetadata{dimensions:3,divisions:2,primaries:p,gamma:g,gamut:0,min_amount:0.,max_amount:2.,flags:None,table_md5:"test".into()};
   let t=DisplayTransform::new(&l,&m).unwrap();let mut audit=GamutAudit::default();
   for x in [[0.;3],[1.;3],[0.1,0.3,0.8],[0.4;3]]{let y=t.sample(x,&mut audit).unwrap();assert!((0..3).all(|i|(x[i]-y[i]).abs()<2e-5),"{p}/{g}: {x:?} -> {y:?}");}
   m.gamut=1;assert!(DisplayTransform::new(&l,&m).is_err());
  }}
 }
}

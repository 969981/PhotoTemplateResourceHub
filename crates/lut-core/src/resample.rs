//! Domain-preserving resampling and finite, sampled numeric error.
use super::Lut;
#[derive(Clone,Copy,Debug)]
pub enum Method{Trilinear,Tetrahedral}
impl Method{
 pub fn sample(self,l:&Lut,p:[f32;3])->Result<[f32;3],String>{match self{Self::Trilinear=>l.sample(p),Self::Tetrahedral=>l.sample_tetrahedral(p)}}
}
fn point(i:usize,n:usize,min:[f32;3],max:[f32;3])->[f32;3]{
 let q=[i%n,(i/n)%n,i/(n*n)];
 std::array::from_fn(|k|if q[k]==0{min[k]}else if q[k]==n-1{max[k]}else{(min[k] as f64+(max[k] as f64-min[k] as f64)*q[k]as f64/(n-1)as f64)as f32})
}
pub fn resample(l:&Lut,n:usize,method:Method)->Result<Lut,String>{
 if !(2..=65).contains(&n){return Err("resampling grid outside 2..65".into());}
 if n==l.size(){return Ok(l.clone());}
 let(min,max)=l.domain();
 let data=(0..n.pow(3)).map(|i|method.sample(l,point(i,n,min,max))).collect::<Result<Vec<_>,_>>()?;
 Lut::new(n,min,max,data)
}
#[derive(Debug)]
pub struct Error{pub channels:usize,pub max_abs:f64,pub rmse:f64}
/// Uniform grid plus offset cell centers; not a bound on unseen colors.
pub fn compare(a:&Lut,b:&Lut,method:Method)->Result<Error,String>{
 if a.domain()!=b.domain(){return Err("comparison domain mismatch".into());}
 let(min,max)=a.domain();let mut max_abs=0f64;let mut sum=0.;let mut channels=0;
 for i in 0..17usize.pow(3)+16usize.pow(3){
  let p=if i<17usize.pow(3){point(i,17,min,max)}else{let j=i-17usize.pow(3);let q=[j%16,(j/16)%16,j/256];std::array::from_fn(|k|(min[k]as f64+(max[k]as f64-min[k]as f64)*(q[k]as f64+0.5)/16.)as f32)};
  let x=method.sample(a,p)?;let y=method.sample(b,p)?;
  for k in 0..3{let d=(x[k]as f64-y[k]as f64).abs();if !d.is_finite(){return Err("nonfinite comparison".into());}max_abs=max_abs.max(d);sum+=d*d;channels+=1;}
 }
 Ok(Error{channels,max_abs,rmse:(sum/channels as f64).sqrt()})
}
/// Shortest round-trippable f32 decimals; preserve nonstandard CUBE domain.
pub fn cube(l:&Lut)->Result<Vec<u8>,String>{
 use std::fmt::Write;
 let (a,b)=l.domain();let mut s=format!("LUT_3D_SIZE {}\nDOMAIN_MIN {} {} {}\nDOMAIN_MAX {} {} {}\n",l.size(),a[0],a[1],a[2],b[0],b[1],b[2]);
 for [r,g,b] in l.samples(){writeln!(s,"{r} {g} {b}").map_err(|e|e.to_string())?;}Ok(s.into_bytes())
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn preserve_domain_and_exact_serialization(){
  let l=Lut::new(2,[-1.,0.,2.],[2.,1.,3.],(0..8).map(|i|[i as f32/7.,0.12345678,-0.3]).collect()).unwrap();
  let b=resample(&l,17,Method::Trilinear).unwrap();assert_eq!(l.domain(),b.domain());assert!(compare(&l,&b,Method::Trilinear).unwrap().max_abs<1e-6);
  assert_eq!(Lut::parse_cube(std::str::from_utf8(&cube(&l).unwrap()).unwrap()).unwrap(),l);
  assert_eq!(resample(&l,2,Method::Tetrahedral).unwrap(),l);
  assert!(resample(&l,66,Method::Trilinear).is_err());
 }
}

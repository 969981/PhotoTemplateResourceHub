use recipe_core::{catalog,inverse_fit::{fit_v2,persistence::VerifiedFit,perceptual::srgb_delta_e}};
use xmp_core::rgb_table::{profile,extract};
use lut_core::Lut;
use serde_json::json;
fn main()->Result<(),Box<dyn std::error::Error>>{
 let mut rows=Vec::new();let recipes=catalog()?.recipes;assert_eq!(recipes.len(),100);
 for (i,r) in recipes.into_iter().enumerate(){
  let source=r.parameters.generate(33)?;let f=fit_v2(&source,33)?;
  let fit=VerifiedFit::from_source(&source,f.parameters,33)?;
  let n=32usize;let mut data=Vec::with_capacity(n.pow(3));
  for b in 0..n{for g in 0..n{for r in 0..n{
   let x=[r,g,b].map(|v|v as f64/(n-1)as f64);data.push(fit.editable.apply(x,1.)?.map(|v|v as f32));
  }}}
  let baked=Lut::new(n,[0.;3],[1.;3],data)?;
  let xml=profile(&baked,&r.name_zh,&format!("{:032x}",i+1))?;
  let decoded=extract(&xml)?;
  let quant=baked.samples().iter().flatten().zip(decoded.samples().iter().flatten()).map(|(a,b)|(a-b).abs()).fold(0f32,f32::max);
  assert!(quant<=0.5/65535.+1e-7);
  let mut de=Vec::new();let mut sum=0.;
  for b in 0..11{for g in 0..11{for r in 0..11{
   let x=[r,g,b].map(|v|(v as f64+0.37)/11.);
   let a=fit.editable.apply(x,1.)?;
   let q=decoded.sample_tetrahedral(x.map(|v|v as f32))?.map(|v|v as f64);
   de.push(srgb_delta_e(a,q)?);sum+=(0..3).map(|k|(a[k]-q[k]).powi(2)).sum::<f64>();
  }}}
  de.sort_by(f64::total_cmp);let count=de.len();let mean=de.iter().sum::<f64>()/count as f64;
  let rmse=(sum/(3*count)as f64).sqrt();
  eprintln!("{} profile_rmse={:.8} profile_de={:.8} quant_max={:.8} bytes={}",r.id,rmse,mean,quant,xml.len());
  rows.push(json!({"id":r.id,"grid":n,"xml_bytes":xml.len(),"max_node_quantization":quant,"points":count,"rmse":rmse,"delta_e_mean":mean,"delta_e_p95":de[(0.95*count as f64).ceil()as usize-1],"delta_e_max":de[count-1]}));
 }
 let out=std::env::args().nth(1).ok_or("usage: rgb_table_benchmark OUTPUT.json")?;
 std::fs::write(out,serde_json::to_string_pretty(&json!({"recipes":rows.len(),"adobe_import_validated":false,"target":"edited PTRFIT transform","interpolation":"tetrahedral","results":rows}))?)?;Ok(())
}

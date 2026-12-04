use recipe_core::{catalog,inverse_fit::{fit_v2,persistence::VerifiedFit}};
use xmp_core::inverse_export::convert;
use serde_json::json;
fn main()->Result<(),Box<dyn std::error::Error>>{
 let mut rows=Vec::new();let mut improved=0;let mut selected_projected=0;
 let mut sums=[0.;4];
 let recipes=catalog()?.recipes;assert_eq!(recipes.len(),100);
 for (i,r) in recipes.into_iter().enumerate(){
  let source=r.parameters.generate(33)?;let fit=fit_v2(&source,33)?;
  let f=VerifiedFit::from_source(&source,fit.parameters,33)?;
  let (xml,a)=convert(&f,1.,&r.name_zh,&format!("{:032x}",i+1))?;
  assert!(xmp_core::inspect(&xml)?.rejected.is_empty());assert!(!a.adobe_equivalence_validated);
  let selected=if a.selected=="projected"{selected_projected+=1;&a.projected}else{&a.direct};
  if selected.rgb_rmse<a.direct.rgb_rmse{improved+=1;}
  sums[0]+=a.direct.rgb_rmse;sums[1]+=selected.rgb_rmse;sums[2]+=a.direct.delta_e_mean;sums[3]+=selected.delta_e_mean;
  eprintln!("{} direct_rmse={:.8} selected_rmse={:.8} direct_de={:.8} selected_de={:.8} selected={}",r.id,a.direct.rgb_rmse,selected.rgb_rmse,a.direct.delta_e_mean,selected.delta_e_mean,a.selected);
  rows.push(json!({"id":r.id,"audit":a}));
 }
 let report=json!({"recipes":rows.len(),"projected_selected":selected_projected,"holdout_rgb_improved":improved,
  "means":sums.map(|v|v/rows.len()as f64),"results":rows});
 let out=std::env::args().nth(1).ok_or("usage: inverse_xmp_benchmark OUTPUT.json")?;
 std::fs::write(out,serde_json::to_string_pretty(&report)?)?;Ok(())
}

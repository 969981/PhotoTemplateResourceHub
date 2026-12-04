//! A reproducible approximate display-RGB distance, not Nikon visual equivalence.
use crate::{Result,nikon_preview};
use serde_json::Value;
pub const VERSION:&str="nikon-rgb-probes-v1";
// 5x5x5 uniform RGB probes plus 17 grayscale probes. Compare like-for-like.
pub const DIM:usize=426;
pub fn vector(name:&str,bytes:&[u8])->Result<Vec<f32>>{
 let(cube,_)=nikon_preview::prepare_size(name,bytes,17)?;
 let lut=crate::catalog::parse_local(&cube,name,"cube")?.lut;
 let mut result=Vec::with_capacity(DIM);
 for b in 0..5{for g in 0..5{for r in 0..5{
  result.extend(lut.sample_tetrahedral([r as f32/4.,g as f32/4.,b as f32/4.])?);
 }}}
 for i in 0..17{result.extend(lut.sample_tetrahedral([i as f32/16.;3])?);}
 Ok(result)
}
pub fn valid(v:&[f32])->bool{v.len()==DIM&&v.iter().all(|x|x.is_finite()&&(0. ..=1.).contains(x))}
pub fn distance(a:&[f32],b:&[f32])->Result<f64>{
 if !valid(a)||!valid(b){return Err("invalid feature vector".into());}
 Ok((a.iter().zip(b).map(|(a,b)|(f64::from(*a)-f64::from(*b)).powi(2)).sum::<f64>()/DIM as f64).sqrt())
}
pub fn thumbnail(name:&str,bytes:&[u8])->Result<(String,Value)>{
 // Fixed synthetic 144x96 RGB swatch card, not a user photo.
 let swatches=[[220,70,55],[230,160,85],[232,215,75],[85,175,100],[70,180,190],[65,105,220],[155,85,190],[205,85,155],[238,202,175],[160,108,78],[60,90,115],[180,200,215]];
 let img=image::RgbaImage::from_fn(144,96,|x,y|{
  let v=if y<64{swatches[(y/32*6+x/24)as usize]}else{let t=(x*255/143)as u8;[t,t,t]};
  image::Rgba([v[0],v[1],v[2],255])
 });
 let im=image::DynamicImage::ImageRgba8(img);
 let s=crate::Session{full:im.clone(),preview:im,icc:vec![],name:"synthetic-rgb-card".into(),source:"synthetic sRGB".into(),identity:"nikon-swatch-v1".into()};
 let r=nikon_preview::render(&s,name,bytes,1.)?;
 Ok((r["image"]["url"].as_str().ok_or("missing thumbnail")?.to_string(),r["report"].clone()))
}

#[derive(Clone,Debug)]
pub struct StyleEntry{pub id:String,pub name:String,pub mode:String,pub category:String,pub vector:Vec<f32>}
/// Stable complete-link greedy grouping in SHA order. All group members
/// satisfy the threshold pairwise; cross-mode distances remain null.
pub fn analyze(mut entries:Vec<StyleEntry>,threshold:f64)->Result<Value>{
 use serde_json::json;
 use std::collections::BTreeMap;
 if !threshold.is_finite()||!(0.0..=0.20).contains(&threshold)||entries.len()>500{return Err("阈值须在0–0.20之间，最多500项".into());}
 entries.sort_by(|a,b|a.id.cmp(&b.id));
 if entries.windows(2).any(|p|p[0].id==p[1].id)||entries.iter().any(|v|!valid(&v.vector)){return Err("invalid analysis entries".into());}
 let n=entries.len();let mut matrix=vec![vec![None::<f64>;n];n];let mut comparable=0usize;let mut zero=0usize;let mut near=0usize;
 for i in 0..n{matrix[i][i]=Some(0.);for j in i+1..n{
  if entries[i].mode!=entries[j].mode{continue}
  let d=distance(&entries[i].vector,&entries[j].vector)?;
  matrix[i][j]=Some(d);matrix[j][i]=Some(d);comparable+=1;
  if d==0.{zero+=1;}if d<=threshold{near+=1;}
 }}
 let mut groups:Vec<Vec<usize>>=Vec::new();
 for i in 0..n{
  let best=groups.iter().enumerate().filter_map(|(g,members)|{
   let mut max=0.0f64;
   for &j in members{let d=matrix[i][j]?;if d>threshold{return None}max=max.max(d);}
   Some((g,max))
  }).min_by(|a,b|a.1.total_cmp(&b.1).then_with(||a.0.cmp(&b.0)));
  if let Some((g,_))=best{groups[g].push(i)}else{groups.push(vec![i]);}
 }
 let clusters:Vec<Value>=groups.iter().enumerate().map(|(g,members)|{
  let center=*members.iter().min_by(|&&a,&&b|{
   let mean=|i:usize|members.iter().map(|&j|matrix[i][j].unwrap()).sum::<f64>();
   mean(a).total_cmp(&mean(b)).then_with(||a.cmp(&b))
  }).unwrap();
  let mut diameter=0.0f64;
  for &i in members{for &j in members{diameter=diameter.max(matrix[i][j].unwrap());}}
  json!({"group":g+1,"mode":entries[center].mode,"medoid":entries[center].id,"medoid_name":entries[center].name,"diameter":diameter,"members":members.iter().map(|&i|entries[i].id.clone()).collect::<Vec<_>>()})
 }).collect();
 // User-provided categories only. Require at least two agreeing labeled
 // neighbors among the nearest five within threshold; ambiguous ties abstain.
 let mut suggestions=Vec::new();
 for i in 0..n{
  if !entries[i].category.trim().is_empty(){continue}
  let mut neighbors:Vec<(f64,usize)>=(0..n).filter(|&j|j!=i&&!entries[j].category.trim().is_empty()).filter_map(|j|matrix[i][j].filter(|&d|d<=threshold).map(|d|(d,j))).collect();
  neighbors.sort_by(|a,b|a.0.total_cmp(&b.0).then_with(||a.1.cmp(&b.1)));neighbors.truncate(5);
  let mut counts=BTreeMap::<String,usize>::new();
  for &(_,j) in &neighbors{*counts.entry(entries[j].category.clone()).or_default()+=1;}
  let mut ranked:Vec<_>=counts.into_iter().collect();ranked.sort_by(|a,b|b.1.cmp(&a.1).then_with(||a.0.cmp(&b.0)));
  if let Some((category,count))=ranked.first(){
   if *count>=2&&*count*2>neighbors.len()&&ranked.get(1).is_none_or(|r|r.1<*count){
    suggestions.push(json!({"sha256":entries[i].id,"name":entries[i].name,"suggested_category":category,"agreeing_neighbors":count,"labeled_neighbors":neighbors.len(),"evidence":neighbors.iter().map(|(d,j)|json!({"sha256":entries[*j].id,"category":entries[*j].category,"distance":d})).collect::<Vec<_>>()}));
   }
  }
 }
 Ok(json!({"algorithm":VERSION,"grouping":"deterministic-greedy-complete-link-v1","threshold":threshold,"dimension":DIM,"count":n,"comparable_pairs":comparable,"cross_mode_pairs":n.saturating_mul(n.saturating_sub(1))/2-comparable,"zero_distance_pairs":zero,"near_pairs":near,"entries":entries.iter().map(|e|json!({"sha256":e.id,"name":e.name,"mode":e.mode,"category":e.category})).collect::<Vec<_>>(),"matrix":matrix,"clusters":clusters,"suggestions":suggestions,"warning":"approximate RGB response only; zero distance is not binary equality; categories are suggestions, never auto-written"}))
}

#[cfg(test)]mod tests{
 use super::*;
 #[test]fn grouping_and_labels(){
 fn e(id:&str,mode:&str,category:&str,v:f32)->StyleEntry{StyleEntry{id:id.into(),name:id.into(),mode:mode.into(),category:category.into(),vector:vec![v;DIM]}}
 let a=vec![e("a","flex","日系写真",0.),e("b","flex","日系写真",0.01),e("c","flex","",0.02),e("d","flex","",0.04),e("e","classic","",0.01)];
 let r=analyze(a.clone(),0.03).unwrap();assert_eq!(r["comparable_pairs"],6);assert_eq!(r["cross_mode_pairs"],4);assert!(r["matrix"][0][4].is_null());assert_eq!(r["matrix"][0][0],0.);
 for c in r["clusters"].as_array().unwrap(){assert!(c["diameter"].as_f64().unwrap()<=0.03)}
 assert_eq!(r["suggestions"][0]["sha256"],"c");assert_eq!(r["suggestions"][0]["suggested_category"],"日系写真");
 let mut reversed=a;reversed.reverse();assert_eq!(analyze(reversed,0.03).unwrap(),r);
 assert!(analyze(vec![],f64::NAN).is_err());
 }
 #[test]fn metric(){let a=vec![0.;DIM];let b=vec![1.;DIM];assert_eq!(distance(&a,&a).unwrap(),0.);assert_eq!(distance(&a,&b).unwrap(),1.);assert_eq!(distance(&a,&b),distance(&b,&a));assert!(distance(&a,&[0.]).is_err());}
}

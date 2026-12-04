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

pub const VERSION_V2:&str="nikon-full-rgb-spatial-probes-v2";
pub const SPATIAL_DIM:usize=48;
pub const DIM_V2:usize=DIM+SPATIAL_DIM;
pub fn dimension(version:&str)->Result<usize>{
 match version{VERSION=>Ok(DIM),VERSION_V2=>Ok(DIM_V2),_=>Err("unknown Nikon feature version".into())}
}
pub fn valid_version(v:&[f32],version:&str)->bool{
 dimension(version).is_ok_and(|n|v.len()==n)&&v.iter().all(|x|x.is_finite()&&(0. ..=1.).contains(x))
}
/// Fixed neutral, opaque spatial target. Three horizontal bands have
/// different stripe periods. Probe actual pixel changes on both sides of
/// boundaries, independent of global color, not the raw slider numbers.
pub(crate) fn spatial_response(bytes:&[u8])->Result<Vec<f32>>{
 use image::{DynamicImage,ImageBuffer,Rgb};
 let(p,_)=nikon_preview::spatial_parameters(bytes)?;
 let src=ImageBuffer::from_fn(512,384,|x,y|{
  let band=y/128;let period=[2,8,32][band as usize];
  let value=if (x/period)%2==0{22000u16}else{42000u16};
  Rgb([value;3])
 });
 let out=image_core::spatial::apply(DynamicImage::ImageRgb16(src.clone()),p,1.)?.into_rgb16();
 let mut result=Vec::with_capacity(SPATIAL_DIM);
 for (band,period) in [2u32,8,32].into_iter().enumerate(){
  let y=64+128*band as u32;let edge=256;
  for k in 0..16{
   let offset=(k*period/8)as i32-period as i32;
   let x=(edge+offset)as u32;
   let d=(f32::from(out.get_pixel(x,y)[0])-f32::from(src.get_pixel(x,y)[0]))/65535.;
   result.push((0.5+d*0.5).clamp(0.,1.));
  }
 }
 Ok(result)
}
pub fn vector_version(name:&str,bytes:&[u8],version:&str)->Result<Vec<f32>>{
 if version==VERSION{return vector(name,bytes)}
 dimension(version)?;
 let(cube,_)=nikon_preview::prepare_mode(name,bytes,17,"direct_full")?;
 let lut=crate::catalog::parse_local(&cube,name,"cube")?.lut;
 let mut result=Vec::with_capacity(DIM_V2);
 for b in 0..5{for g in 0..5{for r in 0..5{result.extend(lut.sample_tetrahedral([r as f32/4.,g as f32/4.,b as f32/4.])?);}}}
 for i in 0..17{result.extend(lut.sample_tetrahedral([i as f32/16.;3])?);}
 result.extend(spatial_response(bytes)?);
 if !valid_version(&result,version){return Err("invalid V2 vector".into());}
 Ok(result)
}
pub fn distance_version(a:&[f32],b:&[f32],version:&str)->Result<f64>{
 if version==VERSION{return distance(a,b)}
 if !valid_version(a,version)||!valid_version(b,version){return Err("invalid versioned feature vector".into());}
 let mean=|x:&[f32],y:&[f32]|x.iter().zip(y).map(|(a,b)|(f64::from(*a)-f64::from(*b)).powi(2)).sum::<f64>()/x.len() as f64;
 Ok((0.8*mean(&a[..DIM],&b[..DIM])+0.2*mean(&a[DIM..],&b[DIM..])).sqrt())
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
pub fn analyze(entries:Vec<StyleEntry>,threshold:f64)->Result<Value>{analyze_version(entries,threshold,VERSION)}
pub fn analyze_version(mut entries:Vec<StyleEntry>,threshold:f64,version:&str)->Result<Value>{
 let dim=dimension(version)?;
 use serde_json::json;
 use std::collections::BTreeMap;
 if !threshold.is_finite()||!(0.0..=0.20).contains(&threshold)||entries.len()>500{return Err("阈值须在0–0.20之间，最多500项".into());}
 entries.sort_by(|a,b|a.id.cmp(&b.id));
 if entries.windows(2).any(|p|p[0].id==p[1].id)||entries.iter().any(|v|!valid_version(&v.vector,version)){return Err("invalid analysis entries".into());}
 let n=entries.len();let mut matrix=vec![vec![None::<f64>;n];n];let mut comparable=0usize;let mut zero=0usize;let mut near=0usize;
 for i in 0..n{matrix[i][i]=Some(0.);for j in i+1..n{
  if entries[i].mode!=entries[j].mode{continue}
  let d=distance_version(&entries[i].vector,&entries[j].vector,version)?;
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
 Ok(json!({"algorithm":version,"grouping":"deterministic-greedy-complete-link-v1","threshold":threshold,"dimension":dim,"feature_blocks":if version==VERSION_V2{json!({"rgb":DIM,"spatial":SPATIAL_DIM,"rgb_weight":0.8,"spatial_weight":0.2})}else{json!({"rgb":DIM,"rgb_weight":1.0})},"count":n,"comparable_pairs":comparable,"cross_mode_pairs":n.saturating_mul(n.saturating_sub(1))/2-comparable,"zero_distance_pairs":zero,"near_pairs":near,"entries":entries.iter().map(|e|json!({"sha256":e.id,"name":e.name,"mode":e.mode,"category":e.category})).collect::<Vec<_>>(),"matrix":matrix,"clusters":clusters,"suggestions":suggestions,"warning":"experimental rendering response; V2 weights and thresholds are heuristic; zero distance is not binary equality; categories are suggestions, never auto-written"}))
}


/// Audit collisions in the 426-dimensional probe fingerprint without assuming
/// a collision means identical appearance. Preserve the original record order.

/// Compare two complete versioned analyses of the identical library snapshot.
/// Group IDs are local to an analysis; compare membership, never group numbers.
pub fn migration(old:&Value,new:&Value)->Result<Value>{
 use serde_json::json;
 use std::collections::{BTreeMap,BTreeSet};
 if old["algorithm"]!=VERSION||new["algorithm"]!=VERSION_V2||old["threshold"]!=new["threshold"]||old["entries"]!=new["entries"]{return Err("incompatible analysis snapshots".into());}
 let entries=old["entries"].as_array().ok_or("missing entries")?;
 let n=entries.len();
 if n>500{return Err("too many entries".into());}
 let threshold=old["threshold"].as_f64().filter(|x|(0. ..=0.20).contains(x)).ok_or("invalid threshold")?;
 let ids:Vec<&str>=entries.iter().map(|e|e["sha256"].as_str().ok_or("missing identity")).collect::<std::result::Result<_,_>>()?;
 if ids.iter().copied().collect::<BTreeSet<_>>().len()!=n{return Err("duplicate identities".into());}
 fn groups<'a>(r:&'a Value,ids:&[&str])->Result<BTreeMap<&'a str,usize>>{
  let mut out=BTreeMap::new();
  for (g,group) in r["clusters"].as_array().ok_or("missing clusters")?.iter().enumerate(){
   for id in group["members"].as_array().ok_or("missing members")?{
    let id=id.as_str().ok_or("invalid identity")?;
    if !ids.contains(&id)||out.insert(id,g).is_some(){return Err("invalid partition".into());}
   }
  }
  if out.len()!=ids.len(){return Err("incomplete partition".into());}Ok(out)
 }
 let a=groups(old,&ids)?;let b=groups(new,&ids)?;
 let mut overlap=BTreeMap::<(usize,usize),usize>::new();
 let mut from=BTreeMap::<usize,BTreeSet<usize>>::new();let mut to=BTreeMap::<usize,BTreeSet<usize>>::new();
 for &id in &ids{let x=a[id];let y=b[id];*overlap.entry((x,y)).or_default()+=1;from.entry(x).or_default().insert(y);to.entry(y).or_default().insert(x);}
 let overlap_rows:Vec<_>=overlap.into_iter().map(|((x,y),count)|json!({"old_group":x+1,"new_group":y+1,"count":count})).collect();
 let unchanged_groups=from.iter().filter(|(&x,ys)|ys.len()==1&&to[ys.iter().next().unwrap()].len()==1&&to[ys.iter().next().unwrap()].contains(&x)).count();
 let split_groups=from.values().filter(|s|s.len()>1).count();let merged_groups=to.values().filter(|s|s.len()>1).count();
 let mut together=[0usize;4];let mut near=[0usize;4];let mut changed=Vec::<(f64,usize,usize,f64,f64)>::new();
 let mut abs_sum=0.;let mut signed_sum=0.;let mut count=0usize;
 let mut thresholds=vec![0.,0.005,0.01,0.02,0.03,0.05,0.075,0.10,0.15,0.20,threshold];
 thresholds.sort_by(f64::total_cmp);thresholds.dedup();
 let mut sweeps=vec![[0usize;4];thresholds.len()];
 let mut transitions=Vec::new();
 for i in 0..n{for j in i+1..n{
  let x=old["matrix"][i][j].as_f64();let y=new["matrix"][i][j].as_f64();
  let (x,y)=match(x,y){(None,None)=>continue,(Some(x),Some(y)) if (0. ..=1.).contains(&x)&&(0. ..=1.).contains(&y)=>(x,y),_=>return Err("incompatible distance matrices".into())};
  count+=1;let delta=y-x;signed_sum+=delta;abs_sum+=delta.abs();
  if delta!=0.{changed.push((delta.abs(),i,j,x,y));}
  let co=usize::from(a[ids[i]]==a[ids[j]])*2+usize::from(b[ids[i]]==b[ids[j]]);together[co]+=1;
  let near_code=usize::from(x<=threshold)*2+usize::from(y<=threshold);near[near_code]+=1;
  if co==1||co==2||near_code==1||near_code==2{transitions.push(json!({"left":entries[i],"right":entries[j],"old_distance":x,"new_distance":y,"old_same_group":co>=2,"new_same_group":co%2==1,"old_near":near_code>=2,"new_near":near_code%2==1}));}
  for (k,&t) in thresholds.iter().enumerate(){sweeps[k][usize::from(x<=t)*2+usize::from(y<=t)]+=1;}
 }}
 if old["comparable_pairs"].as_u64()!=Some(count as u64)||new["comparable_pairs"].as_u64()!=Some(count as u64){return Err("distance count mismatch".into());}
 changed.sort_by(|a,b|b.0.total_cmp(&a.0).then_with(||a.1.cmp(&b.1)).then_with(||a.2.cmp(&b.2)));
 let biggest:Vec<_>=changed.iter().take(30).map(|&(d,i,j,x,y)|json!({"left":entries[i],"right":entries[j],"old_distance":x,"new_distance":y,"absolute_delta":d})).collect();
 let counts=|v:[usize;4]|json!({"neither":v[0],"new_only":v[1],"old_only":v[2],"both":v[3]});
 let sweep:Vec<_>=thresholds.into_iter().zip(sweeps).map(|(t,v)|json!({"threshold":t,"old_near":v[2]+v[3],"new_near":v[1]+v[3],"new_only":v[1],"old_only":v[2],"both":v[3]})).collect();
 Ok(json!({"old_algorithm":VERSION,"new_algorithm":VERSION_V2,"threshold":threshold,"count":n,"comparable_pairs":count,"changed_distances":changed.len(),"mean_absolute_delta":if count>0{Some(abs_sum/count as f64)}else{None},"mean_signed_delta":if count>0{Some(signed_sum/count as f64)}else{None},"old_groups":from.len(),"new_groups":to.len(),"unchanged_membership_groups":unchanged_groups,"split_old_groups":split_groups,"merged_new_groups":merged_groups,"group_overlap":overlap_rows,"same_group_pairs":counts(together),"near_pairs":counts(near),"threshold_sweep":sweep,"largest_distance_changes":biggest,"pair_transitions":transitions,"warning":"Threshold sweep compares near pairs, not partitions at alternate thresholds; algorithm differences are not measured camera errors. No categories or source files are changed."}))
}

pub fn collision_detail(left:&[u8],right:&[u8])->Result<Value>{
 use serde_json::json;
 use nikon_core::Container;
 use std::collections::{BTreeMap,BTreeSet};
 let a=Container::parse(left)?;let b=Container::parse(right)?;
 let ai=a.recipe_json()?;let bi=b.recipe_json()?;
 let index=|c:&Container|->BTreeMap<u32,Vec<Vec<u8>>>{
  let mut m=BTreeMap::<u32,Vec<Vec<u8>>>::new();
  for r in &c.records{m.entry(r.tag).or_default().push(r.payload.clone());}m
 };
 let am=index(&a);let bm=index(&b);
 let tags:BTreeSet<u32>=am.keys().chain(bm.keys()).copied().collect();
 let mut changes=Vec::new();
 for tag in tags{let av=am.get(&tag);let bv=bm.get(&tag);if av==bv{continue}
  let lengths=|v:Option<&Vec<Vec<u8>>>|v.map(|x|x.iter().map(Vec::len).collect::<Vec<_>>()).unwrap_or_default();
  let offsets:Vec<usize>=match(av,bv){
   (Some(x),Some(y)) if x.len()==1&&y.len()==1&&x[0].len()==y[0].len()=>x[0].iter().zip(&y[0]).enumerate().filter_map(|(i,(a,b))|if a!=b{Some(i)}else{None}).collect(),
   _=>vec![]
  };
  changes.push(json!({"tag":format!("0x{tag:08x}"),"left_lengths":lengths(av),"right_lengths":lengths(bv),"changed_byte_offsets":offsets}));
 }
 let classic=ai["semantic_status"]!="flexible_color";
 if ai["semantic_status"]!=bi["semantic_status"]{return Err("cross-mode collision audit is not supported".into());}
 let to_report=|c:&Container|->Result<xmp_core::Report>{
  let xml=if classic{c.export_classic_xmp()?}else{c.export_xmp(true)?};xmp_core::inspect(&xml)
 };
 let ar=to_report(&a)?;let br=to_report(&b)?;
 let aa=serde_json::to_value(&ar.advanced).map_err(crate::err)?;
 let ba=serde_json::to_value(&br.advanced).map_err(crate::err)?;
 let mapped_render_inputs_equal=ar.parameters==br.parameters&&aa==ba;
 let lut_diff=|size:usize|->Result<Value>{
  let (ac,_)=nikon_preview::prepare_size("a",left,size)?;let (bc,_)=nikon_preview::prepare_size("b",right,size)?;
  let al=crate::catalog::parse_local(&ac,"a","cube")?.lut;let bl=crate::catalog::parse_local(&bc,"b","cube")?.lut;
  let mut squared=0.0f64;let mut max=0.0f64;let mut different=0usize;
  for (x,y) in al.samples().iter().zip(bl.samples()){let mut changed=false;for k in 0..3{let d=(f64::from(x[k])-f64::from(y[k])).abs();squared+=d*d;max=max.max(d);changed|=d!=0.;}different+=usize::from(changed);}
  Ok(json!({"size":size,"samples":size.pow(3),"different_samples":different,"rms":(squared/(size.pow(3)*3) as f64).sqrt(),"max_channel_delta":max,"cube_equal":ac==bc}))
 };
 let d17=lut_diff(17)?;let d33=lut_diff(33)?;
 let differing_sections:Vec<_>=["parameters","parameter_states","color_blender","color_grading","classic","curve","base_mode_hex"].into_iter().filter(|&k|ai.get(k)!=bi.get(k)).collect();
 let order_equal=a.records.iter().map(|r|r.tag).eq(b.records.iter().map(|r|r.tag));
 let classification=if left==right{"binary_identical"}else if d33["cube_equal"]!=true||d17["cube_equal"]!=true{"probe_sampling_collision"}else if mapped_render_inputs_equal&&!differing_sections.is_empty(){"unrepresented_semantic_difference"}else if !mapped_render_inputs_equal{"render_model_collision"}else{"metadata_or_unresolved_binary_difference"};
 Ok(json!({"classification":classification,"byte_identical":left==right,"record_order_equal":order_equal,"changed_tags":changes,"differing_semantic_sections":differing_sections,"mapped_render_inputs_equal":mapped_render_inputs_equal,"lut17":d17,"lut33":d33,"left_mapping":{"mapped":ar.mapped,"unsupported":ar.unsupported,"rejected":ar.rejected},"right_mapping":{"mapped":br.mapped,"unsupported":br.unsupported,"rejected":br.rejected},"warning":"Equality of approximate LUTs is not Nikon camera equivalence; unresolved flags and spatial operators may differ"}))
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
 #[test]fn collision_metadata_and_spatial(){
 use nikon_core::{Container,Record};
 let sample=|name:&str,sharp:u8|Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x200,payload:name.as_bytes().to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1e00,payload:vec![128,1]},Record{tag:0x600,payload:vec![sharp,1]}]}.serialize().unwrap();
 let a=sample("A",128);let b=sample("B",128);let c=sample("B",132);
 let m=collision_detail(&a,&b).unwrap();assert_eq!(m["classification"],"metadata_or_unresolved_binary_difference");assert_eq!(m["lut33"]["cube_equal"],true);
 let s=collision_detail(&b,&c).unwrap();assert_eq!(s["classification"],"unrepresented_semantic_difference");assert_eq!(s["lut17"]["cube_equal"],true);assert!(s["changed_tags"].as_array().unwrap().iter().any(|t|t["tag"]=="0x00000600"));
 }
 #[test]fn versioned_spatial_feature(){
 use nikon_core::{Container,Record};
 let sample=|clarity:u8|Container{records:vec![Record{tag:0x100,payload:b"0310".to_vec()},Record{tag:0x200,payload:b"Probe".to_vec()},Record{tag:0x300,payload:vec![0,32]},Record{tag:0x1e00,payload:vec![128,1]},Record{tag:0x700,payload:vec![clarity,4]}]}.serialize().unwrap();
 let a=sample(128);let b=sample(148);
 let x=vector_version("a",&a,VERSION_V2).unwrap();let y=vector_version("b",&b,VERSION_V2).unwrap();
 assert_eq!(x.len(),474);assert_eq!(&x[..DIM],&y[..DIM]);assert_ne!(&x[DIM..],&y[DIM..]);
 assert!(distance_version(&x,&y,VERSION_V2).unwrap()>0.);assert_eq!(distance_version(&x,&x,VERSION_V2).unwrap(),0.);
 assert!(distance_version(&x,&y,VERSION).is_err());assert!(vector_version("a",&a,"invalid").is_err());
 }
 #[test]fn migration_partitions(){
 let entry=|id:&str,v:f32,version:&str|StyleEntry{id:id.into(),name:id.into(),mode:"flex".into(),category:String::new(),vector:vec![v;dimension(version).unwrap()]};
 let old=analyze_version(vec![entry("a",0.,VERSION),entry("b",0.01,VERSION),entry("c",0.5,VERSION)],0.03,VERSION).unwrap();
 let new=analyze_version(vec![entry("a",0.,VERSION_V2),entry("b",0.5,VERSION_V2),entry("c",0.51,VERSION_V2)],0.03,VERSION_V2).unwrap();
 let r=migration(&old,&new).unwrap();assert_eq!(r["count"],3);assert_eq!(r["same_group_pairs"]["old_only"],1);assert_eq!(r["same_group_pairs"]["new_only"],1);assert_eq!(r["split_old_groups"],1);assert_eq!(r["merged_new_groups"],1);assert_eq!(r["pair_transitions"].as_array().unwrap().len(),2);
 let sweep=r["threshold_sweep"].as_array().unwrap();assert!(sweep.windows(2).all(|p|p[0]["old_near"].as_u64()<=p[1]["old_near"].as_u64()&&p[0]["new_near"].as_u64()<=p[1]["new_near"].as_u64()));
 assert!(migration(&new,&old).is_err());
 }
 #[test]fn metric(){let a=vec![0.;DIM];let b=vec![1.;DIM];assert_eq!(distance(&a,&a).unwrap(),0.);assert_eq!(distance(&a,&b).unwrap(),1.);assert_eq!(distance(&a,&b),distance(&b,&a));assert!(distance(&a,&[0.]).is_err());}
}

//! Pinned corpus audit; no original or edited preset bytes leave the runner.
use super::*;
use std::{path::{Path,PathBuf},fs};
use serde_json::json;
#[derive(Default,Serialize)]
struct FieldStats{eligible:usize,mutations:usize,exact_restore:usize,invalid_rejected:usize,missing_or_inactive:usize,changed_bytes:usize}
fn collect(root:&Path)->Vec<PathBuf>{
 let mut stack=vec![root.to_path_buf()];let mut files=vec![];
 while let Some(dir)=stack.pop(){for e in fs::read_dir(dir).unwrap(){let e=e.unwrap();let t=e.file_type().unwrap();let p=e.path();
 if t.is_symlink(){continue;}if t.is_dir(){if e.file_name()!=".git"{stack.push(p);}continue;}if !t.is_file(){continue;}
 let ext=p.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase();
 if matches!(ext.as_str(),"np3"|"ncp")||(ext.is_empty()&&fs::read(&p).is_ok_and(|b|b.starts_with(MAGIC))){files.push(p);}
 }}files.sort();files
}
fn allowed_diff(a:&Container,b:&Container,tag:u32,offsets:&[usize])->usize{
 assert_eq!(a.records.len(),b.records.len());let mut count=0;
 for (p,q) in a.records.iter().zip(&b.records){
  assert_eq!(p.tag,q.tag);assert_eq!(p.payload.len(),q.payload.len());
  for(i,(&x,&y))in p.payload.iter().zip(&q.payload).enumerate(){if x!=y{assert_eq!(p.tag,tag,"unrelated tag changed");assert!(offsets.contains(&i),"unrelated byte changed");count+=1;}}
 }
 assert_eq!(Container::parse(&b.serialize().unwrap()).unwrap(),*b);count
}
fn scalar_req(key:&str,v:f64)->EditRequest{let mut r=EditRequest::default();r.parameters.insert(key.into(),v);r}
fn color_req(key:&str,v:i32)->EditRequest{let mut r=EditRequest::default();r.colors.insert(key.into(),v);r}
fn color_value(info:&Value,key:&str)->Option<i32>{
 let p:Vec<_>=key.split('.').collect();let v=match p.as_slice(){["blender",c,f]=>&info["color_blender"][*c][*f],["grading",t,f]=>&info["color_grading"][*t][*f],["grading",f]=>&info["color_grading"][*f],_=>return None};v.as_i64().and_then(|x|i32::try_from(x).ok())
}
fn color_fields()->Vec<(String,u32,Vec<usize>,i32,i32)>{
 let mut out=vec![];
 for(i,c)in CHANNELS.iter().enumerate(){for(j,f)in ["hue","chroma","brightness"].iter().enumerate(){out.push((format!("blender.{c}.{f}"),0x1f00,vec![i*3+j],-100,100));}}
 for(i,t)in TONES.iter().enumerate(){out.push((format!("grading.{t}.hue"),0x2000,vec![i*4,i*4+1],0,360));for(j,f)in [(2,"chroma"),(3,"brightness")]{out.push((format!("grading.{t}.{f}"),0x2000,vec![i*4+j],-100,100));}}
 out.push(("grading.blending".into(),0x2000,vec![16],0,100));out.push(("grading.balance".into(),0x2000,vec![18],-100,100));out
}
#[derive(Default,Serialize)]
struct CurveStats{present:usize,predicted:usize,unsupported:usize,exact:usize,within_one:usize,samples:usize,max_abs:u16,rmse:f64,mutated:usize,unchanged_noop:usize,baked_samples:usize,baked_max_normalized:f64,baked_rmse:f64}
#[derive(Default,Serialize)]
struct Roundtrip{tested:usize,strict_ok:usize,strict_rejected:usize,byte_exact:usize,changed:usize,negative_chroma_clipped:usize,changed_other:usize,skipped:BTreeMap<String,usize>}
#[test]
#[ignore="requires pinned Nikon-Recipes checkout"]
fn pinned_native_mutation_audit(){
 let root=PathBuf::from(std::env::var("NIKON_CORPUS").unwrap());let output=PathBuf::from(std::env::var("NIKON_NATIVE_AUDIT").unwrap());
 let files=collect(&root);let mut fields=BTreeMap::<String,FieldStats>::new();let colors=color_fields();let mut flexible=0;let mut classic=0;let mut curves=CurveStats::default();let mut curve_sum=0.;let mut bake_sum=0.;let mut rt=Roundtrip::default();
 for path in &files{
  let bytes=fs::read(path).unwrap();let c=Container::parse(&bytes).unwrap();let info=c.recipe_json().unwrap();assert_eq!(c.serialize().unwrap(),bytes);
  if info["semantic_status"]!="flexible_color"{classic+=1;continue;}flexible+=1;
  for (key,tag,scale,lo,hi) in FIELDS{
   let stat=fields.entry(key.into()).or_default();
   let old=info["parameters"][key].as_f64();
   assert!(c.edited(&scalar_req(key,hi+1.)).is_err());stat.invalid_rejected+=1;
   let Some(old)=old else{stat.missing_or_inactive+=1;assert!(c.edited(&scalar_req(key,0.)).is_err());continue;};
   stat.eligible+=1;
   // Independently test both ends and one adjacent value; exclude identity.
   let next=if old+1./scale<=hi{old+1./scale}else{old-1./scale};
   let candidates=[lo,hi,next];let mut done=vec![];
   for value in candidates{if value==old||done.contains(&value){continue;}done.push(value);
    let edited=c.edited(&scalar_req(key,value)).unwrap();let n=allowed_diff(&c,&edited,tag,&[0]);assert_eq!(n,1);
    assert_eq!(edited.inspect().unwrap()["parameters"][key].as_f64(),Some(value));
    assert_eq!(edited.edited(&scalar_req(key,old)).unwrap(),c);stat.mutations+=1;stat.exact_restore+=1;stat.changed_bytes+=n;
   }
  }
  for (key,tag,offsets,lo,hi) in &colors{
   let stat=fields.entry(key.clone()).or_default();assert!(c.edited(&color_req(key,*hi+1)).is_err());stat.invalid_rejected+=1;
   let Some(old)=color_value(&info,key).filter(|v|(*lo..=*hi).contains(v))else{stat.missing_or_inactive+=1;continue;};stat.eligible+=1;
   let next=if old<*hi{old+1}else{old-1};let mut done=vec![];
   for value in [*lo,*hi,next]{if value==old||done.contains(&value){continue;}done.push(value);
    let edited=c.edited(&color_req(key,value)).unwrap();let n=allowed_diff(&c,&edited,*tag,offsets);assert!((1..=offsets.len()).contains(&n));
    if offsets.len()==2{let i=offsets[0];assert_eq!(c.one(*tag).unwrap().unwrap()[i]&0xf0,edited.one(*tag).unwrap().unwrap()[i]&0xf0);}
    assert_eq!(color_value(&edited.inspect().unwrap(),key),Some(value));assert_eq!(edited.edited(&color_req(key,old)).unwrap(),c);
    stat.mutations+=1;stat.exact_restore+=1;stat.changed_bytes+=n;
   }
  }
  if let Some(raw)=c.one(2).unwrap(){
   curves.present+=1;
   if let Ok(pred)=c.predicted_lut(){
    assert_eq!(raw.len(),578);assert_eq!(pred.len(),257);curves.predicted+=1;
    let stored:Vec<_>=raw[64..].chunks_exact(2).map(|p|u16::from_be_bytes([p[0],p[1]])).collect();
    let mut local_max=0u16;
    for(&a,&b)in stored.iter().zip(&pred){let d=a.abs_diff(b);local_max=local_max.max(d);curve_sum+=f64::from(d).powi(2);curves.samples+=1;}
    curves.max_abs=curves.max_abs.max(local_max);if local_max==0{curves.exact+=1;}if local_max<=1{curves.within_one+=1;}
    let pts:Vec<[u8;2]>=serde_json::from_value(info["curve"]["points"].clone()).unwrap();
    let req=curve::CurveRequest::Edit{points:pts.clone(),resize:false};
    assert_eq!(c.curve_edited(&req,true).unwrap(),c);curves.unchanged_noop+=1;
    let mut changed=pts.clone();let i=changed.len()/2;changed[i][1]=if changed[i][1]<255{changed[i][1]+1}else{changed[i][1]-1};
    let edited=c.curve_edited(&curve::CurveRequest::Edit{points:changed.clone(),resize:false},true).unwrap();
    let mut offsets:Vec<usize>=(9..9+2*pts.len()).collect();offsets.extend(64..578);
    assert!(allowed_diff(&c,&edited,2,&offsets)>0);assert_eq!(edited.inspect().unwrap()["curve"]["points"],json!(changed));curves.mutated+=1;
    // Compare exported 16 control points, piecewise linear, to stored 257 samples.
    let baked=xmp::points(&info["curve"],true);
    if baked.len()>=2&&stored.iter().all(|v|*v<=32767){
     for(i,&v)in stored.iter().enumerate(){let at=i as f64*255./256.;let w=baked.windows(2).find(|w|at<=f64::from(w[1][0])).unwrap();let t=(at-f64::from(w[0][0]))/f64::from(w[1][0]-w[0][0]);let y=(f64::from(w[0][1])*(1.-t)+f64::from(w[1][1])*t)/255.;let d=(y-f64::from(v)/32767.).abs();bake_sum+=d*d;curves.baked_samples+=1;curves.baked_max_normalized=curves.baked_max_normalized.max(d);}
    }
   }else{curves.unsupported+=1;}
  }
  // Apply this preset's own approximate XMP to its original native template.
  let xml=c.export_xmp(true).unwrap();rt.tested+=1;
  let (out,report)=c.apply_xmp(&xml,false,false).unwrap();
  let strict=c.apply_xmp(&xml,true,false);
  match strict{Ok((s,_))=>{rt.strict_ok+=1;assert_eq!(s,out)},Err(_)=>rt.strict_rejected+=1}
  for key in report["skipped"].as_object().unwrap().keys(){*rt.skipped.entry(key.clone()).or_default()+=1;}
  if out==c{rt.byte_exact+=1;}else{
   rt.changed+=1;
   // Known lossy forward conversion clamps negative grading chroma to zero.
   let mut expected=c.clone();let mut req=EditRequest::default();
   for tone in TONES{let key=format!("grading.{tone}.chroma");if color_value(&info,&key).is_some_and(|v|(-100..0).contains(&v)){req.colors.insert(key,0);}}
   if !req.colors.is_empty(){expected=c.edited(&req).unwrap();}
   if out==expected{rt.negative_chroma_clipped+=1;}else{rt.changed_other+=1;}
  }
 }
 if curves.samples>0{curves.rmse=(curve_sum/curves.samples as f64).sqrt();}
 if curves.baked_samples>0{curves.baked_rmse=(bake_sum/curves.baked_samples as f64).sqrt();}
 let mutations:usize=fields.values().map(|s|s.mutations).sum();let restored:usize=fields.values().map(|s|s.exact_restore).sum();
 let report=json!({"revision":"5b5b2d6d5fc55a5b9b039ebcb1dbaecbad468697","count":files.len(),"flexible":flexible,"classic":classic,"fields":fields,"field_count":fields.len(),"mutations":mutations,"exact_restores":restored,"curve":curves,"roundtrip":rt,"vendor_equivalence_validated":false});
 fs::create_dir_all(output.parent().unwrap()).unwrap();fs::write(&output,serde_json::to_vec_pretty(&report).unwrap()).unwrap();println!("Nikon native audit: {}",report);
 assert_eq!(files.len(),282);assert_eq!(flexible,264);assert_eq!(classic,18);assert_eq!(fields.len(),44);assert_eq!(mutations,restored);assert!(mutations>0);assert_eq!(rt.tested,264);assert_eq!(rt.changed_other,0);
}

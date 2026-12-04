use xmp_core::rgb_table::{extract_native,extract};
use serde_json::json;
use xmp_core::table_color::{bake_srgb,DisplayTransform,GamutAudit};
use recipe_core::inverse_fit::{fit_v2,perceptual::srgb_delta_e,persistence::VerifiedFit};
fn main()->Result<(),Box<dyn std::error::Error>>{
 let mut args=std::env::args().skip(1);let out=args.next().ok_or("usage: rgb_table_external OUTPUT.json PROFILE...")?;
 let mut rows=Vec::new();
 for path in args{
  let xml=std::fs::read_to_string(&path)?;
  let (lut,meta)=extract_native(&xml)?;
  assert_eq!(lut.size(),32);
  assert_eq!(lut.samples().len(),32768);
  assert_eq!(extract(&xml).is_ok(),meta.display_srgb());
  eprintln!("{} native={} primaries={} gamma={} gamut={} amount={}..{} md5={}",path,lut.size(),meta.primaries,meta.gamma,meta.gamut,meta.min_amount,meta.max_amount,meta.table_md5);
  let (digest,encoded)=xmp_core::rgb_table::encode_native(&lut,&meta)?;
  assert_eq!(digest,meta.table_md5);
  let (decoded,metadata)=xmp_core::rgb_table::decode_native(&digest,&encoded)?;
  assert_eq!(decoded,lut);assert_eq!(metadata,meta);
  let new_xml=xmp_core::rgb_table::profile_native(&lut,&meta,"Native table repack",&"a".repeat(32))?;
  let (repacked,repacked_meta)=extract_native(&new_xml)?;
  assert_eq!(repacked,lut);assert_eq!(repacked_meta,meta);
  eprintln!("{} native_repack=exact md5={}",path,digest);
  let archive=xmp_core::native_archive::NativeArchive::from_xmp(xml.as_bytes())?;
  let archived=archive.encode()?;
  let restored=xmp_core::native_archive::NativeArchive::decode(&archived)?;
  assert_eq!(restored.source_bytes(),xml.as_bytes());
  assert_eq!(restored.metadata,meta);assert_eq!(restored.lut,lut);
  eprintln!("{} native_archive_bytes={} source_exact=true",path,archived.len());
  let (baked,clip)=bake_srgb(&lut,&meta,33)?;
  let f=fit_v2(&baked,33)?;
  let fit=VerifiedFit::from_source(&baked,f.parameters,33)?;
  let linked=xmp_core::linked_asset::LinkedAsset{native:restored,fit:fit.clone(),strength:0.73,bake_grid:33};
  let asset_bytes=linked.encode()?;
  let asset=xmp_core::linked_asset::LinkedAsset::decode(&asset_bytes)?;
  assert_eq!(asset.native.source_bytes(),xml.as_bytes());
  assert_eq!(asset.strength,0.73);
  assert!(asset.fit.matches_source(&baked));
  assert_eq!(asset.fit.editable.residual,fit.editable.residual);
  for x in [[0.1,0.3,0.9],[0.6,0.5,0.4]]{
   let y=asset.fit.editable.apply(x,asset.strength)?;let z=fit.editable.apply(x,0.73)?;assert!((0..3).all(|i|(y[i]-z[i]).abs()<1e-12));
  }
  eprintln!("{} linked_asset_bytes={} source_link=verified strength=0.73",path,asset_bytes.len());
  let native=DisplayTransform::new(&lut,&meta)?;
  let mut independent=GamutAudit::default();
  let mut errors=[0.;3];let mut de=[0.;3];let mut max_de=[0f64;3];
  for b in 0..11{for g in 0..11{for r in 0..11{
   let x=[r,g,b].map(|i|(i as f64+0.37)/11.);
   let target=native.sample(x,&mut independent)?;
   let raw=baked.sample(x.map(|x|x as f32))?.map(|x|x as f64);
   let pure=fit.editable.apply(x,0.)?;
   let compensated=fit.editable.apply(x,1.)?;
   for (i,y) in [raw,pure,compensated].into_iter().enumerate(){
    errors[i]+=(0..3).map(|k|(y[k]-target[k]).powi(2)).sum::<f64>();
    let d=srgb_delta_e(y,target)?;de[i]+=d;max_de[i]=max_de[i].max(d);
   }
  }}}
  let rmse=errors.map(|v|(v/(3*1331)as f64).sqrt());let mean_de=de.map(|v|v/1331.);
  eprintln!("{} baked_rmse={:.8} pure_rmse={:.8} compensated_rmse={:.8} baked_de={:.8} pure_de={:.8} compensated_de={:.8} input_clip={} output_clip={} points={}",path,rmse[0],rmse[1],rmse[2],mean_de[0],mean_de[1],mean_de[2],clip.input_clipped,clip.output_clipped,clip.points);
  rows.push(json!({"file":std::path::Path::new(&path).file_name().unwrap().to_string_lossy(),"metadata":meta,"sample_count":lut.samples().len(),"display_srgb_supported":meta.display_srgb(),"native_repack_exact":true,"native_archive_exact":true,"archive_bytes":archived.len(),"linked_asset_bytes":asset_bytes.len(),"source_link_verified":true,"bake_gamut_audit":clip,"holdout_gamut_audit":independent,"rmse_bake_pure_compensated":rmse,"mean_de_bake_pure_compensated":mean_de,"max_de_bake_pure_compensated":max_de}));
 }
 assert_eq!(rows.len(),3);
 std::fs::write(out,serde_json::to_string_pretty(&json!({"source":"third-party generated Fujifilm-LUTs profiles; not Adobe originals","profiles":rows,"adobe_render_validated":false}))?)?;
 Ok(())
}

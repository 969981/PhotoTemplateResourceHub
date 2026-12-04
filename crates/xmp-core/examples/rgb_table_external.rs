use xmp_core::rgb_table::{extract_native,extract};
use serde_json::json;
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
  rows.push(json!({"file":std::path::Path::new(&path).file_name().unwrap().to_string_lossy(),"metadata":meta,"sample_count":lut.samples().len(),"display_srgb_supported":meta.display_srgb()}));
 }
 assert_eq!(rows.len(),3);
 std::fs::write(out,serde_json::to_string_pretty(&json!({"source":"third-party generated Fujifilm-LUTs profiles; not Adobe originals","profiles":rows,"adobe_render_validated":false}))?)?;
 Ok(())
}

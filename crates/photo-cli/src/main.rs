use std::{error::Error,fs,io::{BufWriter,Write},path::Path};
use lut_core::Lut;
fn cube(lut:&Lut,path:&Path)->Result<(),Box<dyn Error>>{
 let mut w=BufWriter::new(fs::OpenOptions::new().write(true).create_new(true).open(path)?);
 writeln!(w,"LUT_3D_SIZE {}\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1",lut.size())?;
 for [r,g,b] in lut.samples(){writeln!(w,"{r:.6} {g:.6} {b:.6}")?;}w.flush()?;Ok(())
}
fn main()->Result<(),Box<dyn Error>>{
 let args:Vec<String>=std::env::args().collect();let c=recipe_core::catalog()?;
 match args.get(1).map(String::as_str){
 Some("xmp-info") if args.len()==3=>{
   let report=xmp_core::inspect_file(Path::new(&args[2]))?;
   println!("{}",serde_json::to_string_pretty(&report)?);
 },
 Some("xmp-cube") if args.len()==6&&args[5]=="--accept-approximation"=>{
   let report=xmp_core::inspect_file(Path::new(&args[2]))?;
   if report.mapped.is_empty(){return Err("no supported XMP parameters".into());}
   eprintln!("Approximate display sRGB only; {} mapped, {} unsupported, {} rejected; NOT Adobe rendering",report.mapped.len(),report.unsupported.len(),report.rejected.len());
   cube(&report.parameters()?.generate(args[3].parse()?)?,Path::new(&args[4]))?;
 },
 Some("raw-apply-options") if args.len()==13=>{
   use raw_core::develop::{DevelopOptions,WhiteBalance};
   let r=c.recipes.iter().find(|r|r.id==args[2]).ok_or("unknown recipe")?;
   let strength:f32=args[3].parse()?;
   if !(0. ..=1.).contains(&strength){return Err("invalid strength".into());}
   let white_balance=match args[7].as_str(){"camera"=>WhiteBalance::Camera,"auto"=>WhiteBalance::Auto,"daylight"=>WhiteBalance::Daylight,_=>return Err("invalid white balance".into())};
   let half_size=match args[11].as_str(){"full"=>false,"half"=>true,_=>return Err("invalid size mode".into())};
   let interpolation=match args[12].as_str(){"trilinear"=>image_core::Interpolation::Trilinear,"tetrahedral"=>image_core::Interpolation::Tetrahedral,_=>return Err("invalid interpolation".into())};
   let options=DevelopOptions{white_balance,brightness:args[8].parse()?,highlight:args[9].parse()?,quality:args[10].parse()?,half_size};
   let im=raw_core::develop::develop_with_options(Path::new(&args[4]),Path::new(&args[5]),options)?;
   let managed=color_core::normalize(im,None,color_core::Policy::AssumeSrgbIfMissing)?;
   let out=image_core::apply(managed.image,&r.parameters.generate(33)?,image_core::Options{strength,interpolation,parallel:true})?;
   let file=fs::OpenOptions::new().write(true).create_new(true).open(&args[6])?;
   let mut writer=BufWriter::new(file);color_core::write_png(&mut writer,&out,managed.output_icc)?;writer.flush()?;
   println!("RAW developed: {}x{}; {:?}; {:?}; {}",out.width(),out.height(),out.color(),options,args[6]);
 },
 Some("raw-apply") if args.len()==7=>{
   let r=c.recipes.iter().find(|r|r.id==args[2]).ok_or("unknown recipe")?;
   let strength:f32=args[3].parse()?;
   let im=raw_core::develop::develop_srgb16(Path::new(&args[4]),Path::new(&args[5]))?;
   let managed=color_core::normalize(im,None,color_core::Policy::AssumeSrgbIfMissing)?;
   let out=image_core::apply(managed.image,&r.parameters.generate(33)?,image_core::Options{strength,interpolation:image_core::Interpolation::Tetrahedral,parallel:true})?;
   let file=fs::OpenOptions::new().write(true).create_new(true).open(&args[6])?;
   let mut writer=BufWriter::new(file);color_core::write_png(&mut writer,&out,managed.output_icc)?;writer.flush()?;
   println!("RAW developed: {}x{}; {:?}; LibRaw sRGB; {}",out.width(),out.height(),out.color(),args[6]);
 },
 Some("raw-info") if args.len()==3=>{
   let raw=raw_core::decode(Path::new(&args[2]))?;
   println!("{}",serde_json::to_string_pretty(&raw_core::metadata(&raw)?)?);
 },
 Some("raw-linear-stats") if args.len()==3=>{
   let raw=raw_core::decode(Path::new(&args[2]))?;
   let linear=raw_core::camera_linear(&raw)?;
   println!("{}",serde_json::to_string_pretty(&raw_core::stats(&linear)?)?);
 },
 Some("list") if args.len()==2=>for r in &c.recipes{println!("{}\t{}",r.id,r.name_zh);},
 Some("cube") if args.len()==5=>{let r=c.recipes.iter().find(|r|r.id==args[2]).ok_or("unknown recipe")?;cube(&r.parameters.generate(args[3].parse()?)?,Path::new(&args[4]))?;},
 Some("hald-cube") if args.len()==4=>{
   let h=image_core::hald(image::open(&args[2])?)?;
   cube(&h.lut,Path::new(&args[3]))?;
   println!("Hald: {}x{}; {}-bit; LUT {}^3",h.width,h.height,h.bits,h.lut.size());
 },
 Some("apply-managed") if args.len()>=8=>{
   let r=c.recipes.iter().find(|r|r.id==args[2]).ok_or("unknown recipe")?;
   let strength:f32=args[3].parse()?;
   let interpolation=match args[4].as_str(){"trilinear"=>image_core::Interpolation::Trilinear,"tetrahedral"=>image_core::Interpolation::Tetrahedral,_=>return Err("invalid interpolation".into())};
   let external=if let Some(path)=args[5].strip_prefix("profile:"){Some(fs::read(path)?)}else{None};
   let out=Path::new(&args[6]);fs::create_dir_all(out)?;let l=r.parameters.generate(33)?;
   for input in &args[7..]{
      let policy=match args[5].as_str(){"embedded"=>color_core::Policy::RequireEmbedded,"assume-srgb"=>color_core::Policy::AssumeSrgbIfMissing,_=>color_core::Policy::ExternalIfMissing(external.as_deref().ok_or("invalid color policy")?)};
      let managed=color_core::open(Path::new(input),policy)?;
      let im=image_core::apply(managed.image,&l,image_core::Options{strength,interpolation,parallel:true})?;
      let name=Path::new(input).file_name().ok_or("invalid filename")?.to_string_lossy();
      let dest=out.join(format!("{name}.{}.managed.png",r.id));
      let file=fs::OpenOptions::new().write(true).create_new(true).open(&dest)?;
      let mut writer=BufWriter::new(file);color_core::write_png(&mut writer,&im,managed.output_icc)?;writer.flush()?;
      println!("{} {:?} {}",dest.display(),im.color(),managed.source);
   }
 },
 Some("apply-native") if args.len()>=7=>{
   let r=c.recipes.iter().find(|r|r.id==args[2]).ok_or("unknown recipe")?;
   let strength:f32=args[3].parse()?;
   let interpolation=match args[4].as_str(){"trilinear"=>image_core::Interpolation::Trilinear,"tetrahedral"=>image_core::Interpolation::Tetrahedral,_=>return Err("invalid interpolation".into())};
   let out=Path::new(&args[5]);fs::create_dir_all(out)?;let l=r.parameters.generate(33)?;
   for input in &args[6..]{
      let im=image_core::apply(image::open(input)?,&l,image_core::Options{strength,interpolation,parallel:true})?;
      let name=Path::new(input).file_name().ok_or("invalid filename")?.to_string_lossy();let dest=out.join(format!("{name}.{}.native.png",r.id));
      let file=fs::OpenOptions::new().write(true).create_new(true).open(&dest)?;
      let mut writer=BufWriter::new(file);im.write_to(&mut writer,image::ImageFormat::Png)?;writer.flush()?;
      println!("{} {:?}",dest.display(),im.color());
   }
 },
 Some("apply") if args.len()>=6=>{
   let r=c.recipes.iter().find(|r|r.id==args[2]).ok_or("unknown recipe")?;
   let strength:f32=args[3].parse()?;if !(0. ..=1.).contains(&strength){return Err("strength must be 0..1".into());}
   let out=Path::new(&args[4]);fs::create_dir_all(out)?;let l=r.parameters.generate(33)?;
   // Explicitly 8-bit display RGB preview; no ICC or EXIF handling.
   for input in &args[5..]{
     let mut im=image::open(input)?.to_rgba8();
     for p in im.pixels_mut(){let rgb=[p[0]as f32/255.,p[1]as f32/255.,p[2]as f32/255.];let v=l.apply(rgb,strength)?;for i in 0..3{p[i]=(v[i].clamp(0.,1.)*255.).round()as u8;}}
     let name=Path::new(input).file_name().ok_or("invalid filename")?.to_string_lossy();let dest=out.join(format!("{name}.{}.png",r.id));
     let file=fs::OpenOptions::new().write(true).create_new(true).open(&dest)?;
     im.write_to(&mut BufWriter::new(file),image::ImageFormat::Png)?;println!("{}",dest.display());
   }
 },
 _=>return Err("usage: photo-cli xmp-info INPUT.xmp | xmp-cube INPUT.xmp SIZE OUT.cube --accept-approximation | raw-apply-options ID STRENGTH DCRAW_EMU IN OUT WB BRIGHTNESS HIGHLIGHT QUALITY full|half INTERPOLATION | raw-apply ID STRENGTH DCRAW_EMU INPUT OUTPUT.png | raw-info IN | raw-linear-stats IN | list | cube ID SIZE OUT.cube | apply ID STRENGTH OUT_DIR INPUT... | apply-native ID STRENGTH trilinear|tetrahedral OUT_DIR INPUT... | hald-cube IN OUT.cube | apply-managed ID STRENGTH trilinear|tetrahedral embedded|assume-srgb|profile:PATH OUT_DIR INPUT...".into())
 };Ok(())
}

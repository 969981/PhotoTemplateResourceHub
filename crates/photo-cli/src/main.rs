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
 Some("list") if args.len()==2=>for r in &c.recipes{println!("{}\t{}",r.id,r.name_zh);},
 Some("cube") if args.len()==5=>{let r=c.recipes.iter().find(|r|r.id==args[2]).ok_or("unknown recipe")?;cube(&r.parameters.generate(args[3].parse()?)?,Path::new(&args[4]))?;},
 Some("hald-cube") if args.len()==4=>{
   let h=image_core::hald(image::open(&args[2])?)?;
   cube(&h.lut,Path::new(&args[3]))?;
   println!("Hald: {}x{}; {}-bit; LUT {}^3",h.width,h.height,h.bits,h.lut.size());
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
 _=>return Err("usage: photo-cli list | cube ID SIZE OUT.cube | apply ID STRENGTH OUT_DIR INPUT... | apply-native ID STRENGTH trilinear|tetrahedral OUT_DIR INPUT... | hald-cube IN OUT.cube".into())
 };Ok(())
}

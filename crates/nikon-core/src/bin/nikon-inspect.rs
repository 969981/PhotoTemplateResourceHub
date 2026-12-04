use nikon_core::Container;
use std::{env,fs};
fn write_new(path:&str,bytes:&[u8])->Result<(),String>{use std::io::Write;let mut f=fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(|e|e.to_string())?;f.write_all(bytes).map_err(|e|e.to_string())}
fn run()->Result<(),String>{
    let args:Vec<_>=env::args().collect();
    match args.as_slice(){
        [_,cmd,input] if cmd=="inspect"=>{let data=fs::read(input).map_err(|e|e.to_string())?;let c=Container::parse(&data)?;let v=c.recipe_json()?;println!("{}",serde_json::to_string(&v).map_err(|e|e.to_string())?);Ok(())}
        [_,cmd,input,output] if cmd=="roundtrip"=>{let data=fs::read(input).map_err(|e|e.to_string())?;let c=Container::parse(&data)?;use std::io::Write;let mut f=fs::OpenOptions::new().write(true).create_new(true).open(output).map_err(|e|e.to_string())?;f.write_all(&c.serialize()?).map_err(|e|e.to_string())}
        [_,cmd,input,request,output] if cmd=="edit"=>{let data=fs::read(input).map_err(|e|e.to_string())?;let c=Container::parse(&data)?;let req=serde_json::from_slice(&fs::read(request).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;let bytes=c.edited(&req)?.serialize()?;use std::io::Write;let mut f=fs::OpenOptions::new().write(true).create_new(true).open(output).map_err(|e|e.to_string())?;f.write_all(&bytes).map_err(|e|e.to_string())}
        [_,cmd,input] if cmd=="predict-lut"=>{let c=Container::parse(&fs::read(input).map_err(|e|e.to_string())?)?;println!("{}",serde_json::to_string(&c.predicted_lut()?).map_err(|e|e.to_string())?);Ok(())}
        [_,cmd,input,request,output,flag] if cmd=="curve"&&flag=="--experimental"=>{let c=Container::parse(&fs::read(input).map_err(|e|e.to_string())?)?;let req=serde_json::from_slice(&fs::read(request).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;let bytes=c.curve_edited(&req,true)?.serialize()?;use std::io::Write;let mut f=fs::OpenOptions::new().write(true).create_new(true).open(output).map_err(|e|e.to_string())?;f.write_all(&bytes).map_err(|e|e.to_string())}
        [_,cmd,input,output] if cmd=="from-json"=>{let v=serde_json::from_slice(&fs::read(input).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;let bytes=Container::restore_json(nikon_core::json_recipe::select_recipe(&v,None)?)?.serialize()?;write_new(output,&bytes)}
        [_,cmd,input,output,path] if cmd=="from-json"=>{let v=serde_json::from_slice(&fs::read(input).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;let bytes=Container::restore_json(nikon_core::json_recipe::select_recipe(&v,Some(path))?)?.serialize()?;write_new(output,&bytes)}
        [_,cmd,input,output,flag] if cmd=="xmp"&&flag=="--approximate"=>{let c=Container::parse(&fs::read(input).map_err(|e|e.to_string())?)?;write_new(output,c.export_xmp(false)?.as_bytes())}
        [_,cmd,input,output,flag,bake] if cmd=="xmp"&&flag=="--approximate"&&bake=="--bake-curve"=>{let c=Container::parse(&fs::read(input).map_err(|e|e.to_string())?)?;write_new(output,c.export_xmp(true)?.as_bytes())}
        _=>Err("usage: nikon-inspect inspect INPUT | roundtrip INPUT OUTPUT | edit INPUT REQUEST.json OUTPUT | predict-lut INPUT | curve INPUT REQUEST.json OUTPUT --experimental | from-json INPUT OUTPUT [SOURCE_PATH] | xmp INPUT OUTPUT --approximate [--bake-curve] (new file only)".into())
    }
}
fn main(){if let Err(e)=run(){eprintln!("{e}");std::process::exit(1);}}

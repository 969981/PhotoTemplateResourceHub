//! Display RGB integer image processing. No implicit ICC, RAW or EXIF conversion.
use image::{DynamicImage, ImageBuffer, Rgb, Rgba, GenericImageView};
use lut_core::Lut;
use rayon::prelude::*;
pub mod spatial;

#[derive(Clone,Copy,Debug)]
pub enum Interpolation { Trilinear, Tetrahedral }
impl Interpolation {
    pub fn sample(self,lut:&Lut,rgb:[f32;3])->Result<[f32;3],String>{
        match self{Self::Trilinear=>lut.sample(rgb),Self::Tetrahedral=>lut.sample_tetrahedral(rgb)}
    }
}
#[derive(Clone,Copy,Debug)]
pub struct Options {pub strength:f32,pub interpolation:Interpolation,pub parallel:bool}
impl Options {
    fn validate(self)->Result<(),String>{if !(0. ..=1.).contains(&self.strength){Err("invalid strength".into())}else{Ok(())}}
}
fn map16(p:&mut [u16],lut:&Lut,opt:Options)->Result<(),String>{
    let rgb=std::array::from_fn(|i|p[i] as f32/65535.);
    let mapped=opt.interpolation.sample(lut,rgb)?;
    for i in 0..3{p[i]=((rgb[i]*(1.-opt.strength)+mapped[i]*opt.strength).clamp(0.,1.)*65535.).round() as u16;}
    Ok(())
}
fn map8(p:&mut [u8],lut:&Lut,opt:Options)->Result<(),String>{
    let rgb=std::array::from_fn(|i|p[i] as f32/255.);
    let mapped=opt.interpolation.sample(lut,rgb)?;
    for i in 0..3{p[i]=((rgb[i]*(1.-opt.strength)+mapped[i]*opt.strength).clamp(0.,1.)*255.).round() as u8;}
    Ok(())
}
/// Preserve native integer depth and RGB/RGBA layout. Reject implicit grayscale/float conversions.
pub fn apply(image:DynamicImage,lut:&Lut,opt:Options)->Result<DynamicImage,String>{
    opt.validate()?;
    macro_rules! process{
        ($im:expr,$channels:expr,$mapper:ident,$pixel:ty,$variant:ident)=>{
            {let (w,h)=$im.dimensions();let mut raw=$im.into_raw();
            if opt.strength!=0.{
                if opt.parallel{raw.par_chunks_exact_mut($channels).try_for_each(|p|$mapper(p,lut,opt))?;}
                else{for p in raw.chunks_exact_mut($channels){$mapper(p,lut,opt)?;}}
            }
            let buf:ImageBuffer<$pixel,_>=ImageBuffer::from_raw(w,h,raw).ok_or("invalid image buffer")?;
            Ok(DynamicImage::$variant(buf))}
        }
    }
    match image{
        DynamicImage::ImageRgb8(im)=>process!(im,3,map8,Rgb<u8>,ImageRgb8),
        DynamicImage::ImageRgba8(im)=>process!(im,4,map8,Rgba<u8>,ImageRgba8),
        DynamicImage::ImageRgb16(im)=>process!(im,3,map16,Rgb<u16>,ImageRgb16),
        DynamicImage::ImageRgba16(im)=>process!(im,4,map16,Rgba<u16>,ImageRgba16),
        _=>Err("unsupported input: require native RGB/RGBA u8/u16".into())
    }
}
#[derive(Debug)]
pub struct Hald {pub lut:Lut,pub bits:u8,pub width:u32,pub height:u32}
/// Decode integer samples without an 8-bit intermediate; alpha must be fully opaque.
/// Geometry alone does not prove an image is intended to be a Hald.
pub fn hald(image:DynamicImage)->Result<Hald,String>{
    let (w,h)=image.dimensions();
    if !(2u32..=16).any(|l|l.pow(3)==w&&w==h){return Err("invalid Hald geometry".into());}
    let (pixels,bits):(Vec<[f32;3]>,u8)=match image{
        DynamicImage::ImageRgb8(im)=>(im.pixels().map(|p|p.0.map(|x|x as f32/255.)).collect(),8),
        DynamicImage::ImageRgb16(im)=>(im.pixels().map(|p|p.0.map(|x|x as f32/65535.)).collect(),16),
        DynamicImage::ImageRgba8(im)=>{
            if im.pixels().any(|p|p[3]!=255){return Err("nonopaque alpha".into());}
            (im.pixels().map(|p|std::array::from_fn(|i|p[i]as f32/255.)).collect(),8)
        },
        DynamicImage::ImageRgba16(im)=>{
            if im.pixels().any(|p|p[3]!=65535){return Err("nonopaque alpha".into());}
            (im.pixels().map(|p|std::array::from_fn(|i|p[i]as f32/65535.)).collect(),16)
        },
        _=>return Err("unsupported Hald color type".into())
    };
    Ok(Hald{lut:Lut::from_hald(w as usize,h as usize,pixels)?,bits,width:w,height:h})
}
#[cfg(test)]
mod tests{
 use super::*;
 use std::io::Cursor;
 use image::ImageFormat;
 fn identity()->Lut{Lut::new(2,[0.;3],[1.;3],(0..8).map(|i|[(i%2)as f32,((i/2)%2)as f32,(i/4)as f32]).collect()).unwrap()}
 fn fixture()->DynamicImage{DynamicImage::ImageRgb16(ImageBuffer::from_fn(8,8,|x,y|{let i=x+y*8;Rgb([(i*997+13)as u16,(i*503+27)as u16,(i*211+29)as u16])}))}
 #[test]fn png_and_tiff_16_bit_hald(){for fmt in [ImageFormat::Png,ImageFormat::Tiff]{let im=fixture();let mut b=Cursor::new(Vec::new());im.write_to(&mut b,fmt).unwrap();let decoded=image::load_from_memory_with_format(b.get_ref(),fmt).unwrap();assert_eq!(decoded.color(),image::ColorType::Rgb16);let h=hald(decoded).unwrap();assert_eq!(h.bits,16);assert_eq!(h.lut.size(),4);let src=im.as_rgb16().unwrap();for (a,p) in h.lut.samples().iter().zip(src.pixels()){for c in 0..3{assert_eq!((a[c]*65535.).round()as u16,p[c]);}}}}
 #[test]fn zero_strength_exact_and_alpha(){let im=DynamicImage::ImageRgba16(ImageBuffer::from_fn(9,7,|x,y|Rgba([(x*131+11)as u16,(y*531+17)as u16,59231,(x+y+123)as u16])));let l=identity();let out=apply(im.clone(),&l,Options{strength:0.,interpolation:Interpolation::Trilinear,parallel:true}).unwrap();assert_eq!(out.as_rgba16().unwrap(),im.as_rgba16().unwrap());let out=apply(im.clone(),&l,Options{strength:1.,interpolation:Interpolation::Tetrahedral,parallel:true}).unwrap();assert_eq!(out.as_rgba16().unwrap(),im.as_rgba16().unwrap());}
 #[test]fn serial_parallel_equivalent(){let im=fixture();let l=Lut::new(2,[0.;3],[1.;3],vec![[0.13,0.8,0.33];8]).unwrap();for interpolation in [Interpolation::Trilinear,Interpolation::Tetrahedral]{let opt=Options{strength:0.7,interpolation,parallel:false};let a=apply(im.clone(),&l,opt).unwrap();let b=apply(im.clone(),&l,Options{parallel:true,..opt}).unwrap();assert_eq!(a.as_rgb16().unwrap(),b.as_rgb16().unwrap());assert_ne!(a.as_rgb16().unwrap(),im.as_rgb16().unwrap());}}
 #[test]fn invalid_geometry_alpha_and_strength(){let im=DynamicImage::ImageRgba16(ImageBuffer::from_pixel(8,8,Rgba([1,2,3,4])));assert!(hald(im).is_err());assert!(hald(DynamicImage::ImageRgb8(ImageBuffer::new(9,9))).is_err());assert!(apply(fixture(),&identity(),Options{strength:f32::NAN,interpolation:Interpolation::Trilinear,parallel:false}).is_err());}
}

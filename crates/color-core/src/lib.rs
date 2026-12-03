//! Explicit ICC-to-display-sRGB conversion, preserving 16-bit precision.
//! Untagged inputs require explicit opt-in. No camera RAW decoding.
use std::{error::Error,io::Write,path::Path};
use image::{DynamicImage,ImageDecoder,ImageEncoder,ImageReader,ImageBuffer,Rgba};
use lcms2::{Profile,Transform,PixelFormat,Intent};
pub type Result<T> = std::result::Result<T,Box<dyn Error>>;
pub enum Policy<'a>{RequireEmbedded,AssumeSrgbIfMissing,ExternalIfMissing(&'a [u8])}
pub struct Managed {pub image:DynamicImage,pub output_icc:Vec<u8>,pub source:String}
fn rgb_profile(bytes:&[u8])->Result<Profile>{
    if bytes.len()<128||bytes.len()>16*1024*1024||&bytes[16..20]!=b"RGB "||&bytes[36..40]!=b"acsp"{return Err("invalid or non-RGB ICC profile".into());}
    Ok(Profile::new_icc(bytes)?)
}
// Only bypass if serialized profiles agree byte-for-byte except creation time
// and optional ICC profile ID. Never infer equivalence from a profile name.
fn same_profile(a:&[u8],b:&[u8])->bool{
    a.len()==b.len()&&a.len()>=128&&a[..24]==b[..24]&&a[36..84]==b[36..84]&&a[100..]==b[100..]
}
/// Work in native-endian u16 RGB. Alpha is copied separately and never transformed.
pub fn normalize(image:DynamicImage,embedded:Option<&[u8]>,policy:Policy<'_>)->Result<Managed>{
    let output=Profile::new_srgb();
    let output_icc=output.icc()?;
    let (input,source)=match (embedded,policy){
        (Some(_),Policy::ExternalIfMissing(_))=>return Err("external profile conflicts with embedded ICC".into()),
        (Some(bytes),_) => (Some(rgb_profile(bytes)?),"embedded_icc"),
        (None,Policy::RequireEmbedded)=>return Err("missing embedded ICC; explicitly choose assume-srgb or external profile".into()),
        (None,Policy::AssumeSrgbIfMissing)=>(None,"explicit_assumed_srgb"),
        (None,Policy::ExternalIfMissing(bytes))=>(Some(rgb_profile(bytes)?),"external_icc")
    };
    if !matches!(image,DynamicImage::ImageRgb8(_)|DynamicImage::ImageRgba8(_)|DynamicImage::ImageRgb16(_)|DynamicImage::ImageRgba16(_)){return Err("require integer RGB/RGBA input".into());}
    let mut rgba=image.into_rgba16();
    if let Some(input)=input{
        let serialized=input.icc()?;
        if same_profile(&serialized,&output_icc){
            return Ok(Managed{image:DynamicImage::ImageRgba16(rgba),output_icc,source:source.into()});
        }
        let transform:Transform<[u16;3],[u16;3]>=Transform::new(&input,PixelFormat::RGB_16,&output,PixelFormat::RGB_16,Intent::RelativeColorimetric)?;
        // Bounded working buffer: one row at a time.
        for row in rgba.rows_mut(){
            let pixels:Vec<_>=row.collect();
            let mut rgb:Vec<[u16;3]>=pixels.iter().map(|p|[p[0],p[1],p[2]]).collect();
            transform.transform_in_place(&mut rgb);
            for (p,q) in pixels.into_iter().zip(rgb){p[0]=q[0];p[1]=q[1];p[2]=q[2];}
        }
    }
    Ok(Managed{image:DynamicImage::ImageRgba16(rgba),output_icc,source:source.into()})
}
/// Decoder metadata is consumed before decoding. Orientation is baked into pixels.
pub fn open(path:&Path,policy:Policy<'_>)->Result<Managed>{
    let mut decoder=ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
    let icc=decoder.icc_profile()?;
    let orientation=decoder.orientation()?;
    let mut image=DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    normalize(image,icc.as_deref(),policy)
}
/// Embed the destination sRGB ICC, not the original source profile.
pub fn write_png<W:Write>(writer:W,image:&DynamicImage,icc:Vec<u8>)->Result<()>{
    let mut encoder=image::codecs::png::PngEncoder::new(writer);
    encoder.set_icc_profile(icc)?;
    encoder.write_image(image.as_bytes(),image.width(),image.height(),image.color().into())?;
    Ok(())
}
#[cfg(test)]
mod tests{
 use super::*;use std::io::Cursor;
 fn fixture()->DynamicImage{DynamicImage::ImageRgba16(ImageBuffer::from_fn(3,2,|x,y|Rgba([(x*11003+117)as u16,(y*12345+819)as u16,41017,(x+y+701)as u16])))}
 #[test]fn explicit_untagged_and_alpha(){
    let input=fixture();assert!(normalize(input.clone(),None,Policy::RequireEmbedded).is_err());
    let a=normalize(input.clone(),None,Policy::AssumeSrgbIfMissing).unwrap();assert_eq!(a.image.as_rgba16().unwrap(),input.as_rgba16().unwrap());
    assert!(normalize(input.clone(),Some(b"invalid"),Policy::AssumeSrgbIfMissing).is_err());
    let p=Profile::new_srgb().icc().unwrap();let b=normalize(input.clone(),Some(&p),Policy::RequireEmbedded).unwrap();
    for (a,b) in input.as_rgba16().unwrap().pixels().zip(b.image.as_rgba16().unwrap().pixels()){assert_eq!(a[3],b[3]);for c in 0..3{assert_eq!(a[c],b[c],"identical ICC must be a no-op");}}
    assert!(normalize(input,Some(&p),Policy::ExternalIfMissing(&p)).is_err());
 }
 #[test]fn output_profile_and_depth(){
    let a=normalize(fixture(),None,Policy::AssumeSrgbIfMissing).unwrap();let mut buf=Vec::new();
    write_png(&mut buf,&a.image,a.output_icc.clone()).unwrap();
    let mut d=image::codecs::png::PngDecoder::new(Cursor::new(buf)).unwrap();
    assert_eq!(d.icc_profile().unwrap().unwrap(),a.output_icc);
    let b=DynamicImage::from_decoder(d).unwrap();
    assert_eq!(b.as_rgba16().unwrap(),a.image.as_rgba16().unwrap());
 }
 #[test]fn non_srgb_transform(){
    use lcms2::{CIExyY,CIExyYTRIPLE,ToneCurve};
    let white=CIExyY{x:0.3127,y:0.3290,Y:1.};
    let primaries=CIExyYTRIPLE{Red:CIExyY{x:0.64,y:0.33,Y:1.},Green:CIExyY{x:0.21,y:0.71,Y:1.},Blue:CIExyY{x:0.15,y:0.06,Y:1.}};
    let gamma=ToneCurve::new(2.2);
    let p=Profile::new_rgb(&white,&primaries,&[&gamma,&gamma,&gamma]).unwrap().icc().unwrap();
    let a=fixture();let b=normalize(a.clone(),Some(&p),Policy::RequireEmbedded).unwrap();
    assert_ne!(a.as_rgba16().unwrap(),b.image.as_rgba16().unwrap());
    for (a,b) in a.as_rgba16().unwrap().pixels().zip(b.image.as_rgba16().unwrap().pixels()){assert_eq!(a[3],b[3]);}
 }
}

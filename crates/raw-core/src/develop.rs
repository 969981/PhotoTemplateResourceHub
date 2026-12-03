//! Explicit external LibRaw backend, no implicit fallback or shell.
use std::{path::Path,process::{Command,Stdio},io::Read};
use image::{DynamicImage,ImageBuffer,Rgb};
const MAX_PIXELS:usize=100_000_000;
const MAX_BYTES:u64=600_000_000+65536;
fn token<'a>(data:&'a[u8],at:&mut usize)->Result<&'a[u8],String>{
    loop{
        while data.get(*at).is_some_and(|x|x.is_ascii_whitespace()){*at+=1;}
        if data.get(*at)==Some(&b'#'){while data.get(*at).is_some_and(|x|*x!=b'\n'){*at+=1;}}
        else{break;}
    }
    let start=*at;
    while data.get(*at).is_some_and(|x|!x.is_ascii_whitespace()&&*x!=b'#'){*at+=1;}
    if *at==start||*at>65536{return Err("invalid PPM header".into());}Ok(&data[start..*at])
}
fn number(data:&[u8],at:&mut usize)->Result<usize,String>{
    std::str::from_utf8(token(data,at)?).map_err(|_|"invalid PPM number")?.parse().map_err(|_|"invalid PPM number".into())
}
/// P6 maxval=65535, big-endian samples. Consume exactly one raster separator
/// (or CRLF), never skip arbitrary whitespace that could be pixel data.
pub fn parse_ppm16(data:&[u8])->Result<DynamicImage,String>{
    let mut at=0;
    if token(data,&mut at)?!=b"P6"{return Err("require P6 PPM".into());}
    let w=number(data,&mut at)?;let h=number(data,&mut at)?;
    if number(data,&mut at)?!=65535{return Err("require 16-bit PPM".into());}
    if data.get(at..at+2)==Some(b"\r\n"){at+=2;}
    else if data.get(at).is_some_and(|b|b.is_ascii_whitespace()){at+=1;}
    else{return Err("missing raster separator".into());}
    let pixels=w.checked_mul(h).filter(|n|*n>0&&*n<=MAX_PIXELS).ok_or("invalid dimensions")?;
    if data.len()-at!=pixels*6{return Err("PPM raster size mismatch".into());}
    let rgb=data[at..].chunks_exact(2).map(|v|u16::from_be_bytes([v[0],v[1]])).collect();
    let image:ImageBuffer<Rgb<u16>,Vec<u16>>=ImageBuffer::from_raw(w as u32,h as u32,rgb).ok_or("invalid RGB16 image")?;
    Ok(DynamicImage::ImageRgb16(image))
}
/// Ask dcraw_emu for 16-bit display sRGB, camera WB, AHD demosaic,
/// no automatic brightening. LibRaw handles its own camera matrix and orientation.
pub fn develop_srgb16(executable:&Path,input:&Path)->Result<DynamicImage,String>{
    let input=input.canonicalize().map_err(|e|e.to_string())?;
    let mut child=Command::new(executable).args(["-w","-o","1","-g","2.4","12.92","-W","-6","-q","3","-Z","-"]).arg(input).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().map_err(|e|format!("start LibRaw: {e}"))?;
    let mut buf=Vec::new();
    let read=child.stdout.take().ok_or("missing stdout")?.take(MAX_BYTES+1).read_to_end(&mut buf);
    if read.is_err()||buf.len()as u64>MAX_BYTES{let _=child.kill();let _=child.wait();return Err("LibRaw output exceeds limit or read failed".into());}
    let status=child.wait().map_err(|e|e.to_string())?;
    if !status.success(){return Err(format!("LibRaw failed: {status}"));}
    parse_ppm16(&buf)
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn ppm_preserves_big_endian_and_whitespace(){
    let mut data=b"P6\n# fixture\n2 1\n65535\n".to_vec();data.extend([0x20,0x01,0x0a,0x02,0xff,0xfe,0,1,2,3,4,5]);
    let im=parse_ppm16(&data).unwrap();assert_eq!(im.as_rgb16().unwrap().as_raw(),&[8193,2562,65534,1,515,1029]);
    data.push(0);assert!(parse_ppm16(&data).is_err());
 }
 #[test]fn rejects_invalid_ppm(){for d in [b"P6 1 1 255\nabc".as_slice(),b"P6 0 1 65535\n",b"P5 1 1 65535\n",b"P6 1000000000 1 65535\n"]{assert!(parse_ppm16(d).is_err());}}
}

//! Narrow RGBTable subset: 3D, 2..32, encoded sRGB, clip gamut, default amount range.
//! Format evidence: DNG SDK dng_big_table.cpp/h and public RGBTable format research.
//! This is not an Adobe rendering engine.
use lut_core::Lut;
use flate2::{write::ZlibEncoder,read::ZlibDecoder,Compression};
use std::io::{Read,Write};
use md5::{Md5,Digest};
const ALPHABET:&[u8;85]=b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ.-:+=^!/*?`'|()[]{}@%$#";
const MAX_RAW:usize=48+6*32*32*32;
const MAX_TEXT:usize=2*MAX_RAW;
fn encode85(bytes:&[u8])->String{
 let mut out=String::new();
 for chunk in bytes.chunks(4){
  let mut buf=[0;4];buf[..chunk.len()].copy_from_slice(chunk);
  let mut v=u32::from_le_bytes(buf);
  for _ in 0..chunk.len()+1{out.push(ALPHABET[(v%85)as usize]as char);v/=85;}
 }
 out
}
fn decode85(s:&str)->Result<Vec<u8>,String>{
 if s.len()>MAX_TEXT||s.len()%5==1{return Err("invalid RGBTable text length".into());}
 let mut out=Vec::new();
 for c in s.as_bytes().chunks(5){
  let mut v=0u64;let mut m=1u64;
  for b in c{let i=ALPHABET.iter().position(|x|x==b).ok_or("invalid RGBTable alphabet")?;v+=i as u64*m;m*=85;}
  let n=c.len()-1;
  if n==4&&v>u32::MAX as u64{return Err("base85 overflow".into());}
  out.extend_from_slice(&(v as u32).to_le_bytes()[..n]);
 }
 if encode85(&out)!=s{return Err("noncanonical base85".into());}
 Ok(out)
}
fn id(raw:&[u8])->String{format!("{:x}",Md5::digest(raw))}
fn u32_at(b:&[u8],i:usize)->u32{u32::from_le_bytes(b[i..i+4].try_into().unwrap())}
fn ramp(i:usize,n:usize)->u16{((i*65535+n/2)/(n-1))as u16}
fn check(l:&Lut)->Result<(),String>{
 if !(2..=32).contains(&l.size())||l.domain()!=([0.;3],[1.;3])||l.samples().iter().flatten().any(|v|!(0. ..=1.).contains(v)){
  return Err("RGBTable requires 2..32 unit-domain bounded RGB LUT".into());
 }Ok(())
}
pub fn encode(l:&Lut)->Result<(String,String),String>{
 let meta=TableMetadata{dimensions:3,divisions:l.size(),primaries:0,gamma:1,gamut:0,min_amount:0.,max_amount:2.,flags:None,table_md5:String::new()};
 encode_native(l,&meta)
}
/// Serialize native samples without transforming or clipping their color space.
pub fn encode_native(l:&Lut,meta:&TableMetadata)->Result<(String,String),String>{
 check(l)?;let n=l.size();
 if meta.dimensions!=3||meta.divisions!=n||meta.primaries>4||meta.gamma>4||meta.gamut>1||
 !meta.min_amount.is_finite()||!meta.max_amount.is_finite()||!(0. ..=1.).contains(&meta.min_amount)||meta.max_amount<1.{
  return Err("invalid native table metadata".into());
 }
 let mut raw=Vec::with_capacity(48+6*n.pow(3));
 for x in [1u32,1,3,n as u32]{raw.extend(x.to_le_bytes());}
 for r in 0..n{for g in 0..n{for b in 0..n{
  let q=l.samples()[r+n*g+n*n*b];
  for (j,i) in [r,g,b].into_iter().enumerate(){let value=(q[j]as f64*65535.).round()as u16;raw.extend(value.wrapping_sub(ramp(i,n)).to_le_bytes());}
 }}}
 for x in [meta.primaries,meta.gamma,meta.gamut]{raw.extend(x.to_le_bytes());}
 raw.extend(meta.min_amount.to_le_bytes());raw.extend(meta.max_amount.to_le_bytes());
 if let Some(flags)=meta.flags{raw.extend(flags.to_le_bytes());}
 let mut z=ZlibEncoder::new(Vec::new(),Compression::default());z.write_all(&raw).map_err(|e|e.to_string())?;
 let mut packed=(raw.len()as u32).to_le_bytes().to_vec();packed.extend(z.finish().map_err(|e|e.to_string())?);
 Ok((id(&raw),encode85(&packed)))
}
#[derive(Debug,Clone,PartialEq,serde::Serialize,serde::Deserialize)]
pub struct TableMetadata{
 pub dimensions:u32,pub divisions:usize,pub primaries:u32,pub gamma:u32,pub gamut:u32,
 pub min_amount:f64,pub max_amount:f64,pub flags:Option<u32>,pub table_md5:String,
}
impl TableMetadata{
 pub fn display_srgb(&self)->bool{self.primaries==0&&self.gamma==1&&self.gamut==0&&self.flags.unwrap_or(0)==0}
}
/// Decode stored numeric samples in their native table space. Never assume sRGB.
pub fn decode_native(digest:&str,encoded:&str)->Result<(Lut,TableMetadata),String>{
 if digest.len()!=32||!digest.bytes().all(|b|b.is_ascii_hexdigit()){return Err("invalid table identifier".into());}
 let packed=decode85(encoded)?;
 if packed.len()<5{return Err("truncated RGBTable".into());}
 let expected=u32_at(&packed,0)as usize;
 if !(44+6*8..=MAX_RAW).contains(&expected){return Err("invalid decompressed size".into());}
 let mut raw=Vec::with_capacity(expected);
 let mut decoder=ZlibDecoder::new(&packed[4..]);decoder.by_ref().take((expected+1)as u64).read_to_end(&mut raw).map_err(|e|e.to_string())?;
 if raw.len()!=expected||decoder.total_in()as usize!=packed.len()-4||!id(&raw).eq_ignore_ascii_case(digest){return Err("RGBTable size, stream or MD5 mismatch".into());}
 if [u32_at(&raw,0),u32_at(&raw,4),u32_at(&raw,8)]!=[1,1,3]{return Err("unsupported RGBTable version/dimensions".into());}
 let n=u32_at(&raw,12)as usize;
 if !(2..=32).contains(&n)||![44+6*n.pow(3),48+6*n.pow(3)].contains(&raw.len()){return Err("invalid RGBTable grid".into());}
 let foot=16+6*n.pow(3);
 let meta=TableMetadata{dimensions:3,divisions:n,primaries:u32_at(&raw,foot),gamma:u32_at(&raw,foot+4),gamut:u32_at(&raw,foot+8),
 min_amount:f64::from_le_bytes(raw[foot+12..foot+20].try_into().unwrap()),max_amount:f64::from_le_bytes(raw[foot+20..foot+28].try_into().unwrap()),
 flags:if raw.len()==foot+32{Some(u32_at(&raw,foot+28))}else{None},table_md5:id(&raw)};
 if meta.primaries>4||meta.gamma>4||meta.gamut>1||!meta.min_amount.is_finite()||!meta.max_amount.is_finite()||!(0. ..=1.).contains(&meta.min_amount)||meta.max_amount<1.{return Err("invalid RGBTable metadata".into());}
 let mut data=vec![[0.;3];n.pow(3)];let mut off=16;
 for r in 0..n{for g in 0..n{for b in 0..n{
  let q=&mut data[r+n*g+n*n*b];
  for (j,i) in [r,g,b].into_iter().enumerate(){let v=u16::from_le_bytes(raw[off..off+2].try_into().unwrap());off+=2;q[j]=v.wrapping_add(ramp(i,n))as f32/65535.;}
 }}}
 Ok((Lut::new(n,[0.;3],[1.;3],data)?,meta))
}
pub fn decode(digest:&str,encoded:&str)->Result<Lut,String>{
 let (lut,meta)=decode_native(digest,encoded)?;
 if !meta.display_srgb(){return Err("native RGBTable is not supported display sRGB; inspect metadata first".into());}
 Ok(lut)
}
const CRS:&str="http://ns.adobe.com/camera-raw-settings/1.0/";
const RDF:&str="http://www.w3.org/1999/02/22-rdf-syntax-ns#";
fn escape(s:&str)->String{s.replace('&',"&amp;").replace('<',"&lt;").replace('>',"&gt;").replace('"',"&quot;")}
pub fn profile(l:&Lut,name:&str,uuid:&str)->Result<String,String>{
 profile_xml(encode(l)?,name,uuid)
}
/// New experimental Look containing only the native table, not other source XMP settings.
pub fn profile_native(l:&Lut,meta:&TableMetadata,name:&str,uuid:&str)->Result<String,String>{
 if meta.gamut!=0||meta.flags.unwrap_or(0)!=0{return Err("unsupported Look semantics for native profile export".into());}
 profile_xml(encode_native(l,meta)?,name,uuid)
}
fn profile_xml(encoded:(String,String),name:&str,uuid:&str)->Result<String,String>{
 if name.is_empty()||name.chars().count()>80||name.chars().any(char::is_control)||uuid.len()!=32||!uuid.bytes().all(|b|b.is_ascii_hexdigit()){return Err("invalid profile metadata".into());}
 let (id,table)=encoded;let id=id.to_uppercase();
 Ok(format!(r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="{RDF}"><rdf:Description rdf:about="" xmlns:crs="{CRS}" crs:PresetType="Look" crs:UUID="{}" crs:Version="14.3" crs:ProcessVersion="11.0" crs:HasSettings="True" crs:SupportsAmount="True" crs:RequiresRGBTables="False" crs:RGBTable="{id}" crs:Table_{id}="{table}"><crs:Name><rdf:Alt><rdf:li xml:lang="x-default">{}</rdf:li></rdf:Alt></crs:Name><crs:Group><rdf:Alt><rdf:li xml:lang="x-default">PhotoTemplate Experimental</rdf:li></rdf:Alt></crs:Group></rdf:Description></rdf:RDF></x:xmpmeta>"#,uuid.to_uppercase(),escape(name)))
}
/// Extract only the referenced table, not other Adobe adjustments.
pub fn extract_native(xml:&str)->Result<(Lut,TableMetadata),String>{
 if xml.len()>MAX_TEXT+65536{return Err("profile too large".into());}
 let doc=roxmltree::Document::parse(xml).map_err(|e|e.to_string())?;
 let nodes:Vec<_>=doc.descendants().filter(|n|n.has_tag_name((RDF,"Description"))&&n.attribute((CRS,"RGBTable")).is_some()).collect();
 if nodes.len()!=1{return Err("expected exactly one referenced RGBTable".into());}
 let n=nodes[0];let digest=n.attribute((CRS,"RGBTable")).unwrap();
 let key=format!("Table_{digest}");
 let table=n.attribute((CRS,key.as_str())).ok_or("referenced table missing")?;
 decode_native(digest,table)
}
pub fn extract(xml:&str)->Result<Lut,String>{
 let (l,m)=extract_native(xml)?;if !m.display_srgb(){return Err("native RGBTable is not supported display sRGB".into());}Ok(l)
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn base85_partial_and_invalid(){
  for n in 0..32{let b:Vec<_>=(0..n).map(|i|(i*197+251)as u8).collect();assert_eq!(decode85(&encode85(&b)).unwrap(),b);}
  assert!(decode85("0").is_err());assert!(decode85("#####").is_err());
 }
 #[test]fn independent_python_identity_vector(){
  // Generated independently using Python struct, hashlib and zlib; not an Adobe fixture.
  let l=decode("5f212dc5150bf0db8d1cf5f7b4b4d001","71000OcImwBRLy1{X$/w9'=(bLC9YE^|f00Aze88").unwrap();
  for (i,q) in l.samples().iter().enumerate(){assert_eq!(*q,[(i%2)as f32,((i/2)%2)as f32,(i/4)as f32]);}
  assert_eq!(encode(&l).unwrap().0,"5f212dc5150bf0db8d1cf5f7b4b4d001");
 }
 #[test]fn native_metadata_roundtrip(){
  let l=Lut::new(2,[0.;3],[1.;3],(0..8).map(|i|[i as f32/7.,0.25,0.75]).collect()).unwrap();
  for p in 0..5{for g in 0..5{
   let m=TableMetadata{dimensions:3,divisions:2,primaries:p,gamma:g,gamut:0,min_amount:0.25,max_amount:1.75,flags:Some(0),table_md5:String::new()};
   let (id,t)=encode_native(&l,&m).unwrap();let (q,mut got)=decode_native(&id,&t).unwrap();
   assert_eq!(encode_native(&q,&got).unwrap().0,id);got.table_md5.clear();assert_eq!(got,m);
   let x=profile_native(&q,&got,"native",&"a".repeat(32)).unwrap();
   assert_eq!(extract_native(&x).unwrap().1.table_md5,id);
  }}
 }
 #[test]fn asymmetric_order_and_quantization(){
  let l=Lut::new(2,[0.;3],[1.;3],(0..8).map(|i|[i as f32/7.,(7-i)as f32/7.,0.23]).collect()).unwrap();
  let xml=profile(&l,"A & B",&"a".repeat(32)).unwrap();let q=extract(&xml).unwrap();
  assert!(q.samples().iter().flatten().zip(l.samples().iter().flatten()).all(|(x,y)|(x-y).abs()<=0.5/65535.+1e-7));
  let (id,t)=encode(&l).unwrap();assert!(decode(&"0".repeat(32),&t).is_err());
  assert!(decode(&id,&t[..t.len()-2]).is_err());
  assert!(extract(&xml.replace("crs:RGBTable=","crs:Ignored=")).is_err());
 }
}

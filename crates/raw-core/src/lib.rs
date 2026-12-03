//! RAW inspection and conservative Bayer camera-linear diagnostics.
//! No camera-to-display conversion, tone mapping, or color-managed LUT application.
use rawloader::{RawImage,RawImageData,CFA};
use serde::Serialize;
use std::path::Path;

#[derive(Debug,Serialize)]
pub struct Metadata {
    pub make:String,pub model:String,pub width:usize,pub height:usize,pub components:usize,
    pub cfa:String,pub crops:[usize;4],pub blacklevels:[u16;4],pub whitelevels:[u16;4],
    pub wb_coeffs:[Option<f32>;4],pub xyz_to_cam:[[Option<f32>;3];4],
    pub orientation:String,pub data_kind:String,pub sample_count:usize,
}
fn finite(x:f32)->Option<f32>{x.is_finite().then_some(x)}
pub fn decode(path:&Path)->Result<RawImage,String>{
    rawloader::decode_file(path).map_err(|e|format!("RAW decode: {e:?}"))
}
pub fn metadata(r:&RawImage)->Result<Metadata,String>{
    let (kind,len)=match &r.data{RawImageData::Integer(v)=>("integer",v.len()),RawImageData::Float(v)=>("float",v.len())};
    if r.width==0||r.height==0||r.cpp==0||r.width.checked_mul(r.height).and_then(|x|x.checked_mul(r.cpp))!=Some(len){return Err("RAW geometry mismatch".into());}
    Ok(Metadata{make:r.make.clone(),model:r.model.clone(),width:r.width,height:r.height,components:r.cpp,cfa:r.cfa.name.clone(),crops:r.crops,blacklevels:r.blacklevels,whitelevels:r.whitelevels,wb_coeffs:r.wb_coeffs.map(finite),xyz_to_cam:r.xyz_to_cam.map(|v|v.map(finite)),orientation:format!("{:?}",r.orientation),data_kind:kind.into(),sample_count:len})
}
#[derive(Debug)]
pub struct LinearBayer {pub width:usize,pub height:usize,pub rgb:Vec<[f32;3]>}
/// Explicit basic 3x3 same-color neighborhood interpolation. Preserve measured channel.
/// Work on original coordinates so odd crops cannot change CFA phase. White balance
/// is normalized to green; values above 1 are retained (no highlight clipping here).
pub fn bayer_linear(data:&[u16],w:usize,h:usize,cfa:&CFA,crops:[usize;4],black:[u16;4],white:[u16;4],wb:[f32;4])->Result<LinearBayer,String>{
    if w<2||h<2||w.checked_mul(h)!=Some(data.len())||cfa.width!=2||cfa.height!=2{return Err("require integer 2x2 Bayer mosaic".into());}
    let colors=[cfa.color_at(0,0),cfa.color_at(0,1),cfa.color_at(1,0),cfa.color_at(1,1)];
    if colors.iter().any(|&c|c>2)||colors.iter().filter(|&&c|c==0).count()!=1||colors.iter().filter(|&&c|c==1).count()!=2||colors.iter().filter(|&&c|c==2).count()!=1{return Err("unsupported CFA layout".into());}
    if (0..3).any(|i|white[i]<=black[i]||!wb[i].is_finite()||wb[i]<=0.){return Err("invalid levels or camera WB".into());}
    let gains=[wb[0]/wb[1],1.,wb[2]/wb[1]];
    if gains.iter().any(|x|!x.is_finite()||*x>64.){return Err("invalid normalized WB".into());}
    let [top,right,bottom,left]=crops;
    let end_y=h.checked_sub(bottom).ok_or("crop exceeds height")?;
    let end_x=w.checked_sub(right).ok_or("crop exceeds width")?;
    if end_y<=top||end_x<=left||end_y-top<2||end_x-left<2{return Err("invalid active crop".into());}
    let normalized=|y:usize,x:usize|{let c=cfa.color_at(y,x);let v=data[y*w+x];(v.saturating_sub(black[c])as f32/(white[c]-black[c])as f32)*gains[c]};
    let mut rgb=Vec::new();rgb.try_reserve_exact((end_y-top)*(end_x-left)).map_err(|_|"allocation failed")?;
    for y in top..end_y{for x in left..end_x{
        let c=cfa.color_at(y,x);let mut sums=[0.;3];let mut counts=[0u32;3];
        for yy in y.saturating_sub(1).max(top)..=(y+1).min(end_y-1){for xx in x.saturating_sub(1).max(left)..=(x+1).min(end_x-1){
            let k=cfa.color_at(yy,xx);sums[k]+=normalized(yy,xx);counts[k]+=1;
        }}
        if counts.contains(&0){return Err("missing CFA neighbor".into());}
        let mut v=std::array::from_fn(|i|sums[i]/counts[i]as f32);v[c]=normalized(y,x);rgb.push(v);
    }}
    Ok(LinearBayer{width:end_x-left,height:end_y-top,rgb})
}
pub fn camera_linear(r:&RawImage)->Result<LinearBayer,String>{
    metadata(r)?;
    if r.cpp!=1{return Err("non-mosaic RAW unsupported".into());}
    let data=match &r.data{RawImageData::Integer(v)=>v,_=>return Err("float RAW unsupported".into())};
    bayer_linear(data,r.width,r.height,&r.cfa,r.crops,r.blacklevels,r.whitelevels,r.wb_coeffs)
}
#[derive(Debug,Serialize)]
pub struct LinearStats{pub width:usize,pub height:usize,pub min:[f32;3],pub max:[f32;3],pub mean:[f64;3],pub above_one:[usize;3],pub color_space:&'static str}
pub fn stats(im:&LinearBayer)->Result<LinearStats,String>{
    if im.rgb.is_empty()||im.width.checked_mul(im.height)!=Some(im.rgb.len()){return Err("invalid linear image".into());}
    let mut min=[f32::INFINITY;3];let mut max=[f32::NEG_INFINITY;3];let mut sum=[0f64;3];let mut above=[0;3];
    for p in &im.rgb{for i in 0..3{if !p[i].is_finite(){return Err("nonfinite camera sample".into());}min[i]=min[i].min(p[i]);max[i]=max[i].max(p[i]);sum[i]+=p[i]as f64;above[i]+=usize::from(p[i]>1.);}}
    Ok(LinearStats{width:im.width,height:im.height,min,max,mean:sum.map(|v|v/im.rgb.len()as f64),above_one:above,color_space:"camera_linear_rgb_not_display_srgb"})
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn all_bayer_phases_and_odd_crop(){
    for pattern in ["RGGB","BGGR","GRBG","GBRG"]{
        let c=CFA::new(pattern);let v:Vec<u16>=(0..36).map(|i|[300,500,700][c.color_at(i/6,i%6)]).collect();
        let im=bayer_linear(&v,6,6,&c,[1,1,1,1],[100;4],[1100;4],[2.,1.,0.5,1.]).unwrap();
        assert_eq!((im.width,im.height),(4,4));
        for p in im.rgb{for i in 0..3{assert!((p[i]-[0.4,0.4,0.3][i]).abs()<1e-6);}}
    }
 }
 #[test]fn preserve_highlights_and_reject_bad_inputs(){
    let c=CFA::new("RGGB");let data=vec![1000;16];
    let im=bayer_linear(&data,4,4,&c,[0;4],[0;4],[1000;4],[2.,1.,1.,1.]).unwrap();
    assert_eq!(stats(&im).unwrap().above_one,[16,0,0]);
    assert!(bayer_linear(&data,4,4,&c,[0;4],[1000;4],[1000;4],[1.;4]).is_err());
    assert!(bayer_linear(&data,4,4,&c,[4,0,0,0],[0;4],[1000;4],[1.;4]).is_err());
 }
}

pub mod develop;

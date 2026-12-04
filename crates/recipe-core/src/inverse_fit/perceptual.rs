//! CIEDE2000 with unit weights; RGB conversion assumes encoded sRGB, D65 white.
//! No profile detection, HDR conversion or viewing-condition simulation.
pub fn srgb_lab(rgb:[f64;3])->Result<[f64;3],String>{
    if rgb.iter().any(|x|!x.is_finite()||!(-1e-6..=1.+1e-6).contains(x)){return Err("invalid sRGB".into());}
    let [r,g,b]=rgb.map(|x|{let x=x.clamp(0.,1.);if x<=0.04045{x/12.92}else{((x+0.055)/1.055).powf(2.4)}});
    let xyz=[(0.4124564*r+0.3575761*g+0.1804375*b)/0.95047,
        0.2126729*r+0.7151522*g+0.0721750*b,
        (0.0193339*r+0.1191920*g+0.9503041*b)/1.08883];
    let [x,y,z]=xyz.map(|v|if v>216./24389.{v.cbrt()}else{(24389./27.*v+16.)/116.});
    Ok([116.*y-16.,500.*(x-y),200.*(y-z)])
}
pub fn delta_e2000(lab1:[f64;3],lab2:[f64;3])->Result<f64,String>{
    if lab1.iter().chain(&lab2).any(|x|!x.is_finite()||x.abs()>1000.){return Err("invalid Lab".into());}
    let [l1,a1,b1]=lab1;let [l2,a2,b2]=lab2;
    let c=(a1.hypot(b1)+a2.hypot(b2))/2.;
    let q=c.powi(7);let g=0.5*(1.-(q/(q+25f64.powi(7))).sqrt());
    let a1=(1.+g)*a1;let a2=(1.+g)*a2;
    let c1=a1.hypot(b1);let c2=a2.hypot(b2);
    let hue=|a:f64,b:f64|if a==0.&&b==0.{0.}else{b.atan2(a).to_degrees().rem_euclid(360.)};
    let h1=hue(a1,b1);let h2=hue(a2,b2);
    let dl=l2-l1;let dc=c2-c1;
    let dh=if c1*c2==0.{0.}else if (h2-h1).abs()<=180.{h2-h1}else if h2>h1{h2-h1-360.}else{h2-h1+360.};
    let dh=2.*(c1*c2).sqrt()*(dh/2.).to_radians().sin();
    let l=(l1+l2)/2.;let c=(c1+c2)/2.;
    let h=if c1*c2==0.{h1+h2}else if (h1-h2).abs()<=180.{(h1+h2)/2.}else if h1+h2<360.{(h1+h2+360.)/2.}else{(h1+h2-360.)/2.};
    let cos=|x:f64|x.to_radians().cos();
    let t=1.-0.17*cos(h-30.)+0.24*cos(2.*h)+0.32*cos(3.*h+6.)-0.20*cos(4.*h-63.);
    let sl=1.+0.015*(l-50.).powi(2)/(20.+(l-50.).powi(2)).sqrt();
    let sc=1.+0.045*c;let sh=1.+0.015*c*t;
    let theta=30.*(-((h-275.)/25.).powi(2)).exp();
    let q=c.powi(7);let rt=-2.*(q/(q+25f64.powi(7))).sqrt()*(2.*theta).to_radians().sin();
    let (x,y,z)=(dl/sl,dc/sc,dh/sh);
    Ok((x*x+y*y+z*z+rt*y*z).max(0.).sqrt())
}
pub fn srgb_delta_e(a:[f64;3],b:[f64;3])->Result<f64,String>{delta_e2000(srgb_lab(a)?,srgb_lab(b)?)}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn reference_pairs(){
        // Sharma et al. (2005), supplementary CIEDE2000 test pairs, rounded expected values.
        let pairs=[
            ([50.,2.6772,-79.7751],[50.,0.,-82.7485],2.0425),
            ([50.,3.1571,-77.2803],[50.,0.,-82.7485],2.8615),
            ([50.,2.8361,-74.0200],[50.,0.,-82.7485],3.4412),
            ([50.,-1.3802,-84.2814],[50.,0.,-82.7485],1.0000),
            ([50.,0.,0.],[50.,-1.,2.],2.3669),
            ([50.,2.49,-0.001],[50.,-2.49,0.0009],7.1792),
            ([50.,2.49,-0.001],[50.,-2.49,0.0011],7.2195)
        ];
        for (a,b,e) in pairs{
            assert!((delta_e2000(a,b).unwrap()-e).abs()<0.0001);
            assert!((delta_e2000(b,a).unwrap()-e).abs()<0.0001);
        }
        assert_eq!(srgb_delta_e([0.3;3],[0.3;3]).unwrap(),0.);
        let white=srgb_lab([1.;3]).unwrap();
        assert!((white[0]-100.).abs()<0.001&&white[1].abs()<0.001&&white[2].abs()<0.001);
        assert!(srgb_lab([f64::NAN,0.,0.]).is_err());
        assert!(srgb_lab([1.001,0.,0.]).is_err());
        assert_eq!(srgb_lab([1.0000002,-0.0000002,0.]).unwrap(),srgb_lab([1.,0.,0.]).unwrap());
    }
}

//! Deterministic display-RGB approximation, not recovery of original editor settings.
use super::{Band, Curves, Parameters};
use lut_core::Lut;
pub mod persistence;
pub mod perceptual;

#[derive(Debug, Clone, Copy)]
pub struct ErrorStats {
    pub channels: usize,
    pub rmse: f64,
    pub mean_absolute: f64,
    pub p95_absolute: f64,
    pub max_absolute: f64,
}
#[derive(Debug, Clone)]
pub struct FitResult {
    pub parameters: Parameters,
    pub training: ErrorStats,
    pub validation: ErrorStats,
    pub validation_compensated: ErrorStats,
    /// Signed RGB correction indexed by ORIGINAL input RGB, not a composable output LUT.
    pub residual: Lut,
}
impl FitResult {
    pub fn apply(&self, rgb: [f64; 3], strength: f64) -> Result<[f64; 3], String> {
        if !strength.is_finite() || !(0. ..=1.).contains(&strength) {
            return Err("invalid residual strength".into());
        }
        let base = self.parameters.transform(rgb)?;
        let delta = self.residual.sample(rgb.map(|x| x as f32))?;
        Ok(std::array::from_fn(|i| (base[i] + strength * delta[i] as f64).clamp(0.,1.)))
    }
}

type Sample = ([f64; 3], [f64; 3]);
fn points(lut: &Lut, n: usize, centered: bool) -> Result<Vec<Sample>, String> {
    let mut out = Vec::with_capacity(n.pow(3));
    let coord = |i: usize| if centered { (i as f64 + 0.5) / n as f64 } else { i as f64 / (n-1) as f64 };
    for b in 0..n { for g in 0..n { for r in 0..n {
        let x = [coord(r), coord(g), coord(b)];
        out.push((x, lut.sample(x.map(|v| v as f32))?.map(|v| v as f64)));
    }}}
    Ok(out)
}
fn model(v: &[f64], stage: usize) -> Parameters {
    let mut p = Parameters {
        exposure: v[0], contrast: v[1], saturation: v[2], lift: v[3],
        gain: [v[4],v[5],v[6]], shadows: [0.;3], highlights: [0.;3],
        curves: Curves::default(), hsl: vec![], skin_protection: 0.,
    };
    if stage >= 1 {
        // Shared curve with fixed endpoints and ordered interior knots.
        p.curves.all = Some(vec![[0.,0.],[0.25,v[7]],[0.5,v[8]],[0.75,v[9]],[1.,1.]]);
    }
    if stage >= 2 {
        p.hsl = (0..6).map(|i| Band { center: i as f64 * 60., width: 60.,
            hue: v[10+3*i], saturation: v[11+3*i], lightness: v[12+3*i] }).collect();
    }
    if stage >= 3 {
        p.shadows=[v[28],v[29],v[30]];
        p.highlights=[v[31],v[32],v[33]];
    }
    if stage >= 4 {
        let channel=|i:usize| vec![[0.,0.],[0.25,v[i]],[0.5,v[i+1]],[0.75,v[i+2]],[1.,1.]];
        p.curves.r=Some(channel(34));
        p.curves.g=Some(channel(37));
        p.curves.b=Some(channel(40));
    }
    p
}
fn loss(p: &Parameters, samples: &[Sample]) -> f64 {
    samples.iter().map(|(x,y)| {
        let q = p.transform_unchecked(*x);
        (0..3).map(|i| (q[i]-y[i]).powi(2)).sum::<f64>()
    }).sum::<f64>() / (3*samples.len()) as f64
}
fn stats(samples: &[Sample], mut predict: impl FnMut([f64;3]) -> Result<[f64;3],String>) -> Result<ErrorStats,String> {
    let mut errors=Vec::with_capacity(3*samples.len());
    for (x,y) in samples { let q=predict(*x)?; for i in 0..3 {errors.push((q[i]-y[i]).abs());} }
    errors.sort_by(f64::total_cmp);
    let n=errors.len();
    Ok(ErrorStats { channels:n, rmse:(errors.iter().map(|e|e*e).sum::<f64>()/n as f64).sqrt(),
        mean_absolute:errors.iter().sum::<f64>()/n as f64,
        p95_absolute:errors[((0.95*n as f64).ceil() as usize).saturating_sub(1)],
        max_absolute:errors[n-1] })
}
/// Fit a unit-domain, bounded display RGB LUT. Training lattice and offset validation
/// are disjoint; validation measures interpolation fidelity, not original-photo accuracy.
pub fn fit(lut: &Lut, residual_size: usize) -> Result<FitResult,String> {
    if lut.domain()!=([0.;3],[1.;3]) || lut.samples().iter().flatten().any(|x| !(0. ..=1.).contains(x)) {
        return Err("only unit-domain bounded display RGB LUTs supported".into());
    }
    if ![17,33,65].contains(&residual_size) {return Err("unsupported residual resolution".into());}
    let train=points(lut,9,false)?;
    let holdout=points(lut,16,true)?;
    let mut v=vec![0.,1.,1.,0.,1.,1.,1.,0.25,0.5,0.75];
    v.resize(28,0.);
    let neutral=v.clone();
    let mut bounds=vec![(-2.,2.,0.25),(0.2,2.,0.2),(0.,2.,0.2),(0.,0.25,0.05)];
    bounds.extend([(0.5,1.5,0.1);3]);
    bounds.extend([(0.,1.,0.08);3]);
    for _ in 0..6 {bounds.extend([(-45.,45.,8.),(-1.,1.,0.15),(-0.3,0.3,0.04)]);}
    // Weak neutral prior discourages arbitrary equivalent parameter combinations.
    let objective=|v:&[f64],stage| {
        loss(&model(v,stage),&train) + 1e-7*v.iter().zip(&neutral).enumerate()
            .map(|(i,(x,y))| ((x-y)/bounds[i].2).powi(2)).sum::<f64>()
    };
    for (stage,count) in [(0,7),(1,10),(2,28)] {
        let mut best=objective(&v,stage);
        for level in 0..7 {
            for _ in 0..3 {
                let mut changed=false;
                for i in 0..count {
                    let old=v[i];
                    let (lo,hi,step)=bounds[i];
                    let (lo,hi)=if (7..=9).contains(&i) {
                        (if i==7 {lo} else {v[i-1]},if i==9 {hi} else {v[i+1]})
                    } else {(lo,hi)};
                    let mut selected=old;
                    for sign in [-1.,1.] {
                        v[i]=(old+sign*step*0.5f64.powi(level)).clamp(lo,hi);
                        let value=objective(&v,stage);
                        if value+1e-15<best {best=value;selected=v[i];changed=true;}
                    }
                    v[i]=selected;
                }
                if !changed {break;}
            }
        }
    }
    let parameters=model(&v,2);
    finish(lut,residual_size,parameters,&train,&holdout)
}
fn finish(lut:&Lut,residual_size:usize,parameters:Parameters,train:&[Sample],holdout:&[Sample])->Result<FitResult,String>{
    parameters.validate()?;
    let training=stats(train,|x|Ok(parameters.transform_unchecked(x)))?;
    let validation=stats(holdout,|x|Ok(parameters.transform_unchecked(x)))?;
    let residual=build_residual(lut,&parameters,residual_size)?;
    let validation_compensated=stats(holdout,|x|{
        let p=parameters.transform_unchecked(x);
        let d=residual.sample(x.map(|v|v as f32))?;
        Ok(std::array::from_fn(|i|(p[i]+d[i] as f64).clamp(0.,1.)))
    })?;
    Ok(FitResult{parameters,training,validation,validation_compensated,residual})
}


 /// Rebuild a signed residual directly against the source, never by upsampling a prior residual.
 pub fn build_residual(lut:&Lut,parameters:&Parameters,n:usize)->Result<Lut,String>{
    parameters.validate()?;
    if ![17,33,65].contains(&n){return Err("unsupported residual resolution".into());}
    if lut.domain()!=([0.;3],[1.;3]) || lut.samples().iter().flatten().any(|x|!(0. ..=1.).contains(x)){
        return Err("only unit-domain bounded display RGB LUTs supported".into());
    }
    Lut::new(n,[0.;3],[1.;3],points(lut,n,false)?.into_iter().map(|(x,y)|{
        let p=parameters.transform_unchecked(x);
        std::array::from_fn(|i|(y[i]-p[i]) as f32)
    }).collect())
 }

/// V2 warm-starts from V1, expands to 43 coordinates and jointly refines.
/// Only training data chooses the candidate; holdout is report-only.
pub fn fit_v2(lut:&Lut,residual_size:usize)->Result<FitResult,String>{
    let baseline=fit(lut,residual_size)?;
    let train=points(lut,9,false)?;
    let holdout=points(lut,16,true)?;
    let p=&baseline.parameters;
    let c=p.curves.all.as_ref().ok_or("missing V1 curve")?;
    let mut v=vec![p.exposure,p.contrast,p.saturation,p.lift,p.gain[0],p.gain[1],p.gain[2],c[1][1],c[2][1],c[3][1]];
    for h in &p.hsl {v.extend([h.hue,h.saturation,h.lightness]);}
    v.extend([0.;6]);
    for _ in 0..3 {v.extend([0.25,0.5,0.75]);}
    let mut neutral=vec![0.,1.,1.,0.,1.,1.,1.,0.25,0.5,0.75];
    neutral.resize(34,0.);
    for _ in 0..3 {neutral.extend([0.25,0.5,0.75]);}
    let mut bounds=vec![(-2.,2.,0.16),(0.2,2.,0.12),(0.,2.,0.12),(0.,0.25,0.025)];
    bounds.extend([(0.5,1.5,0.06);3]);
    bounds.extend([(0.,1.,0.04);3]);
    for _ in 0..6 {bounds.extend([(-45.,45.,4.),(-1.,1.,0.08),(-0.3,0.3,0.025)]);}
    bounds.extend([(-0.2,0.2,0.025);6]);
    bounds.extend([(0.,1.,0.04);9]);
    let objective=|v:&[f64],stage|loss(&model(v,stage),&train)+1e-8*v.iter().zip(&neutral).enumerate()
        .map(|(i,(x,y))|((x-y)/bounds[i].2).powi(2)).sum::<f64>();
    let mut selected=p.clone();
    let mut selected_loss=loss(p,&train);
    for (stage,count) in [(3,34),(4,43)]{
        let mut best=objective(&v,stage);
        for level in 0..7{
            for _ in 0..4{
                let mut changed=false;
                for i in 0..count{
                    let old=v[i];
                    let (mut lo,mut hi,step)=bounds[i];
                    let start=if (7..10).contains(&i){Some(7)}else if i>=34{Some(34+3*((i-34)/3))}else{None};
                    if let Some(s)=start{
                        if i>s{lo=v[i-1];}
                        if i<s+2{hi=v[i+1];}
                    }
                    let mut choice=old;
                    for sign in [-1.,1.]{
                        v[i]=(old+sign*step*0.5f64.powi(level)).clamp(lo,hi);
                        let score=objective(&v,stage);
                        if score+1e-15<best{best=score;choice=v[i];changed=true;}
                    }
                    v[i]=choice;
                }
                if !changed{break;}
            }
        }
        let candidate=model(&v,stage);
        let error=loss(&candidate,&train);
        if error<selected_loss{selected_loss=error;selected=candidate;}
    }
    finish(lut,residual_size,selected,&train,&holdout)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(f: impl Fn([f32;3])->[f32;3])->Lut {
        let n=17;
        let data=(0..n*n*n).map(|i|f([(i%n)as f32/16.,((i/n)%n)as f32/16.,(i/n/n)as f32/16.])).collect();
        Lut::new(n,[0.;3],[1.;3],data).unwrap()
    }
    #[test] fn identity() {
        let l=fixture(|x|x);let r=fit(&l,17).unwrap();
        assert!(r.validation.rmse<1e-6);
        assert!(r.validation_compensated.rmse<1e-6);
        assert_eq!(r.training.channels,2187);
        assert_eq!(r.validation.channels,12288);
        assert!(r.apply([0.3,0.6,0.8],f64::NAN).is_err());
    }
    #[test] fn cross_channel_residual() {
        let l=fixture(|[r,g,b]|[0.7*r+0.3*b,g,0.8*b+0.2*g]);
        let r=fit(&l,17).unwrap();
        assert!(r.validation_compensated.rmse<r.validation.rmse);
        assert!(r.validation_compensated.rmse<0.02);
        let p=[0.25,0.5,0.75];let expected=l.sample(p.map(|x|x as f32)).unwrap();
        let actual=r.apply(p,1.).unwrap();
        assert!((0..3).all(|i|(actual[i]-expected[i] as f64).abs()<1e-6));
    }
    #[test] fn v2_shadow_and_channel_curve(){
        let mut p=super::super::catalog().unwrap().recipes[0].parameters.clone();
        p.shadows=[0.04,-0.03,0.08];
        p.highlights=[0.09,0.01,-0.04];
        p.curves.r=Some(vec![[0.,0.],[0.25,0.16],[0.5,0.56],[0.75,0.83],[1.,1.]]);
        let l=p.generate(33).unwrap();
        let a=fit(&l,17).unwrap();
        let b=fit_v2(&l,17).unwrap();
        assert!(b.training.rmse<=a.training.rmse+1e-12);
        b.parameters.validate().unwrap();
        assert!(b.validation.rmse.is_finite());
        assert!(b.validation_compensated.rmse.is_finite());
    }
    #[test] fn rejects_unsupported() {
        assert!(fit(&fixture(|_|[1.1;3]),17).is_err());
        assert!(fit(&fixture(|x|x),16).is_err());
    }
}

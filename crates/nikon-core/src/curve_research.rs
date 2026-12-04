//! Read-only candidate comparison. No model selection is applied to native editing.
use super::*;
use std::{path::{Path,PathBuf},fs};
#[derive(Default,Serialize)]
struct Stats{curves:usize,exact:usize,within_one:usize,samples:usize,max_abs:u16,rmse:f64,#[serde(skip)]sum:f64}
impl Stats{fn add(&mut self,a:&[u16],b:&[u16]){assert_eq!(a.len(),b.len());let mut max=0;for(&x,&y)in a.iter().zip(b){let d=x.abs_diff(y);max=max.max(d);self.sum+=f64::from(d).powi(2);self.samples+=1;}self.curves+=1;self.exact+=usize::from(max==0);self.within_one+=usize::from(max<=1);self.max_abs=self.max_abs.max(max);self.rmse=(self.sum/self.samples as f64).sqrt();}}
fn spline(x:&[f64],y:&[f64],kind:&str)->Vec<f64>{
 let n=x.len();let h:Vec<_>=x.windows(2).map(|p|p[1]-p[0]).collect();let d:Vec<_>=y.windows(2).zip(&h).map(|(p,h)|(p[1]-p[0])/h).collect();
 let mut a=vec![vec![0.;n+1];n];
 if kind=="not_a_knot"&&n>=4{a[0][0]=-h[1];a[0][1]=h[0]+h[1];a[0][2]=-h[0];a[n-1][n-3]=-h[n-2];a[n-1][n-2]=h[n-3]+h[n-2];a[n-1][n-1]=-h[n-3];}
 else if kind=="clamped_secant"||kind=="clamped_zero"{let s=if kind=="clamped_zero"{0.}else{d[0]};let t=if kind=="clamped_zero"{0.}else{d[n-2]};a[0][0]=2.*h[0];a[0][1]=h[0];a[0][n]=6.*(d[0]-s);a[n-1][n-2]=h[n-2];a[n-1][n-1]=2.*h[n-2];a[n-1][n]=6.*(t-d[n-2]);}
 else{a[0][0]=1.;a[n-1][n-1]=1.;}
 for i in 1..n-1{a[i][i-1]=h[i-1];a[i][i]=2.*(h[i-1]+h[i]);a[i][i+1]=h[i];a[i][n]=6.*(d[i]-d[i-1]);}
 for i in 0..n{let p=(i..n).max_by(|&j,&k|a[j][i].abs().total_cmp(&a[k][i].abs())).unwrap();a.swap(i,p);let z=a[i][i];assert!(z.abs()>1e-12);for j in i..=n{a[i][j]/=z;}let row=a[i].clone();for k in 0..n{if k==i{continue;}let z=a[k][i];for j in i..=n{a[k][j]-=z*row[j];}}}
 a.into_iter().map(|r|r[n]).collect()
}
fn pchip(x:&[f64],y:&[f64])->Vec<f64>{
 let n=x.len();let h:Vec<_>=x.windows(2).map(|p|p[1]-p[0]).collect();let d:Vec<_>=y.windows(2).zip(&h).map(|(p,h)|(p[1]-p[0])/h).collect();if n==2{return vec![d[0];2];}
 let mut m=vec![0.;n];for i in 1..n-1{if d[i-1]*d[i]>0.{let a=2.*h[i]+h[i-1];let b=h[i]+2.*h[i-1];m[i]=(a+b)/(a/d[i-1]+b/d[i]);}}
 let end=|h0:f64,h1:f64,d0:f64,d1:f64|{let z=((2.*h0+h1)*d0-h0*d1)/(h0+h1);if z*d0<=0.{0.}else if d0*d1<0.&&z.abs()>3.*d0.abs(){3.*d0}else{z}};
 m[0]=end(h[0],h[1],d[0],d[1]);m[n-1]=end(h[n-2],h[n-3],d[n-2],d[n-3]);m
}
fn predict(raw:&[u8],kind:&str)->Vec<u16>{
 let n=raw[8]as usize;let x:Vec<_>=raw[9..9+2*n].chunks_exact(2).map(|p|f64::from(p[0])).collect();let y:Vec<_>=raw[9..9+2*n].chunks_exact(2).map(|p|f64::from(p[1])).collect();
 let m=if kind=="pchip"{pchip(&x,&y)}else{spline(&x,&y,kind)};
 let gamma=f64::from(raw[6])+f64::from(raw[7])/100.;
 (0..257).map(|j|{let p=((j as f64*255./256.-f64::from(raw[2]))/f64::from(raw[3]-raw[2])).clamp(0.,1.).powf(1./gamma)*255.;
 let v=if p<=x[0]{y[0]}else if p>=x[n-1]{y[n-1]}else{let i=(0..n-1).find(|&i|p<=x[i+1]).unwrap();let h=x[i+1]-x[i];let t=(p-x[i])/h;let s=1.-t;
 if kind=="linear"{s*y[i]+t*y[i+1]}else if kind=="pchip"{(2.*t.powi(3)-3.*t*t+1.)*y[i]+(t.powi(3)-2.*t*t+t)*h*m[i]+(-2.*t.powi(3)+3.*t*t)*y[i+1]+(t.powi(3)-t*t)*h*m[i+1]}else{s*y[i]+t*y[i+1]+((s.powi(3)-s)*m[i]+(t.powi(3)-t)*m[i+1])*h*h/6.}};
 let z=(f64::from(raw[4])+f64::from(raw[5]-raw[4])*(v/255.).clamp(0.,1.))/255.;(z.clamp(0.,1.)*32767.).round_ties_even()as u16}).collect()
}
fn files(root:&Path,out:&mut Vec<PathBuf>){for e in fs::read_dir(root).unwrap(){let e=e.unwrap();let t=e.file_type().unwrap();let p=e.path();if t.is_dir()&&e.file_name()!=".git"{files(&p,out);}else if t.is_file()&&fs::read(&p).is_ok_and(|b|b.starts_with(MAGIC)){out.push(p);}}}
#[test]#[ignore="requires pinned corpus"]
fn pinned_curve_candidates(){
 let root=PathBuf::from(std::env::var("NIKON_CORPUS").unwrap());let output=PathBuf::from(std::env::var("NIKON_CURVE_AUDIT").unwrap());let mut paths=vec![];files(&root,&mut paths);
 let mut all=BTreeMap::<String,Stats>::new();let mut residual=BTreeMap::<String,Stats>::new();let mut groups=BTreeMap::<String,usize>::new();let mut exact_union=0;let mut best=BTreeMap::<String,usize>::new();
 let names=["natural","linear","pchip","clamped_secant","clamped_zero","not_a_knot"];
 for p in paths{let c=Container::parse(&fs::read(p).unwrap()).unwrap();if c.inspect().unwrap()["semantic_status"]!="flexible_color"{continue;}let Some(raw)=c.one(2).unwrap()else{continue;};let baseline=c.predicted_lut().unwrap();let stored:Vec<_>=raw[64..].chunks_exact(2).map(|p|u16::from_be_bytes([p[0],p[1]])).collect();
 let mismatch=baseline!=stored;if mismatch{*groups.entry(format!("header={};points={}",hex(&raw[..8]),raw[8])).or_default()+=1;}
 let mut errors=vec![];let mut any=false;
 for name in names{let v=if name=="natural"{baseline.clone()}else{predict(raw,name)};let error:f64=v.iter().zip(&stored).map(|(&x,&y)|f64::from(x.abs_diff(y)).powi(2)).sum();if error==0.{any=true;}errors.push((name,error));all.entry(name.into()).or_default().add(&stored,&v);if mismatch{residual.entry(name.into()).or_default().add(&stored,&v);}}
 if any{exact_union+=1;}if mismatch{errors.sort_by(|a,b|a.1.total_cmp(&b.1));*best.entry(errors[0].0.into()).or_default()+=1;}
 }
 assert_eq!(all["natural"].curves,139);assert_eq!(all["natural"].exact,103);assert_eq!(residual["natural"].curves,36);
 let report=json!({"algorithm_candidates":all,"baseline_mismatch_subset":residual,"mismatch_header_point_groups":groups,"best_candidate_on_mismatch":best,"any_candidate_exact":exact_union,"in_sample_only":true,"production_algorithm_changed":false});
 fs::create_dir_all(output.parent().unwrap()).unwrap();fs::write(output,serde_json::to_vec_pretty(&report).unwrap()).unwrap();println!("Nikon curve candidate audit: {report}");
}

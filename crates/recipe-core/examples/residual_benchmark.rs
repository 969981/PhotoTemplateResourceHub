use recipe_core::{catalog,inverse_fit::{fit_v2,build_residual,persistence::EditableFit}};
use serde_json::json;
fn main()->Result<(),Box<dyn std::error::Error>>{
    let mut rows=Vec::new();
    let mut sums=[[0.;2];3];
    let mut worst=[[0f64;2];3];
    let mut improved=[0usize;2];
    let recipes=catalog()?.recipes;
    assert_eq!(recipes.len(),100);
    for recipe in recipes{
        let source=recipe.parameters.generate(33)?;
        let fit=fit_v2(&source,17)?;
        let mut results=Vec::new();
        let mut previous=None;
        for (i,n) in [17,33,65].into_iter().enumerate(){
            let original=EditableFit{parameters:fit.parameters.clone(),residual:build_residual(&source,&fit.parameters,n)?};
            let bytes=original.encode()?;
            let restored=EditableFit::decode(&bytes)?;
            assert_eq!(original.residual,restored.residual);
            let mut sum=[0.;2];
            let mut max=[0f64;2];
            let mut roundtrip_max=0f64;
            // 23^3 offset grid independent of all residual lattices.
            for b in 0..23{for g in 0..23{for r in 0..23{
                let x=[r,g,b].map(|v|(v as f64+0.37)/23.);
                let target=source.sample(x.map(|v|v as f32))?.map(|v|v as f64);
                let truth=recipe.parameters.transform(x)?;
                let actual=restored.apply(x,1.)?;
                let before=original.apply(x,1.)?;
                for k in 0..3{
                    roundtrip_max=roundtrip_max.max((actual[k]-before[k]).abs());
                    for (j,y) in [target,truth].into_iter().enumerate(){
                        let e=(actual[k]-y[k]).abs();sum[j]+=e*e;max[j]=max[j].max(e);
                    }
                }
            }}}
            assert!(roundtrip_max<1e-12);
            let rmse=sum.map(|s|(s/(3*23usize.pow(3)) as f64).sqrt());
            if let Some(p)=previous{if rmse[0]<p{improved[i-1]+=1;}}
            previous=Some(rmse[0]);
            for j in 0..2{sums[i][j]+=rmse[j];worst[i][j]=worst[i][j].max(rmse[j]);}
            eprintln!("{} grid={} lut_rmse={:.8} analytical_rmse={:.8} bytes={} roundtrip_max={:.12}",recipe.id,n,rmse[0],rmse[1],bytes.len(),roundtrip_max);
            results.push(json!({"grid":n,"bytes":bytes.len(),"lut_rmse":rmse[0],"analytical_rmse":rmse[1],
                "lut_max":max[0],"analytical_max":max[1],"roundtrip_max":roundtrip_max}));
        }
        rows.push(json!({"id":recipe.id,"results":results}));
    }
    let aggregates:Vec<_>=[17,33,65].into_iter().enumerate().map(|(i,n)|json!({"grid":n,
        "mean_lut_rmse":sums[i][0]/rows.len() as f64,"mean_analytical_rmse":sums[i][1]/rows.len() as f64,
        "worst_lut_rmse":worst[i][0],"worst_analytical_rmse":worst[i][1]})).collect();
    let report=json!({"schema_version":1,"recipes":rows.len(),"packages_tested":rows.len()*3,"validation_grid":23,
        "validation_offset":0.37,"source_grid":33,"improved_17_to_33":improved[0],"improved_33_to_65":improved[1],
        "aggregates":aggregates,"results":rows});
    let out=std::env::args().nth(1).ok_or("usage: residual_benchmark OUTPUT.json")?;
    std::fs::write(out,serde_json::to_string_pretty(&report)?)?;
    Ok(())
}

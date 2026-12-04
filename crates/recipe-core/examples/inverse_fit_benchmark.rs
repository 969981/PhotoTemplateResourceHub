use recipe_core::{catalog, inverse_fit::{fit, fit_v2, ErrorStats}};
use serde_json::{json, Value};
use std::collections::HashSet;

fn metrics(s: ErrorStats) -> Value {
    json!({"channels":s.channels,"rmse":s.rmse,"mae":s.mean_absolute,
           "p95_absolute":s.p95_absolute,"max_absolute":s.max_absolute})
}
fn summarize(values: &[f64]) -> Value {
    let mut v=values.to_vec();
    v.sort_by(f64::total_cmp);
    let n=v.len();
    json!({"mean":v.iter().sum::<f64>()/n as f64,"median":(v[(n-1)/2]+v[n/2])/2.,
           "p95":v[((0.95*n as f64).ceil() as usize)-1],"max":v[n-1]})
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let recipes=catalog()?.recipes;
    assert_eq!(recipes.len(),100,"catalog coverage changed");
    let mut seen=HashSet::new();
    let mut rows=Vec::new();
    let mut pure=Vec::new();
    let mut compensated=Vec::new();
    let mut analytical=Vec::new();
    let mut improved=0usize;
    let mut v1_pure=Vec::new();
    let mut v1_compensated=Vec::new();
    let mut v2_pure_improved=0usize;
    let mut v2_comp_improved=0usize;
    for recipe in recipes {
        assert!(seen.insert(recipe.id.clone()),"duplicate recipe ID");
        let lut=recipe.parameters.generate(33)?;
        // Fitter receives only the LUT, never the source parameters.
        let baseline=fit(&lut,17)?;
        let result=fit_v2(&lut,17)?;
        assert!(result.training.rmse<=baseline.training.rmse+1e-12);
        let old_a=baseline.validation.rmse;
        let old_b=baseline.validation_compensated.rmse;
        v1_pure.push(old_a); v1_compensated.push(old_b);
        let a=result.validation.rmse;
        let b=result.validation_compensated.rmse;
        assert!(a.is_finite() && b.is_finite());
        if b<a {improved+=1;}
        if a<old_a {v2_pure_improved+=1;}
        if b<old_b {v2_comp_improved+=1;}
        pure.push(a); compensated.push(b);
        // Separate analytical forward-model check on an unrelated 11^3 offset lattice.
        let mut sum=[0.;2];
        let mut max=[0f64;2];
        let n=11;
        for z in 0..n {for y in 0..n {for x in 0..n {
            let p=[(x as f64+0.37)/n as f64,(y as f64+0.37)/n as f64,(z as f64+0.37)/n as f64];
            let truth=recipe.parameters.transform(p)?;
            for (j,strength) in [0.,1.].into_iter().enumerate() {
                let actual=result.apply(p,strength)?;
                for k in 0..3 {
                    let d=(actual[k]-truth[k]).abs();
                    sum[j]+=d*d;max[j]=max[j].max(d);
                }
            }
        }}}
        let channels=3*n*n*n;
        let rmse=sum.map(|s|(s/channels as f64).sqrt());
        analytical.push(rmse[1]);
        eprintln!("{}: v1_pure={:.6} v1_compensated={:.6} v2_pure={:.6} v2_compensated={:.6}",recipe.id,old_a,old_b,a,b);
        rows.push(json!({"id":recipe.id,"name_zh":recipe.name_zh,
            "original_parameters":recipe.parameters,"fitted_parameters":result.parameters,
            "v1_parameters":baseline.parameters,"v1_validation_pure":metrics(baseline.validation),
            "v1_validation_compensated":metrics(baseline.validation_compensated),
            "training":metrics(result.training),"validation_pure":metrics(result.validation),
            "validation_compensated":metrics(result.validation_compensated),
            "analytical_reference":{"channels":channels,"pure_rmse":rmse[0],"compensated_rmse":rmse[1],
                "pure_max":max[0],"compensated_max":max[1]},
            "residual_improved":b<a}));
    }
    let report=json!({"schema_version":2,"source":"project-authored recipes; not third-party LUTs",
        "source_grid":33,"residual_grid":17,"validation_grid":16,"analytical_grid":11,
        "recipes":rows.len(),"residual_improved":improved,
        "v2_pure_improved":v2_pure_improved,"v2_compensated_improved":v2_comp_improved,
        "v1_pure_rmse":summarize(&v1_pure),"v1_compensated_rmse":summarize(&v1_compensated),
        "pure_rmse":summarize(&pure),"compensated_rmse":summarize(&compensated),
        "analytical_compensated_rmse":summarize(&analytical),
        "results":rows});
    let out=std::env::args().nth(1).ok_or("usage: inverse_fit_benchmark OUTPUT.json")?;
    std::fs::write(out,serde_json::to_string_pretty(&report)?)?;
    Ok(())
}

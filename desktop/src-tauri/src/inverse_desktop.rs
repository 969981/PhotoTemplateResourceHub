use super::*;
use recipe_core::{Parameters,inverse_fit::{fit_v2,persistence::VerifiedFit}};
use sha2::{Digest,Sha256};

#[derive(Default)]
pub struct InverseState(Mutex<Option<(String,VerifiedFit)>>);
fn review(f:&VerifiedFit,token:&str,metrics:Option<serde_json::Value>)->serde_json::Value{
    serde_json::json!({"token":token,"source_sha256":f.source_sha256.iter().map(|b|format!("{b:02x}")).collect::<Vec<_>>().join(""),
        "parameters":f.editable.parameters,"residual_size":f.editable.residual.size(),
        "color_space":"assumed display sRGB","metrics":metrics})
}
fn install(state:&InverseState,f:VerifiedFit,metrics:Option<serde_json::Value>)->core::Result<serde_json::Value>{
    let token=format!("{:x}",Sha256::digest(f.encode()?));
    let value=review(&f,&token,metrics);
    *state.0.lock().map_err(|e|e.to_string())?=Some((token,f));
    Ok(value)
}
fn edited(state:&InverseState,token:&str,parameters:Parameters)->core::Result<VerifiedFit>{
    parameters.validate()?;
    let lock=state.0.lock().map_err(|e|e.to_string())?;
    let (current,f)=lock.as_ref().ok_or("no inverse fit session")?;
    if current!=token{return Err("inverse fit session changed".into());}
    let mut f=f.clone();f.editable.parameters=parameters;Ok(f)
}
#[tauri::command]
pub async fn begin_inverse_fit(state:State<'_,InverseState>,size:usize,confirmed_srgb:bool)->core::Result<Option<serde_json::Value>>{
    if !confirmed_srgb{return Err("confirm assumed display sRGB before fitting".into());}
    if ![17,33,65].contains(&size){return Err("invalid residual size".into());}
    let work=tauri::async_runtime::spawn_blocking(move||{
        let path=match rfd::FileDialog::new().add_filter("3D CUBE / Hald",&["cube","png","tif","tiff"]).pick_file(){Some(p)=>p,None=>return Ok(None)};
        let ext=path.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase();
        let format=match ext.as_str(){"cube"=>"cube","png"|"tif"|"tiff"=>"hald",_=>return Err("unsupported LUT file".into())};
        let bytes=core::catalog::read_local(&path)?;
        let l=core::catalog::parse_local(&bytes,"inverse source",format)?;
        let fit=fit_v2(&l.lut,size)?;
        let metrics=serde_json::json!({"pure_rmse":fit.validation.rmse,"compensated_rmse":fit.validation_compensated.rmse,"validation_channels":fit.validation.channels});
        let verified=VerifiedFit{source_sha256:recipe_core::inverse_fit::persistence::source_fingerprint(&l.lut),
            editable:recipe_core::inverse_fit::persistence::EditableFit{parameters:fit.parameters,residual:fit.residual}};
        Ok::<_,String>(Some((verified,metrics)))
    }).await.map_err(|e|e.to_string())??;
    match work{Some((f,m))=>install(&state,f,Some(m)).map(Some),None=>Ok(None)}
}
#[tauri::command]
pub async fn open_inverse_fit(state:State<'_,InverseState>)->core::Result<Option<serde_json::Value>>{
    let f=tauri::async_runtime::spawn_blocking(||{
        let path=match rfd::FileDialog::new().add_filter("Verified PTRFIT",&["ptrfit"]).pick_file(){Some(p)=>p,None=>return Ok(None)};
        let bytes=core::catalog::read_local(&path)?;
        VerifiedFit::decode(&bytes).map(Some)
    }).await.map_err(|e|e.to_string())??;
    match f{Some(f)=>install(&state,f,None).map(Some),None=>Ok(None)}
}
#[tauri::command]
pub async fn preview_inverse_fit(state:State<'_,InverseState>,photo:State<'_,AppState>,token:String,parameters:Parameters,residual_strength:f64)->core::Result<PreviewResult>{
    let f=edited(&state,&token,parameters)?;let s=photo.current()?;
    tauri::async_runtime::spawn_blocking(move||{
        let lut=f.bake(33,residual_strength)?;
        let l=core::catalog::parse_local(&lut_core::resample::cube(&lut)?,"inverse fit","cube")?;
        core::preview_selected(&s,&Edit{recipe_id:l.info.id.clone(),strength:1.,interpolation:"trilinear".into()},Some(&l))
    }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn export_inverse_fit(state:State<'_,InverseState>,token:String,parameters:Parameters,format:String,size:usize,residual_strength:f64)->core::Result<bool>{
    let f=edited(&state,&token,parameters)?;
    tauri::async_runtime::spawn_blocking(move||{
        let bytes=match format.as_str(){"ptrfit"=>f.encode()?,"cube"=>lut_core::resample::cube(&f.bake(size,residual_strength)?)?,_=>return Err("unsupported inverse export".into())};
        let path=match rfd::FileDialog::new().add_filter(&format,&[&format]).set_file_name(format!("inverse-fit.{format}")).save_file(){Some(p)=>p,None=>return Ok(false)};
        if !path.extension().and_then(|s|s.to_str()).is_some_and(|s|s.eq_ignore_ascii_case(&format)){return Err("wrong file extension".into());}
        core::recipe_editor::write_new(&path,&bytes)?;Ok(true)
    }).await.map_err(|e|e.to_string())?
}

fn xmp_digest(f:&VerifiedFit,strength:f64)->core::Result<String>{
    let mut h=Sha256::new();h.update(f.encode()?);h.update(strength.to_le_bytes());Ok(format!("{:x}",h.finalize()))
}
fn xmp_conversion(f:&VerifiedFit,strength:f64)->core::Result<(String,xmp_core::inverse_export::Audit,String)>{
    let digest=xmp_digest(f,strength)?;
    let (xml,audit)=xmp_core::inverse_export::convert(f,strength,"Inverse LUT approximation",&digest[..32])?;
    Ok((xml,audit,digest))
}
#[tauri::command]
pub async fn review_inverse_xmp(state:State<'_,InverseState>,token:String,parameters:Parameters,residual_strength:f64)->core::Result<serde_json::Value>{
    let f=edited(&state,&token,parameters)?;
    tauri::async_runtime::spawn_blocking(move||{
        let (_,audit,digest)=xmp_conversion(&f,residual_strength)?;
        Ok(serde_json::json!({"digest":digest,"audit":audit}))
    }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn export_inverse_xmp(state:State<'_,InverseState>,token:String,parameters:Parameters,residual_strength:f64,digest:String,confirmed:bool,format:String)->core::Result<bool>{
    if !confirmed{return Err("confirm XMP conversion loss".into());}
    let f=edited(&state,&token,parameters)?;
    if xmp_digest(&f,residual_strength)?!=digest{return Err("XMP review is stale".into());}
    tauri::async_runtime::spawn_blocking(move||{
        let (xml,audit,_)=xmp_conversion(&f,residual_strength)?;
        let bytes=match format.as_str(){"xmp"=>xml.into_bytes(),"json"=>serde_json::to_vec_pretty(&audit).map_err(|e|e.to_string())?,_=>return Err("unsupported XMP export".into())};
        let path=match rfd::FileDialog::new().add_filter(&format,&[&format]).set_file_name(format!("inverse-approx.{format}")).save_file(){Some(p)=>p,None=>return Ok(false)};
        if !path.extension().and_then(|s|s.to_str()).is_some_and(|s|s.eq_ignore_ascii_case(&format)){return Err("wrong file extension".into());}
        core::recipe_editor::write_new(&path,&bytes)?;Ok(true)
    }).await.map_err(|e|e.to_string())?
}

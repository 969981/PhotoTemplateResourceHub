use super::*;
use recipe_core::{Parameters,inverse_fit::{fit_v2,persistence::VerifiedFit}};
use sha2::{Digest,Sha256};
use xmp_core::{native_archive::NativeArchive,linked_asset::LinkedAsset};

#[derive(Default)]
pub struct InverseState(Mutex<Option<(String,VerifiedFit,Option<NativeArchive>)>>);
fn review(f:&VerifiedFit,token:&str,metrics:Option<serde_json::Value>)->serde_json::Value{
    serde_json::json!({"token":token,"source_sha256":f.source_sha256.iter().map(|b|format!("{b:02x}")).collect::<Vec<_>>().join(""),
        "parameters":f.editable.parameters,"residual_size":f.editable.residual.size(),
        "color_space":"assumed display sRGB","metrics":metrics})
}
fn install(state:&InverseState,f:VerifiedFit,metrics:Option<serde_json::Value>,native:Option<NativeArchive>,strength:f64)->core::Result<serde_json::Value>{
    let mut h=Sha256::new();h.update(f.encode()?);if let Some(a)=&native{h.update(a.source_sha256);}let token=format!("{:x}",h.finalize());
    let mut value=review(&f,&token,metrics);
    value["linked_native"]=serde_json::json!(native.is_some());value["strength"]=serde_json::json!(strength);
    *state.0.lock().map_err(|e|e.to_string())?=Some((token,f,native));
    Ok(value)
}
fn edited(state:&InverseState,token:&str,parameters:Parameters)->core::Result<VerifiedFit>{
    parameters.validate()?;
    let lock=state.0.lock().map_err(|e|e.to_string())?;
    let (current,f,_)=lock.as_ref().ok_or("no inverse fit session")?;
    if current!=token{return Err("inverse fit session changed".into());}
    let mut f=f.clone();f.editable.parameters=parameters;Ok(f)
}
#[tauri::command]
pub async fn begin_inverse_fit(state:State<'_,InverseState>,size:usize,confirmed_srgb:bool,confirmed_native_conversion:bool)->core::Result<Option<serde_json::Value>>{
    if !confirmed_srgb{return Err("confirm assumed display sRGB before fitting".into());}
    if ![17,33,65].contains(&size){return Err("invalid residual size".into());}
    let work=tauri::async_runtime::spawn_blocking(move||{
        let path=match rfd::FileDialog::new().add_filter("3D CUBE / Hald / RGBTable Profile",&["cube","png","tif","tiff","xmp"]).pick_file(){Some(p)=>p,None=>return Ok(None)};
        let ext=path.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase();
        let format=match ext.as_str(){"cube"=>"cube","png"|"tif"|"tiff"=>"hald","xmp"=>"xmp",_=>return Err("unsupported LUT file".into())};
        let bytes=core::catalog::read_local(&path)?;
        let (lut,conversion,native)=if format=="xmp"{
            let archive=NativeArchive::from_xmp(&bytes)?;
            let meta=&archive.metadata;
            if !confirmed_native_conversion && !meta.display_srgb(){return Err("confirm native profile gamut conversion first".into());}
            let (lut,audit)=xmp_core::table_color::bake_srgb(&archive.lut,meta,33)?;
            (lut,Some(serde_json::json!({"native_metadata":meta,"gamut_audit":audit,"scope":"embedded table only, sRGB display approximation; fingerprint identifies baked LUT"})),Some(archive))
        }else{(core::catalog::parse_local(&bytes,"inverse source",format)?.lut,None,None)};
        let fit=fit_v2(&lut,size)?;
        let metrics=serde_json::json!({"pure_rmse":fit.validation.rmse,"compensated_rmse":fit.validation_compensated.rmse,"validation_channels":fit.validation.channels,"native_conversion":conversion});
        let verified=VerifiedFit{source_sha256:recipe_core::inverse_fit::persistence::source_fingerprint(&lut),
            editable:recipe_core::inverse_fit::persistence::EditableFit{parameters:fit.parameters,residual:fit.residual}};
        Ok::<_,String>(Some((verified,metrics,native)))
    }).await.map_err(|e|e.to_string())??;
    match work{Some((f,m,native))=>install(&state,f,Some(m),native,1.).map(Some),None=>Ok(None)}
}
#[tauri::command]
pub async fn open_inverse_fit(state:State<'_,InverseState>)->core::Result<Option<serde_json::Value>>{
    let f=tauri::async_runtime::spawn_blocking(||{
        let path=match rfd::FileDialog::new().add_filter("Verified PTRFIT / Linked asset",&["ptrfit","ptrasset"]).pick_file(){Some(p)=>p,None=>return Ok::<_,String>(None)};
        let bytes=core::catalog::read_local(&path)?;
        if bytes.starts_with(b"PTRASST1"){
            let a=LinkedAsset::decode(&bytes)?;
            if a.bake_grid!=33{return Err("desktop currently supports linked bake grid 33".into());}
            let audit=a.validate()?;
            let metrics=serde_json::json!({"native_conversion":{"native_metadata":a.native.metadata,"gamut_audit":audit,"scope":"linked original verified; display edit only"}});
            Ok(Some((a.fit,Some(a.native),a.strength,Some(metrics))))
        }else{Ok(Some((VerifiedFit::decode(&bytes)?,None,1.,None)))}
    }).await.map_err(|e|e.to_string())??;
    match f{Some((f,native,strength,metrics))=>install(&state,f,metrics,native,strength).map(Some),None=>Ok(None)}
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

#[tauri::command]
pub async fn inspect_rgb_profile()->core::Result<Option<serde_json::Value>>{
    tauri::async_runtime::spawn_blocking(||{
        let path=match rfd::FileDialog::new().add_filter("RGBTable XMP",&["xmp"]).pick_file(){Some(p)=>p,None=>return Ok(None)};
        let bytes=core::catalog::read_local(&path)?;
        let xml=std::str::from_utf8(&bytes).map_err(|e|e.to_string())?;
        let (_,m)=xmp_core::rgb_table::extract_native(xml)?;
        Ok(Some(serde_json::json!({"metadata":m,"display_srgb_supported":m.display_srgb(),"scope":"embedded table only, not complete Adobe look"})))
    }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn export_inverse_profile(state:State<'_,InverseState>,token:String,parameters:Parameters,residual_strength:f64,confirmed:bool)->core::Result<bool>{
    if !confirmed{return Err("confirm experimental profile export".into());}
    let f=edited(&state,&token,parameters)?;
    tauri::async_runtime::spawn_blocking(move||{
        let n=32usize;let mut data=Vec::with_capacity(n.pow(3));
        for b in 0..n{for g in 0..n{for r in 0..n{
            let x=[r,g,b].map(|v|v as f64/(n-1)as f64);
            data.push(f.editable.apply(x,residual_strength)?.map(|v|v as f32));
        }}}
        let lut=lut_core::Lut::new(n,[0.;3],[1.;3],data)?;
        let digest=xmp_digest(&f,residual_strength)?;
        let xml=xmp_core::rgb_table::profile(&lut,"Inverse LUT experimental profile",&digest[..32])?;
        let path=match rfd::FileDialog::new().add_filter("Experimental XMP Profile",&["xmp"]).set_file_name("inverse-profile.xmp").save_file(){Some(p)=>p,None=>return Ok(false)};
        if !path.extension().and_then(|s|s.to_str()).is_some_and(|s|s.eq_ignore_ascii_case("xmp")){return Err("wrong file extension".into());}
        core::recipe_editor::write_new(&path,xml.as_bytes())?;Ok(true)
    }).await.map_err(|e|e.to_string())?
}

#[tauri::command]
pub async fn native_profile_convert(format:String,confirmed:bool)->core::Result<bool>{
    if !confirmed{return Err("confirm native profile operation".into());}
    if !["ptrrgb","original","repack"].contains(&format.as_str()){return Err("unsupported native archive operation".into());}
    tauri::async_runtime::spawn_blocking(move||{
        use xmp_core::native_archive::NativeArchive;
        let path=match rfd::FileDialog::new().add_filter("Native Profile / Archive",&["xmp","ptrrgb","ptrasset"]).pick_file(){Some(p)=>p,None=>return Ok(false)};
        let bytes=core::catalog::read_local(&path)?;
        let archive=match path.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase().as_str(){
            "xmp"=>NativeArchive::from_xmp(&bytes)?,"ptrrgb"=>NativeArchive::decode(&bytes)?,"ptrasset"=>LinkedAsset::decode(&bytes)?.native,_=>return Err("unsupported native file".into())};
        let (ext,data)=match format.as_str(){
            "ptrrgb"=>("ptrrgb",archive.encode()?),
            "original"=>("xmp",archive.source_bytes().to_vec()),
            "repack"=>{
                let mut h=Sha256::new();h.update(b"PTR-NATIVE-LOOK01");h.update(archive.source_sha256);
                let digest=format!("{:x}",h.finalize());
                ("xmp",archive.repack("Native RGBTable experimental",&digest[..32])?.into_bytes())
            },
            _=>unreachable!()
        };
        let path=match rfd::FileDialog::new().add_filter(ext,&[ext]).set_file_name(format!("native-{format}.{ext}")).save_file(){Some(p)=>p,None=>return Ok(false)};
        if !path.extension().and_then(|s|s.to_str()).is_some_and(|s|s.eq_ignore_ascii_case(ext)){return Err("wrong file extension".into());}
        core::recipe_editor::write_new(&path,&data)?;Ok(true)
    }).await.map_err(|e|e.to_string())?
}

#[tauri::command]
pub async fn save_linked_asset(state:State<'_,InverseState>,token:String,parameters:Parameters,residual_strength:f64)->core::Result<bool>{
    let fit=edited(&state,&token,parameters)?;
    let native={
        let lock=state.0.lock().map_err(|e|e.to_string())?;
        let (current,_,native)=lock.as_ref().ok_or("no session")?;
        if current!=&token{return Err("inverse fit session changed".into());}
        native.clone().ok_or("no linked original profile")?
    };
    tauri::async_runtime::spawn_blocking(move||{
        let a=LinkedAsset{native,fit,strength:residual_strength,bake_grid:33};
        let bytes=a.encode()?;
        let path=match rfd::FileDialog::new().add_filter("Linked photography asset",&["ptrasset"]).set_file_name("linked-template.ptrasset").save_file(){Some(p)=>p,None=>return Ok(false)};
        if !path.extension().and_then(|s|s.to_str()).is_some_and(|s|s.eq_ignore_ascii_case("ptrasset")){return Err("wrong file extension".into());}
        core::recipe_editor::write_new(&path,&bytes)?;Ok(true)
    }).await.map_err(|e|e.to_string())?
}

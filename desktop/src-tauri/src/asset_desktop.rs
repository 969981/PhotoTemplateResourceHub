use super::*;
pub struct AssetState(pub Mutex<core::asset_library::Library>);
#[tauri::command]
pub async fn import_assets(state:State<'_,AssetState>)->core::Result<serde_json::Value>{
 let files=tauri::async_runtime::spawn_blocking(||rfd::FileDialog::new().add_filter("Photography assets",&["np3","ncp","xmp","cube","png","tif","tiff","json","ptrfit","ptrrgb","ptrasset"]).pick_files()).await.map_err(|e|e.to_string())?;
 let Some(files)=files else{return Ok(serde_json::json!({"cancelled":true}));};
 if files.len()>100{return Err("select at most 100 files".into());}
 let mut db=state.0.lock().map_err(|e|e.to_string())?;
 let mut accepted=Vec::new();let mut failed=Vec::new();
 for path in files{
  let name=path.file_name().unwrap_or_default().to_string_lossy().into_owned();
  match db.import_file(&path){Ok(r)=>accepted.push(r),Err(e)=>failed.push(serde_json::json!({"name":name,"error":e}))}
 }
 Ok(serde_json::json!({"accepted":accepted,"failed":failed,"cancelled":false}))
}
#[tauri::command]
pub fn list_assets(state:State<'_,AssetState>,kind:String,query:String,after:String)->core::Result<core::asset_library::Page>{
 state.0.lock().map_err(|e|e.to_string())?.list(&kind,&query,&after,30)
}
#[tauri::command]
pub fn asset_relations(state:State<'_,AssetState>,id:String)->core::Result<Vec<core::asset_library::Relation>>{
 state.0.lock().map_err(|e|e.to_string())?.relations(&id)
}
#[tauri::command]
pub async fn export_asset(state:State<'_,AssetState>,id:String)->core::Result<bool>{
 let (_,kind,bytes)=state.0.lock().map_err(|e|e.to_string())?.read(&id)?;
 let ext=match kind.as_str(){"NP3"=>"np3","NCP"=>"ncp","PROFILE"|"XMP"=>"xmp","CUBE"=>"cube","HALD"=>if bytes.starts_with(b"\x89PNG\r\n\x1a\n"){"png"}else{"tiff"},"RECIPE"=>"json","PTRFIT"=>"ptrfit","PTRRGB"=>"ptrrgb","PTRASSET"=>"ptrasset",_=>return Err("unknown asset kind".into())};
 tauri::async_runtime::spawn_blocking(move||{
  let path=match rfd::FileDialog::new().add_filter(ext,&[ext]).set_file_name(format!("asset-{}.{}",&id[..12],ext)).save_file(){Some(p)=>p,None=>return Ok(false)};
  if !path.extension().and_then(|s|s.to_str()).is_some_and(|s|s.eq_ignore_ascii_case(ext)){return Err("wrong file extension".into());}
  core::recipe_editor::write_new(&path,&bytes)?;Ok(true)
 }).await.map_err(|e|e.to_string())?
}

#[tauri::command]
pub async fn backup_assets(state:State<'_,AssetState>)->core::Result<Option<core::asset_library::Snapshot>>{
 let path=tauri::async_runtime::spawn_blocking(||rfd::FileDialog::new().add_filter("Asset database",&["sqlite"]).set_file_name("asset-library-backup.sqlite").save_file()).await.map_err(|e|e.to_string())?;
 let Some(path)=path else{return Ok(None)};
 if !path.extension().and_then(|s|s.to_str()).is_some_and(|s|s.eq_ignore_ascii_case("sqlite")){return Err("wrong file extension".into());}
 let db=state.0.lock().map_err(|e|e.to_string())?;db.backup(&path).map(Some)
}
#[tauri::command]
pub async fn merge_assets(state:State<'_,AssetState>,confirmed:bool)->core::Result<Option<core::asset_library::Merge>>{
 if !confirmed{return Err("confirm non-destructive asset merge".into());}
 let path=tauri::async_runtime::spawn_blocking(||rfd::FileDialog::new().add_filter("Asset database",&["sqlite"]).pick_file()).await.map_err(|e|e.to_string())?;
 let Some(path)=path else{return Ok(None)};
 let mut db=state.0.lock().map_err(|e|e.to_string())?;db.merge(&path).map(Some)
}

#![cfg_attr(not(debug_assertions),windows_subsystem = "windows")]
use std::sync::Arc;
use photo_studio::{self as core,AppState,Edit,Opened,RecipeItem,RawOptions,PreviewResult};
use tauri::State;
#[tauri::command]
fn list_recipes()->core::Result<Vec<RecipeItem>>{core::recipes()}
#[tauri::command]
async fn open_photo(state:State<'_,AppState>,assume_srgb:bool)->core::Result<Option<Opened>>{
 let work=tauri::async_runtime::spawn_blocking(move||{
  let path=match rfd::FileDialog::new().add_filter("照片",&["jpg","jpeg","png","tif","tiff"]).pick_file(){Some(p)=>p,None=>return Ok(None)};
  let session=Arc::new(core::open(&path,assume_srgb)?);let info=core::opened(&session)?;
  Ok::<_,String>(Some((session,info)))
 }).await.map_err(|e|e.to_string())??;
 match work{Some((s,info))=>{*state.0.lock().map_err(|e|e.to_string())?=Some(s);Ok(Some(info))},None=>Ok(None)}
}
#[tauri::command]
async fn open_raw_photo(state:State<'_,AppState>,options:RawOptions)->core::Result<Option<Opened>>{
 let work=tauri::async_runtime::spawn_blocking(move||{
  let path=match rfd::FileDialog::new().add_filter("RAW",&["nef","nrw","cr2","arw","raf","dng"]).pick_file(){Some(p)=>p,None=>return Ok(None)};
  let exe=match rfd::FileDialog::new().set_title("选择可信 LibRaw dcraw_emu.exe").add_filter("LibRaw",&["exe"]).pick_file(){Some(p)=>p,None=>return Ok(None)};
  let session=Arc::new(core::open_raw(&path,&exe,options)?);let info=core::opened(&session)?;
  Ok::<_,String>(Some((session,info)))
 }).await.map_err(|e|e.to_string())??;
 match work{Some((s,info))=>{*state.0.lock().map_err(|e|e.to_string())?=Some(s);Ok(Some(info))},None=>Ok(None)}
}
#[tauri::command]
async fn import_edit(state:State<'_,AppState>)->core::Result<Option<Edit>>{
 let s=state.current()?;tauri::async_runtime::spawn_blocking(move||{
  let p=match rfd::FileDialog::new().add_filter("PhotoTemplate JSON",&["json"]).pick_file(){Some(p)=>p,None=>return Ok(None)};
  Ok(Some(core::load_edit(&s,&p)?))
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn render_preview(state:State<'_,AppState>,edit:Edit)->core::Result<PreviewResult>{
 let s=state.current()?;tauri::async_runtime::spawn_blocking(move||core::preview_stats(&s,&edit)).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn export_photo(state:State<'_,AppState>,edit:Edit)->core::Result<bool>{
 let s=state.current()?;tauri::async_runtime::spawn_blocking(move||{
  let p=match rfd::FileDialog::new().add_filter("16位 PNG",&["png"]).set_file_name("edited.png").save_file(){Some(p)=>p,None=>return Ok(false)};
  if p.extension().and_then(|s|s.to_str()).map(|s|s.eq_ignore_ascii_case("png"))!=Some(true){return Err("请选择 PNG 文件".into());}
  core::export(&s,&edit,&p)?;Ok(true)
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn export_edit(state:State<'_,AppState>,edit:Edit)->core::Result<bool>{
 let s=state.current()?;tauri::async_runtime::spawn_blocking(move||{
  let p=match rfd::FileDialog::new().add_filter("PhotoTemplate 编辑参数",&["json"]).set_file_name("photo-edit.json").save_file(){Some(p)=>p,None=>return Ok(false)};
  if p.extension().and_then(|s|s.to_str()).map(|s|s.eq_ignore_ascii_case("json"))!=Some(true){return Err("请选择 JSON 文件".into());}
  core::save_edit(&s,&edit,&p)?;Ok(true)
 }).await.map_err(|e|e.to_string())?
}
fn main(){tauri::Builder::default().manage(AppState::default()).invoke_handler(tauri::generate_handler![list_recipes,open_photo,open_raw_photo,render_preview,export_photo,export_edit,import_edit]).run(tauri::generate_context!()).expect("desktop runtime failed");}

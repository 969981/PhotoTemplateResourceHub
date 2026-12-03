#![cfg_attr(not(debug_assertions),windows_subsystem = "windows")]
use std::sync::{Arc,Mutex};
use photo_studio::{self as core,AppState,Edit,Opened,RecipeItem,RawOptions,PreviewResult};
use tauri::State;
struct CatalogState(Mutex<rusqlite::Connection>);
#[derive(Default)]
struct LocalState(Mutex<Option<Arc<core::catalog::Local>>>);
impl LocalState{
 fn selected(&self,edit:&Edit)->core::Result<Option<Arc<core::catalog::Local>>>{
  if !edit.recipe_id.starts_with("local:"){return Ok(None);}
  let l=self.0.lock().map_err(|e|e.to_string())?.clone().ok_or("请先导入本地 LUT")?;
  if l.info.id!=edit.recipe_id{return Err("本地 LUT 已变化".into());}Ok(Some(l))
 }
}
#[tauri::command]
fn list_categories()->core::Result<Vec<core::catalog::Category>>{core::catalog::categories()}
#[tauri::command]
fn search_catalog(state:State<'_,CatalogState>,query:String,source:String,category:String,offset:u32)->core::Result<core::catalog::Page>{
 let db=state.0.lock().map_err(|e|e.to_string())?;core::catalog::search(&db,&query,&source,&category,offset)
}
#[tauri::command]
async fn import_cube(state:State<'_,LocalState>)->core::Result<Option<core::catalog::LocalInfo>>{
 let work=tauri::async_runtime::spawn_blocking(move||{
  let p=match rfd::FileDialog::new().add_filter("3D CUBE",&["cube"]).pick_file(){Some(p)=>p,None=>return Ok(None)};
  core::catalog::import_cube(&p).map(Some)
 }).await.map_err(|e|e.to_string())??;
 if let Some(l)=work{let info=l.info.clone();*state.0.lock().map_err(|e|e.to_string())?=Some(Arc::new(l));Ok(Some(info))}else{Ok(None)}
}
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
async fn render_preview(state:State<'_,AppState>,local:State<'_,LocalState>,edit:Edit)->core::Result<PreviewResult>{
 let s=state.current()?;let l=local.selected(&edit)?;tauri::async_runtime::spawn_blocking(move||core::preview_selected(&s,&edit,l.as_deref())).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn export_photo(state:State<'_,AppState>,local:State<'_,LocalState>,edit:Edit)->core::Result<bool>{
 let s=state.current()?;let l=local.selected(&edit)?;tauri::async_runtime::spawn_blocking(move||{
  let p=match rfd::FileDialog::new().add_filter("16位 PNG",&["png"]).set_file_name("edited.png").save_file(){Some(p)=>p,None=>return Ok(false)};
  if p.extension().and_then(|s|s.to_str()).map(|s|s.eq_ignore_ascii_case("png"))!=Some(true){return Err("请选择 PNG 文件".into());}
  core::export_selected(&s,&edit,&p,l.as_deref());Ok(true)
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
fn main(){tauri::Builder::default().manage(AppState::default()).manage(LocalState::default()).manage(CatalogState(Mutex::new(core::catalog::init().expect("catalog initialization failed")))).invoke_handler(tauri::generate_handler![list_categories,search_catalog,import_cube,list_recipes,open_photo,open_raw_photo,render_preview,export_photo,export_edit,import_edit]).run(tauri::generate_context!()).expect("desktop runtime failed");}

#![cfg_attr(not(debug_assertions),windows_subsystem = "windows")]
use std::{sync::{Arc,Mutex},collections::BTreeMap};
use photo_studio::{self as core,AppState,Edit,Opened,RecipeItem,RawOptions,PreviewResult};
use tauri::{State,Manager};

// Inverse-fit sessions retain immutable source identity and editable parameter snapshots.
mod inverse_desktop;
mod asset_desktop;

struct CatalogState(Mutex<rusqlite::Connection>);
struct LocalState(Mutex<core::local_store::Store>);
#[derive(Default)]
struct PendingXmp(Mutex<Option<core::xmp_import::Pending>>);
#[derive(Default)]
struct AdapterState(Mutex<Option<core::template_adapter::Adapter>>);
#[tauri::command]
async fn inspect_template_adapter(state:State<'_,AdapterState>)->core::Result<Option<serde_json::Value>>{
 let result=tauri::async_runtime::spawn_blocking(||{
  let p=match rfd::FileDialog::new().add_filter("Parametric templates",&["np3","NP3","ncp","NCP","xmp","json","cube","png","tiff","tif"]).add_filter("All files (extensionless Nikon)",&["*"]).pick_file(){Some(p)=>p,None=>return Ok(None)};
  core::template_adapter::Adapter::read(&p).map(Some)
 }).await.map_err(|e|e.to_string())??;
 if let Some(a)=result{let report=serde_json::to_value(a.review()).map_err(|e|e.to_string())?;*state.0.lock().map_err(|e|e.to_string())?=Some(a);Ok(Some(report))}else{Ok(None)}
}
fn adapter_current(state:&AdapterState,sha:&str,confirmed:bool)->core::Result<core::template_adapter::Adapter>{
 if !confirmed{return Err("请确认转换损失".into());}
 let guard=state.0.lock().map_err(|e|e.to_string())?;let a=guard.as_ref().ok_or("no inspected template")?;
 if a.source_sha256!=sha{return Err("source template changed".into());}Ok(a.clone())
}
#[tauri::command]
async fn preview_template_adapter(state:State<'_,AdapterState>,photo:State<'_,AppState>,sha:String,confirmed:bool,strength:f32,interpolation:String)->core::Result<PreviewResult>{
 let a=adapter_current(&state,&sha,confirmed)?;let s=photo.current()?;
 tauri::async_runtime::spawn_blocking(move||{let bytes=a.cube(33)?;let l=core::catalog::parse_local(&bytes,&a.name,"cube")?;
 core::preview_selected(&s,&Edit{recipe_id:l.info.id.clone(),strength,interpolation},Some(&l))}).await.map_err(|e|e.to_string())?
}
#[tauri::command]
fn save_template_adapter(state:State<'_,AdapterState>,local:State<'_,LocalState>,sha:String,confirmed:bool)->core::Result<core::catalog::LocalInfo>{
 let a=adapter_current(&state,&sha,confirmed)?;local.0.lock().map_err(|e|e.to_string())?.import_adapter(&a)
}
#[tauri::command]
fn adapter_history(local:State<'_,LocalState>,id:String)->core::Result<Vec<serde_json::Value>>{local.0.lock().map_err(|e|e.to_string())?.adapter_reports(&id)}
#[tauri::command]
fn reopen_template_adapter(state:State<'_,AdapterState>,local:State<'_,LocalState>,id:String,index:usize,source_sha:String)->core::Result<serde_json::Value>{
 let a=local.0.lock().map_err(|e|e.to_string())?.reopen_adapter(&id,index,&source_sha)?;
 let review=serde_json::to_value(a.review()).map_err(|e|e.to_string())?;
 *state.0.lock().map_err(|e|e.to_string())?=Some(a);Ok(review)
}
#[tauri::command]
fn edit_nikon_adapter(state:State<'_,AdapterState>,sha:String,request:nikon_core::EditRequest)->core::Result<serde_json::Value>{
 let mut guard=state.0.lock().map_err(|e|e.to_string())?;
 let a=guard.as_ref().ok_or("no inspected template")?;
 if a.source_sha256!=sha{return Err("source template changed".into());}
 let edited=a.edited_nikon(&request)?;
 let review=serde_json::to_value(edited.review()).map_err(|e|e.to_string())?;
 *guard=Some(edited);Ok(review)
}
#[derive(Default)]
struct NikonBatchState(Mutex<Option<core::nikon_batch::Batch>>);
#[tauri::command]
async fn scan_nikon_batch(state:State<'_,NikonBatchState>,mixed:bool)->core::Result<Option<core::nikon_batch::Summary>>{
 let result=tauri::async_runtime::spawn_blocking(move||{
  let root=match rfd::FileDialog::new().pick_folder(){Some(p)=>p,None=>return Ok(None)};
  core::nikon_batch::Batch::scan_mixed(&root,mixed).map(Some)
 }).await.map_err(|e|e.to_string())??;
 if let Some(batch)=result{let review=batch.summary.clone();*state.0.lock().map_err(|e|e.to_string())?=Some(batch);Ok(Some(review))}else{Ok(None)}
}
#[tauri::command]
fn save_nikon_batch(state:State<'_,NikonBatchState>,local:State<'_,LocalState>,token:String,confirmed:bool)->core::Result<core::nikon_batch::Saved>{
 let batch=state.0.lock().map_err(|e|e.to_string())?.as_ref().ok_or("no reviewed Nikon batch")?.clone();
 let mut store=local.0.lock().map_err(|e|e.to_string())?;batch.save(&mut store,&token,confirmed)
}
#[tauri::command]
async fn export_template_batch(state:State<'_,NikonBatchState>,token:String,confirmed:bool,formats:Vec<String>,size:usize,hald_level:usize)->core::Result<Option<core::nikon_batch::ExportSummary>>{
 if !confirmed{return Err("confirm conversion losses first".into());}
 let batch=state.0.lock().map_err(|e|e.to_string())?.as_ref().ok_or("no reviewed batch")?.clone();
 if batch.summary.token!=token{return Err("batch changed".into());}
 tauri::async_runtime::spawn_blocking(move||{
  let root=match rfd::FileDialog::new().pick_folder(){Some(p)=>p,None=>return Ok(None)};
  batch.export(&root,&token,confirmed,&formats,size,hald_level).map(Some)
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
fn edit_nikon_curve(state:State<'_,AdapterState>,sha:String,points:Vec<[u8;2]>,confirmed:bool)->core::Result<serde_json::Value>{
 let mut guard=state.0.lock().map_err(|e|e.to_string())?;
 let a=guard.as_ref().ok_or("no inspected template")?;
 if a.source_sha256!=sha{return Err("source changed".into());}
 let next=a.curve_nikon(points,confirmed)?;let review=serde_json::to_value(next.review()).map_err(|e|e.to_string())?;*guard=Some(next);Ok(review)
}
#[tauri::command]
async fn reverse_nikon_xmp(state:State<'_,AdapterState>,sha:String,strict:bool,confirmed:bool)->core::Result<Option<serde_json::Value>>{
 let a=adapter_current(&state,&sha,confirmed)?;
 let result=tauri::async_runtime::spawn_blocking(move||{
  use std::io::Read;
  let path=match rfd::FileDialog::new().add_filter("XMP",&["xmp"]).pick_file(){Some(p)=>p,None=>return Ok(None)};
  let mut bytes=Vec::new();std::fs::File::open(path).map_err(|e|e.to_string())?.take(8*1024*1024+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
  if bytes.len()>8*1024*1024{return Err("XMP exceeds 8MiB".into());}
  let xml=std::str::from_utf8(&bytes).map_err(|e|e.to_string())?;a.apply_nikon_xmp(xml,strict).map(Some)
 }).await.map_err(|e|e.to_string())??;
 if let Some(next)=result{let mut guard=state.0.lock().map_err(|e|e.to_string())?;
  if guard.as_ref().map(|a|a.source_sha256.as_str())!=Some(sha.as_str()){return Err("source changed".into());}
  let review=serde_json::to_value(next.review()).map_err(|e|e.to_string())?;*guard=Some(next);Ok(Some(review))
 }else{Ok(None)}
}
#[tauri::command]
async fn export_template_adapter(state:State<'_,AdapterState>,sha:String,confirmed:bool,format:String,size:usize)->core::Result<bool>{
 let a=adapter_current(&state,&sha,confirmed)?;
 tauri::async_runtime::spawn_blocking(move||{
  let bytes=a.export_bytes(&format,size)?;
  let path=match rfd::FileDialog::new().add_filter(&format,&[&format]).set_file_name(format!("converted.{format}")).save_file(){Some(p)=>p,None=>return Ok(false)};
  core::recipe_editor::write_new(&path,&bytes)?;Ok(true)
 }).await.map_err(|e|e.to_string())?
}
#[derive(Default)]
struct AuthoredState(Mutex<Option<(core::recipe_editor::Draft,Option<core::recipe_editor::HistoryParent>)>>);
#[tauri::command]
fn begin_recipe(state:State<'_,AuthoredState>,source:String)->core::Result<core::recipe_editor::Review>{
 let draft=core::recipe_editor::Draft::new(&source)?;let review=draft.review()?;
 *state.0.lock().map_err(|e|e.to_string())?=Some((draft,None));Ok(review)
}
fn authored_draft(state:&AuthoredState,token:&str)->core::Result<core::recipe_editor::Draft>{
 let g=state.0.lock().map_err(|e|e.to_string())?;let (d,_)=g.as_ref().ok_or("没有自主配方草稿")?;
 if d.token()?!=token{return Err("草稿已变化".into());}Ok(d.clone())
}
#[tauri::command]
async fn preview_recipe(state:State<'_,AuthoredState>,photo:State<'_,AppState>,token:String,changes:BTreeMap<String,f64>,shape:Option<core::recipe_editor::Shape>,strength:f32,interpolation:String)->core::Result<PreviewResult>{
 let d=authored_draft(&state,&token)?;let s=photo.current()?;
 tauri::async_runtime::spawn_blocking(move||{let data=d.edited_full(&changes,shape.as_ref())?.cube()?;let l=core::catalog::parse_local(&data,"draft","cube")?;
 core::preview_selected(&s,&Edit{recipe_id:l.info.id.clone(),strength,interpolation},Some(&l))}).await.map_err(|e|e.to_string())?
}
#[tauri::command]
fn save_recipe(state:State<'_,AuthoredState>,local:State<'_,LocalState>,token:String,changes:BTreeMap<String,f64>,shape:Option<core::recipe_editor::Shape>,name:String)->core::Result<core::catalog::LocalInfo>{
 let guard=state.0.lock().map_err(|e|e.to_string())?;
 let (d,parent)=guard.as_ref().ok_or("没有自主配方草稿")?;
 if d.token()?!=token{return Err("草稿已变化".into());}
 local.0.lock().map_err(|e|e.to_string())?.save_authored_child(d,&changes,shape.as_ref(),&name,parent.as_ref())
}
#[tauri::command]
async fn export_recipe_file(state:State<'_,AuthoredState>,token:String,changes:BTreeMap<String,f64>,shape:Option<core::recipe_editor::Shape>,name:String,format:String,size:usize)->core::Result<bool>{
 let d=authored_draft(&state,&token)?;
 tauri::async_runtime::spawn_blocking(move||{
  let draft=d.edited_full(&changes,shape.as_ref())?;
  let (data,ext)=match format.as_str(){
   "json"=>(serde_json::to_vec_pretty(&core::recipe_editor::Portable::new(&draft,&name)?).map_err(|e|e.to_string())?,"json"),
   "cube"=>(draft.cube_size(size)?,"cube"),
   _=>return Err("unknown export format".into())};
  let path=match rfd::FileDialog::new().add_filter(ext,&[ext]).set_file_name(format!("recipe.{ext}")).save_file(){Some(p)=>p,None=>return Ok(false)};
  core::recipe_editor::write_new(&path,&data)?;Ok(true)
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn import_recipe_file(state:State<'_,AuthoredState>)->core::Result<Option<(String,core::recipe_editor::Review)>>{
 let result=tauri::async_runtime::spawn_blocking(move||{
  use std::io::Read;
  let path=match rfd::FileDialog::new().add_filter("PhotoTemplate JSON",&["json"]).pick_file(){Some(p)=>p,None=>return Ok(None)};
  let mut data=Vec::new();std::fs::File::open(path).map_err(|e|e.to_string())?.take(256*1024+1).read_to_end(&mut data).map_err(|e|e.to_string())?;
  core::recipe_editor::Portable::decode(&data).map(Some)
 }).await.map_err(|e|e.to_string())??;
 if let Some(p)=result{let review=p.draft.review()?;*state.0.lock().map_err(|e|e.to_string())?=Some((p.draft,None));Ok(Some((p.name,review)))}else{Ok(None)}
}
#[tauri::command]
fn reopen_authored(state:State<'_,AuthoredState>,local:State<'_,LocalState>,id:String,index:usize)->core::Result<(String,core::recipe_editor::Review)>{
 let mut guard=state.0.lock().map_err(|e|e.to_string())?;
 let (name,draft,parent)=local.0.lock().map_err(|e|e.to_string())?.reopen_authored(&id,index)?;
 let review=draft.review()?;*guard=Some((draft,Some(parent)));Ok((name,review))
}
#[tauri::command]
fn authored_parents(local:State<'_,LocalState>,id:String)->core::Result<Vec<serde_json::Value>>{local.0.lock().map_err(|e|e.to_string())?.authored_parents(&id)}
#[tauri::command]
fn authored_reports(local:State<'_,LocalState>,id:String)->core::Result<Vec<serde_json::Value>>{local.0.lock().map_err(|e|e.to_string())?.authored_reports(&id)}
#[tauri::command]
fn cancel_recipe(state:State<'_,AuthoredState>)->core::Result<()>{*state.0.lock().map_err(|e|e.to_string())?=None;Ok(())}
#[tauri::command]
async fn inspect_xmp(state:State<'_,PendingXmp>)->core::Result<Option<serde_json::Value>>{
 *state.0.lock().map_err(|e|e.to_string())?=None;
 let p=tauri::async_runtime::spawn_blocking(move||{
  match rfd::FileDialog::new().add_filter("Lightroom XMP",&["xmp"]).pick_file(){
   Some(path)=>core::xmp_import::Pending::read(&path).map(Some),None=>Ok(None)
  }
 }).await.map_err(|e|e.to_string())??;
 if let Some(p)=p{
  let report=serde_json::to_value(p.review()).map_err(|e|e.to_string())?;
  *state.0.lock().map_err(|e|e.to_string())?=Some(p);Ok(Some(report))
 }else{Ok(None)}
}
#[tauri::command]
fn cancel_xmp(state:State<'_,PendingXmp>)->core::Result<()>{
 *state.0.lock().map_err(|e|e.to_string())?=None;Ok(())
}
#[tauri::command]
fn confirm_xmp(state:State<'_,PendingXmp>,local:State<'_,LocalState>,sha256:String,draft_token:String,accepted_approximation:bool,changes:BTreeMap<String,f64>,curves:xmp_core::editor::CurveChanges)->core::Result<core::catalog::LocalInfo>{
 if !accepted_approximation{return Err("必须明确接受近似转换及参数损失".into());}
 let mut guard=state.0.lock().map_err(|e|e.to_string())?;
 if guard.as_ref().map(|p|p.sha256.as_str())!=Some(sha256.as_str()){return Err("待导入 XMP 已变化，请重新检查".into());}
 let p=guard.as_ref().ok_or("没有待确认 XMP")?;
 if p.token()!=draft_token{return Err("待编辑版本已变化".into());}
 let result=local.0.lock().map_err(|e|e.to_string())?.import_xmp_edited_full(p,&changes,&curves)?;
 *guard=None;Ok(result)
}
#[tauri::command]
async fn preview_xmp(state:State<'_,PendingXmp>,photo:State<'_,AppState>,sha256:String,draft_token:String,changes:BTreeMap<String,f64>,curves:xmp_core::editor::CurveChanges,strength:f32,interpolation:String)->core::Result<PreviewResult>{
 let p={let guard=state.0.lock().map_err(|e|e.to_string())?;let p=guard.as_ref().ok_or("没有待确认 XMP")?;if p.sha256!=sha256||p.token()!=draft_token{return Err("待导入 XMP 已变化".into());}p.clone()};
 let s=photo.current()?;
 tauri::async_runtime::spawn_blocking(move||{
  let edited=p.edited_full(&changes,&curves)?;let data=edited.cube()?;
  let l=core::catalog::parse_local(&data,&p.name,"cube")?;
  let edit=Edit{recipe_id:l.info.id.clone(),strength,interpolation};
  core::preview_selected(&s,&edit,Some(&l))
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
fn reopen_xmp(state:State<'_,PendingXmp>,local:State<'_,LocalState>,id:String,index:usize)->core::Result<serde_json::Value>{
 let mut guard=state.0.lock().map_err(|e|e.to_string())?;*guard=None;
 let p=local.0.lock().map_err(|e|e.to_string())?.reopen_xmp(&id,index)?;
 let report=serde_json::to_value(p.review()).map_err(|e|e.to_string())?;
 *guard=Some(p);Ok(report)
}
#[tauri::command]
fn xmp_reports(local:State<'_,LocalState>,id:String)->core::Result<Vec<serde_json::Value>>{
 local.0.lock().map_err(|e|e.to_string())?.xmp_reports(&id)
}
impl LocalState{
 fn selected(&self,edit:&Edit)->core::Result<Option<Arc<core::catalog::Local>>>{
  if !edit.recipe_id.starts_with("local:"){return Ok(None);}
  Ok(Some(self.0.lock().map_err(|e|e.to_string())?.get(&edit.recipe_id)?))
 }
}
#[tauri::command]
fn list_categories()->core::Result<Vec<core::catalog::Category>>{core::catalog::categories()}
#[tauri::command]
fn search_catalog(state:State<'_,CatalogState>,query:String,source:String,category:String,offset:u32)->core::Result<core::catalog::Page>{
 let db=state.0.lock().map_err(|e|e.to_string())?;core::catalog::search(&db,&query,&source,&category,offset)
}
#[tauri::command]
fn index_local_fingerprints(state:State<'_,LocalState>,after:String,refresh:bool)->core::Result<core::local_store::IndexPage>{
 state.0.lock().map_err(|e|e.to_string())?.index_fingerprints(&after,refresh)
}
#[tauri::command]
fn local_fingerprint_groups(state:State<'_,LocalState>,after:String)->core::Result<core::local_store::GroupPage>{
 state.0.lock().map_err(|e|e.to_string())?.fingerprint_groups(&after)
}
#[tauri::command]
fn compare_local_luts(state:State<'_,LocalState>,id:String,after:String)->core::Result<core::local_store::DuplicateReport>{
 state.0.lock().map_err(|e|e.to_string())?.compare_local(&id,&after)
}
#[tauri::command]
fn batch_local_metadata(state:State<'_,LocalState>,ids:Vec<String>,patch:core::local_store::BatchPatch)->core::Result<core::local_store::BatchReport>{
 state.0.lock().map_err(|e|e.to_string())?.batch_update(&ids,patch)
}
#[tauri::command]
fn managed_local(state:State<'_,LocalState>)->core::Result<Vec<core::local_store::ManagedLocal>>{
 state.0.lock().map_err(|e|e.to_string())?.managed()
}
#[tauri::command]
fn update_local_metadata(state:State<'_,LocalState>,id:String,metadata:core::local_store::LocalMetadata)->core::Result<()>{
 state.0.lock().map_err(|e|e.to_string())?.set_metadata(&id,metadata)
}
#[tauri::command]
async fn backup_library(state:State<'_,LocalState>)->core::Result<Option<core::local_store::BackupReport>>{
 let path=tauri::async_runtime::spawn_blocking(||rfd::FileDialog::new().add_filter("SQLite",&["sqlite"]).set_file_name("photo-template-backup.sqlite").save_file()).await.map_err(|e|e.to_string())?;
 if let Some(path)=path{Ok(Some(state.0.lock().map_err(|e|e.to_string())?.backup(&path)?))}else{Ok(None)}
}
#[tauri::command]
async fn merge_library(state:State<'_,LocalState>,confirmed:bool)->core::Result<Option<core::local_store::MergeReport>>{
 if !confirmed{return Err("必须确认合并备份，不覆盖现有模板".into());}
 let path=tauri::async_runtime::spawn_blocking(||rfd::FileDialog::new().add_filter("PhotoTemplate SQLite",&["sqlite"]).pick_file()).await.map_err(|e|e.to_string())?;
 if let Some(path)=path{Ok(Some(state.0.lock().map_err(|e|e.to_string())?.merge_backup(&path)?))}else{Ok(None)}
}
#[tauri::command]
fn list_local(state:State<'_,LocalState>)->core::Result<Vec<core::catalog::LocalInfo>>{
 state.0.lock().map_err(|e|e.to_string())?.list()
}
#[tauri::command]
async fn import_cube(state:State<'_,LocalState>,format:String,confirmed_srgb:bool)->core::Result<Option<core::catalog::LocalInfo>>{
 if !confirmed_srgb{return Err("必须确认 LUT 输入输出为显示 sRGB".into());}
 if format!="cube"&&format!="hald"{return Err("unknown LUT format".into());}
 let kind=format.clone();
 let path=tauri::async_runtime::spawn_blocking(move||{
  if kind=="cube"{rfd::FileDialog::new().add_filter("3D CUBE",&["cube"]).pick_file()}
  else{rfd::FileDialog::new().add_filter("HaldCLUT",&["png","tif","tiff"]).pick_file()}
 }).await.map_err(|e|e.to_string())?;
 if let Some(p)=path{Ok(Some(state.0.lock().map_err(|e|e.to_string())?.import(&p,&format)?))}else{Ok(None)}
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
async fn render_photo_comparison(state:State<'_,AppState>,local:State<'_,LocalState>,ids:Vec<String>,strength:f32,interpolation:String,edge:u32)->core::Result<core::ComparisonBatch>{
 let limit=match edge{160=>12,640=>6,_=>return Err("unsupported comparison size".into())};
 if ids.is_empty()||ids.len()>limit||ids.iter().any(|id|id.len()>128){return Err("invalid comparison request".into());}
 let s=state.current()?;
 let entries={
  let mut store=local.0.lock().map_err(|e|e.to_string())?;
  ids.into_iter().map(|id|{let selected=if id.starts_with("local:"){store.get(&id).map(Some)}else{Ok(None)};(id,selected)}).collect()
 };
 tauri::async_runtime::spawn_blocking(move||core::compare_photos(&s,entries,strength,&interpolation,edge)).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn render_style_thumbnails(state:State<'_,AppState>,ids:Vec<String>,strength:f32,interpolation:String)->core::Result<Vec<core::StyleThumb>>{
 let s=state.current()?;tauri::async_runtime::spawn_blocking(move||core::style_thumbnails(&s,&ids,strength,&interpolation)).await.map_err(|e|e.to_string())?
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
  core::export_selected(&s,&edit,&p,l.as_deref())?;Ok(true)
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
#[tauri::command]
fn parameter_dictionary()->core::Result<serde_json::Value>{serde_json::from_str(include_str!("../../../taxonomy/photography-parameters.json")).map_err(|e|e.to_string())}
fn main(){tauri::Builder::default().manage(AppState::default()).manage(PendingXmp::default()).manage(AdapterState::default()).manage(NikonBatchState::default()).manage(AuthoredState::default()).manage(inverse_desktop::InverseState::default()).setup(|app|{
 let dir=app.path().app_data_dir()?;std::fs::create_dir_all(&dir)?;
 let store=core::local_store::Store::open(&dir.join("local-luts.sqlite")).map_err(std::io::Error::other)?;
 app.manage(LocalState(Mutex::new(store)));
 app.manage(asset_desktop::AssetState(Mutex::new(core::asset_library::Library::open(&dir.join("asset-library.sqlite")).map_err(std::io::Error::other)?)));Ok(())
 }).manage(CatalogState(Mutex::new(core::catalog::init().expect("catalog initialization failed")))).invoke_handler(tauri::generate_handler![asset_desktop::backup_assets,asset_desktop::merge_assets,asset_desktop::import_assets,asset_desktop::list_assets,asset_desktop::asset_relations,asset_desktop::export_asset,inverse_desktop::begin_inverse_fit,inverse_desktop::open_inverse_fit,inverse_desktop::preview_inverse_fit,inverse_desktop::export_inverse_fit,inverse_desktop::save_linked_asset,inverse_desktop::native_profile_convert,inverse_desktop::inspect_rgb_profile,inverse_desktop::export_inverse_profile,inverse_desktop::review_inverse_xmp,inverse_desktop::export_inverse_xmp,parameter_dictionary,inspect_template_adapter,preview_template_adapter,save_template_adapter,adapter_history,reopen_template_adapter,edit_nikon_adapter,edit_nikon_curve,reverse_nikon_xmp,scan_nikon_batch,save_nikon_batch,export_template_batch,export_template_adapter,begin_recipe,preview_recipe,save_recipe,export_recipe_file,import_recipe_file,reopen_authored,authored_parents,authored_reports,cancel_recipe,list_categories,search_catalog,import_cube,inspect_xmp,confirm_xmp,preview_xmp,cancel_xmp,xmp_reports,reopen_xmp,index_local_fingerprints,local_fingerprint_groups,compare_local_luts,batch_local_metadata,managed_local,update_local_metadata,backup_library,merge_library,list_local,list_recipes,open_photo,open_raw_photo,render_photo_comparison,render_style_thumbnails,render_preview,export_photo,export_edit,import_edit]).run(tauri::generate_context!()).expect("desktop runtime failed");}

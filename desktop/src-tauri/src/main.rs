#![cfg_attr(not(debug_assertions),windows_subsystem = "windows")]
use std::{sync::{Arc,Mutex},collections::BTreeMap};
use photo_studio::{self as core,AppState,Edit,Opened,RecipeItem,RawOptions,PreviewResult};
use tauri::{State,Manager};
struct CatalogState(Mutex<rusqlite::Connection>);
struct LocalState(Mutex<core::local_store::Store>);
#[derive(Default)]
struct PendingXmp(Mutex<Option<core::xmp_import::Pending>>);
#[derive(Default)]
struct AuthoredState(Mutex<Option<core::recipe_editor::Draft>>);
#[tauri::command]
fn begin_recipe(state:State<'_,AuthoredState>,source:String)->core::Result<core::recipe_editor::Review>{
 let draft=core::recipe_editor::Draft::new(&source)?;let review=draft.review()?;
 *state.0.lock().map_err(|e|e.to_string())?=Some(draft);Ok(review)
}
fn authored_draft(state:&AuthoredState,token:&str)->core::Result<core::recipe_editor::Draft>{
 let g=state.0.lock().map_err(|e|e.to_string())?;let d=g.as_ref().ok_or("没有自主配方草稿")?;
 if d.token()?!=token{return Err("草稿已变化".into());}Ok(d.clone())
}
#[tauri::command]
async fn preview_recipe(state:State<'_,AuthoredState>,photo:State<'_,AppState>,token:String,changes:BTreeMap<String,f64>,strength:f32,interpolation:String)->core::Result<PreviewResult>{
 let d=authored_draft(&state,&token)?;let s=photo.current()?;
 tauri::async_runtime::spawn_blocking(move||{let data=d.edited(&changes)?.cube()?;let l=core::catalog::parse_local(&data,"draft","cube")?;
 core::preview_selected(&s,&Edit{recipe_id:l.info.id.clone(),strength,interpolation},Some(&l))}).await.map_err(|e|e.to_string())?
}
#[tauri::command]
fn save_recipe(state:State<'_,AuthoredState>,local:State<'_,LocalState>,token:String,changes:BTreeMap<String,f64>,name:String)->core::Result<core::catalog::LocalInfo>{
 let d=authored_draft(&state,&token)?;local.0.lock().map_err(|e|e.to_string())?.save_authored(&d,&changes,&name)
}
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
async fn nikon_open(state:State<'_,core::nikon_editor::NikonState>)->core::Result<Option<serde_json::Value>>{
 let next=tauri::async_runtime::spawn_blocking(||{match rfd::FileDialog::new().set_title("选择 Nikon Picture Control 文件").pick_file(){Some(p)=>core::nikon_editor::Draft::open(&p).map(Some),None=>Ok(None)}}).await.map_err(|e|e.to_string())??;
 if let Some(d)=next{let review=d.review()?;*state.0.lock().map_err(|e|e.to_string())?=Some(d);Ok(Some(review))}else{Ok(None)}
}
#[tauri::command]
fn nikon_edit(state:State<'_,core::nikon_editor::NikonState>,token:String,request:nikon_core::EditRequest)->core::Result<serde_json::Value>{
 state.0.lock().map_err(|e|e.to_string())?.as_mut().ok_or("请先导入 Nikon 预设")?.edit(&token,&request)
}
#[tauri::command]
fn nikon_reset(state:State<'_,core::nikon_editor::NikonState>,token:String)->core::Result<serde_json::Value>{
 state.0.lock().map_err(|e|e.to_string())?.as_mut().ok_or("请先导入 Nikon 预设")?.reset(&token)
}
#[tauri::command]
async fn nikon_save(state:State<'_,core::nikon_editor::NikonState>,token:String,format:String,bake:bool)->core::Result<bool>{
 let bytes=state.0.lock().map_err(|e|e.to_string())?.as_ref().ok_or("请先导入 Nikon 预设")?.output(&token,&format,bake)?;
 tauri::async_runtime::spawn_blocking(move||{
  let p=match rfd::FileDialog::new().add_filter("Nikon export",&[format.as_str()]).set_file_name(format!("nikon-edited.{format}")).save_file(){Some(p)=>p,None=>return Ok(false)};
  if p.extension().and_then(|s|s.to_str()).map(|s|s.eq_ignore_ascii_case(&format))!=Some(true){return Err("文件扩展名不匹配".into());}
  core::nikon_editor::save_new(&p,&bytes)?;Ok(true)
 }).await.map_err(|e|e.to_string())?
}


#[tauri::command]
fn nikon_curve_preview(state:State<'_,core::nikon_editor::NikonState>,token:String,request:nikon_core::curve::CurveRequest)->core::Result<serde_json::Value>{
 state.0.lock().map_err(|e|e.to_string())?.as_ref().ok_or("请先导入 Nikon 预设")?.curve_preview(&token,&request)
}
#[tauri::command]
fn nikon_curve_apply(state:State<'_,core::nikon_editor::NikonState>,token:String,request:nikon_core::curve::CurveRequest,confirmed:bool)->core::Result<serde_json::Value>{
 state.0.lock().map_err(|e|e.to_string())?.as_mut().ok_or("请先导入 Nikon 预设")?.curve_apply(&token,&request,confirmed)
}
#[tauri::command]
async fn nikon_xmp_pick()->core::Result<Option<String>>{
 tauri::async_runtime::spawn_blocking(||{
  use std::io::Read;
  let p=match rfd::FileDialog::new().add_filter("Adobe XMP",&["xmp"]).pick_file(){Some(p)=>p,None=>return Ok(None)};
  let mut bytes=Vec::new();std::fs::File::open(p).map_err(|e|e.to_string())?.take(2_000_001).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
  if bytes.len()>2_000_000{return Err("XMP 超过 2 MB".into());}
  Ok(Some(String::from_utf8(bytes).map_err(|e|e.to_string())?))
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
fn nikon_xmp_apply(state:State<'_,core::nikon_editor::NikonState>,token:String,xml:String,strict:bool,experimental:bool,apply:bool)->core::Result<serde_json::Value>{
 state.0.lock().map_err(|e|e.to_string())?.as_mut().ok_or("请先导入 Nikon 预设")?.import_xmp(&token,&xml,strict,experimental,apply)
}


#[tauri::command]
async fn nikon_library_import(state:State<'_,core::nikon_library::NikonLibrary>,folder:bool)->core::Result<Option<serde_json::Value>>{
 let paths=tauri::async_runtime::spawn_blocking(move||{
  if folder{match rfd::FileDialog::new().pick_folder(){Some(p)=>core::nikon_library::folder_files(&p).map(Some),None=>Ok(None)}}else{Ok(rfd::FileDialog::new().pick_files())}
 }).await.map_err(|e|e.to_string())??;
 if let Some(paths)=paths{Ok(Some(state.0.lock().map_err(|e|e.to_string())?.import(&paths)?))}else{Ok(None)}
}
#[tauri::command]
fn nikon_library_search(state:State<'_,core::nikon_library::NikonLibrary>,query:String,format:String,favorite:bool,offset:u32)->core::Result<serde_json::Value>{state.0.lock().map_err(|e|e.to_string())?.search(&query,&format,favorite,offset)}
#[tauri::command]
fn nikon_library_favorite(state:State<'_,core::nikon_library::NikonLibrary>,id:String,value:bool)->core::Result<()>{state.0.lock().map_err(|e|e.to_string())?.favorite(&id,value)}
#[tauri::command]
fn nikon_library_open(state:State<'_,core::nikon_library::NikonLibrary>,editor:State<'_,core::nikon_editor::NikonState>,id:String)->core::Result<serde_json::Value>{
 let draft=state.0.lock().map_err(|e|e.to_string())?.draft(&id)?;let r=draft.review()?;
 *editor.0.lock().map_err(|e|e.to_string())?=Some(draft);Ok(r)
}
#[tauri::command]
fn nikon_library_compare(state:State<'_,core::nikon_library::NikonLibrary>,left:String,right:String)->core::Result<serde_json::Value>{state.0.lock().map_err(|e|e.to_string())?.compare(&left,&right)}
#[tauri::command]
async fn nikon_library_export(state:State<'_,core::nikon_library::NikonLibrary>,ids:Vec<String>,bake:bool)->core::Result<Option<serde_json::Value>>{
 let folder=tauri::async_runtime::spawn_blocking(||rfd::FileDialog::new().pick_folder()).await.map_err(|e|e.to_string())?;
 if let Some(p)=folder{Ok(Some(state.0.lock().map_err(|e|e.to_string())?.export_xmp(&ids,&p,bake)?))}else{Ok(None)}
}


#[tauri::command]
fn nikon_history(state:State<'_,core::nikon_editor::NikonState>,token:String,redo:bool)->core::Result<serde_json::Value>{
 state.0.lock().map_err(|e|e.to_string())?.as_mut().ok_or("请先导入预设")?.history(&token,redo)
}
#[tauri::command]
fn nikon_library_metadata(state:State<'_,core::nikon_library::NikonLibrary>,id:String,category:String,tags:Vec<String>)->core::Result<()>{
 state.0.lock().map_err(|e|e.to_string())?.metadata(&id,&category,&tags)
}
#[tauri::command]
fn nikon_library_save_version(state:State<'_,core::nikon_library::NikonLibrary>,editor:State<'_,core::nikon_editor::NikonState>,token:String)->core::Result<serde_json::Value>{
 let(name,bytes,parent)=editor.0.lock().map_err(|e|e.to_string())?.as_ref().ok_or("请先导入预设")?.snapshot(&token)?;
 state.0.lock().map_err(|e|e.to_string())?.save_version(&name,&bytes,&parent)
}
#[tauri::command]
fn nikon_library_parents(state:State<'_,core::nikon_library::NikonLibrary>,id:String)->core::Result<Vec<String>>{state.0.lock().map_err(|e|e.to_string())?.parents(&id)}


#[tauri::command]
async fn nikon_photo_preview(editor:State<'_,core::nikon_editor::NikonState>,photo:State<'_,AppState>,token:String,strength:f32,mode:String)->core::Result<serde_json::Value>{
 let(name,bytes,_)=editor.0.lock().map_err(|e|e.to_string())?.as_ref().ok_or("请先导入预设")?.snapshot(&token)?;
 let session=photo.current()?;
 tauri::async_runtime::spawn_blocking(move||core::nikon_preview::batch_mode(&session,vec![(name,bytes)],strength,&mode)).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn nikon_photo_compare(library:State<'_,core::nikon_library::NikonLibrary>,photo:State<'_,AppState>,ids:Vec<String>,strength:f32,mode:String)->core::Result<serde_json::Value>{
 if ids.is_empty()||ids.len()>4{return Err("请选择1–4个库内预设".into());}
 let items={let db=library.0.lock().map_err(|e|e.to_string())?;let mut rows=Vec::new();for id in ids{let d=db.draft(&id)?;let r=d.review()?;let(_,bytes,_)=d.snapshot(&id)?;let name=r["recipe"]["name"].as_str().filter(|v|!v.is_empty()).or_else(||r["file_name"].as_str()).unwrap_or("Nikon").to_string();rows.push((name,bytes));}rows};
 let session=photo.current()?;
 tauri::async_runtime::spawn_blocking(move||core::nikon_preview::batch_mode(&session,items,strength,&mode)).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn nikon_export_cube(editor:State<'_,core::nikon_editor::NikonState>,token:String,size:usize,mode:String)->core::Result<Option<serde_json::Value>>{
 let(name,bytes,_)=editor.0.lock().map_err(|e|e.to_string())?.as_ref().ok_or("请先导入预设")?.snapshot(&token)?;
 tauri::async_runtime::spawn_blocking(move||{
  let p=match rfd::FileDialog::new().add_filter("3D CUBE",&["cube"]).set_file_name("nikon-approximate.cube").save_file(){Some(p)=>p,None=>return Ok(None)};
  if p.extension().and_then(|v|v.to_str()).map(|s|s.eq_ignore_ascii_case("cube"))!=Some(true){return Err("请选择 CUBE 文件".into());}
  let(cube,report)=core::nikon_preview::prepare_mode(&name,&bytes,size,&mode)?;core::nikon_editor::save_new(&p,&cube)?;Ok(Some(report))
 }).await.map_err(|e|e.to_string())?
}


#[tauri::command]
async fn nikon_photo_export(editor:State<'_,core::nikon_editor::NikonState>,photo:State<'_,AppState>,token:String,strength:f32,mode:String)->core::Result<Option<serde_json::Value>>{
 let(name,bytes,_)=editor.0.lock().map_err(|e|e.to_string())?.as_ref().ok_or("请先导入预设")?.snapshot(&token)?;
 let session=photo.current()?;
 tauri::async_runtime::spawn_blocking(move||{
  let p=match rfd::FileDialog::new().add_filter("16位 PNG",&["png"]).set_file_name("nikon-approximate.png").save_file(){Some(p)=>p,None=>return Ok(None)};
  if p.extension().and_then(|v|v.to_str()).map(|s|s.eq_ignore_ascii_case("png"))!=Some(true){return Err("请选择 PNG 文件".into());}
  Ok(Some(core::nikon_preview::export_full_mode(&session,&name,&bytes,strength,&p,&mode)?))
 }).await.map_err(|e|e.to_string())?
}


#[tauri::command]
async fn nikon_similar(state:State<'_,core::nikon_library::NikonLibrary>,id:String)->core::Result<serde_json::Value>{
 state.0.lock().map_err(|e|e.to_string())?.similar(&id,12)
}
#[tauri::command]
async fn nikon_thumbnails(state:State<'_,core::nikon_library::NikonLibrary>,ids:Vec<String>)->core::Result<serde_json::Value>{
 state.0.lock().map_err(|e|e.to_string())?.thumbnails(&ids)
}


#[tauri::command]
async fn nikon_style_analysis(state:State<'_,core::nikon_library::NikonLibrary>,threshold:f64,version:String)->core::Result<serde_json::Value>{
 state.0.lock().map_err(|e|e.to_string())?.style_analysis_version(threshold,&version)
}
#[tauri::command]
async fn nikon_style_export(state:State<'_,core::nikon_library::NikonLibrary>,threshold:f64,version:String)->core::Result<bool>{
 let data={let db=state.0.lock().map_err(|e|e.to_string())?;serde_json::to_vec_pretty(&db.style_analysis_version(threshold,&version)?).map_err(|e|e.to_string())?};
 tauri::async_runtime::spawn_blocking(move||{
  let p=match rfd::FileDialog::new().add_filter("JSON",&["json"]).set_file_name("nikon-style-analysis.json").save_file(){Some(p)=>p,None=>return Ok(false)};
  if p.extension().and_then(|s|s.to_str()).map(|s|s.eq_ignore_ascii_case("json"))!=Some(true){return Err("请选择 JSON 文件".into());}
  core::nikon_editor::save_new(&p,&data)?;Ok(true)
 }).await.map_err(|e|e.to_string())?
}


#[tauri::command]
async fn nikon_zero_audit(state:State<'_,core::nikon_library::NikonLibrary>)->core::Result<serde_json::Value>{
 state.0.lock().map_err(|e|e.to_string())?.zero_distance_audit()
}
#[tauri::command]
async fn nikon_zero_export(state:State<'_,core::nikon_library::NikonLibrary>)->core::Result<bool>{
 let data={let db=state.0.lock().map_err(|e|e.to_string())?;serde_json::to_vec_pretty(&db.zero_distance_audit()?).map_err(|e|e.to_string())?};
 tauri::async_runtime::spawn_blocking(move||{
  let p=match rfd::FileDialog::new().add_filter("JSON",&["json"]).set_file_name("nikon-zero-distance-audit.json").save_file(){Some(p)=>p,None=>return Ok(false)};
  if p.extension().and_then(|s|s.to_str()).map(|s|s.eq_ignore_ascii_case("json"))!=Some(true){return Err("请选择 JSON 文件".into());}
  core::nikon_editor::save_new(&p,&data)?;Ok(true)
 }).await.map_err(|e|e.to_string())?
}


#[tauri::command]
async fn nikon_style_migration(state:State<'_,core::nikon_library::NikonLibrary>,threshold:f64)->core::Result<serde_json::Value>{
 state.0.lock().map_err(|e|e.to_string())?.style_migration(threshold)
}
#[tauri::command]
async fn nikon_migration_export(state:State<'_,core::nikon_library::NikonLibrary>,threshold:f64)->core::Result<bool>{
 let data={let db=state.0.lock().map_err(|e|e.to_string())?;serde_json::to_vec_pretty(&db.style_migration(threshold)?).map_err(|e|e.to_string())?};
 tauri::async_runtime::spawn_blocking(move||{
  let p=match rfd::FileDialog::new().add_filter("JSON",&["json"]).set_file_name("nikon-style-migration.json").save_file(){Some(p)=>p,None=>return Ok(false)};
  if p.extension().and_then(|s|s.to_str()).map(|s|s.eq_ignore_ascii_case("json"))!=Some(true){return Err("请选择 JSON 文件".into());}
  core::nikon_editor::save_new(&p,&data)?;Ok(true)
 }).await.map_err(|e|e.to_string())?
}


#[tauri::command]
async fn nikon_response_audit()->core::Result<serde_json::Value>{
 tauri::async_runtime::spawn_blocking(core::nikon_calibration::sensitivity).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn nikon_base_evidence(state:State<'_,core::nikon_library::NikonLibrary>)->core::Result<serde_json::Value>{
 state.0.lock().map_err(|e|e.to_string())?.classic_evidence()
}


#[tauri::command]
async fn nikon_interaction_audit()->core::Result<serde_json::Value>{
 tauri::async_runtime::spawn_blocking(core::nikon_calibration::interactions).await.map_err(|e|e.to_string())?
}


#[tauri::command]
async fn nikon_response_scan()->core::Result<serde_json::Value>{
 tauri::async_runtime::spawn_blocking(core::nikon_calibration::response_scan).await.map_err(|e|e.to_string())?
}


#[tauri::command]
async fn nikon_reference_compare(mode:String)->core::Result<Option<serde_json::Value>>{
 tauri::async_runtime::spawn_blocking(move||{
  let path=match rfd::FileDialog::new().add_filter("Reference manifest",&["json"]).pick_file(){Some(p)=>p,None=>return Ok(None)};
  let report=if mode=="all"{core::nikon_reference::evaluate_all(&path)?}else{core::nikon_reference::evaluate(&path,&mode)?};
  let mut saved=false;
  if let Some(p)=rfd::FileDialog::new().add_filter("JSON",&["json"]).set_file_name("nikon-reference-report.json").save_file(){
   if p.extension().and_then(|s|s.to_str()).map(|s|s.eq_ignore_ascii_case("json"))!=Some(true){return Err("请选择 JSON 文件".into());}
   core::nikon_editor::save_new(&p,&serde_json::to_vec_pretty(&report).map_err(|e|e.to_string())?)?;saved=true;
  }
  Ok(Some(serde_json::json!({"report":report,"saved":saved})))
 }).await.map_err(|e|e.to_string())?
}


#[tauri::command]
async fn nikon_fit_reference()->core::Result<Option<serde_json::Value>>{
 tauri::async_runtime::spawn_blocking(move||{
  let path=match rfd::FileDialog::new().add_filter("Fit manifest",&["json"]).pick_file(){Some(p)=>p,None=>return Ok(None)};
  let report=core::nikon_reference::fit(&path)?;let mut saved=false;
  if let Some(p)=rfd::FileDialog::new().add_filter("JSON",&["json"]).set_file_name("nikon-fit-report.json").save_file(){
   if p.extension().and_then(|s|s.to_str()).map(|s|s.eq_ignore_ascii_case("json"))!=Some(true){return Err("请选择 JSON 文件".into());}
   core::nikon_editor::save_new(&p,&serde_json::to_vec_pretty(&report).map_err(|e|e.to_string())?)?;saved=true;
  }
  Ok(Some(serde_json::json!({"report":report,"saved":saved})))
 }).await.map_err(|e|e.to_string())?
}


#[tauri::command]
async fn nikon_synthetic_fit()->core::Result<serde_json::Value>{
 tauri::async_runtime::spawn_blocking(core::nikon_reference::synthetic_fit_benchmark).await.map_err(|e|e.to_string())?
}


#[tauri::command]
async fn nikon_mixed_fit()->core::Result<serde_json::Value>{
 tauri::async_runtime::spawn_blocking(core::nikon_reference::synthetic_mixed_fit_benchmark).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn nikon_config_compare()->core::Result<Option<serde_json::Value>>{
 tauri::async_runtime::spawn_blocking(move||{
  let p=match rfd::FileDialog::new().add_filter("Calibration config / fit report",&["json"]).pick_file(){Some(p)=>p,None=>return Ok(None)};
  let config=core::nikon_reference::import_config(&p)?;
  let m=match rfd::FileDialog::new().add_filter("Reference manifest",&["json"]).pick_file(){Some(p)=>p,None=>return Ok(None)};
  let report=core::nikon_reference::compare_config(&m,&config)?;
  let mut saved=false;
  if let Some(p)=rfd::FileDialog::new().add_filter("JSON",&["json"]).set_file_name("nikon-config-comparison.json").save_file(){
   if p.extension().and_then(|s|s.to_str()).map(|s|s.eq_ignore_ascii_case("json"))!=Some(true){return Err("请选择 JSON 文件".into());}
   core::nikon_editor::save_new(&p,&serde_json::to_vec_pretty(&report).map_err(|e|e.to_string())?)?;saved=true;
  }
  Ok(Some(serde_json::json!({"report":report,"saved":saved})))
 }).await.map_err(|e|e.to_string())?
}


#[tauri::command]
async fn nikon_adaptive_fit()->core::Result<serde_json::Value>{
 tauri::async_runtime::spawn_blocking(core::nikon_reference::synthetic_adaptive_fit).await.map_err(|e|e.to_string())?
}


#[tauri::command]
async fn nikon_robustness()->core::Result<serde_json::Value>{
 tauri::async_runtime::spawn_blocking(core::nikon_reference::synthetic_robustness).await.map_err(|e|e.to_string())?
}

#[tauri::command]
async fn nikon_extended_response()->core::Result<serde_json::Value>{
 tauri::async_runtime::spawn_blocking(core::nikon_reference::extended_coefficient_audit).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn nikon_extended_fit(huber:bool)->core::Result<Option<serde_json::Value>>{
 tauri::async_runtime::spawn_blocking(move||{
  let path=match rfd::FileDialog::new().add_filter("Fit manifest",&["json"]).pick_file(){Some(p)=>p,None=>return Ok(None)};
  let report=core::nikon_reference::fit_extended(&path,huber)?;let mut saved=false;
  if let Some(p)=rfd::FileDialog::new().add_filter("JSON",&["json"]).set_file_name("nikon-extended-fit-report.json").save_file(){
   if p.extension().and_then(|s|s.to_str()).map(|s|s.eq_ignore_ascii_case("json"))!=Some(true){return Err("请选择 JSON 文件".into());}
   core::nikon_editor::save_new(&p,&serde_json::to_vec_pretty(&report).map_err(|e|e.to_string())?)?;saved=true;
  }
  Ok(Some(serde_json::json!({"report":report,"saved":saved})))
 }).await.map_err(|e|e.to_string())?
}


#[tauri::command]
async fn nikon_extended_synthetic()->core::Result<serde_json::Value>{
 tauri::async_runtime::spawn_blocking(core::nikon_reference::extended_synthetic_benchmark).await.map_err(|e|e.to_string())?
}

#[tauri::command]
async fn nikon_coupled_fit()->core::Result<serde_json::Value>{
 tauri::async_runtime::spawn_blocking(core::nikon_reference::extended_coupled_benchmark).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn nikon_loss_comparison()->core::Result<serde_json::Value>{
 tauri::async_runtime::spawn_blocking(core::nikon_reference::extended_loss_comparison).await.map_err(|e|e.to_string())?
}
fn main(){tauri::Builder::default().manage(AppState::default()).manage(core::nikon_editor::NikonState::default()).manage(PendingXmp::default()).manage(AuthoredState::default()).setup(|app|{
 let dir=app.path().app_data_dir()?;std::fs::create_dir_all(&dir)?;
 let store=core::local_store::Store::open(&dir.join("local-luts.sqlite")).map_err(std::io::Error::other)?;
 app.manage(LocalState(Mutex::new(store)));let nikon=core::nikon_library::Store::open(&dir.join("nikon-presets.sqlite")).map_err(std::io::Error::other)?;app.manage(core::nikon_library::NikonLibrary(Mutex::new(nikon)));Ok(())
 }).manage(CatalogState(Mutex::new(core::catalog::init().expect("catalog initialization failed")))).invoke_handler(tauri::generate_handler![nikon_coupled_fit,nikon_loss_comparison,nikon_extended_synthetic,nikon_extended_response,nikon_extended_fit,nikon_robustness,nikon_adaptive_fit,nikon_mixed_fit,nikon_config_compare,nikon_synthetic_fit,nikon_fit_reference,nikon_reference_compare,nikon_response_scan,nikon_interaction_audit,nikon_response_audit,nikon_base_evidence,nikon_style_migration,nikon_migration_export,nikon_zero_audit,nikon_zero_export,nikon_style_analysis,nikon_style_export,nikon_similar,nikon_thumbnails,nikon_photo_export,nikon_photo_preview,nikon_photo_compare,nikon_export_cube,nikon_history,nikon_library_metadata,nikon_library_save_version,nikon_library_parents,nikon_library_import,nikon_library_search,nikon_library_favorite,nikon_library_open,nikon_library_compare,nikon_library_export,nikon_curve_preview,nikon_curve_apply,nikon_xmp_pick,nikon_xmp_apply,nikon_open,nikon_edit,nikon_reset,nikon_save,begin_recipe,preview_recipe,save_recipe,authored_reports,cancel_recipe,list_categories,search_catalog,import_cube,inspect_xmp,confirm_xmp,preview_xmp,cancel_xmp,xmp_reports,reopen_xmp,list_local,list_recipes,open_photo,open_raw_photo,render_style_thumbnails,render_preview,export_photo,export_edit,import_edit]).run(tauri::generate_context!()).expect("desktop runtime failed");}

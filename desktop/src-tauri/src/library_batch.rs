//! Atomic metadata operations; does not touch LUT data or provenance.
use super::{Store,LocalMetadata,Result,err};
use serde::{Serialize,Deserialize};
use rusqlite::params;
use std::collections::BTreeSet;
const LIMIT:usize=256;
#[derive(Debug,Default,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchPatch{pub category:Option<String>,pub add_tags:Vec<String>,pub remove_tags:Vec<String>,pub archived:Option<bool>,pub favorite:Option<bool>}
#[derive(Debug,Serialize)]
pub struct BatchReport{pub selected:usize,pub changed:usize,pub unchanged:usize}
fn tag(t:&str)->Result<String>{
 let t=t.trim();
 if t.is_empty()||t.chars().count()>32||t.chars().any(char::is_control){return Err("标签须为1–32个非控制字符".into());}
 Ok(t.into())
}
impl Store{
 pub fn batch_update(&mut self,ids:&[String],patch:BatchPatch)->Result<BatchReport>{
  if ids.is_empty()||ids.len()>LIMIT||ids.iter().collect::<BTreeSet<_>>().len()!=ids.len(){return Err("请选择1–256个不同的本地模板".into());}
  if patch.add_tags.len()>16||patch.remove_tags.len()>16{return Err("每次最多增加或移除16个标签".into());}
  let add=patch.add_tags.iter().map(|t|tag(t)).collect::<Result<Vec<_>>>()?;
  let remove=patch.remove_tags.iter().map(|t|tag(t).map(|s|s.to_lowercase())).collect::<Result<BTreeSet<_>>>()?;
  if add.iter().any(|t|remove.contains(&t.to_lowercase())){return Err("同一标签不能同时增加与移除".into());}
  if let Some(category)=&patch.category{if !category.is_empty()&&!super::catalog::categories()?.iter().any(|c|&c.id==category){return Err("unknown category".into());}}
  let tx=self.db.transaction().map_err(err)?;let mut changed=0;
  for id in ids{
   let (name,category,raw,archived,favorite):(String,String,String,bool,bool)=tx.query_row("SELECT COALESCE(m.display_name,l.name),COALESCE(m.category,''),COALESCE(m.tags_json,'[]'),COALESCE(m.archived,0),COALESCE(f.favorite,0) FROM local_lut l LEFT JOIN local_metadata m ON l.id=m.local_id LEFT JOIN local_favorite f ON l.id=f.local_id WHERE l.id=?1",params![id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).map_err(err)?;
   let old_tags:Vec<String>=serde_json::from_str(&raw).map_err(err)?;
   let mut tags=old_tags.clone();tags.retain(|t|!remove.contains(&t.to_lowercase()));
   for t in &add{if !tags.iter().any(|x|x.to_lowercase()==t.to_lowercase()){tags.push(t.clone());}}
   let next_cat=patch.category.clone().unwrap_or_else(||category.clone());
   let next_archive=patch.archived.unwrap_or(archived);let next_favorite=patch.favorite.unwrap_or(favorite);
   let meta_changed=next_cat!=category||tags!=old_tags||next_archive!=archived;
   if meta_changed{
    let m=Self::normalize_metadata(LocalMetadata{name,category:next_cat,tags,archived:next_archive})?;
    tx.execute("INSERT INTO local_metadata VALUES(?1,?2,?3,?4,?5) ON CONFLICT(local_id) DO UPDATE SET category=excluded.category,tags_json=excluded.tags_json,archived=excluded.archived",params![id,m.name,m.category,serde_json::to_string(&m.tags).map_err(err)?,m.archived]).map_err(err)?;
   }
   if patch.favorite.is_some(){
    tx.execute("INSERT INTO local_favorite VALUES(?1,?2) ON CONFLICT(local_id) DO UPDATE SET favorite=excluded.favorite",params![id,next_favorite]).map_err(err)?;
   }
   if meta_changed||next_favorite!=favorite{changed+=1;}
  }
  tx.commit().map_err(err)?;self.active=None;Ok(BatchReport{selected:ids.len(),changed,unchanged:ids.len()-changed})
 }
}
#[cfg(test)]mod tests{
 use super::*;use std::{path::Path,collections::BTreeMap};
 #[test]fn batch_metadata_favorites_and_rollback(){
  let mut store=Store::open(Path::new(":memory:")).unwrap();let d=crate::recipe_editor::Draft::new("neutral").unwrap();
  let a=store.save_authored(&d,&BTreeMap::new(),"first").unwrap();
  let b=store.save_authored(&d,&BTreeMap::from([("exposure".into(),0.7)]),"second").unwrap();
  let ids=vec![a.id.clone(),b.id.clone()];
  let r=store.batch_update(&ids,BatchPatch{add_tags:vec!["Portrait".into(),"portrait".into()],archived:Some(true),favorite:Some(true),..Default::default()}).unwrap();assert_eq!(r.changed,2);
  let rows=store.managed().unwrap();assert!(rows.iter().all(|r|r.favorite&&r.metadata.archived&&r.metadata.tags==vec!["Portrait"]));
  assert!(store.batch_update(&[a.id.clone(),"missing".into()],BatchPatch{favorite:Some(false),..Default::default()}).is_err());
  assert!(store.managed().unwrap().iter().all(|r|r.favorite));
  let r=store.batch_update(&ids,BatchPatch{remove_tags:vec!["PORTRAIT".into()],archived:Some(false),favorite:Some(false),..Default::default()}).unwrap();assert_eq!(r.changed,2);
  assert!(store.managed().unwrap().iter().all(|r|!r.favorite&&!r.metadata.archived&&r.metadata.tags.is_empty()));
  assert!(store.batch_update(&[a.id.clone(),a.id.clone()],BatchPatch::default()).is_err());
  assert_eq!(store.authored_reports(&a.id).unwrap().len(),1);assert_eq!(store.get(&a.id).unwrap().info.id,a.id);
 }
}

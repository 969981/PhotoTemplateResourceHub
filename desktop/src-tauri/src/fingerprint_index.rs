//! Rebuildable, content-addressed index. Never edits LUT payloads.
use super::{Store,Result,err,catalog,library_fingerprint::hash};
use lut_core::fingerprint::{Signature,VERSION};
use rusqlite::params;
use serde::Serialize;
const PAGE:usize=32;
#[derive(Serialize,Debug)]
pub struct IndexPage{pub version:&'static str,pub total:usize,pub indexed:usize,pub checked:usize,pub rebuilt:usize,pub reused:usize,pub skipped:Vec<IndexSkip>,pub next_after:Option<String>}
#[derive(Serialize,Debug)]
pub struct IndexSkip{pub id:String,pub reason:String}
#[derive(Serialize,Debug)]
pub struct GroupMember{pub id:String,pub name:String,pub format:String,pub size:usize,pub archived:bool}
#[derive(Serialize,Debug)]
pub struct Group{pub fingerprint:String,pub count:usize,pub members:Vec<GroupMember>}
#[derive(Serialize,Debug)]
pub struct GroupPage{pub version:&'static str,pub total_templates:usize,pub indexed:usize,pub groups:Vec<Group>,pub next_after:Option<String>}
fn cursor_ok(s:&str,len:usize)->bool{s.is_empty()||(s.len()==len&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)))}
impl Store{
 /// Re-index all pages in ID order; skip cache hits unless refresh requested.
 /// The cache is derived, not an integrity check for previously indexed bytes.
 pub fn index_fingerprints(&mut self,after:&str,refresh:bool)->Result<IndexPage>{
  if !after.is_empty()&&!after.strip_prefix("local:").is_some_and(|s|cursor_ok(s,64)&&!s.is_empty()){return Err("invalid index cursor".into());}
  let total=self.db.query_row("SELECT count(*) FROM local_lut",[],|r|r.get(0)).map_err(err)?;
  let mut result=IndexPage{version:VERSION,total,indexed:0,checked:0,rebuilt:0,reused:0,skipped:vec![],next_after:None};
  let ids={
   let mut st=self.db.prepare("SELECT id FROM local_lut WHERE id>?1 ORDER BY id LIMIT 33").map_err(err)?;
   let rows=st.query_map(params![after],|r|r.get::<_,String>(0)).map_err(err)?;
   rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?
  };
  if ids.len()>PAGE{result.next_after=Some(ids[PAGE-1].clone());}
  let tx=self.db.transaction().map_err(err)?;
  for id in ids.into_iter().take(PAGE){
   result.checked+=1;
   let cached:Option<String>=tx.query_row("SELECT fingerprint FROM lut_fingerprint WHERE local_id=?1 AND version=?2",params![id,VERSION],|r|r.get(0)).optional().map_err(err)?;
   if !refresh&&cached.as_deref().is_some_and(|x|cursor_ok(x,64)&&!x.is_empty()){result.reused+=1;continue;}
   let compute=(||->Result<String>{
    let (name,format,size,data):(String,String,usize,Vec<u8>)=tx.query_row("SELECT name,format,size,payload FROM local_lut WHERE id=?1",params![id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).map_err(err)?;
    let l=catalog::parse_local(&data,&name,&format)?;
    if l.info.id!=id||l.info.size!=size{return Err("LUT identity mismatch".into());}
    hash(&Signature::new(&l.lut)?)
   })();
   match compute{
    Ok(fp)=>{tx.execute("INSERT INTO lut_fingerprint(local_id,version,fingerprint) VALUES(?1,?2,?3) ON CONFLICT(local_id,version) DO UPDATE SET fingerprint=excluded.fingerprint",params![id,VERSION,fp]).map_err(err)?;result.rebuilt+=1;}
    Err(reason)=>{tx.execute("DELETE FROM lut_fingerprint WHERE local_id=?1 AND version=?2",params![id,VERSION]).map_err(err)?;result.skipped.push(IndexSkip{id,reason});}
   }
  }
  result.indexed=tx.query_row("SELECT count(*) FROM lut_fingerprint WHERE version=?1",params![VERSION],|r|r.get(0)).map_err(err)?;
  tx.commit().map_err(err)?;Ok(result)
 }
 /// Identical quantized fingerprints only. Never infer transitive similarity.
 /// Member previews are limited to 64; group count is exact.
 pub fn fingerprint_groups(&self,after:&str)->Result<GroupPage>{
  if !cursor_ok(after,64){return Err("invalid group cursor".into());}
  let total_templates=self.db.query_row("SELECT count(*) FROM local_lut",[],|r|r.get(0)).map_err(err)?;
  let indexed=self.db.query_row("SELECT count(*) FROM lut_fingerprint WHERE version=?1",params![VERSION],|r|r.get(0)).map_err(err)?;
  let mut st=self.db.prepare("SELECT fingerprint,count(*) FROM lut_fingerprint WHERE version=?1 AND fingerprint>?2 GROUP BY fingerprint HAVING count(*)>1 ORDER BY fingerprint LIMIT 33").map_err(err)?;
  let rows=st.query_map(params![VERSION,after],|r|Ok((r.get::<_,String>(0)?,r.get::<_,usize>(1)?))).map_err(err)?;
  let keys=rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?;
  let next_after=if keys.len()>PAGE{Some(keys[PAGE-1].0.clone())}else{None};
  let mut groups=Vec::new();
  for (fingerprint,count) in keys.into_iter().take(PAGE){
   let mut st=self.db.prepare("SELECT l.id,COALESCE(m.display_name,l.name),l.format,l.size,COALESCE(m.archived,0) FROM lut_fingerprint f JOIN local_lut l ON l.id=f.local_id LEFT JOIN local_metadata m ON m.local_id=l.id WHERE f.version=?1 AND f.fingerprint=?2 ORDER BY l.id LIMIT 64").map_err(err)?;
   let rows=st.query_map(params![VERSION,fingerprint],|r|Ok(GroupMember{id:r.get(0)?,name:r.get(1)?,format:r.get(2)?,size:r.get(3)?,archived:r.get(4)?})).map_err(err)?;
   let members=rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?;
   groups.push(Group{fingerprint,count,members});
  }
  Ok(GroupPage{version:VERSION,total_templates,indexed,groups,next_after})
 }
}
use rusqlite::OptionalExtension;
#[cfg(test)]mod tests{
 use super::*;use std::{path::Path,collections::BTreeMap};
 #[test]fn index_reuses_and_groups_distinct_payloads(){
  let mut store=Store::open(Path::new(":memory:")).unwrap();
  let d=crate::recipe_editor::Draft::new("neutral").unwrap();
  let a=store.save_authored(&d,&BTreeMap::new(),"neutral").unwrap();
  let mut data=d.cube().unwrap();data.extend_from_slice(b"\n# second serialization\n");
  let b=catalog::parse_local(&data,"copy","cube").unwrap();
  store.db.execute("INSERT INTO local_lut VALUES(?1,'copy','cube',?2,?3)",params![b.info.id,b.info.size,data]).unwrap();
  let c=store.save_authored(&d,&BTreeMap::from([("exposure".into(),0.7)]),"bright").unwrap();
  let first=store.index_fingerprints("",false).unwrap();assert_eq!((first.indexed,first.rebuilt),(3,3));
  let again=store.index_fingerprints("",false).unwrap();assert_eq!((again.reused,again.rebuilt),(3,0));
  let g=store.fingerprint_groups("").unwrap();assert_eq!(g.groups.len(),1);assert_eq!(g.groups[0].count,2);assert!(g.groups[0].members.iter().any(|m|m.id==a.id));assert!(!g.groups[0].members.iter().any(|m|m.id==c.id));
  let forced=store.index_fingerprints("",true).unwrap();assert_eq!(forced.rebuilt,3);
  store.db.execute("UPDATE local_lut SET payload=x'00' WHERE id=?1",params![a.id]).unwrap();
  let refreshed=store.index_fingerprints("",true).unwrap();assert_eq!(refreshed.skipped.len(),1);assert_eq!(refreshed.indexed,2);assert!(store.fingerprint_groups("").unwrap().groups.is_empty());
  assert_eq!(store.list().unwrap().len(),3);assert!(store.fingerprint_groups("bad").is_err());
 }
}

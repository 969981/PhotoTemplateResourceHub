use serde::{Deserialize, Serialize};
#[derive(Debug, Serialize, Deserialize)]
pub struct Category { pub id: String, pub name_zh: String, pub name_en: String, pub parent: Option<String> }
#[derive(Debug, Serialize, Deserialize)]
pub struct Tag { pub id: String, pub dimension: String, pub name_zh: String, pub name_en: String }
pub fn categories() -> serde_json::Result<Vec<Category>> { serde_json::from_str(include_str!("../../../taxonomy/categories.json")) }
pub fn tags() -> serde_json::Result<Vec<Tag>> { serde_json::from_str(include_str!("../../../taxonomy/tags.json")) }
#[cfg(test)] mod tests { use super::*; use std::collections::HashSet;
#[test] fn taxonomy_integrity() { let c = categories().unwrap(); let ids: HashSet<_> = c.iter().map(|x| &x.id).collect(); assert_eq!(ids.len(), c.len()); assert_eq!(c.iter().filter(|x| x.parent.is_none()).count(), 12); for item in &c { if let Some(p) = &item.parent { assert!(ids.contains(p)); } } let t = tags().unwrap(); assert_eq!(t.iter().map(|x| &x.id).collect::<HashSet<_>>().len(), t.len()); }
}

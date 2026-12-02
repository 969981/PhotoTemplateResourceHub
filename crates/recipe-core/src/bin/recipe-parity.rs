use std::{io::{self,Write},error::Error};
fn main()->Result<(),Box<dyn Error>>{
 let c=recipe_core::catalog()?;let mut out=io::BufWriter::new(io::stdout().lock());
 for r in c.recipes{for n in [17,33,65]{
   let l=r.parameters.generate(n)?;
   // Binary stream: id length, UTF8 id, dimension, then red-fast f32 little endian.
   out.write_all(&(r.id.len()as u32).to_le_bytes())?;out.write_all(r.id.as_bytes())?;out.write_all(&(n as u32).to_le_bytes())?;
   for v in l.samples(){for x in v{out.write_all(&x.to_le_bytes())?;}}
 }}
 out.flush()?;Ok(())
}

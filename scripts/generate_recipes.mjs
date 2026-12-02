import fs from 'node:fs/promises';
import crypto from 'node:crypto';
import {generateRecipe,serializeCube} from '../site/recipe-core.mjs';
import {parseCube,applyPixel} from '../site/core.mjs';
const data=JSON.parse(await fs.readFile('recipes/chinese-styles.json','utf8'));
const cats=new Set(JSON.parse(await fs.readFile('taxonomy/categories.json','utf8')).map(x=>x.id));
const ids=new Set(), hashes=new Set(), results=[];
const out='build/recipe-luts';await fs.mkdir(out,{recursive:true});
for(const r of data.recipes){
 if(!/^[a-z0-9-]+$/.test(r.id)||ids.has(r.id)||!cats.has(r.category)||!r.name_zh)throw Error('invalid recipe metadata');ids.add(r.id);
 for(const n of [17,33,65]){
  const lut=generateRecipe(r,n),text=serializeCube(lut),parsed=parseCube(text);
  let error=0;for(let i=0;i<lut.data.length;i++)error=Math.max(error,Math.abs(lut.data[i]-parsed.data[i]));
  if(error>6e-7)throw Error('roundtrip error');
  const sha=crypto.createHash('sha256').update(text).digest('hex');if(hashes.has(sha))throw Error('duplicate generated LUT');hashes.add(sha);
  const p=[.24,.52,.81],zero=applyPixel(parsed,p,0);if(zero.some((v,i)=>Math.abs(v-p[i])>1e-7))throw Error('strength zero mismatch');
  await fs.writeFile(out+'/'+r.id+'-'+n+'.cube',text);
  results.push({id:r.id,resolution:n,sha256:sha,max_roundtrip_error:error});
 }
}
await fs.writeFile('build/recipe-report.json',JSON.stringify({recipes:ids.size,generated_luts:results.length,unique_hashes:hashes.size,results,publication_approved:false},null,2)+'\n');
console.log('Recipe generation: '+ids.size+' recipes; '+results.length+' LUTs; '+hashes.size+' unique SHA256');

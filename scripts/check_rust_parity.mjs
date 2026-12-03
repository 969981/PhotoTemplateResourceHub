import fs from 'node:fs';
import {spawnSync} from 'node:child_process';
import {generateRecipe} from '../site/recipe-core.mjs';
const c=JSON.parse(fs.readFileSync('recipes/chinese-styles.json','utf8'));
const exe=process.argv[2]||'target/release/recipe-parity';
const run=spawnSync(exe,[],{maxBuffer:Math.max(160*1024*1024,c.recipes.length*(17**3+33**3+65**3)*12+1024*1024)});
if(run.status!==0||run.error)throw Error(String(run.error||run.stderr));
let at=0,max=0,values=0,records=0;const results=[];
for(const r of c.recipes)for(const n of [17,33,65]){
 const len=run.stdout.readUInt32LE(at);at+=4;
 const id=run.stdout.toString('utf8',at,at+len);at+=len;
 const dim=run.stdout.readUInt32LE(at);at+=4;
 if(id!==r.id||dim!==n)throw Error('record mismatch');
 const js=generateRecipe(r,n).data;let err=0;
 for(const v of js){const x=run.stdout.readFloatLE(at);at+=4;if(!Number.isFinite(x))throw Error('nonfinite');err=Math.max(err,Math.abs(x-v));values++;}
 if(err>2e-6)throw Error(id+' max error '+err);
 max=Math.max(max,err);records++;results.push({id,n,max_absolute_error:err});
}
if(at!==run.stdout.length)throw Error('trailing bytes');
fs.mkdirSync('build',{recursive:true});fs.writeFileSync('build/rust-parity.json',JSON.stringify({records,values,max_absolute_error:max,results},null,2));
console.log('Rust JS parity: '+records+' LUTs; '+values+' channel values; max error '+max);

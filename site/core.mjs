export function filterRows(rows, filters, cats, tags, aliases={}) {
 const q=filters.query.trim().toLowerCase(), alias=aliases[filters.query.trim()];
 return rows.filter(r=>{
  const matched=r.categories.some(c=>c===filters.category||c.startsWith(filters.category+'.'));
  if(filters.category&&!matched||filters.source&&r.source_id!==filters.source||filters.format&&r.format_candidate!==filters.format||filters.tag&&!r.tags.includes(filters.tag)||filters.translated&&!r.name_zh)return false;
  const words=[r.name_zh,r.name_original,r.source_id,r.format_candidate,...r.categories.flatMap(c=>[c,cats[c]?.name_zh,cats[c]?.name_en]),...r.tags.flatMap(t=>[t,tags[t]?.name_zh,tags[t]?.name_en])].filter(Boolean).join(' ').toLowerCase();
  return !q||q.split(/\s+/).every(w=>words.includes(w))||(alias&&r.categories.some(c=>c===alias||c.startsWith(alias+'.')));
 });
}
export function parseCube(text){
 let n=0,min=[0,0,0],max=[1,1,1],v=[],seen=new Set();
 for(const raw of text.replace(/^\ufeff/,'').split(/\r?\n/)){
  const line=raw.trim();if(!line||line.startsWith('#')||/^TITLE\s/.test(line))continue;
  const p=line.split('#')[0].trim().split(/\s+/), k=p[0];
  if(['LUT_3D_SIZE','DOMAIN_MIN','DOMAIN_MAX'].includes(k)){
   if(seen.has(k)||v.length)throw Error('重复或乱序的 CUBE 头');seen.add(k);
   if(k==='LUT_3D_SIZE'){n=Number(p[1]);if(p.length!==2||!Number.isInteger(n)||n<2||n>65)throw Error('浏览器支持 2–65³ LUT');}
   else {let a=p.slice(1).map(Number);if(a.length!==3||!a.every(Number.isFinite))throw Error('无效 DOMAIN');if(k==='DOMAIN_MIN')min=a;else max=a;}
  }else{
   if(!n||p.length!==3||v.length>=3*n**3)throw Error('不支持 1D shaper 或无效采样');
   const a=p.map(Number);if(!a.every(Number.isFinite)||a.some(x=>Math.abs(x)>1e6))throw Error('无效数值');v.push(...a);
  }
 }
 if(!n||v.length!==3*n**3||min.some((x,i)=>!(max[i]>x)||!Number.isFinite(max[i]-x)))throw Error('CUBE 数量或定义域无效');
 return {n,min,max,data:Float32Array.from(v)};
}
export function applyPixel(lut,rgb,strength){
 const {n,min,max,data}=lut,p=rgb.map((v,i)=>Math.min(1,Math.max(0,(v-min[i])/(max[i]-min[i])))*(n-1));
 const lo=p.map(Math.floor),hi=lo.map(x=>Math.min(x+1,n-1)),f=p.map((x,i)=>x-lo[i]),out=[0,0,0];
 for(let b=0;b<2;b++)for(let g=0;g<2;g++)for(let r=0;r<2;r++){
  const i=3*((r?hi[0]:lo[0])+n*((g?hi[1]:lo[1])+n*(b?hi[2]:lo[2]))), w=(r?f[0]:1-f[0])*(g?f[1]:1-f[1])*(b?f[2]:1-f[2]);
  for(let c=0;c<3;c++)out[c]+=data[i+c]*w;
 }
 return out.map((x,i)=>Math.min(1,Math.max(0,rgb[i]*(1-strength)+x*strength)));
}
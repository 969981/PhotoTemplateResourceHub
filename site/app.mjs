import {filterRows,parseCube,applyPixel} from './core.mjs';
import {generateRecipe} from './recipe-core.mjs';
const $=id=>document.getElementById(id), el=(tag,text,cls)=>{const x=document.createElement(tag);if(text!==undefined)x.textContent=text;if(cls)x.className=cls;return x;};
let rows=[],cats={},tags={},aliases={},limit=48;
function option(id,value,name){const x=el('option',name);x.value=value;$(id).append(x)}
function display(reset=false){
 if(reset)limit=48;
 const fs={query:$('query').value,category:$('category').value,source:$('source').value,format:$('format').value,tag:$('tag').value,translated:$('translated').checked};
 const matches=filterRows(rows,fs,cats,tags,aliases);
 $('count').textContent='匹配 '+matches.length+' / '+rows.length+' 项候选资源';$('cards').replaceChildren();
 for(const r of matches.slice(0,limit)){
  const card=el('article',undefined,'card'),chips=el('div',undefined,'chips');
  card.append(el('p',r.source_id+' · '+r.format_candidate,'meta'),el('h3',r.name_zh||r.name_original));
  if(r.name_zh)card.append(el('p',r.name_original,'meta'));
  for(const c of r.categories)chips.append(el('span',cats[c]?.name_zh||c,'chip'));
  for(const t of r.tags)chips.append(el('span',tags[t]?.name_zh||t,'chip'));
  card.append(chips,el('p','授权：'+(r.declared_license||'未确认')+'（未发布审核）','meta'));
  $('cards').append(card);
 }
 $('more').hidden=matches.length<=limit;
}
for(const id of ['query','category','source','format','tag','translated'])$(id).addEventListener('input',()=>display(true));
$('more').addEventListener('click',()=>{limit+=48;display()});
try{
 const response=await fetch('data/catalog.json');if(!response.ok)throw Error('索引未构建');
 const data=await response.json();rows=data.rows;cats=Object.fromEntries(data.categories.map(c=>[c.id,c]));tags=Object.fromEntries(data.tags.map(t=>[t.id,t]));aliases=data.aliases;
 for(const c of data.categories)option('category',c.id,(c.parent?'　':'')+c.name_zh);
 for(const x of [...new Set(rows.map(r=>r.source_id))].sort())option('source',x,x);
 for(const x of [...new Set(rows.map(r=>r.format_candidate))].sort())option('format',x,x);
 for(const t of data.tags)option('tag',t.id,t.name_zh);
 display();
}catch(e){$('count').textContent='资源索引加载失败：'+e.message+'。请先运行构建脚本。'}
let lut=null,original=null,frame=0,recipes=[];
try {const response=await fetch('data/recipes.json');if(!response.ok)throw Error('配方加载失败');recipes=(await response.json()).recipes;for(const r of recipes)option('recipe',r.id,r.name_zh+' · '+r.name_en)} catch(e){$('previewStatus').textContent=e.message}
$('recipe').addEventListener('change',()=>{try{const r=recipes.find(x=>x.id===$('recipe').value);lut=r?generateRecipe(r,33):null;$('cube').value='';schedule()}catch(e){$('previewStatus').textContent=e.message}});
function render(){
 if(!original)return;
 const strength=Number($('strength').value)/100;$('strengthValue').value=Math.round(strength*100)+'%';
 const target=$('after');target.width=original.width;target.height=original.height;const ctx=target.getContext('2d'),output=ctx.createImageData(original.width,original.height);output.data.set(original.data);
 if(lut)for(let i=0;i<output.data.length;i+=4){const rgb=[original.data[i]/255,original.data[i+1]/255,original.data[i+2]/255],v=applyPixel(lut,rgb,strength);for(let c=0;c<3;c++)output.data[i+c]=Math.round(255*v[c]);}
 ctx.putImageData(output,0,0);$('previewStatus').textContent=lut?'已应用 '+lut.n+'³ LUT；本地显示 sRGB 假设。':'已加载照片，请选择自主配方或 CUBE。';
}
function schedule(){cancelAnimationFrame(frame);frame=requestAnimationFrame(render)}
$('strength').addEventListener('input',()=>{$('strengthValue').value=$('strength').value+'%';schedule()});
$('photo').addEventListener('change',async()=>{try{const f=$('photo').files[0];if(!f)return;if(f.size>40*1024*1024)throw Error('照片超过 40 MiB');const im=await createImageBitmap(f);const factor=Math.min(1,512/Math.max(im.width,im.height)),c=$('before');c.width=Math.max(1,Math.round(im.width*factor));c.height=Math.max(1,Math.round(im.height*factor));const ctx=c.getContext('2d');ctx.drawImage(im,0,0,c.width,c.height);im.close();original=ctx.getImageData(0,0,c.width,c.height);schedule()}catch(e){$('previewStatus').textContent=e.message}});
$('cube').addEventListener('change',async()=>{try{const f=$('cube').files[0];if(!f)return;if(f.size>40*1024*1024)throw Error('CUBE 超过 40 MiB');lut=parseCube(await f.text());$('recipe').value='';$('previewStatus').textContent='已读取 '+lut.n+'³ LUT';schedule()}catch(e){lut=null;$('previewStatus').textContent=e.message}});

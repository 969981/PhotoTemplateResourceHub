const $=id=>document.getElementById(id);
const invoke=(name,args={})=>window.__TAURI__.core.invoke(name,args);
let recipes=[],selected="korean-cream-v2",session=false,busy=false,request=0,timer;
let favorites=new Set();
try{favorites=new Set(JSON.parse(localStorage.getItem("favorites")||"[]"));}catch{}
function status(s){$("status").textContent=s}
function edit(){return {recipe_id:selected,strength:Number($("strength").value)/100,interpolation:$("interpolation").value}}
function controls(){for(const id of ["open","openRaw","save","sidecar","loadSidecar"])$(id).disabled=busy||(!["open","openRaw"].includes(id)&&!session)}
function list(){
 const q=$("search").value.trim().toLowerCase();$("recipes").replaceChildren();
 for(const r of recipes.filter(r=>(!$("favorites").checked||favorites.has(r.id))&&(r.id.toLowerCase().includes(q)||r.name_zh.includes(q)))){
  const row=document.createElement("div");row.className="recipe"+(r.id===selected?" active":"");
  const b=document.createElement("button");b.textContent=r.name_zh;b.onclick=()=>{selected=r.id;list();schedule()};
  const s=document.createElement("button");s.className="star";s.textContent=favorites.has(r.id)?"★":"☆";s.title="收藏";s.onclick=()=>{if(favorites.has(r.id))favorites.delete(r.id);else favorites.add(r.id);try{localStorage.setItem("favorites",JSON.stringify([...favorites]))}catch{}list()};
  row.append(b,s);$("recipes").append(row)
 }
 $("selected").textContent=recipes.find(r=>r.id===selected)?.name_zh||"—";
}
async function render(id){
 if(!session||busy)return;
 try{const result=await invoke("render_preview",{edit:edit()});if(id===request){$("after").src=result.url;histogram(result);status("预览已更新 · 原图未修改")}}catch(e){if(id===request)status(String(e))}
}
function schedule(){clearTimeout(timer);const id=++request;$("value").value=$("strength").value+"%";timer=setTimeout(()=>render(id),120)}
async function exclusive(fn){if(busy)return;busy=true;++request;clearTimeout(timer);controls();try{await fn()}catch(e){status(String(e))}finally{busy=false;controls();if(session)schedule()}}
$("open").onclick=()=>exclusive(async()=>{status("请选择照片…");const result=await invoke("open_photo",{assumeSrgb:$("assume").checked});if(!result){status("已取消导入");return}session=true;$("before").src=result.preview;$("after").src=result.preview;$("info").textContent=result.name+" · "+result.width+" × "+result.height+" · "+result.source;status("照片已导入")});
$("save").onclick=()=>exclusive(async()=>{status("请选择新文件路径…");const ok=await invoke("export_photo",{edit:edit()});status(ok?"16位 PNG 已导出":"已取消导出")});
$("sidecar").onclick=()=>exclusive(async()=>{const ok=await invoke("export_edit",{edit:edit()});status(ok?"编辑参数已保存":"已取消保存")});
$("search").oninput=list;$("favorites").onchange=list;$("strength").oninput=schedule;$("interpolation").onchange=schedule;$("reset").onclick=()=>{$("strength").value=70;schedule()};
try{recipes=await invoke("list_recipes");list();controls()}catch(e){status("启动失败："+String(e))}

function histogram(result){
 const c=$("hist"),ctx=c.getContext("2d");ctx.clearRect(0,0,c.width,c.height);const max=Math.max(1,...result.histogram.flat());
 ctx.globalCompositeOperation="screen";
 for(let k=0;k<3;k++){ctx.fillStyle=["#db6666","#70c58a","#7199e4"][k];ctx.beginPath();ctx.moveTo(0,c.height);
 for(let i=0;i<256;i++)ctx.lineTo(i*c.width/255,c.height-result.histogram[k][i]/max*(c.height-4));
 ctx.lineTo(c.width,c.height);ctx.closePath();ctx.fill();}
 ctx.globalCompositeOperation="source-over";
}
$("openRaw").onclick=()=>exclusive(async()=>{status("选择 RAW 和可信 LibRaw EXE…");const result=await invoke("open_raw_photo",{options:{white_balance:$("wb").value,brightness:Number($("brightness").value),highlight:Number($("highlight").value),quality:3,half_size:$("half").checked}});if(!result){status("取消");return}session=true;$("before").src=result.preview;$("after").src=result.preview;$("info").textContent=result.name+" · "+result.width+" × "+result.height+" · "+result.source;status("RAW 已导入")});
$("loadSidecar").onclick=()=>exclusive(async()=>{const e=await invoke("import_edit");if(!e){status("取消");return}selected=e.recipe_id;$("strength").value=e.strength*100;$("interpolation").value=e.interpolation;list();status("编辑参数已恢复")});

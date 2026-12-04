import {EditHistory} from "./edit-history.mjs";
const $=id=>document.getElementById(id);
const invoke=(name,args={})=>window.__TAURI__.core.invoke(name,args);
let assetAfter=null,assetFilter=null;
let inverseSession=null,inverseParams=null,inverseXmpReview=null;
const inverseHistory=new EditHistory(50);let inverseRevision=0;
let recipes=[],selected="korean-cream-v2",session=false,busy=false,localCubes=[],request=0,timer,thumbPage=0,thumbGeneration=0,pendingXmp=null,xmpChanges={},xmpCurves={},draftRevision=0,authoredDraft=null,authoredChanges={},authoredRevision=0,authoredShape=null;
const authoredHistory=new EditHistory(50);let authoredTimer,authoredInFlight=false,authoredQueued=false;
let favorites=new Set();let localCategories=[],manageId=null;let duplicateId=null,duplicateAfter=null;let groupAfter=null;let visualIds=[],localThumbPage=0,visualRevision=0;const batchIds=new Set();let adapterReport=null;let nikonEdits={parameters:{},colors:{}};let nikonBatch=null,nikonCurvePoints=[];
try{favorites=new Set(JSON.parse(localStorage.getItem("favorites")||"[]"));}catch{}
function status(s){$("status").textContent=s}
function edit(){return {recipe_id:selected,strength:Number($("strength").value)/100,interpolation:$("interpolation").value}}
function controls(){if(typeof assetControls==='function')assetControls();if(typeof inverseEnabled==='function')inverseEnabled();$("adapterInspect").disabled=busy;const adapterReady=!!adapterReport&&$("adapterConsent").checked;$("adapterPreview").disabled=busy||!session||!adapterReady;$("adapterCube").disabled=busy||!adapterReady;$("adapterXmp").disabled=busy||!adapterReady||!adapterReport?.can_export_xmp;$("adapterJson").disabled=busy||!adapterReady;$("adapterSave").disabled=busy||!adapterReady;$("adapterNative").disabled=busy||!adapterReady||!["NP3","NCP"].includes(adapterReport?.source_format);$("nikonApply").disabled=busy||adapterReport?.detail?.semantic_status!=="flexible_color";$("nikonReverse").disabled=busy||!adapterReady||adapterReport?.detail?.semantic_status!=="flexible_color";$("nikonCurveApply").disabled=busy||!$("nikonCurveConsent").checked||nikonCurvePoints.length<2;$("nikonBatchScan").disabled=busy;$("nikonBatchSave").disabled=busy||!nikonBatch?.accepted||!$("nikonBatchConsent").checked;$("batchExport").disabled=busy||!nikonBatch?.accepted||!$("nikonBatchConsent").checked;$("adapterHistory").disabled=busy||!selected.startsWith("local:");for(const id of ["open","openRaw","save","sidecar","loadSidecar","cubeImport","haldImport","thumbs","xmpImport"])$(id).disabled=busy||(!["open","openRaw","cubeImport","haldImport","xmpImport"].includes(id)&&!session)||(id==="sidecar"&&selected.startsWith("local:"));$("xmpHistory").disabled=busy||!selected.startsWith("local:");$("xmpConfirm").disabled=busy||!pendingXmp?.report.mapped.length||!$("xmpConsent").checked;$("xmpCancel").disabled=busy;$("xmpPreview").disabled=busy||!session||!pendingXmp?.report.mapped.length;$("xmpReset").disabled=busy||!pendingXmp;$("recipeNeutral").disabled=busy;$("recipeDerive").disabled=busy||selected.startsWith("local:");$("recipeHistory").disabled=busy||!selected.startsWith("local:");$("recipePreview").disabled=busy||!session||!authoredDraft;$("recipeSave").disabled=busy||!authoredDraft;$("recipeReset").disabled=busy||!authoredDraft;$("recipeClose").disabled=busy;$("recipeImport").disabled=busy;$("recipeExportJson").disabled=busy||!authoredDraft;$("recipeExportCube").disabled=busy||!authoredDraft;$("recipeUndo").disabled=busy||!authoredDraft||!authoredHistory.past.length;$("recipeRedo").disabled=busy||!authoredDraft||!authoredHistory.future.length;$("localManage").disabled=busy||!selected.startsWith("local:");$("localCompare").disabled=busy||!selected.startsWith("local:");$("localCompareMore").disabled=busy||!duplicateAfter;$("localIndex").disabled=busy;$("localGroups").disabled=busy;$("localGroupsMore").disabled=busy||!groupAfter;$("localBackup").disabled=busy;$("localRestore").disabled=busy||!$("localRestoreConsent").checked;$("localMetaSave").disabled=busy||!manageId;$("batchApply").disabled=busy||!batchIds.size;$("batchAll").disabled=busy||!filteredLocal().length;$("batchClear").disabled=busy||!batchIds.size;$("visualAdd").disabled=busy||visualIds.length>=6||visualIds.includes(selected);$("visualRender").disabled=busy||!session||!visualIds.length;$("visualClear").disabled=busy||!visualIds.length;$("localThumbs").disabled=busy||!session||!filteredLocal().length;$("localThumbPrev").disabled=busy||!session||localThumbPage===0;$("localThumbNext").disabled=busy||!session||(localThumbPage+1)*12>=filteredLocal().length}
function filteredRecipes(){const q=$("search").value.trim().toLowerCase();return recipes.filter(r=>(!$("favorites").checked||favorites.has(r.id))&&(r.id.toLowerCase().includes(q)||r.name_zh.includes(q)))}
function list(){
 const q=$("search").value.trim().toLowerCase();$("recipes").replaceChildren();
 for(const r of filteredRecipes()){
  const row=document.createElement("div");row.className="recipe"+(r.id===selected?" active":"");
  const b=document.createElement("button");b.textContent=r.name_zh;b.onclick=()=>{selected=r.id;list();schedule()};
  const s=document.createElement("button");s.className="star";s.textContent=favorites.has(r.id)?"★":"☆";s.title="收藏";s.onclick=()=>{if(favorites.has(r.id))favorites.delete(r.id);else favorites.add(r.id);try{localStorage.setItem("favorites",JSON.stringify([...favorites]))}catch{}list()};
  row.append(b,s);$("recipes").append(row)
 }
 $("selected").textContent=(localCubes.find(r=>r.id===selected)?.name_zh||recipes.find(r=>r.id===selected)?.name_zh)||"—";controls();
}
async function render(id){
 if(!session||busy)return;
 try{const result=await invoke("render_preview",{edit:edit()});if(id===request){$("after").src=result.url;histogram(result);status("预览已更新 · 原图未修改")}}catch(e){if(id===request)status(String(e))}
}
function clearThumbs(){$("adapterImage").removeAttribute("src");invalidateVisual(true);if(pendingXmp)invalidateDraft();if(authoredDraft)invalidateAuthored();++thumbGeneration;thumbPage=0;$("thumbGrid").replaceChildren();$("thumbPrev").disabled=true;$("thumbNext").disabled=true}
function schedule(){clearTimeout(timer);const id=++request;$("value").value=$("strength").value+"%";timer=setTimeout(()=>render(id),120)}
async function exclusive(fn){if(busy)return;busy=true;++request;clearTimeout(timer);if(authoredDraft)invalidateAuthored();controls();try{await fn()}catch(e){status(String(e))}finally{busy=false;controls();if(session)schedule();queueAuthored()}}
$("open").onclick=()=>exclusive(async()=>{status("请选择照片…");const result=await invoke("open_photo",{assumeSrgb:$("assume").checked});if(!result){status("已取消导入");return}session=true;clearThumbs();$("before").src=result.preview;$("after").src=result.preview;$("info").textContent=result.name+" · "+result.width+" × "+result.height+" · "+result.source;status("照片已导入")});
$("save").onclick=()=>exclusive(async()=>{status("请选择新文件路径…");const ok=await invoke("export_photo",{edit:edit()});status(ok?"16位 PNG 已导出":"已取消导出")});
$("sidecar").onclick=()=>exclusive(async()=>{const ok=await invoke("export_edit",{edit:edit()});status(ok?"编辑参数已保存":"已取消保存")});
$("search").oninput=()=>{clearThumbs();list()};$("favorites").onchange=()=>{clearThumbs();list()};$("strength").oninput=()=>{clearThumbs();schedule()};$("interpolation").onchange=()=>{clearThumbs();schedule()};$("reset").onclick=()=>{$("strength").value=70;clearThumbs();schedule()};
try{recipes=await invoke("list_recipes");list();controls()}catch(e){status("启动失败："+String(e))}

function histogram(result){
 const c=$("hist"),ctx=c.getContext("2d");ctx.clearRect(0,0,c.width,c.height);const max=Math.max(1,...result.histogram.flat());
 ctx.globalCompositeOperation="screen";
 for(let k=0;k<3;k++){ctx.fillStyle=["#db6666","#70c58a","#7199e4"][k];ctx.beginPath();ctx.moveTo(0,c.height);
 for(let i=0;i<256;i++)ctx.lineTo(i*c.width/255,c.height-result.histogram[k][i]/max*(c.height-4));
 ctx.lineTo(c.width,c.height);ctx.closePath();ctx.fill();}
 ctx.globalCompositeOperation="source-over";
}
$("openRaw").onclick=()=>exclusive(async()=>{status("选择 RAW 和可信 LibRaw EXE…");const result=await invoke("open_raw_photo",{options:{white_balance:$("wb").value,brightness:Number($("brightness").value),highlight:Number($("highlight").value),quality:3,half_size:$("half").checked}});if(!result){status("取消");return}session=true;clearThumbs();$("before").src=result.preview;$("after").src=result.preview;$("info").textContent=result.name+" · "+result.width+" × "+result.height+" · "+result.source;status("RAW 已导入")});
$("loadSidecar").onclick=()=>exclusive(async()=>{const e=await invoke("import_edit");if(!e){status("取消");return}selected=e.recipe_id;$("strength").value=e.strength*100;$("interpolation").value=e.interpolation;clearThumbs();list();status("编辑参数已恢复")});

function filteredLocal(){
 const q=$("localSearch").value.trim().toLowerCase(),cat=$("localCategory").value,archived=$("localArchive").checked;
 return localCubes.filter(l=>{const m=l.metadata;return m&&m.archived===archived&&(!$("localFavorites").checked||l.favorite)&&(!cat||m.category===cat||m.category.startsWith(cat+"."))&&[m.name,l.original_name,m.category,...m.tags].join(" ").toLowerCase().includes(q)});
}
function renderLocal(){
 const rows=filteredLocal();$("localCube").replaceChildren();
 for(const l of rows){const row=document.createElement("div"),pick=document.createElement("input"),star=document.createElement("button");row.className="localBatchRow";pick.type="checkbox";pick.checked=batchIds.has(l.id);pick.setAttribute("aria-label","选择 "+l.name_zh);pick.onchange=()=>{if(busy){pick.checked=batchIds.has(l.id);return}if(pick.checked){if(batchIds.size>=256){pick.checked=false;status("最多256项");return}batchIds.add(l.id)}else batchIds.delete(l.id);updateBatchCount();controls()};star.textContent=l.favorite?"★":"☆";star.title="切换收藏";star.onclick=()=>applyBatch([l.id],{favorite:!l.favorite},false);const button=document.createElement("button");button.textContent=l.name_zh+" · "+l.size+"³"+(l.metadata.archived?" · 已归档":"");button.onclick=()=>{if(busy)return;selected=l.id;list();schedule()};$("localCube").append(row);row.append(pick,button,star)}
 updateBatchCount();
 $("localCount").textContent=rows.length+" / "+localCubes.length+" 项";
}
async function refreshLocal(){localCubes=await invoke("managed_local");invalidateVisual(true);renderLocal();renderVisualSelection();list()}
function localFilterChanged(){invalidateVisual(true);renderLocal();controls()}
$("localSearch").oninput=localFilterChanged;$("localCategory").onchange=localFilterChanged;$("localArchive").onchange=localFilterChanged;$("localFavorites").onchange=localFilterChanged;
$("localManage").onclick=()=>{if(busy)return;const l=localCubes.find(x=>x.id===selected);if(!l)return;manageId=l.id;const m=l.metadata;$("localMeta").hidden=false;$("localMetaName").value=m.name;$("localMetaCategory").value=m.category;$("localMetaTags").value=m.tags.join("，");$("localMetaArchived").checked=m.archived;controls()};
$("localMetaCancel").onclick=()=>{if(busy)return;manageId=null;$("localMeta").hidden=true;controls()};
$("localMetaSave").onclick=()=>exclusive(async()=>{if(!manageId)return;const metadata={name:$("localMetaName").value,category:$("localMetaCategory").value,tags:$("localMetaTags").value.split(/[,，]/).map(s=>s.trim()).filter(Boolean),archived:$("localMetaArchived").checked};await invoke("update_local_metadata",{id:manageId,metadata});manageId=null;$("localMeta").hidden=true;await refreshLocal();status("本地模板信息已保存；归档可恢复")});
$("localRestoreConsent").onchange=controls;
$("localRestore").onclick=()=>exclusive(async()=>{if(!$("localRestoreConsent").checked)return;const r=await invoke("merge_library",{confirmed:true});if(!r)return;await refreshLocal();$("localRestoreConsent").checked=false;$("localBackupStatus").textContent="合并完成：新增 "+r.new_templates+" 项，复用 "+r.reused_templates+" 项；新增来源 "+r.new_provenance+" 条，保留现有信息 "+r.retained_metadata+" 项";status("备份已合并，现有资源未覆盖")});
$("localBackup").onclick=()=>exclusive(async()=>{const r=await invoke("backup_library");if(!r)return;$("localBackupStatus").textContent="备份验证通过："+r.templates+" 项，归档 "+r.archived+" 项；"+r.backup_bytes+" 字节；SHA256 "+r.sha256;status("完整 SQLite 快照已保存")});
function importLocal(format){return exclusive(async()=>{
 if(!$("cubeSrgb").checked){status("请先确认 LUT 输入和输出均为显示 sRGB");return}
 const l=await invoke("import_cube",{format,confirmedSrgb:true});if(!l)return;
 selected=l.id;await refreshLocal();status("本地 LUT 已保存；重复文件自动去重")
})}
$("cubeImport").onclick=()=>importLocal("cube");$("haldImport").onclick=()=>importLocal("hald");
try{await refreshLocal()}catch(e){status("本地模板库："+String(e))}
let catalogOffset=0,catalogRequest=0;
async function queryCatalog(reset=false){
 if(reset)catalogOffset=0;const seq=++catalogRequest;
 try{const p=await invoke("search_catalog",{query:$("catalogQuery").value,source:$("catalogSource").value,category:$("catalogCategory").value,offset:catalogOffset});if(seq!==catalogRequest)return;
 $("catalogCount").textContent=p.total+" 项候选 · "+(p.total?catalogOffset+1:0)+"–"+Math.min(catalogOffset+60,p.total);
 $("catalogRows").replaceChildren();for(const r of p.items){const d=document.createElement("details");const t=document.createElement("summary");t.textContent=r.name_zh||r.name;const info=document.createElement("p");info.className="small";info.textContent=r.source+" · "+r.format+" · "+r.path+" · "+r.revision+" · "+(r.declared_license||"许可未登记")+"（待审核）";d.append(t,info);$("catalogRows").append(d)}
 $("catalogMore").disabled=catalogOffset+60>=p.total;$("catalogPrev").disabled=catalogOffset===0;
 }catch(e){$("catalogCount").textContent=String(e)}
}
$("catalogQuery").oninput=()=>queryCatalog(true);$("catalogSource").onchange=()=>queryCatalog(true);$("catalogCategory").onchange=()=>queryCatalog(true);
$("catalogMore").onclick=()=>{catalogOffset+=60;queryCatalog()};$("catalogPrev").onclick=()=>{catalogOffset=Math.max(0,catalogOffset-60);queryCatalog()};
try{localCategories=await invoke("list_categories");for(const c of localCategories){const o=document.createElement("option");o.value=c.id;o.textContent=c.name_zh;$("catalogCategory").append(o)}await queryCatalog()}catch(e){$("catalogCount").textContent=String(e)}

async function showThumbnails(){
 if(!session||busy)return;
 const rows=filteredRecipes(),page=thumbPage,group=rows.slice(page*12,page*12+12);
 if(!group.length){$("thumbGrid").textContent="无匹配配方";return}
 const generation=++thumbGeneration;
 $("thumbs").disabled=true;$("thumbPrev").disabled=true;$("thumbNext").disabled=true;
 $("thumbGrid").textContent="计算实际照片效果…";
 try{
  const result=await invoke("render_style_thumbnails",{ids:group.map(r=>r.id),strength:Number($("strength").value)/100,interpolation:$("interpolation").value});
  if(generation!==thumbGeneration)return;
  $("thumbGrid").replaceChildren();
  for(const t of result){const b=document.createElement("button"),im=document.createElement("img"),label=document.createElement("span");
   im.src=t.url;im.alt="";label.textContent=group.find(r=>r.id===t.id)?.name_zh||t.id;
   b.append(im,label);b.onclick=()=>{if(busy)return;selected=t.id;list();schedule()};$("thumbGrid").append(b)}
  $("thumbPrev").disabled=page===0;$("thumbNext").disabled=(page+1)*12>=rows.length;
 }catch(e){if(generation===thumbGeneration)$("thumbGrid").textContent=String(e)}
 finally{controls()}
}
$("thumbs").onclick=()=>{thumbPage=0;showThumbnails()};$("thumbPrev").onclick=()=>{thumbPage=Math.max(0,thumbPage-1);showThumbnails()};$("thumbNext").onclick=()=>{thumbPage++;showThumbnails()};

function showXmpReports(reviews,editable,localId=null){
 $("xmpReview").hidden=false;$("xmpConsent").checked=false;
 $("xmpConsent").parentElement.hidden=!editable;$("xmpConfirm").hidden=!editable;$("xmpCancel").textContent=editable?"取消":"关闭";
 const root=$("xmpReport");root.replaceChildren();$("xmpEditor").hidden=!editable;$("xmpPreviewImage").removeAttribute("src");
 if(!reviews.length){root.textContent="此模板没有 XMP 转换报告";return}
 for(const [index,review] of reviews.entries()){
  const r=review.report,head=document.createElement("p");head.textContent=review.name+" · "+r.algorithm+" · SHA256 "+review.sha256;root.append(head);
  if(review.parent){const p=document.createElement("p");p.textContent="父版本："+review.parent.local_id;root.append(p)}
  if(!editable&&localId&&r.algorithm==="xmp-display-approx-v3"){const b=document.createElement("button");b.textContent="从此版本继续编辑";b.onclick=()=>exclusive(async()=>{pendingXmp=null;const next=await invoke("reopen_xmp",{id:localId,index});beginXmpDraft(next);status("历史版本哈希已验证，可继续编辑")});root.append(b)}
  const caveat=document.createElement("p");caveat.textContent="仅显示 sRGB 近似映射；绝对 RAW 色温、相机配置文件及局部调整不能从成片恢复。";root.append(caveat);
  if(r.advanced?.controls){const d=document.createElement("details"),t=document.createElement("summary"),v=document.createElement("p");t.textContent="高级映射参数值";v.textContent=Object.entries(r.advanced.controls).map(([k,x])=>k+": "+x).join("、")||"无";d.append(t,v);root.append(d);}
  for(const [label,items] of [["已近似映射",r.mapped],["未支持（不会应用）",r.unsupported],["拒绝的参数",Object.entries(r.rejected).map(([k,v])=>k+": "+v)],["元数据（不影响计算）",r.metadata]]){
   const d=document.createElement("details"),title=document.createElement("summary"),body=document.createElement("p");
   title.textContent=label+" · "+items.length;body.textContent=items.map(k=>review.labels?.[k]&&review.labels[k]!==k?review.labels[k]+" ("+k+")":k).join("、")||"无";d.append(title,body);d.open=label!=="元数据（不影响计算）";root.append(d);
  }
 }
}
$("xmpImport").onclick=()=>exclusive(async()=>{
 pendingXmp=null;$("xmpReview").hidden=true;
 const r=await invoke("inspect_xmp");if(!r){status("已取消 XMP 检查");return}
 beginXmpDraft(r);status("请核对转换损失报告后确认");
});
$("xmpConsent").onchange=controls;
$("xmpConfirm").onclick=()=>exclusive(async()=>{
 if(!pendingXmp||!$("xmpConsent").checked)return;
 const l=await invoke("confirm_xmp",{sha256:pendingXmp.sha256,draftToken:pendingXmp.draft_token,acceptedApproximation:true,changes:xmpChanges,curves:xmpCurves});
 pendingXmp=null;$("xmpReview").hidden=true;selected=l.id;await refreshLocal();status("XMP 近似 LUT 已保存，原始文件未修改");
});
$("xmpCancel").onclick=()=>exclusive(async()=>{await invoke("cancel_xmp");pendingXmp=null;$("xmpReview").hidden=true;status("已关闭 XMP 报告")});
$("xmpHistory").onclick=()=>exclusive(async()=>{await invoke("cancel_xmp");pendingXmp=null;const id=selected;showXmpReports(await invoke("xmp_reports",{id}),false,id)});

function renderXmpFields(){
 const root=$("xmpFields");root.replaceChildren();if(!pendingXmp)return;
 const groups=new Map();
 for(const field of pendingXmp.fields||[]){
  if(!groups.has(field.group)){const d=document.createElement("details"),title=document.createElement("summary");title.textContent=field.group;d.append(title);d.open=field.group==="基础调色";groups.set(field.group,d);root.append(d);}
  const row=document.createElement("label"),name=document.createElement("span"),input=document.createElement("input");
  name.textContent=field.name_zh+" ("+field.key+")";input.type="number";input.min=field.min;input.max=field.max;input.step="any";
  input.value=xmpChanges[field.key]??Number(field.value.toFixed(8));
  input.onchange=()=>{if(busy){input.value=xmpChanges[field.key]??field.value;return}const value=input.valueAsNumber;if(!Number.isFinite(value)||value<field.min||value>field.max){input.value=xmpChanges[field.key]??Number(field.value.toFixed(8));status("参数超出支持范围");return;}
   if(Math.abs(value-field.value)<1e-8)delete xmpChanges[field.key];else xmpChanges[field.key]=value;
   invalidateDraft();};
  row.append(name,input);groups.get(field.group).append(row);
 }
}
$("xmpReset").onclick=()=>{if(busy)return;xmpChanges={};xmpCurves={};renderXmpFields();renderXmpCurves();invalidateDraft()};
$("xmpPreview").onclick=()=>exclusive(async()=>{if(!pendingXmp)return;const revision=draftRevision;const result=await invoke("preview_xmp",{sha256:pendingXmp.sha256,draftToken:pendingXmp.draft_token,changes:xmpChanges,curves:xmpCurves,strength:Number($("strength").value)/100,interpolation:$("interpolation").value});if(revision===draftRevision){$("xmpPreviewImage").src=result.url;status("XMP 草稿预览 · 尚未保存")}});

function invalidateDraft(){++draftRevision;$("xmpPreviewImage").removeAttribute("src");$("xmpConsent").checked=false;controls()}
function renderXmpCurves(){
 const root=$("xmpCurves");root.replaceChildren();if(!pendingXmp)return;
 const ns="http://www.w3.org/2000/svg";
 for(const field of pendingXmp.curves||[]){
  const points=(xmpCurves[field.key]||field.points).map(p=>[...p]);
  const d=document.createElement("details"),title=document.createElement("summary");title.textContent=field.name_zh+" · "+points.length+" 点";d.append(title);
  const graph=document.createElementNS(ns,"svg");graph.setAttribute("viewBox","0 0 255 255");graph.setAttribute("aria-label",field.name_zh);
  const line=document.createElementNS(ns,"polyline");line.setAttribute("points",points.map(([x,y])=>x+","+(255-y)).join(" "));line.setAttribute("fill","none");line.setAttribute("stroke","currentColor");line.setAttribute("stroke-width","2");graph.append(line);
  for(const [x,y] of points){const c=document.createElementNS(ns,"circle");c.setAttribute("cx",x);c.setAttribute("cy",255-y);c.setAttribute("r","3");c.setAttribute("fill","currentColor");graph.append(c)}
  d.append(graph);
  const save=next=>{if(busy)return;if(next.some(([x,y],i)=>!Number.isFinite(x)||!Number.isFinite(y)||x<0||x>255||y<0||y>255||(i>0&&x<=next[i-1][0]))||next[0][0]!==0||next.at(-1)[0]!==255){status("曲线横坐标必须严格递增，端点为0和255");return}
   if(JSON.stringify(next)===JSON.stringify(field.points))delete xmpCurves[field.key];else xmpCurves[field.key]=next;
   invalidateDraft();renderXmpCurves();};
  points.forEach((point,i)=>{const row=document.createElement("div");row.className="curveRow";
   for(let k=0;k<2;k++){const input=document.createElement("input");input.type="number";input.min=0;input.max=255;input.step="any";input.value=Number(point[k].toFixed(6));input.setAttribute("aria-label",(k===0?"输入":"输出")+" "+(i+1));input.disabled=k===0&&(i===0||i===points.length-1);input.onchange=()=>{const next=points.map(p=>[...p]);next[i][k]=input.valueAsNumber;save(next);if(!Number.isFinite(input.valueAsNumber))input.value=point[k]};row.append(input)}
   const rm=document.createElement("button");rm.textContent="−";rm.disabled=i===0||i===points.length-1;rm.onclick=()=>save(points.filter((_,j)=>j!==i));row.append(rm);d.append(row);
  });
  const add=document.createElement("button");add.textContent="增加控制点";add.disabled=points.length>=32;add.onclick=()=>{let i=0;for(let j=1;j<points.length-1;j++)if(points[j+1][0]-points[j][0]>points[i+1][0]-points[i][0])i=j;const p=points[i],q=points[i+1],mid=[(p[0]+q[0])/2,(p[1]+q[1])/2];if(mid[0]===p[0]||mid[0]===q[0])return;const next=points.slice();next.splice(i+1,0,mid);save(next)};d.append(add);d.open=true;root.append(d);
 }
}

function beginXmpDraft(r){pendingXmp=r;xmpChanges={};xmpCurves={};++draftRevision;showXmpReports([r],true);renderXmpFields();renderXmpCurves()}

function invalidateAuthored(){++authoredRevision;$("recipePreviewImage").removeAttribute("src");queueAuthored()}
function queueAuthored(force=false){
 clearTimeout(authoredTimer);
 if(!authoredDraft||!session||busy||(!force&&!$("recipeAuto").checked))return;
 authoredTimer=setTimeout(()=>runAuthoredPreview(force),force?0:280)
}
async function runAuthoredPreview(force=false){
 if(!authoredDraft||!session||busy||(!force&&!$("recipeAuto").checked))return;
 if(authoredInFlight){authoredQueued=force||authoredQueued==="force"?"force":"auto";return;}
 authoredInFlight=true;const rev=authoredRevision;
 const args={token:authoredDraft.token,changes:structuredClone(authoredChanges),shape:structuredClone(authoredShape),strength:Number($("strength").value)/100,interpolation:$("interpolation").value};
 $("recipePreviewState").textContent="正在计算草稿…";
 try{const r=await invoke("preview_recipe",args);if(rev===authoredRevision&&!busy&&authoredDraft){$("recipePreviewImage").src=r.url;$("recipePreviewState").textContent="当前草稿预览"}}
 catch(e){if(rev===authoredRevision&&!busy)$("recipePreviewState").textContent=String(e)}
 finally{authoredInFlight=false;const pending=authoredQueued;authoredQueued=false;if(pending||rev!==authoredRevision)queueAuthored(pending==="force")}
}
function recordAuthored(){authoredHistory.record({changes:authoredChanges,shape:authoredShape});invalidateAuthored();controls()}
function moveAuthored(direction){if(busy||!authoredDraft)return;const state=authoredHistory[direction]();if(!state)return;authoredChanges=state.changes;authoredShape=state.shape;renderAuthored();invalidateAuthored();controls()}
function beginAuthoredReview(review,name){authoredDraft=review;authoredChanges={};authoredShape=null;authoredHistory.reset({changes:{},shape:null});$("recipePanel").hidden=false;$("recipeName").value=name;$("recipeOrigin").textContent=review.source;renderAuthored();invalidateAuthored();controls()}
function renderAuthored(){
 const root=$("recipeFields");root.replaceChildren();if(!authoredDraft)return;
 for(const f of authoredDraft.fields){const row=document.createElement("label"),name=document.createElement("span"),input=document.createElement("input");
 name.textContent=f.name_zh;input.type="number";input.min=f.min;input.max=f.max;input.step=f.step;input.value=authoredChanges[f.key]??f.value;
 input.onchange=()=>{const v=input.valueAsNumber;if(busy||!Number.isFinite(v)||v<f.min||v>f.max){input.value=authoredChanges[f.key]??f.value;return}if(v===f.value)delete authoredChanges[f.key];else authoredChanges[f.key]=v;recordAuthored()};row.append(name,input);root.append(row)}
 renderAuthoredShape();
}
function startAuthored(source){return exclusive(async()=>{const review=await invoke("begin_recipe",{source});$("recipeAudit").replaceChildren();beginAuthoredReview(review,source==="neutral"?"我的摄影配方":(recipes.find(r=>r.id===source)?.name_zh||source)+" · 自定义")})}
$("recipeNeutral").onclick=()=>startAuthored("neutral");$("recipeDerive").onclick=()=>startAuthored(selected);
$("recipeReset").onclick=()=>{if(busy)return;authoredChanges={};authoredShape=null;renderAuthored();recordAuthored()};
$("recipePreview").onclick=()=>queueAuthored(true);
$("recipeAuto").onchange=()=>{if($("recipeAuto").checked)queueAuthored();else clearTimeout(authoredTimer)};
$("recipeUndo").onclick=()=>moveAuthored("undo");$("recipeRedo").onclick=()=>moveAuthored("redo");
$("recipeSave").onclick=()=>exclusive(async()=>{if(!authoredDraft)return;const r=await invoke("save_recipe",{token:authoredDraft.token,changes:authoredChanges,shape:authoredShape,name:$("recipeName").value});selected=r.id;await refreshLocal();status("自主模板已保存 · 原配方未修改")});
$("recipeClose").onclick=()=>exclusive(async()=>{await invoke("cancel_recipe");authoredDraft=null;authoredChanges={};authoredShape=null;invalidateAuthored();$("recipePanel").hidden=true});
$("recipeHistory").onclick=()=>exclusive(async()=>{
 const id=selected;const [rows,parents]=await Promise.all([invoke("authored_reports",{id}),invoke("authored_parents",{id})]);
 $("recipeAudit").replaceChildren();
 for(const [index,r] of rows.entries()){const d=document.createElement("details"),t=document.createElement("summary"),p=document.createElement("pre");
 t.textContent=r.name+" · "+r.algorithm;p.textContent=JSON.stringify(r.draft,null,2);d.append(t,p);
 const b=document.createElement("button");b.textContent="验证并继续编辑";b.onclick=()=>exclusive(async()=>{const [name,review]=await invoke("reopen_authored",{id,index});beginAuthoredReview(review,Array.from(name+" · 派生").slice(0,80).join(""));status("历史配方与 LUT 哈希一致")});d.append(b);
 for(const edge of parents.filter(x=>x.recipe_sha256===r.recipe_sha256&&x.name===r.name)){const line=document.createElement("p");line.textContent="父版本："+edge.parent_name+" · "+edge.parent_local_id;d.append(line)}
 $("recipeAudit").append(d)}if(!rows.length)$("recipeAudit").textContent="此 LUT 无自主配方记录"
});

function getAuthoredShape(){return structuredClone(authoredShape||{hsl:authoredDraft.parameters.hsl,curves:authoredDraft.parameters.curves})}
function setAuthoredShape(shape){if(busy)return;authoredShape=shape;recordAuthored();renderAuthoredShape()}
function renderAuthoredShape(){
 const root=$("recipeShape");const opened=new Set([...root.querySelectorAll("details[open] > summary")].map(n=>n.textContent));root.replaceChildren();if(!authoredDraft)return;
 const shape=getAuthoredShape();
 $("recipeRetained").textContent="HSL "+shape.hsl.length+" 个分区；点曲线 "+Object.values(shape.curves).filter(Array.isArray).length+" 条";
 const number=(label,value,min,max,step,change)=>{const row=document.createElement("label"),text=document.createElement("span"),i=document.createElement("input");text.textContent=label;i.type="number";i.min=min;i.max=max;i.step=step;i.value=value;i.onchange=()=>{const v=i.valueAsNumber;if(busy||!Number.isFinite(v)||v<min||v>max||change(v)===false){i.value=value;status("参数无效，已保留原值")}};row.append(text,i);return row};
 const detail=(name)=>{const d=document.createElement("details"),t=document.createElement("summary");t.textContent=name;d.append(t);d.open=opened.has(name);root.append(d);return d};
 const hsl=detail("HSL 自定义色相分区");
 shape.hsl.forEach((b,i)=>{const section=document.createElement("fieldset"),legend=document.createElement("legend");legend.textContent="分区 "+(i+1);section.append(legend);
 for(const [k,label,min,max,step] of [["center","中心色相",0,360,1],["width","影响宽度",1,180,1],["hue","色相偏移",-45,45,1],["saturation","饱和度偏移",-1,1,0.01],["lightness","明度偏移",-0.3,0.3,0.005]])section.append(number(label,b[k],min,max,step,v=>{const n=getAuthoredShape();n.hsl[i][k]=v;setAuthoredShape(n)}));
 const rm=document.createElement("button");rm.textContent="删除分区";rm.onclick=()=>{const n=getAuthoredShape();n.hsl.splice(i,1);setAuthoredShape(n)};section.append(rm);hsl.append(section)});
 const add=document.createElement("button");add.textContent="新增 HSL 分区";add.disabled=shape.hsl.length>=12;add.onclick=()=>{const n=getAuthoredShape();if(n.hsl.length>=12)return;n.hsl.push({center:60,width:40,hue:0,saturation:0,lightness:0});setAuthoredShape(n)};hsl.append(add);
 const channels=[["all","RGB"],["r","红"],["g","绿"],["b","蓝"]];
 for(const [key,name] of channels){
 const d=detail(name+" 点曲线");const points=shape.curves[key];const toggle=document.createElement("button");toggle.textContent=points?"移除曲线":"启用中性曲线";toggle.onclick=()=>{const n=getAuthoredShape();n.curves[key]=points?null:[[0,0],[1,1]];setAuthoredShape(n)};d.append(toggle);if(!points)continue;
 const ns="http://www.w3.org/2000/svg",svg=document.createElementNS(ns,"svg"),line=document.createElementNS(ns,"polyline");svg.setAttribute("viewBox","0 0 255 255");line.setAttribute("points",points.map(([x,y])=>[x*255,255-y*255].join(",")).join(" "));line.setAttribute("fill","none");line.setAttribute("stroke",({all:"currentColor",r:"#df7373",g:"#77c285",b:"#80a5e3"})[key]);line.setAttribute("stroke-width","2");svg.append(line);d.append(svg);
 points.forEach(([x,y],i)=>{const row=document.createElement("div");row.className="authCurveRow";
 row.append(number("输入",x*255,0,255,"any",v=>{const n=getAuthoredShape(),p=n.curves[key];if(i===0||i===p.length-1||v/255<=p[i-1][0]||v/255>=p[i+1][0])return false;p[i][0]=v/255;setAuthoredShape(n)}),number("输出",y*255,0,255,"any",v=>{const n=getAuthoredShape();n.curves[key][i][1]=v/255;setAuthoredShape(n)}));
 const rm=document.createElement("button");rm.textContent="−";rm.disabled=i===0||i===points.length-1;rm.onclick=()=>{const n=getAuthoredShape();n.curves[key].splice(i,1);setAuthoredShape(n)};row.append(rm);d.append(row)});
 const more=document.createElement("button");more.textContent="增加控制点";more.disabled=points.length>=32;more.onclick=()=>{const n=getAuthoredShape(),p=n.curves[key];if(p.length>=32)return;let i=0;for(let j=1;j<p.length-1;j++)if(p[j+1][0]-p[j][0]>p[i+1][0]-p[i][0])i=j;const mid=[(p[i][0]+p[i+1][0])/2,(p[i][1]+p[i+1][1])/2];if(mid[0]>p[i][0]&&mid[0]<p[i+1][0]){p.splice(i+1,0,mid);setAuthoredShape(n)}};d.append(more)
 }
}
function exportAuthored(format){return exclusive(async()=>{if(!authoredDraft)return;const ok=await invoke("export_recipe_file",{token:authoredDraft.token,changes:authoredChanges,shape:authoredShape,name:$("recipeName").value,format,size:Number($("recipeSize").value)});status(ok?"独立 "+format.toUpperCase()+" 已导出":"已取消导出")})}
$("recipeExportJson").onclick=()=>exportAuthored("json");$("recipeExportCube").onclick=()=>exportAuthored("cube");
$("recipeImport").onclick=()=>exclusive(async()=>{const result=await invoke("import_recipe_file");if(!result)return;beginAuthoredReview(result[1],result[0]);status("配方 JSON 已校验，可继续编辑")});

try{
 if(!localCategories.length)localCategories=await invoke("list_categories");
 for(const id of ["localCategory","localMetaCategory"]){const select=$(id);for(const c of localCategories){const o=document.createElement("option");o.value=c.id;o.textContent=c.name_zh;select.append(o)}}
}catch(e){status("本地分类加载失败："+String(e))}

async function compareLocal(reset){
 if(reset){duplicateId=selected;duplicateAfter="";$("localCompareRows").replaceChildren()}
 if(duplicateAfter===null||!duplicateId)return;
 const r=await invoke("compare_local_luts",{id:duplicateId,after:duplicateAfter});
 duplicateAfter=r.next_after;
 const p=document.createElement("p");p.className="small";p.textContent="本页检查 "+r.checked+" 项，候选 "+r.matches.length+" 项，跳过 "+r.skipped.length+" 项。";$("localCompareRows").append(p);
 $("localCompareInfo").textContent="参照："+(localCubes.find(x=>x.id===duplicateId)?.name_zh||duplicateId)+"；"+r.input_points+" 个输入点，双插值 "+r.channel_values+" 个通道值。"+(duplicateAfter?"尚有下一页":"本轮分页结束");
 for(const m of r.matches){const row=document.createElement("button");row.textContent=m.name+" · "+m.format+" "+m.size+"³ · "+(m.classification==="sample_near_identical"?"采样近同":"采样相似")+" · RMSE "+m.rmse.toFixed(6)+" / MAX "+m.max_abs.toFixed(6)+(m.archived?" · 已归档":"");row.onclick=()=>{if(busy)return;selected=m.id;list();schedule()};const add=document.createElement("button");add.textContent="加入照片对比";add.onclick=()=>addVisual(m.id);$("localCompareRows").append(row,add)}
 for(const s of r.skipped){const row=document.createElement("p");row.className="small";row.textContent="跳过 "+s.id+"："+s.reason;$("localCompareRows").append(row)}
 controls()
}
$("localCompare").onclick=()=>exclusive(()=>compareLocal(true));
$("localCompareMore").onclick=()=>exclusive(()=>compareLocal(false));

$("localIndex").onclick=()=>exclusive(async()=>{
 let after="",rebuilt=0,reused=0,skipped=0;const refresh=$("localIndexRefresh").checked;
 $("localGroupRows").replaceChildren();groupAfter=null;
 do{const r=await invoke("index_local_fingerprints",{after,refresh});rebuilt+=r.rebuilt;reused+=r.reused;skipped+=r.skipped.length;after=r.next_after;
 $("localIndexStatus").textContent="索引 "+r.indexed+"/"+r.total+" · 新建/重算 "+rebuilt+" · 复用 "+reused+" · 跳过 "+skipped;
 for(const item of r.skipped){const p=document.createElement("p");p.className="small";p.textContent=item.id+"："+item.reason;$("localGroupRows").append(p)}
 }while(after);
});
async function showFingerprintGroups(reset){
 if(reset){groupAfter="";$("localGroupRows").replaceChildren()}
 if(groupAfter===null)return;
 const r=await invoke("local_fingerprint_groups",{after:groupAfter});groupAfter=r.next_after;
 $("localIndexStatus").textContent="已索引 "+r.indexed+"/"+r.total_templates+"；本页 "+r.groups.length+" 个相同量化指纹组"+(groupAfter?"，还有下一页":"");
 for(const group of r.groups){const d=document.createElement("details"),title=document.createElement("summary");title.textContent=group.count+" 项 · "+group.fingerprint.slice(0,12);d.append(title);
 for(const m of group.members){const b=document.createElement("button");b.textContent=m.name+" · "+m.format+" "+m.size+"³"+(m.archived?" · 已归档":"");b.onclick=()=>{if(busy)return;selected=m.id;list();schedule()};const add=document.createElement("button");add.textContent="加入照片对比";add.onclick=()=>addVisual(m.id);d.append(b,add)}
 if(group.count>group.members.length){const p=document.createElement("p");p.textContent="仅展示前 "+group.members.length+" 项";d.append(p)}$("localGroupRows").append(d)}
}
$("localGroups").onclick=()=>exclusive(()=>showFingerprintGroups(true));$("localGroupsMore").onclick=()=>exclusive(()=>showFingerprintGroups(false));

function visualName(id){return localCubes.find(x=>x.id===id)?.name_zh||recipes.find(x=>x.id===id)?.name_zh||id}
function invalidateVisual(resetThumbs=false){
 ++visualRevision;$("visualGrid").replaceChildren();$("visualStatus").textContent="照片或设置变化，请重新生成对比";
 if(resetThumbs){localThumbPage=0;$("localThumbGrid").replaceChildren();$("localThumbStatus").textContent=""}
}
function renderVisualSelection(){
 const root=$("visualSelection");root.replaceChildren();
 for(const id of visualIds){const b=document.createElement("button");b.textContent=visualName(id)+" ×";b.onclick=()=>{if(busy)return;visualIds=visualIds.filter(x=>x!==id);invalidateVisual();renderVisualSelection();controls()};root.append(b)}
 $("visualCount").textContent=visualIds.length+"/6 款";
}
function addVisual(id){if(busy||visualIds.includes(id))return;if(visualIds.length>=6){status("最多同时对比6款");return}visualIds.push(id);invalidateVisual();renderVisualSelection();controls()}
$("visualAdd").onclick=()=>addVisual(selected);
$("visualClear").onclick=()=>{if(busy)return;visualIds=[];invalidateVisual();renderVisualSelection();controls()};
function displayFrame(root,t,original=false,thumb=false){
 const figure=document.createElement("figure"),img=document.createElement("img"),caption=document.createElement("figcaption");
 img.src=t.url;img.alt=original?"原图":visualName(t.id);caption.textContent=img.alt;figure.append(img,caption);
 if(!original){const use=document.createElement("button");use.textContent="应用此模板";use.onclick=()=>{if(busy)return;selected=t.id;list();schedule()};figure.append(use);
 if(thumb){const add=document.createElement("button");add.textContent="加入对比";add.onclick=()=>addVisual(t.id);figure.append(add)}}
 root.append(figure);
}
async function renderVisual(ids,edge,rootId,statusId){
 if(!session||!ids.length)return;const rev=visualRevision;
 const args={ids:ids.slice(),edge,strength:Number($("strength").value)/100,interpolation:$("interpolation").value};
 $(statusId).textContent="正在生成真实照片预览…";
 const result=await invoke("render_photo_comparison",args);
 if(rev!==visualRevision)return;
 const root=$(rootId);root.replaceChildren();
 if(edge===640)displayFrame(root,result.original,true);
 for(const frame of result.frames)displayFrame(root,frame,false,edge===160);
 for(const failure of result.failures){const p=document.createElement("p");p.textContent=visualName(failure.id)+"："+failure.reason;root.append(p)}
 $(statusId).textContent="成功 "+result.frames.length+" / "+ids.length+" · 强度 "+Math.round(result.strength*100)+"% · "+result.interpolation+(result.failures.length?" · 部分失败":"");
}
$("visualRender").onclick=()=>exclusive(()=>renderVisual(visualIds,640,"visualGrid","visualStatus"));
function localThumbs(page){return exclusive(async()=>{const rows=filteredLocal();localThumbPage=Math.max(0,Math.min(page,Math.ceil(rows.length/12)-1));const ids=rows.slice(localThumbPage*12,localThumbPage*12+12).map(x=>x.id);await renderVisual(ids,160,"localThumbGrid","localThumbStatus")})}
$("localThumbs").onclick=()=>localThumbs(0);$("localThumbPrev").onclick=()=>localThumbs(localThumbPage-1);$("localThumbNext").onclick=()=>localThumbs(localThumbPage+1);
renderVisualSelection();controls();

function updateBatchCount(){$("batchCount").textContent="已选 "+batchIds.size+" / 256 项（包括筛选隐藏项）"}
function applyBatch(ids,patch,clear=true){return exclusive(async()=>{const r=await invoke("batch_local_metadata",{ids,patch:{category:null,add_tags:[],remove_tags:[],archived:null,favorite:null,...patch}});if(clear)batchIds.clear();await refreshLocal();status("批量更新完成：改变 "+r.changed+" 项，未变化 "+r.unchanged+" 项")})}
$("batchAll").onclick=()=>{if(busy)return;for(const l of filteredLocal()){if(batchIds.size>=256)break;batchIds.add(l.id)}renderLocal();controls()};
$("batchClear").onclick=()=>{if(busy)return;batchIds.clear();renderLocal();controls()};
$("batchApply").onclick=()=>{if(busy||!batchIds.size)return;
 const category=$("batchCategory").value,archived=$("batchArchive").value,favorite=$("batchFavorite").value;
 const tags=id=>$(id).value.split(/[,，]/).map(t=>t.trim()).filter(Boolean);
 const patch={category:category==="__keep__"?null:category,add_tags:tags("batchAddTags"),remove_tags:tags("batchRemoveTags"),archived:archived===""?null:archived==="true",favorite:favorite===""?null:favorite==="true"};
 if(patch.category===null&&!patch.add_tags.length&&!patch.remove_tags.length&&patch.archived===null&&patch.favorite===null){status("请选择要修改的属性");return}
 if(!window.confirm("确认更新所选 "+batchIds.size+" 项模板（含筛选隐藏项）？不会删除 LUT。"))return;
 applyBatch([...batchIds],patch);
};
for(const c of localCategories){const o=document.createElement("option");o.value=c.id;o.textContent=c.name_zh;$("batchCategory").append(o)}
updateBatchCount();controls();

$("adapterConsent").onchange=controls;
function showAdapter(r){
 adapterReport=r;$("adapterConsent").checked=false;$("adapterImage").removeAttribute("src");$("adapterPanel").hidden=false;
 $("adapterSummary").textContent=r.source_format+" · "+r.name+" · SHA256 "+r.source_sha256;
 $("adapterLosses").replaceChildren();for(const loss of r.losses){const p=document.createElement("p");p.textContent=loss;$("adapterLosses").append(p)}
 $("adapterDetails").textContent=JSON.stringify(r.detail,null,2);renderNikonFields();renderNikonCurve();controls()
}
$("adapterInspect").onclick=()=>exclusive(async()=>{const r=await invoke("inspect_template_adapter");if(r)showAdapter(r)});
function renderNikonFields(){
 const root=$("nikonFields"),info=adapterReport?.detail?.nikon_info;root.replaceChildren();nikonEdits={parameters:{},colors:{}};
 $("nikonEditor").hidden=info?.semantic_status!=="flexible_color";if($("nikonEditor").hidden)return;
 const field=(label,key,value,min,max,step,group)=>{
  if(typeof value!=="number"||!Number.isFinite(value)||value<min||value>max)return;
  const row=document.createElement("label"),input=document.createElement("input");row.textContent=label;input.type="number";input.min=min;input.max=max;input.step=step;input.value=value;
  input.onchange=()=>{const v=input.valueAsNumber;if(busy||!Number.isFinite(v)||v<min||v>max||Math.abs(v/step-Math.round(v/step))>1e-8){input.value=nikonEdits[group][key]??value;return;}if(v===value)delete nikonEdits[group][key];else nikonEdits[group][key]=v};row.append(input);root.append(row)
 };
 for(const [key,label,min,max,step] of [["sharpening","锐化",-3,9,.25],["clarity","清晰度",-5,5,.25],["mid_range_sharpening","中间范围锐化",-5,5,.25],["contrast","对比度",-100,100,1],["highlights","高光",-100,100,1],["shadows","阴影",-100,100,1],["whites","白场",-100,100,1],["blacks","黑场",-100,100,1],["saturation","饱和度",-100,100,1]])if(info.parameter_states?.[key]==="numeric")field(label,key,info.parameters[key],min,max,step,"parameters");
 const colors={red:"红",orange:"橙",yellow:"黄",green:"绿",cyan:"青",blue:"蓝",purple:"紫",magenta:"洋红"};
 for(const [color,name] of Object.entries(colors))for(const [k,label] of [["hue","色相"],["chroma","色度"],["brightness","明度"]])field(name+" · "+label,"blender."+color+"."+k,info.color_blender?.[color]?.[k],-100,100,1,"colors");
 for(const [tone,name] of [["highlights","高光"],["midtones","中间调"],["shadows","阴影"]])for(const [k,label] of [["hue","色相"],["chroma","色度"],["brightness","明度"]])field(name+"分级 · "+label,"grading."+tone+"."+k,info.color_grading?.[tone]?.[k],k==="hue"?0:-100,k==="hue"?360:100,1,"colors");
 field("分级混合","grading.blending",info.color_grading?.blending,0,100,1,"colors");field("分级平衡","grading.balance",info.color_grading?.balance,-100,100,1,"colors");
}
$("nikonApply").onclick=()=>exclusive(async()=>{if(!adapterReport||adapterReport.detail?.semantic_status!=="flexible_color")return;const r=await invoke("edit_nikon_adapter",{sha:adapterReport.source_sha256,request:{...nikonEdits,name:null,comment:null}});showAdapter(r);status("尼康参数已更新；请重新确认转换损失后预览或另存")});
$("adapterNative").onclick=()=>{if(adapterReport)adapterExport(adapterReport.source_format.toLowerCase())};
$("adapterPreview").onclick=()=>exclusive(async()=>{if(!adapterReport||!$("adapterConsent").checked)return;const r=await invoke("preview_template_adapter",{sha:adapterReport.source_sha256,confirmed:true,strength:Number($("strength").value)/100,interpolation:$("interpolation").value});$("adapterImage").src=r.url});
function adapterExport(format){return exclusive(async()=>{if(!adapterReport||!$("adapterConsent").checked)return;const ok=await invoke("export_template_adapter",{sha:adapterReport.source_sha256,confirmed:true,format,size:Number($("adapterSize").value)});status(ok?"适配器 "+format+" 导出成功":"取消导出")})}
$("adapterCube").onclick=()=>adapterExport("cube");$("adapterXmp").onclick=()=>adapterExport("xmp");$("adapterJson").onclick=()=>adapterExport("json");

$("adapterSave").onclick=()=>exclusive(async()=>{if(!adapterReport||!$("adapterConsent").checked)return;const r=await invoke("save_template_adapter",{sha:adapterReport.source_sha256,confirmed:true});selected=r.id;await refreshLocal();status("33³ LUT 与转换来源已保存至本地模板库")});
$("adapterHistory").onclick=()=>exclusive(async()=>{const rows=await invoke("adapter_history",{id:selected});$("adapterHistoryRows").replaceChildren();for(const [index,r] of rows.entries()){const d=document.createElement("details"),t=document.createElement("summary"),p=document.createElement("pre");t.textContent=r.review.source_format+" · "+r.review.name;p.textContent=JSON.stringify(r,null,2);d.append(t,p);if(["NP3","NCP"].includes(r.review.source_format)){const b=document.createElement("button");b.textContent="恢复原始 Nikon 并继续编辑";const id=selected;b.onclick=()=>exclusive(async()=>{const review=await invoke("reopen_template_adapter",{id,index,sourceSha:r.review.source_sha256});showAdapter(review);status("原始 Tag、源文件及派生 LUT 哈希验证通过")});d.append(b)}$("adapterHistoryRows").append(d)}if(!rows.length)$("adapterHistoryRows").textContent="此 LUT 无统一适配器来源报告"});

function renderNikonCurve(){
 const cv=adapterReport?.detail?.nikon_info?.curve,root=$("nikonCurveFields");
 root.replaceChildren();$("nikonCurveConsent").checked=false;nikonCurvePoints=[];
 const pts=cv?.points,ok=adapterReport?.detail?.semantic_status==="flexible_color"&&cv?.length===578&&Array.isArray(pts)&&pts.length>=2&&pts.length<=20&&cv.points_strictly_increasing;
 $("nikonCurveEditor").hidden=!ok;if(!ok)return;
 nikonCurvePoints=pts.map(p=>p.slice());
 for(let i=0;i<pts.length;i++){
  const row=document.createElement("div");row.textContent="控制点 "+(i+1)+" ";
  for(let j=0;j<2;j++){const input=document.createElement("input");input.type="number";input.min=0;input.max=255;input.step=1;input.value=pts[i][j];input.setAttribute("aria-label",j?"输出":"输入");
   input.onchange=()=>{const v=input.valueAsNumber;if(busy||!Number.isInteger(v)||v<0||v>255||(j===0&&((i>0&&v<=nikonCurvePoints[i-1][0])||(i+1<pts.length&&v>=nikonCurvePoints[i+1][0])))){input.value=nikonCurvePoints[i][j];return;}nikonCurvePoints[i][j]=v};row.append(input)}
  root.append(row)
 }
}
$("nikonCurveConsent").onchange=controls;
$("nikonCurveApply").onclick=()=>exclusive(async()=>{if(!$("nikonCurveConsent").checked)return;const r=await invoke("edit_nikon_curve",{sha:adapterReport.source_sha256,points:nikonCurvePoints,confirmed:true});showAdapter(r);status("实验曲线已重建，原始文件未覆盖")});
$("nikonReverse").onclick=()=>exclusive(async()=>{if(!adapterReport||!$("adapterConsent").checked)return;const r=await invoke("reverse_nikon_xmp",{sha:adapterReport.source_sha256,strict:!$("nikonReverseRelaxed").checked,confirmed:true});if(r){showAdapter(r);status("反向写入已生成新草稿，请检查跳过项和损失报告")}});
$("nikonBatchConsent").onchange=controls;
$("nikonBatchScan").onclick=()=>exclusive(async()=>{
 const r=await invoke("scan_nikon_batch",{mixed:$("batchMixed").checked});if(!r)return;nikonBatch=r;$("nikonBatchConsent").checked=false;
 $("nikonBatchSummary").textContent="候选 "+r.candidates+"，可转换 "+r.accepted+"，拒绝 "+r.rejected;
 const root=$("nikonBatchRows");root.replaceChildren();
 for(const item of r.items){const d=document.createElement("details"),t=document.createElement("summary"),p=document.createElement("p");t.textContent=item.name+" · "+item.status;p.textContent=item.losses.join("；");d.append(t,p);root.append(d)}
 controls()
});
$("nikonBatchSave").onclick=()=>exclusive(async()=>{
 if(!nikonBatch||!$("nikonBatchConsent").checked)return;
 const r=await invoke("save_nikon_batch",{token:nikonBatch.token,confirmed:true});await refreshLocal();
 $("nikonBatchConsent").checked=false;$("nikonBatchSummary").textContent="保存 "+r.saved+"，失败 "+r.failed+"，本批唯一 LUT "+r.unique_luts+"（可能复用已有资源）";
 for(const item of r.failures){const p=document.createElement("p");p.textContent=item.name+"："+item.status;$("nikonBatchRows").append(p)}controls()
});

$("batchExport").onclick=()=>exclusive(async()=>{
 if(!nikonBatch||!$("nikonBatchConsent").checked)return;
 const formats=["native","xmp","cube","json","png","tiff"].filter(k=>$("batchFormat-"+k).checked);
 if(!formats.length){status("请选择至少一种导出格式");return;}
 const r=await invoke("export_template_batch",{token:nikonBatch.token,confirmed:true,formats,size:Number($("batchExportSize").value),haldLevel:Number($("batchHaldLevel").value)});
 if(!r)return;$("nikonBatchConsent").checked=false;
 $("nikonBatchSummary").textContent="导出 "+r.written+"，不支持 "+r.skipped+"，失败 "+r.failed+"；目录 "+r.directory+"；已写 manifest.json";
 for(const item of r.entries.filter(e=>e.status!=="written")){const p=document.createElement("p");p.textContent=item.source_name+" → "+item.target+"："+item.status;$("nikonBatchRows").append(p)}
 controls()
});

let dictionaryRows=[];
function renderDictionary(){
 const q=$("paramSearch").value.trim().toLowerCase(),fmt=$("paramFormat").value,root=$("paramRows");root.replaceChildren();
 const rows=dictionaryRows.filter(r=>(!fmt||r.format===fmt)&&[r.key,r.name_zh,r.name_en,r.concept,r.group].join(" ").toLowerCase().includes(q));
 $("paramCount").textContent=rows.length+" / "+dictionaryRows.length+" 个格式字段（概念关联非算法等价）";
 for(const r of rows){const d=document.createElement("details"),t=document.createElement("summary"),p=document.createElement("p");t.textContent=r.name_zh+" · "+r.format+" · "+r.key;p.textContent=r.name_en+" | "+r.group+" | "+r.unit+" | "+(r.min===null?"结构化":r.min+" ~ "+r.max)+" | "+r.status+" | "+r.concept+" | "+r.notes;d.append(t,p);root.append(d)}
}
$("paramSearch").oninput=renderDictionary;$("paramFormat").onchange=renderDictionary;
$("paramLoad").onclick=()=>exclusive(async()=>{const r=await invoke("parameter_dictionary");dictionaryRows=r.entries;renderDictionary()});

function inverseEnabled(){$("inverseAssetSave").disabled=busy||!inverseSession?.linked_native;for(const id of ['nativeArchiveSave','nativeArchiveRestore','nativeArchiveRepack'])$(id).disabled=busy||!$('nativeArchiveConsent').checked;$("inverseProfileInspect").disabled=busy;$("inverseProfileExport").disabled=busy||!inverseSession||!$("inverseProfileConsent").checked;const current=!!inverseXmpReview&&inverseXmpReview.revision===inverseRevision;if(!current){$("inverseXmpConsent").checked=false;$("inverseXmpAudit").textContent="";}const valid=current&&!busy;$("inverseXmpReview").disabled=busy||!inverseSession;$("inverseXmpConsent").disabled=!valid;$("inverseXmpSave").disabled=$("inverseXmpReport").disabled=!valid||!$("inverseXmpConsent").checked;for(const id of ["inverseReset","inversePreview","inverseSave","inverseCube"])$(id).disabled=!inverseSession||busy;$("inverseUndo").disabled=busy||!inverseSession||!inverseHistory.past.length;$("inverseRedo").disabled=busy||!inverseSession||!inverseHistory.future.length;for(const input of $("inverseFields").querySelectorAll("input"))input.disabled=busy;$("inverseStrength").disabled=busy||!inverseSession;$( "inverseBegin").disabled=busy||!$("inverseConsent").checked;$("inverseOpen").disabled=busy;}
function inverseRecord(){
 if(!inverseSession)return;
 inverseHistory.record({parameters:inverseParams,strength:Number($("inverseStrength").value)});
 inverseXmpReview=null;$("inverseXmpConsent").checked=false;$("inverseXmpAudit").textContent="";inverseRevision++;$("inverseImage").removeAttribute("src");inverseEnabled();
}
function inverseRestore(s){
 if(!s)return;inverseParams=structuredClone(s.parameters);$("inverseStrength").value=s.strength;$("inverseAmount").textContent=s.strength+"%";inverseFields();
 inverseRevision++;$("inverseImage").removeAttribute("src");inverseEnabled();
}
function inverseFields(){
 const root=$("inverseFields");root.replaceChildren();
 if(!inverseParams)return;
 const p=inverseParams;
 function field(parent,name,value,min,max,step,set){
  const label=document.createElement("label"),input=document.createElement("input");
  label.textContent=name+" ";input.type="number";input.min=min;input.max=max;input.step=step;input.value=value;
  input.onchange=()=>{const n=input.valueAsNumber;if(Number.isFinite(n)&&n>=min&&n<=max){set(n);value=n;inverseRecord();}else input.value=value;};
  label.append(input);parent.append(label);return input;
 }
 for(const [k,n,min,max,step] of [["exposure","曝光 EV",-2,2,.01],["contrast","对比度",.2,2,.01],["saturation","饱和度",0,2,.01],["lift","黑位",0,.25,.005]])field(root,n,p[k],min,max,step,v=>p[k]=v);
 for(const [k,n,min,max] of [["gain","RGB 增益",.5,1.5],["shadows","阴影",-.2,.2],["highlights","高光",-.2,.2]])for(let i=0;i<3;i++)field(root,n+" "+"RGB"[i],p[k][i],min,max,.005,v=>p[k][i]=v);
 for(const [k,n] of [["all","主曲线"],["r","红色曲线"],["g","绿色曲线"],["b","蓝色曲线"]]){
  const d=document.createElement("details"),s=document.createElement("summary");s.textContent=n;d.append(s);root.append(d);
  const points=p.curves[k]??[[0,0],[.25,.25],[.5,.5],[.75,.75],[1,1]];
  const ns="http://www.w3.org/2000/svg",svg=document.createElementNS(ns,"svg");
  svg.setAttribute("viewBox","0 0 200 140");svg.setAttribute("width","100%");svg.setAttribute("role","img");svg.setAttribute("aria-label",n+" 可拖动曲线");
  const shape=(tag,attrs)=>{const el=document.createElementNS(ns,tag);for(const [key,val] of Object.entries(attrs))el.setAttribute(key,val);svg.append(el);return el;};
  shape("rect",{x:10,y:10,width:180,height:120,fill:"none",stroke:"currentColor",opacity:.35});
  for(const t of [.25,.5,.75]){shape("line",{x1:10+t*180,y1:10,x2:10+t*180,y2:130,stroke:"currentColor",opacity:.13});shape("line",{x1:10,y1:130-t*120,x2:190,y2:130-t*120,stroke:"currentColor",opacity:.13});}
  shape("line",{x1:10,y1:130,x2:190,y2:10,stroke:"currentColor",opacity:.3,"stroke-dasharray":"3 3"});
  const color={all:"currentColor",r:"#d85353",g:"#30a46c",b:"#477dd8"}[k];
  const line=shape("polyline",{fill:"none",stroke:color,"stroke-width":2});
  const dots=points.map(([x,y],i)=>shape("circle",{cx:10+180*x,cy:130-120*y,r:i===0||i===points.length-1?3:5,fill:color}));
  const inputs=[];
  function redraw(){const pp=p.curves[k]??points;line.setAttribute("points",pp.map(([x,y])=>(10+180*x)+","+(130-120*y)).join(" "));pp.forEach(([,y],i)=>dots[i].setAttribute("cy",130-120*y));}
  function setPoint(i,v){p.curves[k]??=structuredClone(points);p.curves[k][i][1]=v;redraw();}
  d.append(svg);
  for(let i=1;i<points.length-1;i++){
    inputs[i]=field(d,"节点 "+points[i][0],points[i][1],0,1,.005,v=>setPoint(i,v));
    let active=null,initial=0;
    const dot=dots[i];dot.setAttribute("class","inverse-curve-node");
    dot.addEventListener("pointerdown",e=>{if(busy||active!==null)return;active=e.pointerId;initial=(p.curves[k]??points)[i][1];dot.setPointerCapture(active);e.preventDefault();});
    dot.addEventListener("pointermove",e=>{if(active!==e.pointerId)return;const matrix=svg.getScreenCTM();if(!matrix)return;const pos=new DOMPoint(e.clientX,e.clientY).matrixTransform(matrix.inverse());const v=Math.round(Math.min(1,Math.max(0,(130-pos.y)/120))*1000)/1000;setPoint(i,v);inputs[i].value=v;$("inverseImage").removeAttribute("src");});
    dot.addEventListener("pointerup",e=>{if(active!==e.pointerId)return;active=null;inverseRecord();});
    dot.addEventListener("pointercancel",e=>{if(active!==e.pointerId)return;active=null;setPoint(i,initial);inputs[i].value=initial;});
  }
  redraw();
 }
 for(let i=0;i<p.hsl.length;i++){
  const h=p.hsl[i],d=document.createElement("details"),s=document.createElement("summary");s.textContent="HSL "+h.center+"°";d.append(s);root.append(d);
  for(const [k,n,min,max,step] of [["hue","色相",-45,45,.5],["saturation","饱和度",-1,1,.01],["lightness","明度",-.3,.3,.005]])field(d,n,h[k],min,max,step,v=>h[k]=v);
 }
}
function inverseInstall(r){if(!r)return;inverseSession=r;inverseParams=structuredClone(r.parameters);$("inverseStrength").value=(r.strength??1)*100;$("inverseAmount").textContent=$("inverseStrength").value+"%";$("inverseImage").removeAttribute("src");$("inverseStatus").textContent=Number.isFinite(r.metrics?.pure_rmse)?"拟合完成 · RGB RMSE "+r.metrics.pure_rmse.toFixed(6)+" → "+r.metrics.compensated_rmse.toFixed(6):r.linked_native?"原生关联资产校验通过 · 已恢复编辑":"PTRFIT02 校验通过 · 已恢复参数";$("inverseConversionAudit").textContent=r.metrics?.native_conversion?JSON.stringify(r.metrics.native_conversion,null,2):"";inverseHistory.reset({parameters:inverseParams,strength:Number($("inverseStrength").value)});inverseRevision++;inverseFields();inverseEnabled();}
function inverseArgs(){return {token:inverseSession.token,parameters:structuredClone(inverseParams),residualStrength:Number($("inverseStrength").value)/100};}
function inverseRun(fn){return exclusive(async()=>{try{await fn();}catch(e){$("inverseStatus").textContent=String(e);throw e;}});}
$("inverseConsent").onchange=inverseEnabled;
$("inverseStrength").oninput=()=>{$("inverseAmount").textContent=$("inverseStrength").value+"%";$("inverseImage").removeAttribute("src");};
$("inverseStrength").onchange=inverseRecord;
$("inverseBegin").onclick=()=>inverseRun(async()=>inverseInstall(await invoke("begin_inverse_fit",{size:Number($("inverseSize").value),confirmedSrgb:$("inverseConsent").checked,confirmedNativeConversion:$("inverseNativeConsent").checked})));
$("inverseOpen").onclick=()=>inverseRun(async()=>inverseInstall(await invoke("open_inverse_fit")));
$("inverseReset").onclick=()=>{if(inverseSession){inverseParams=structuredClone(inverseSession.parameters);inverseFields();inverseRecord();}};
$("inverseUndo").onclick=()=>inverseRestore(inverseHistory.undo());$("inverseRedo").onclick=()=>inverseRestore(inverseHistory.redo());
$("inversePreview").onclick=()=>inverseRun(async()=>{if(!inverseSession)return;const rev=inverseRevision;const r=await invoke("preview_inverse_fit",inverseArgs());if(rev!==inverseRevision)return;$("inverseImage").src=r.url;$("inverseStatus").textContent="当前参数与残差预览（33³）";});
function inverseExport(format){return inverseRun(async()=>{if(!inverseSession)return;const ok=await invoke("export_inverse_fit",{...inverseArgs(),format,size:Number($("inverseSize").value)});$("inverseStatus").textContent=ok?"导出成功":"取消导出";});}
$("inverseSave").onclick=()=>inverseExport("ptrfit");$("inverseCube").onclick=()=>inverseExport("cube");
inverseEnabled();

$("inverseXmpConsent").onchange=inverseEnabled;
$("inverseXmpReview").onclick=()=>inverseRun(async()=>{
 const rev=inverseRevision;const r=await invoke("review_inverse_xmp",inverseArgs());
 if(rev!==inverseRevision)return;inverseXmpReview={revision:rev,digest:r.digest};$("inverseXmpConsent").checked=false;
 const a=r.audit,m=a[a.selected];$("inverseXmpAudit").textContent="选中方案："+a.selected+"\nRGB RMSE: "+m.rgb_rmse.toFixed(6)+"\n平均 ΔE00: "+m.delta_e_mean.toFixed(4)+"\nP95 ΔE00: "+m.delta_e_p95.toFixed(4)+"\n"+[...a.losses,...a.export.losses].join("\n");inverseEnabled();
});
function inverseXmpExport(format){return inverseRun(async()=>{
 if(!inverseXmpReview||inverseXmpReview.revision!==inverseRevision||!$("inverseXmpConsent").checked)return;
 const ok=await invoke("export_inverse_xmp",{...inverseArgs(),digest:inverseXmpReview.digest,confirmed:true,format});
 $("inverseStatus").textContent=ok?"近似转换文件已另存":"取消导出";
});}
$("inverseXmpSave").onclick=()=>inverseXmpExport("xmp");$("inverseXmpReport").onclick=()=>inverseXmpExport("json");

$("inverseProfileConsent").onchange=inverseEnabled;
$("inverseProfileInspect").onclick=()=>inverseRun(async()=>{
 const r=await invoke("inspect_rgb_profile");if(r)$("inverseProfileMeta").textContent=JSON.stringify(r,null,2);
});
$("inverseProfileExport").onclick=()=>inverseRun(async()=>{
 if(!inverseSession||!$("inverseProfileConsent").checked)return;
 const ok=await invoke("export_inverse_profile",{...inverseArgs(),confirmed:true});
 $("inverseStatus").textContent=ok?"实验 Profile 已另存，需在 Adobe 软件实际验证":"取消导出";
});

$("nativeArchiveConsent").onchange=inverseEnabled;
function nativeArchiveConvert(format){return inverseRun(async()=>{
 const ok=await invoke("native_profile_convert",{format,confirmed:$("nativeArchiveConsent").checked});
 $("inverseStatus").textContent=ok?"原生档案操作完成":"取消操作";
});}
$("nativeArchiveSave").onclick=()=>nativeArchiveConvert("ptrrgb");
$("nativeArchiveRestore").onclick=()=>nativeArchiveConvert("original");
$("nativeArchiveRepack").onclick=()=>nativeArchiveConvert("repack");

$("inverseAssetSave").onclick=()=>inverseRun(async()=>{
 if(!inverseSession?.linked_native)return;
 const ok=await invoke("save_linked_asset",inverseArgs());
 $("inverseStatus").textContent=ok?"原始 Profile 与编辑版本已关联保存":"取消保存";
});

function assetControls(){$("assetMerge").disabled=busy||!$("assetMergeConsent").checked;for(const id of ["assetImport","assetSearch","assetBackup"])$(id).disabled=busy;$("assetMore").disabled=busy||!assetAfter;}
async function assetList(more=false){
 if(!more){assetFilter={kind:$("assetKind").value,query:$("assetQuery").value.trim()};assetAfter=null;$("assetRows").replaceChildren();}
 if(!assetFilter)return;
 const p=await invoke("list_assets",{...assetFilter,after:more?(assetAfter||""):""});
 assetAfter=p.next;$("assetStatus").textContent="匹配资产 "+p.total+" 条";
 for(const a of p.rows){
  const d=document.createElement("details"),s=document.createElement("summary"),pre=document.createElement("pre"),btn=document.createElement("button"),rel=document.createElement("button"),out=document.createElement("pre");
  s.textContent=a.name+" · "+a.kind+" · "+a.bytes+" B · "+a.aliases+" 名称";
  pre.textContent=JSON.stringify({id:a.id,metadata:a.metadata},null,2);btn.textContent="另存原始资产";rel.textContent="查看来源关系";
  btn.onclick=()=>exclusive(async()=>{const ok=await invoke("export_asset",{id:a.id});$("assetStatus").textContent=ok?"原始文件已另存":"取消保存"});
  rel.onclick=()=>exclusive(async()=>{out.textContent=JSON.stringify(await invoke("asset_relations",{id:a.id}),null,2)});
  d.append(s,pre,btn,rel,out);$("assetRows").append(d);
 }
 assetControls();
}
$("assetSearch").onclick=()=>exclusive(()=>assetList());
$("assetMore").onclick=()=>exclusive(()=>assetList(true));
$("assetImport").onclick=()=>exclusive(async()=>{
 const r=await invoke("import_assets");if(r.cancelled)return;
 await assetList();$("assetStatus").textContent="导入 "+r.accepted.length+" · 新增 "+r.accepted.filter(x=>x.inserted).length+" · 失败 "+r.failed.length;
 for(const f of r.failed){const p=document.createElement("p");p.textContent=f.name+"："+f.error;$("assetRows").prepend(p)}
});

$("assetMergeConsent").onchange=assetControls;
$("assetBackup").onclick=()=>exclusive(async()=>{
 const r=await invoke("backup_assets");if(r)$("assetBackupReport").textContent=JSON.stringify(r,null,2);
});
$("assetMerge").onclick=()=>exclusive(async()=>{
 const r=await invoke("merge_assets",{confirmed:$("assetMergeConsent").checked});
 if(r){$("assetMergeConsent").checked=false;$("assetBackupReport").textContent=JSON.stringify(r,null,2);await assetList();}
});

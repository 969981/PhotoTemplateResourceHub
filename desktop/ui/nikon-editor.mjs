import {orderedIndices,landmarkProjection,heatColor,hitCell} from "./nikon-style-map.mjs";
import {wheelPoint,wheelValue,sliderBackground,CHANNEL_HUES} from "./nikon-color-controls.mjs";
const $=id=>document.getElementById(id);
const invoke=(name,args={})=>window.__TAURI__.core.invoke(name,args);
let review=null,busy=false,inputs=[],curveDraft=null,curvePreview=null,xmpXml=null,xmpChecked=null,libPage={total:0,offset:0,rows:[]},libSelected=new Set();
const base=[["sharpening","锐化",-3,9,.25],["mid_range_sharpening","中等范围锐化",-5,5,.25],["clarity","清晰度",-5,5,.25],["contrast","对比度",-100,100,1],["highlights","高光",-100,100,1],["shadows","阴影",-100,100,1],["whites","白色",-100,100,1],["blacks","黑色",-100,100,1],["saturation","饱和度",-100,100,1]];
const channels=[["red","红色"],["orange","橙色"],["yellow","黄色"],["green","绿色"],["cyan","青色"],["blue","蓝色"],["purple","紫色"],["magenta","洋红色"]];
const tones=[["highlights","高光"],["midtones","中间调"],["shadows","阴影"]];
const status=s=>{$("nikonStatus").textContent=s};
const editable=()=>review?.recipe.semantic_status==="flexible_color";
function controls(){for(const id of ["nikonOpen","nikonClose","nikonApply","nikonReset","nikonSave","nikonJson","nikonXmp"])$(id).disabled=busy||(!["nikonOpen","nikonClose"].includes(id)&&!review)||(id==="nikonApply"&&!editable());for(const f of inputs){f.input.disabled=busy||f.inactive;if(f.range)f.range.disabled=busy||f.inactive;}for(const w of document.querySelectorAll(".nikon-wheel"))w.disabled=busy||w.dataset.locked==="1";for(const el of $("nikonCurvePanel").querySelectorAll("button,input"))el.disabled=busy||el.dataset.locked==="1";$("nikonXmpPick").disabled=busy||!editable();$("nikonStrict").disabled=busy;$("nikonXmpExperimental").disabled=busy;$("nikonXmpCheck").disabled=busy||!xmpXml||!editable();$("nikonXmpCommit").disabled=busy||!xmpChecked||!editable();libControls();$("nikonUndo").disabled=busy||!review?.can_undo;$("nikonRedo").disabled=busy||!review?.can_redo;$("nikonLibSaveVersion").disabled=busy||!review;$("nikonPhotoPreview").disabled=busy||!review;$("nikonCubeExport").disabled=busy||!review;$("nikonPhotoExport").disabled=busy||!review;$("nikonPhotoCompare").disabled=busy||libSelected.size<1||libSelected.size>4;$("nikonPhotoStrength").disabled=busy;$("nikonRenderMode").disabled=busy}
async function run(fn){if(busy)return;busy=true;controls();try{await fn()}catch(e){status(String(e))}finally{busy=false;controls()}}
function section(title){const el=document.createElement("section"),h=document.createElement("h3");h.textContent=title;el.append(h);$("nikonFields").append(el);return el}
function field(el,label,group,key,value,min,max,step){
 const row=document.createElement("label"),span=document.createElement("span"),input=document.createElement("input");span.textContent=label;
 input.type=typeof value==="number"||value===null?"number":"text";
 if(input.type==="number"){input.min=min;input.max=max;input.step=step}
 input.value=value??"";const inactive=value===null;input.disabled=inactive;input.placeholder=inactive?"不适用":"";
 row.append(span,input);el.append(row);
 const f={input,group,key,value,inactive,range:null,refresh:null};inputs.push(f);
 input.addEventListener("input",()=>{if(f.range&&input.checkValidity()&&Number.isFinite(input.valueAsNumber))f.range.value=input.value;f.refresh?.();clearPhoto()});
 if(group==="colors"&&input.type==="number"&&!inactive){
  const parts=key.split("."),range=document.createElement("input");range.type="range";range.min=min;range.max=max;range.step=step;range.value=value;range.className="nikon-color-range";range.setAttribute("aria-label",label+" "+key);
  if(parts[0]==="blender")range.style.background=sliderBackground(parts[1],parts[2]);
  else if(parts.at(-1)==="hue")range.style.background="linear-gradient(90deg,#e53935,#e9d83b,#48b454,#36c8cb,#4769dd,#c54bc9,#e53935)";
  range.addEventListener("input",()=>{input.value=range.value;input.dispatchEvent(new Event("input"))});
  el.append(range);f.range=range;
 }
 return f;
}
function colorWheel(el,tone,fields){
 const h=fields.hue,c=fields.chroma,l=fields.brightness;
 if(!h||!c||h.inactive||c.inactive)return;
 const wheel=document.createElement("button");wheel.type="button";wheel.className="nikon-wheel";wheel.setAttribute("aria-label",tone+" 色相与正色度；方向键调整，负色度使用数值框");
 const dot=document.createElement("span");dot.className="nikon-wheel-dot";wheel.append(dot);
 const label=document.createElement("p");label.className="small";
 const refresh=()=>{const hue=h.input.valueAsNumber,chr=c.input.valueAsNumber;const [x,y]=wheelPoint(hue,chr);dot.style.left=x+"%";dot.style.top=y+"%";label.textContent="色相 "+h.input.value+"° · 色度 "+c.input.value+" · 亮度 "+l.input.value+(chr<0?"（负色度仅数值编辑）":"")};
 for(const f of [h,c,l])f.refresh=refresh;
 const set=(hue,chroma)=>{h.input.value=String(hue);c.input.value=String(chroma);h.input.dispatchEvent(new Event("input"));c.input.dispatchEvent(new Event("input"))};
 const pointer=e=>{if(busy||wheel.disabled)return;const rect=wheel.getBoundingClientRect();if(!rect.width||!rect.height)return;const [hue,chroma]=wheelValue((e.clientX-rect.left-rect.width/2)/(rect.width/2),(e.clientY-rect.top-rect.height/2)/(rect.height/2),h.input.valueAsNumber||0);set(hue,chroma)};
 wheel.addEventListener("pointerdown",e=>{if(e.button!==0)return;e.preventDefault();wheel.focus();wheel.setPointerCapture(e.pointerId);pointer(e)});
 wheel.addEventListener("pointermove",e=>{if(wheel.hasPointerCapture(e.pointerId))pointer(e)});
 wheel.addEventListener("keydown",e=>{if(busy||!["ArrowLeft","ArrowRight","ArrowUp","ArrowDown"].includes(e.key))return;e.preventDefault();let hue=h.input.valueAsNumber||0,chr=c.input.valueAsNumber||0;if(e.key==="ArrowLeft"||e.key==="ArrowRight"){hue=(hue+(e.key==="ArrowLeft"?-1:1)+360)%360;}else{chr=Math.max(-100,Math.min(100,chr+(e.key==="ArrowUp"?1:-1)));}set(hue,chr)});
 el.prepend(wheel);el.append(label);refresh();
}

function render(){clearPhoto();const r=review.recipe;inputs=[];curveDraft=null;curvePreview=null;xmpXml=null;xmpChecked=null;$("nikonXmpReport").textContent="";$("nikonImportPanel").hidden=!editable();renderCurve();$("nikonFields").replaceChildren();$("nikonInfo").textContent=review.file_name+" · "+r.format+" "+r.version+" · "+r.semantic_status+" · "+(review.dirty?"草稿已修改":"原始状态");$("nikonRaw").textContent=JSON.stringify(r,null,2);
 if(!editable()){const el=section("经典模式 · 只读");const p=document.createElement("pre");p.textContent=JSON.stringify(r.classic??{},null,2);el.append(p);controls();return}
 const basic=section("基础参数");field(basic,"预设名称","name","name",r.name);for(const [k,label,min,max,step] of base)field(basic,label,"parameters",k,r.parameters[k],min,max,step);
 if(r.comment!==undefined)field(basic,"备注（原有容量内）","comment","comment",r.comment);
 for(const [k,label] of channels){const el=section(label+" · 颜色混合器");el.classList.add("nikon-channel");el.style.borderTopColor="hsl("+CHANNEL_HUES[k]+" 78% 55%)";for(const [p,n] of [["hue","色相"],["chroma","色度"],["brightness","亮度"]])field(el,n,"colors","blender."+k+"."+p,r.color_blender?.[k]?.[p]??null,-100,100,1)}
 for(const [k,label] of tones){const el=section(label+" · 色彩分级"),fields={};for(const [p,n] of [["hue","色相"],["chroma","色度"],["brightness","亮度"]])fields[p]=field(el,n,"colors","grading."+k+"."+p,r.color_grading?.[k]?.[p]??null,p==="hue"?0:-100,p==="hue"?360:100,1);colorWheel(el,label,fields)}
 const mix=section("色彩分级 · 全局");field(mix,"混合","colors","grading.blending",r.color_grading?.blending??null,0,100,1);field(mix,"平衡","colors","grading.balance",r.color_grading?.balance??null,-100,100,1);

 controls()
}
function request(){const result={parameters:{},colors:{}};for(const f of inputs){if(f.inactive)continue;const v=f.input.type==="number"?f.input.valueAsNumber:f.input.value;if(v===f.value)continue;if(f.input.type==="number"&&(!Number.isFinite(v)||!f.input.checkValidity()))throw Error("参数无效："+f.key);if(f.group==="name"||f.group==="comment")result[f.group]=v;else result[f.group][f.key]=v;}return result}
function scalarPending(){const r=request();return Object.keys(r.parameters).length||Object.keys(r.colors).length||r.name!==undefined||r.comment!==undefined}function pending(){return scalarPending()||curveDraft!==null}
$("nikonOpenPanel").onclick=()=>{clearPhoto();$("nikonDialog").showModal();run(()=>libSearch(0))};
$("nikonClose").onclick=()=>{if(!busy)$("nikonDialog").close()};
$("nikonOpen").onclick=()=>run(async()=>{if(review&&(review.dirty||curveDraft||inputs.some(f=>!f.inactive&&String(f.input.value)!==String(f.value)))&&!confirm("放弃当前草稿并打开其他预设？"))return;const r=await invoke("nikon_open");if(r){review=r;render();status("已读取原始预设")}});
$("nikonApply").onclick=()=>run(async()=>{if(curveDraft)throw Error("请先处理待修改曲线");review=await invoke("nikon_edit",{token:review.token,request:request()});render();status("已应用至内存草稿 · 原文件未修改")});
$("nikonReset").onclick=()=>run(async()=>{if(!confirm("恢复原始预设并放弃当前修改？"))return;review=await invoke("nikon_reset",{token:review.token});render();status("已恢复原始参数")});
async function save(format){if(pending())throw Error("请先应用待修改参数");if(format==="xmp"&&!confirm("确认接受近似 XMP 转换及不支持字段丢失？"))return;const ok=await invoke("nikon_save",{token:review.token,format,bake:$("nikonBake").checked});status(ok?"已另存新文件":"已取消保存")}
$("nikonSave").onclick=()=>run(()=>save(review.recipe.format.toLowerCase()));
$("nikonJson").onclick=()=>run(()=>save("json"));
$("nikonXmp").onclick=()=>run(()=>save("xmp"));

function button(text,fn,locked=false){const b=document.createElement("button");b.textContent=text;b.onclick=fn;b.dataset.locked=locked?"1":"0";return b}
function renderCurve(){
 const panel=$("nikonCurvePanel");panel.replaceChildren();panel.hidden=!review;if(!review)return;
 const cv=review.recipe.curve,orig=review.original_curve,h=document.createElement("h3");h.textContent="色调曲线 · 原始 / 当前 / 候选 LUT";panel.append(h);
 const ns="http://www.w3.org/2000/svg",svg=document.createElementNS(ns,"svg");svg.setAttribute("viewBox","0 0 275 275");svg.setAttribute("class","nikon-curve-graph");
 function line(pts,color,dash=false){const el=document.createElementNS(ns,"polyline");el.setAttribute("points",pts.map(([x,y])=>(10+x)+","+(265-y)).join(" "));el.setAttribute("fill","none");el.setAttribute("stroke",color);el.setAttribute("stroke-width","1.6");if(dash)el.setAttribute("stroke-dasharray","4 3");svg.append(el);}
 for(let i=0;i<=4;i++){let v=i*255/4;line([[v,0],[v,255]],"#555");line([[0,v],[255,v]],"#555")}
 line([[0,0],[255,255]],"#777",true);
 const lut=(c,color)=>{if(c?.lut_u16_be?.length===257)line(c.lut_u16_be.map((v,i)=>[i*255/256,Math.max(0,Math.min(255,v*255/32767))]),color)};
 lut(orig,"#999");lut(cv,"#70aaf0");lut(curvePreview?.curve,"#79d5a1");
 const pts=curveDraft?.points??cv?.points??[];
 if(pts.length){line(pts,"#e8bc73",true);for(const [x,y] of pts){const p=document.createElementNS(ns,"circle");p.setAttribute("cx",10+x);p.setAttribute("cy",265-y);p.setAttribute("r",3);p.setAttribute("fill","#e8bc73");svg.append(p)}}
 panel.append(svg);const legend=document.createElement("p");legend.className="small";legend.textContent="灰：源文件 LUT　蓝：当前 LUT　绿：Rust 候选 LUT　金：控制点（非实际照片渲染）";panel.append(legend);
 if(cv?.levels){const p=document.createElement("p");p.textContent="Levels / Gamma: "+JSON.stringify(cv.levels);panel.append(p)}
 if(!editable())return;
 function update(request){curveDraft=request;curvePreview=null;renderCurve();controls()}
 if(!curveDraft){
  if(cv)panel.append(button("编辑控制点",()=>update({operation:"edit",points:cv.points.map(p=>[...p]),resize:true})),button("删除曲线",()=>update({operation:"remove",restore:{contrast:0,highlights:0,shadows:0,whites:0,blacks:0}})));
  else panel.append(button("新增曲线",()=>update({operation:"add",points:[[0,0],[128,128],[255,255]]})));
 }else if(curveDraft.operation==="remove"){
  const p=document.createElement("p");p.textContent="删除曲线后使用以下显式恢复值；默认零不是原有数值。";panel.append(p);
  for(const [k,label] of base.filter(f=>Object.hasOwn(curveDraft.restore,f[0]))){const l=document.createElement("label"),n=document.createElement("input");n.type="number";n.min=-100;n.max=100;n.step=1;n.value=curveDraft.restore[k];l.textContent=label;n.onchange=()=>{if(!n.checkValidity()||!Number.isInteger(n.valueAsNumber)){n.value=curveDraft.restore[k];return}curveDraft.restore[k]=n.valueAsNumber;curvePreview=null;renderCurve();controls()};l.append(n);panel.append(l)}
 }else{
  const list=document.createElement("div");list.className="nikon-point-list";
  pts.forEach((p,i)=>{const row=document.createElement("div");row.className="curveRow";for(let j=0;j<2;j++){const n=document.createElement("input");n.type="number";n.min=0;n.max=255;n.step=1;n.value=p[j];n.setAttribute("aria-label",(j?"输出":"输入")+" "+(i+1));n.onchange=()=>{const v=n.valueAsNumber;if(!Number.isInteger(v)||v<0||v>255||(j===0&&((i>0&&v<=pts[i-1][0])||(i+1<pts.length&&v>=pts[i+1][0])))){n.value=p[j];status("控制点必须为 0–255 整数且 X 严格递增");return}const next=pts.map(a=>[...a]);next[i][j]=v;update({...curveDraft,points:next})};row.append(n)}row.append(button("−",()=>update({...curveDraft,points:pts.filter((_,j)=>j!==i)}),pts.length<=2));list.append(row)});
  panel.append(list,button("增加控制点",()=>{let i=0;for(let j=1;j<pts.length-1;j++)if(pts[j+1][0]-pts[j][0]>pts[i+1][0]-pts[i][0])i=j;if(pts[i+1][0]-pts[i][0]<2)return;const next=pts.map(p=>[...p]);next.splice(i+1,0,[Math.floor((pts[i][0]+pts[i+1][0])/2),Math.round((pts[i][1]+pts[i+1][1])/2)]);update({...curveDraft,points:next})},pts.length>=20));
 }
 if(curveDraft){
  panel.append(button("计算候选 LUT",()=>run(async()=>{if(scalarPending())throw Error("请先处理待修改数值");curvePreview=await invoke("nikon_curve_preview",{token:review.token,request:curveDraft});renderCurve();status("候选曲线已计算 · 未写入")})),
   button("应用实验曲线",()=>run(async()=>{if(scalarPending())throw Error("请先处理待修改数值");if(!confirm("确认实验性曲线写入？原文件不修改，尚未验证相机实际导入。"))return;review=await invoke("nikon_curve_apply",{token:review.token,request:curveDraft,confirmed:true});render();status("已应用曲线至草稿")})),
   button("放弃曲线修改",()=>{curveDraft=null;curvePreview=null;renderCurve();controls()}));
 }
}
function invalidateXmp(){xmpChecked=null;$("nikonXmpReport").textContent="请重新检查转换";controls()}
$("nikonStrict").onchange=invalidateXmp;$("nikonXmpExperimental").onchange=invalidateXmp;
$("nikonXmpPick").onclick=()=>run(async()=>{if(pending())throw Error("请先处理待修改参数或曲线");const xml=await invoke("nikon_xmp_pick");if(xml!==null){xmpXml=xml;invalidateXmp();status("已读取 XMP，尚未应用")}});
function xmpArgs(apply){return {token:review.token,xml:xmpXml,strict:$("nikonStrict").checked,experimental:$("nikonXmpExperimental").checked,apply}}
$("nikonXmpCheck").onclick=()=>run(async()=>{if(pending())throw Error("请先处理待修改参数或曲线");xmpChecked=null;const result=await invoke("nikon_xmp_apply",xmpArgs(false));xmpChecked=xmpArgs(false);$("nikonXmpReport").textContent=JSON.stringify(result.report,null,2);status("转换检查完成 · 草稿未修改")});
$("nikonXmpCommit").onclick=()=>run(async()=>{if(pending())throw Error("请先处理待修改参数或曲线");if(!xmpChecked||JSON.stringify(xmpChecked)!==JSON.stringify(xmpArgs(false)))throw Error("请重新检查");if(!confirm("应用已检查的 XMP 转换？"))return;const result=await invoke("nikon_xmp_apply",xmpArgs(true));review=result.review;render();$("nikonXmpReport").textContent=JSON.stringify(result.report,null,2);status("XMP 已应用至草稿")});
$("nikonDialog").addEventListener("cancel",e=>{if(busy)e.preventDefault()});


function libControls(){
 for(const el of $("nikonLibrary").querySelectorAll("button,input,select"))el.disabled=busy||el.dataset.locked==="1";
 $("nikonLibPrev").disabled=busy||libPage.offset===0;
 $("nikonLibNext").disabled=busy||libPage.offset+libPage.rows.length>=libPage.total;
 $("nikonLibCompare").disabled=busy||libSelected.size!==2;$("nikonSimilar").disabled=busy||libSelected.size!==1;$("nikonThumbs").disabled=busy||libSelected.size<1||libSelected.size>12;
 $("nikonLibExport").disabled=busy||!libSelected.size;$("nikonPhotoCompare").disabled=busy||libSelected.size<1||libSelected.size>4;for(const id of ["nikonMetaLoad","nikonMetaSave","nikonParents"])$(id).disabled=busy||libSelected.size!==1;
 $("nikonLibCount").textContent=(libPage.total?libPage.offset+1:0)+"–"+(libPage.offset+libPage.rows.length)+" / "+libPage.total+" · 已选 "+libSelected.size;
}
function libReport(v){$("nikonLibReport").textContent=JSON.stringify(v,null,2)}
function renderLibrary(){
 const root=$("nikonLibRows");root.replaceChildren();
 for(const r of libPage.rows){
  const row=document.createElement("div");row.className="nikon-lib-row";
  const cb=document.createElement("input");cb.type="checkbox";cb.checked=libSelected.has(r.sha256);cb.setAttribute("aria-label","选择 "+r.name);cb.onchange=()=>{if(cb.checked){if(libSelected.size>=500){cb.checked=false;status("每批最多选择500个");return}libSelected.add(r.sha256)}else libSelected.delete(r.sha256);libControls()};
  const meta=document.createElement("div"),name=document.createElement("strong"),small=document.createElement("div");name.textContent=r.name||r.file_name;small.className="small";small.textContent=r.file_name+" · "+r.format+" · "+r.status+" · "+r.bytes+" B"+(r.category?" · "+r.category:"")+(r.tags?.length?" · "+r.tags.join(" / "):"");meta.append(name,small);
  const fav=button(r.favorite?"★":"☆",()=>run(async()=>{await invoke("nikon_library_favorite",{id:r.sha256,value:!r.favorite});await libSearch(libPage.offset)}));
  const open=button("编辑",()=>run(async()=>{if(review&&(review.dirty||curveDraft||inputs.some(f=>!f.inactive&&String(f.input.value)!==String(f.value)))&&!confirm("放弃当前草稿并打开库内预设？"))return;review=await invoke("nikon_library_open",{id:r.sha256});render();status("已打开库内副本 · 原始库记录不修改")}));
  row.append(cb,meta,fav,open);root.append(row);
 }
 libControls();
}
async function libSearch(offset){libPage=await invoke("nikon_library_search",{query:$("nikonLibQuery").value,format:$("nikonLibFormat").value,favorite:$("nikonLibFav").checked,offset});renderLibrary()}
async function libImport(folder){const r=await invoke("nikon_library_import",{folder});if(r){clearStyleMap();libReport(r);await libSearch(0);status("导入完成 · 新增 "+r.added+" / 重复 "+r.duplicates+" / 失败 "+r.failed)}}
$("nikonLibFiles").onclick=()=>run(()=>libImport(false));$("nikonLibFolder").onclick=()=>run(()=>libImport(true));
$("nikonLibSearch").onclick=()=>run(()=>libSearch(0));$("nikonLibQuery").onkeydown=e=>{if(e.key==="Enter"){e.preventDefault();run(()=>libSearch(0))}};
$("nikonLibFormat").onchange=$("nikonLibFav").onchange=()=>run(()=>libSearch(0));
$("nikonLibPrev").onclick=()=>run(()=>libSearch(Math.max(0,libPage.offset-100)));$("nikonLibNext").onclick=()=>run(()=>libSearch(libPage.offset+100));
$("nikonLibSelect").onclick=()=>{for(const r of libPage.rows){if(libSelected.size>=500)break;libSelected.add(r.sha256)}renderLibrary()};
$("nikonLibClear").onclick=()=>{libSelected.clear();renderLibrary()};
$("nikonLibCompare").onclick=()=>run(async()=>{const [left,right]=libSelected;const r=await invoke("nikon_library_compare",{left,right});libReport(r);status("参数差异 "+r.differences.length+" 项（原始 Tag 仍以二进制为准）")});
$("nikonLibExport").onclick=()=>run(async()=>{if(!confirm("批量转换库中已选原始预设？XMP 为近似映射，不包含编辑器未保存草稿。"))return;const r=await invoke("nikon_library_export",{ids:[...libSelected],bake:$("nikonBake").checked});if(r){libReport(r);status("XMP 已导出 "+r.written+" / 失败 "+r.failed)}});


function history(redo){return run(async()=>{if(pending())throw Error("请先应用或放弃未提交参数");review=await invoke("nikon_history",{token:review.token,redo});render();status(redo?"已重做":"已撤销")})}
$("nikonUndo").onclick=()=>history(false);$("nikonRedo").onclick=()=>history(true);
$("nikonLibSaveVersion").onclick=()=>run(async()=>{if(pending())throw Error("请先应用未提交参数");const r=await invoke("nikon_library_save_version",{token:review.token});clearStyleMap();libReport(r);await libSearch(0);status(r.added?"已保存新版本，原始记录未修改":"相同内容已在资源库中")});
$("nikonMetaLoad").onclick=()=>{const [id]=libSelected;const r=libPage.rows.find(x=>x.sha256===id);if(!r){status("请在当前页选择要编辑的预设");return}$("nikonCategory").value=r.category||"";$("nikonTags").value=(r.tags||[]).join(",")};
$("nikonMetaSave").onclick=()=>run(async()=>{const [id]=libSelected;if(!libPage.rows.some(r=>r.sha256===id))throw Error("请在当前页选择要编辑的预设");const tags=$("nikonTags").value.split(/[,，]/).map(x=>x.trim()).filter(Boolean);await invoke("nikon_library_metadata",{id,category:$("nikonCategory").value,tags});clearStyleMap();await libSearch(libPage.offset);status("分类与标签已保存")});
$("nikonParents").onclick=()=>run(async()=>{const [id]=libSelected;const parents=await invoke("nikon_library_parents",{id});libReport({sha256:id,parents});status("已记录 "+parents.length+" 个直接派生来源")});


function clearPhoto(){$("nikonPhotoResults").replaceChildren();$("nikonPhotoReport").textContent=""}
function showPhoto(result){
 clearPhoto();const root=$("nikonPhotoResults"),reports=[];
 function tile(name,url,error){const figure=document.createElement("figure"),caption=document.createElement("figcaption");caption.textContent=name;figure.append(caption);if(url){const image=document.createElement("img");image.src=url;image.alt=name;figure.append(image)}else{const p=document.createElement("p");p.textContent=error||"未生成";figure.append(p)}root.append(figure)}
 tile("原图 · "+result.source.name,result.source.preview);
 for(const r of result.results){tile(r.name+" · 近似",r.image?.url,r.error);reports.push({name:r.name,report:r.report,error:r.error})}
 $("nikonPhotoReport").textContent=JSON.stringify({source_identity:result.source_identity,results:reports},null,2)
}
$("nikonRenderMode").onchange=clearPhoto;
function photoStrength(){return Number($("nikonPhotoStrength").value)/100}
$("nikonPhotoStrength").oninput=()=>{$("nikonPhotoAmount").value=$("nikonPhotoStrength").value+"%";clearPhoto()};
$("nikonPhotoPreview").onclick=()=>run(async()=>{if(pending())throw Error("请先应用待修改参数");clearPhoto();const r=await invoke("nikon_photo_preview",{mode:$("nikonRenderMode").value,token:review.token,strength:photoStrength()});showPhoto(r);status("当前草稿近似预览已计算")});
$("nikonPhotoCompare").onclick=()=>run(async()=>{clearPhoto();const r=await invoke("nikon_photo_compare",{mode:$("nikonRenderMode").value,ids:[...libSelected],strength:photoStrength()});showPhoto(r);status("库内预设近似对比已计算")});
$("nikonCubeExport").onclick=()=>run(async()=>{if(pending())throw Error("请先应用待修改参数");if(!confirm("导出选定阶数的显示RGB近似LUT？不代表尼康原版渲染，未支持参数会丢失。"))return;const r=await invoke("nikon_export_cube",{mode:$("nikonRenderMode").value,token:review.token,size:Number($("nikonCubeSize").value)});if(r){$("nikonPhotoReport").textContent=JSON.stringify(r,null,2);status("已另存近似 CUBE")}});

$("nikonPhotoExport").onclick=()=>run(async()=>{if(pending())throw Error("请先应用待修改参数");if(!confirm("以当前强度导出近似调色的16位 PNG？原图保持不变，非尼康原版效果。"))return;const r=await invoke("nikon_photo_export",{mode:$("nikonRenderMode").value,token:review.token,strength:photoStrength()});if(r){$("nikonPhotoReport").textContent=JSON.stringify(r,null,2);status("已另存 "+r.width+" × "+r.height+" 的16位 PNG")}});

$("nikonSimilar").onclick=()=>run(async()=>{
 const [id]=libSelected;const r=await invoke("nikon_similar",{id});libReport(r);
 const root=$("nikonSimilarityResults");root.replaceChildren();
 for(const row of r.rows){const item=document.createElement("figure"),label=document.createElement("figcaption");label.textContent=(row.name||row.file_name)+" · 距离 "+row.distance.toFixed(5);item.append(label,button("选择此预设",()=>{libSelected.clear();libSelected.add(row.sha256);renderLibrary()}));root.append(item)}
 status("同模式近似 RGB 距离排序 · "+r.scanned+" 项 / 缓存命中 "+r.cache_hits+" / 失败 "+r.failed)
});
$("nikonThumbs").onclick=()=>run(async()=>{
 const r=await invoke("nikon_thumbnails",{ids:[...libSelected]});const root=$("nikonSimilarityResults");root.replaceChildren();
 for(const row of r.rows){const item=document.createElement("figure"),label=document.createElement("figcaption");label.textContent=(row.name||row.sha256.slice(0,12))+(row.cache_hit?" · 缓存":"");item.append(label);if(row.url){const img=document.createElement("img");img.src=row.url;img.alt="近似RGB测试色卡";item.append(img)}else{const p=document.createElement("p");p.textContent=row.error;item.append(p)}root.append(item)}
 status("固定 RGB 色卡近似预览 · 非实际照片")
});


$("nikonStyleThreshold").onchange=clearStyleMap;$("nikonStyleVersion").onchange=clearStyleMap;
function styleThreshold(){const v=$("nikonStyleThreshold");if(!v.checkValidity()||!Number.isFinite(v.valueAsNumber))throw Error("请输入有效距离阈值");return v.valueAsNumber}
$("nikonStyleAnalyze").onclick=()=>run(async()=>{
 const r=await invoke("nikon_style_analysis",{threshold:styleThreshold(),version:$("nikonStyleVersion").value});showStyleMap(r);
 const summary=$("nikonStyleSummary");summary.textContent=r.algorithm+" · "+r.dimension+" 维 · 有效 "+r.count+"/"+r.library_count+" · 同模式对 "+r.comparable_pairs+" · 跨模式不比较 "+r.cross_mode_pairs+" · 零距离 "+r.zero_distance_pairs+" · 近似对 "+r.near_pairs+" · 分组 "+r.clusters.length+" · 缓存命中 "+r.cache_hits;
 const byId=new Map(r.entries.map(e=>[e.sha256,e]));const root=$("nikonStyleGroups");root.replaceChildren();
 for(const group of r.clusters){const el=document.createElement("figure"),title=document.createElement("figcaption"),desc=document.createElement("p");title.textContent="组 "+group.group+" · "+group.medoid_name;desc.textContent=group.members.length+" 项 · 最大距离 "+group.diameter.toFixed(5);el.append(title,desc,button("选择组内预设",()=>{libSelected.clear();for(const id of group.members)libSelected.add(id);renderLibrary()}));const names=document.createElement("details"),heading=document.createElement("summary");heading.textContent="成员";names.append(heading);for(const id of group.members){const p=document.createElement("p");p.textContent=byId.get(id)?.name||id;names.append(p)}el.append(names);root.append(el);groupSwatches(group,names)}
 const suggestions=$("nikonStyleSuggestions");suggestions.replaceChildren();const h=document.createElement("h4");h.textContent="人工分类辅助建议（"+r.suggestions.length+"）";suggestions.append(h);
 for(const row of r.suggestions){const p=document.createElement("p");p.textContent=row.name+" → "+row.suggested_category+" · "+row.agreeing_neighbors+"/"+row.labeled_neighbors+" 近邻支持";suggestions.append(p)}
 libReport({algorithm:r.algorithm,threshold:r.threshold,count:r.count,comparable_pairs:r.comparable_pairs,near_pairs:r.near_pairs,zero_distance_pairs:r.zero_distance_pairs,clusters:r.clusters.length,suggestions:r.suggestions,failures:r.failures,warning:r.warning});
 status("全库分析完成 · JSON 可另存完整距离矩阵")
});
$("nikonStyleExport").onclick=()=>run(async()=>{const ok=await invoke("nikon_style_export",{threshold:styleThreshold(),version:$("nikonStyleVersion").value});status(ok?"已另存完整分析 JSON":"已取消导出")});


let styleSnapshot=null,heatOrder=[],projectionHits=[];
function clearStyleMap(){
 styleSnapshot=null;heatOrder=[];projectionHits=[];
 $("nikonStyleMap").hidden=true;
 $("nikonStyleSummary").textContent="";
 $("nikonStyleGroups").replaceChildren();$("nikonStyleSuggestions").replaceChildren();$("nikonZeroResults").replaceChildren();$("nikonMigrationSummary").textContent="";$("nikonMigrationSweep").replaceChildren();$("nikonMigrationPairs").replaceChildren();$("nikonCalibrationResult").textContent="";$("nikonCalibrationTable").replaceChildren();clearScan();
}
function mapOption(select,value,label){const o=document.createElement("option");o.value=String(value);o.textContent=label;select.append(o)}
function drawHeat(){
 const r=styleSnapshot;if(!r)return;
 const mode=$("nikonMapMode").value,limit=Number($("nikonHeatLimit").value);
 heatOrder=orderedIndices(r,mode);const n=heatOrder.length,c=$("nikonHeatmap");
 c.width=c.height=Math.max(1,n);const ctx=c.getContext("2d");if(!n)return;
 const im=ctx.createImageData(n,n);
 for(let row=0;row<n;row++)for(let col=0;col<n;col++){
  const d=r.matrix[heatOrder[row]][heatOrder[col]],rgb=heatColor(d,limit),i=(row*n+col)*4;
  im.data[i]=rgb[0];im.data[i+1]=rgb[1];im.data[i+2]=rgb[2];im.data[i+3]=255;
 }
 ctx.putImageData(im,0,0);
}
function drawProjection(){
 const r=styleSnapshot,c=$("nikonProjection"),ctx=c.getContext("2d");ctx.clearRect(0,0,c.width,c.height);projectionHits=[];
 const mode=$("nikonMapMode").value;
 if(!r||!mode){$("nikonAnchors").textContent="选择一个语义模式查看投影。";return}
 const p=landmarkProjection(r,mode);if(!p.points.length)return;
 const pad=34,max=p.max||1,w=c.width-pad*2,h=c.height-pad*2;
 ctx.strokeStyle="#82909d";ctx.strokeRect(pad,pad,w,h);
 ctx.font="12px sans-serif";ctx.fillStyle="#d3dae1";ctx.fillText("0",pad-12,c.height-pad+15);ctx.fillText(max.toFixed(3),c.width-pad-36,c.height-pad+15);ctx.fillText("到 A 的距离",c.width/2-38,c.height-7);
 ctx.save();ctx.translate(12,c.height/2+35);ctx.rotate(-Math.PI/2);ctx.fillText("到 B 的距离",0,0);ctx.restore();
 const groupById=new Map();for(const g of r.clusters)for(const id of g.members)groupById.set(id,g.group);
 for(const q of p.points){
  const x=pad+q.x/max*w,y=c.height-pad-q.y/max*h,g=groupById.get(r.entries[q.index].sha256)||0;
  ctx.fillStyle="hsl("+((g*137.508)%360)+" 70% 66%)";ctx.beginPath();ctx.arc(x,y,4,0,Math.PI*2);ctx.fill();
  if(p.anchors.includes(q.index)){ctx.strokeStyle="#fff";ctx.lineWidth=2;ctx.stroke();}
  projectionHits.push({x,y,index:q.index});
 }
 $("nikonAnchors").textContent="A："+r.entries[p.anchors[0]].name+" / B："+r.entries[p.anchors[1]].name+" · 最远距离 "+p.max.toFixed(5)+" · 同位置可能重叠";
}
function describePair(){
 const r=styleSnapshot;if(!r)return;const a=Number($("nikonMapLeft").value),b=Number($("nikonMapRight").value);
 if(!r.entries[a]||!r.entries[b])return;const d=r.matrix[a][b];
 $("nikonMapDetail").textContent=r.entries[a].name+" × "+r.entries[b].name+" · "+(d===null?"跨模式不可比":"RMS 距离 "+d.toFixed(6))+(a===b?"（同一预设）":"");
}
function setMapMode(){
 if(!styleSnapshot)return;drawHeat();drawProjection();
 for(const id of ["nikonMapLeft","nikonMapRight"]){const el=$(id);el.replaceChildren();for(const i of heatOrder)mapOption(el,i,styleSnapshot.entries[i].name+" · "+styleSnapshot.entries[i].sha256.slice(0,8))}
 if(heatOrder.length>1)$("nikonMapRight").selectedIndex=1;describePair();
 $("nikonMapChoose").disabled=busy||!heatOrder.length;
}
function showStyleMap(r){
 styleSnapshot=r;$("nikonStyleMap").hidden=!r.entries.length;if(!r.entries.length)return;
 const mode=$("nikonMapMode");mode.replaceChildren();mapOption(mode,"","全部模式（热力图）");
 for(const m of [...new Set(r.entries.map(e=>e.mode))].sort())mapOption(mode,m,m);
 if(r.entries.some(e=>e.mode==="flexible_color"))mode.value="flexible_color";else mode.selectedIndex=1;
 setMapMode();
}
$("nikonMapMode").onchange=setMapMode;$("nikonHeatLimit").onchange=drawHeat;
$("nikonMapLeft").onchange=$("nikonMapRight").onchange=describePair;
$("nikonHeatmap").onclick=e=>{
 if(busy||!styleSnapshot)return;const b=e.currentTarget.getBoundingClientRect(),cell=hitCell(e.clientX-b.left,e.clientY-b.top,b.width,b.height,heatOrder.length);
 if(cell){$("nikonMapLeft").value=String(heatOrder[cell[0]]);$("nikonMapRight").value=String(heatOrder[cell[1]]);describePair()}
};
$("nikonProjection").onclick=e=>{
 if(busy||!projectionHits.length)return;const c=e.currentTarget,b=c.getBoundingClientRect(),x=(e.clientX-b.left)*c.width/b.width,y=(e.clientY-b.top)*c.height/b.height;
 const q=projectionHits.map(p=>({...p,d:Math.hypot(p.x-x,p.y-y)})).sort((a,b)=>a.d-b.d||a.index-b.index)[0];
 if(q.d<15){$("nikonMapLeft").value=String(q.index);describePair()}
};
$("nikonMapChoose").onclick=()=>{if(busy||!styleSnapshot)return;libSelected.clear();for(const k of ["nikonMapLeft","nikonMapRight"]){const row=styleSnapshot.entries[Number($(k).value)];if(row)libSelected.add(row.sha256)}renderLibrary();status("已选择图谱中的配方")};
function groupSwatches(group,root){
 let offset=0;const gallery=document.createElement("div"),nav=document.createElement("div");gallery.className="nikon-photo-results";
 const load=button("生成本页色卡",()=>run(async()=>{
  const r=await invoke("nikon_thumbnails",{ids:group.members.slice(offset,offset+12)});gallery.replaceChildren();
  for(const row of r.rows){const fig=document.createElement("figure"),title=document.createElement("figcaption");title.textContent=row.name||row.sha256.slice(0,12);fig.append(title);if(row.url){const im=document.createElement("img");im.src=row.url;im.alt="合成RGB色卡";fig.append(im)}else{const p=document.createElement("p");p.textContent=row.error;fig.append(p)}gallery.append(fig)}
 }));
 const prev=button("上一批",()=>{offset=Math.max(0,offset-12);gallery.replaceChildren();update()}),next=button("下一批",()=>{offset=Math.min(group.members.length-1,offset+12);gallery.replaceChildren();update()}),count=document.createElement("span");
 function update(){count.textContent=(offset+1)+"–"+Math.min(offset+12,group.members.length)+" / "+group.members.length;prev.dataset.locked=offset===0?"1":"0";next.dataset.locked=offset+12>=group.members.length?"1":"0";libControls()}
 nav.className="nikon-actions";nav.append(prev,count,next,load);root.append(nav,gallery);update();
}


$("nikonZeroAudit").onclick=()=>run(async()=>{
 const r=await invoke("nikon_zero_audit");const root=$("nikonZeroResults");root.replaceChildren();
 const summary=document.createElement("p");summary.textContent="零距离 "+r.zero_pairs+" 对 · 有效预设 "+r.analyzed+"/"+r.library_count+" · "+JSON.stringify(r.classes);root.append(summary);
 for(const row of r.rows){const el=document.createElement("figure"),title=document.createElement("figcaption"),desc=document.createElement("p");title.textContent=row.left.name+" × "+row.right.name;desc.textContent=row.detail.classification+" · Tag "+row.detail.changed_tags.length+" · 17阶差异 "+row.detail.lut17.different_samples+" · 33阶差异 "+row.detail.lut33.different_samples;el.append(title,desc,button("选择此配方对",()=>{libSelected.clear();libSelected.add(row.left.sha256);libSelected.add(row.right.sha256);renderLibrary()}));const detail=document.createElement("details"),h=document.createElement("summary"),pre=document.createElement("pre");h.textContent="差异证据";pre.textContent=JSON.stringify({fields:row.semantic_field_names,detail:row.detail},null,2);detail.append(h,pre);el.append(detail);root.append(el)}
 libReport({zero_pairs:r.zero_pairs,classes:r.classes,feature_failures:r.feature_failures,warning:r.warning});status("零距离审计完成 · 不代表原版相机色彩等价")
});
$("nikonZeroExport").onclick=()=>run(async()=>{const ok=await invoke("nikon_zero_export");status(ok?"已另存零距离审计 JSON":"已取消导出")});


$("nikonMigrationRun").onclick=()=>run(async()=>{
 const r=await invoke("nikon_style_migration",{threshold:styleThreshold()});
 $("nikonMigrationSummary").textContent=r.count+" 项 · 分组 "+r.old_groups+" → "+r.new_groups+" · 成员不变 "+r.unchanged_membership_groups+" · 旧组拆分 "+r.split_old_groups+" · 新组合并 "+r.merged_new_groups+" · 同组关系新增 "+r.same_group_pairs.new_only+" / 移除 "+r.same_group_pairs.old_only;
 const table=document.createElement("table"),head=document.createElement("tr");
 for(const label of ["阈值","V1 近似对","V2 近似对","新增","移除"]){const th=document.createElement("th");th.textContent=label;head.append(th)}table.append(head);
 for(const row of r.threshold_sweep){const tr=document.createElement("tr");for(const v of [row.threshold.toFixed(3),row.old_near,row.new_near,row.new_only,row.old_only]){const td=document.createElement("td");td.textContent=String(v);tr.append(td)}table.append(tr)}
 $("nikonMigrationSweep").replaceChildren(table);
 const root=$("nikonMigrationPairs");root.replaceChildren();
 for(const row of r.largest_distance_changes){const el=document.createElement("figure"),h=document.createElement("figcaption"),p=document.createElement("p");h.textContent=row.left.name+" × "+row.right.name;p.textContent=row.old_distance.toFixed(5)+" → "+row.new_distance.toFixed(5)+" · |Δ| "+row.absolute_delta.toFixed(5);el.append(h,p,button("选择配方对",()=>{libSelected.clear();libSelected.add(row.left.sha256);libSelected.add(row.right.sha256);renderLibrary()}));root.append(el)}
 libReport({count:r.count,threshold:r.threshold,mean_absolute_delta:r.mean_absolute_delta,mean_signed_delta:r.mean_signed_delta,near_pairs:r.near_pairs,same_group_pairs:r.same_group_pairs,warning:r.warning});status("迁移计算完成 · 完整交叠及变更记录可导出")
});
$("nikonMigrationExport").onclick=()=>run(async()=>{const ok=await invoke("nikon_migration_export",{threshold:styleThreshold()});status(ok?"已另存迁移分析 JSON":"已取消导出")});


$("nikonResponseAudit").onclick=()=>run(async()=>{const r=await invoke("nikon_response_audit");calibrationTable(["参数","类别","低值 RMS","高值 RMS","跨度 RMS"],r.rows.map(v=>[v.field,v.block,v.low_vs_baseline.rms.toFixed(6),v.high_vs_baseline.rms.toFixed(6),v.low_vs_high.rms.toFixed(6)]));$("nikonCalibrationResult").textContent=JSON.stringify(r,null,2);status("实验参数响应 "+r.responsive_fields+"/"+r.fields+" · 非相机误差")});
$("nikonBaseEvidence").onclick=()=>run(async()=>{const r=await invoke("nikon_base_evidence");calibrationTable(["配方","基础码","名称","滤镜原始值"],r.rows.map(v=>[v.name,v.base_code,v.base_name??"未确认",v.filter.raw??"—"]));$("nikonCalibrationResult").textContent=JSON.stringify(r,null,2);status("经典证据 "+r.classic_count+" 项 · 未知基础 "+r.unknown_base_count)});

function calibrationTable(headers,rows){clearScan();
 const table=document.createElement("table"),head=document.createElement("tr");
 for(const label of headers){const th=document.createElement("th");th.textContent=label;head.append(th)}table.append(head);
 for(const values of rows){const tr=document.createElement("tr");for(const v of values){const td=document.createElement("td");td.textContent=String(v);tr.append(td)}table.append(tr)}
 $("nikonCalibrationTable").replaceChildren(table);
}
$("nikonInteractionAudit").onclick=()=>run(async()=>{
 const r=await invoke("nikon_interaction_audit");
 calibrationTable(["参数 A","参数 B","交互 RMS","最大残差","超阈值数量"],r.rows.map(v=>[v.factor_a.field,v.factor_b.field,v.interaction_rms.toFixed(6),v.max_abs_residual.toFixed(6),v.values_above_0_0001]));
 $("nikonCalibrationResult").textContent=JSON.stringify(r,null,2);status("双参数交互 "+r.pairs+" 对 / "+r.evaluations+" 次计算 · 非相机误差")
});

let scanSnapshot=null;
function clearScan(){scanSnapshot=null;$("nikonScanPanel").hidden=true;$("nikonScanTable").replaceChildren();}
function drawScan(){
 if(!scanSnapshot)return;
 const row=scanSnapshot.rows[Number($("nikonScanField").value)];if(!row)return;
 const c=$("nikonScanChart"),ctx=c.getContext("2d"),w=c.width,h=c.height,pad=44;
 ctx.clearRect(0,0,w,h);const max=Math.max(1e-9,...row.points.flatMap(p=>[p.baseline_rms,p.adjacent_rms??0,p.endpoint_chord_residual_rms]));
 const x=p=>pad+(p.value-row.range[0])/(row.range[1]-row.range[0])*(w-2*pad),y=v=>h-pad-v/max*(h-2*pad);
 ctx.font="11px sans-serif";ctx.strokeStyle="#64748b";ctx.fillStyle="#dce4ed";
 for(let k=0;k<=4;k++){const v=max*k/4,yy=y(v);ctx.beginPath();ctx.moveTo(pad,yy);ctx.lineTo(w-pad,yy);ctx.stroke();ctx.fillText(v.toFixed(4),2,yy+3)}
 for(const p of row.points){ctx.fillText(String(p.value),x(p)-12,h-pad+17);}
 for(const [key,color] of [["baseline_rms","#68a9e2"],["adjacent_rms","#e7b15f"],["endpoint_chord_residual_rms","#c69ae4"]]){
  ctx.strokeStyle=color;ctx.fillStyle=color;ctx.lineWidth=2;ctx.beginPath();let start=true;
  for(const p of row.points){const v=p[key];if(v===null)continue;if(start){ctx.moveTo(x(p),y(v));start=false;}else ctx.lineTo(x(p),y(v));}
  ctx.stroke();for(const p of row.points){if(p[key]===null)continue;ctx.beginPath();ctx.arc(x(p),y(p[key]),3,0,Math.PI*2);ctx.fill()}
 }
 $("nikonScanLegend").textContent="蓝：相对基准 RMS；橙：与前一采样点 RMS；紫：端点弦线残差。"+row.units+"；"+(row.cyclic_hue?"色相为循环量，端点弦线仅作描述。":"端点占用不是内部截断证明。");
 const table=document.createElement("table"),head=document.createElement("tr");
 for(const label of ["参数值","基准 RMS","相邻 RMS/单位","弦线残差","低/高边界通道"]){const th=document.createElement("th");th.textContent=label;head.append(th)}table.append(head);
 for(const p of row.points){const tr=document.createElement("tr");for(const v of [p.value,p.baseline_rms.toFixed(6),p.adjacent_rms_per_unit?.toFixed(6)??"—",p.endpoint_chord_residual_rms.toFixed(6),p.low_boundary_channels===null?"—":p.low_boundary_channels+" / "+p.high_boundary_channels]){const td=document.createElement("td");td.textContent=String(v);tr.append(td)}table.append(tr)}
 $("nikonScanTable").replaceChildren(table);
}
$("nikonScanField").onchange=drawScan;
$("nikonResponseScan").onclick=()=>run(async()=>{
 const r=await invoke("nikon_response_scan");
 calibrationTable(["参数","类别","最大基准 RMS","最大弦线残差","平坦区间"],r.rows.map(v=>[v.field,v.block,v.max_baseline_rms.toFixed(6),v.max_chord_residual_rms.toFixed(6),v.flat_intervals]));
 scanSnapshot=r;const select=$("nikonScanField");select.replaceChildren();for(const [i,row] of r.rows.entries())mapOption(select,i,row.field);
 $("nikonScanPanel").hidden=false;drawScan();$("nikonCalibrationResult").textContent=JSON.stringify(r,null,2);
 status("九级扫描 "+r.fields+" 项 / "+r.evaluations+" 次 · 非相机标定")
});


$("nikonReferenceCompare").onclick=()=>run(async()=>{
 const r=await invoke("nikon_reference_compare",{mode:$("nikonRenderMode").value});if(!r){status("已取消参考清单");return}
 const report=r.report;
 calibrationTable(["区域","像素数","RGB RMSE","ΔE76 D65","ΔE00 D65"],report.regions.map(v=>[v.id,v.pixels,v.rgb_rmse.toFixed(6),v.patch_mean_delta_e76_d65.toFixed(4),v.patch_mean_delta_e00_d65.toFixed(4)]));
 $("nikonCalibrationResult").textContent=JSON.stringify(report,null,2);status("参考测量 "+report.summary.region_count+" 区域 · "+(r.saved?"已另存JSON":"未保存")+" · 不是相机等价证明")
});

$("nikonReferenceAll").onclick=()=>run(async()=>{
 const r=await invoke("nikon_reference_compare",{mode:"all"});if(!r){status("已取消参考清单");return}
 const report=r.report;
 calibrationTable(["模式","平均区域 RMSE","平均 ΔE76","平均 ΔE00","相对 XMP ΔE00 变化"],report.summaries.map(v=>[v.mode,v.summary.mean_region_rgb_rmse.toFixed(6),v.summary.mean_patch_delta_e76_d65.toFixed(4),v.summary.mean_patch_delta_e00_d65.toFixed(4),v.delta_e00_change_vs_xmp?.toFixed(4)??"—"]));
 $("nikonCalibrationResult").textContent=JSON.stringify(report,null,2);status("参考对照 "+report.completed+"/5 · "+(r.saved?"已另存 JSON":"未保存")+" · "+(report.failures.length?"存在失败，不排名":"最低均值 ΔE00："+report.best_mean_patch_delta_e00_modes.join(" / ")))
});

$("nikonFitReference").onclick=()=>run(async()=>{
 const r=await invoke("nikon_fit_reference");if(!r){status("已取消拟合清单");return}
 const p=r.report;
 calibrationTable(["数据集","默认 ΔE00","候选 ΔE00"],[["训练",p.training_before.toFixed(5),p.training_after.toFixed(5)],["留出",p.holdout_before.toFixed(5),p.holdout_after.toFixed(5)]]);
 $("nikonCalibrationResult").textContent=JSON.stringify(p,null,2);status("实验拟合 "+p.training_evaluations+" 次训练评价 · "+(p.holdout_improved?"留出误差下降":"留出误差未下降")+" · 候选未应用")
});

$("nikonSyntheticFit").onclick=()=>run(async()=>{
 const r=await invoke("nikon_synthetic_fit");
 calibrationTable(["系数","初始","已知目标","反求候选","范围归一化误差"],r.coefficients.map(v=>[v.field,v.initial.toFixed(6),v.target.toFixed(6),v.fitted.toFixed(6),v.normalized_range_error.toFixed(6)]));
 $("nikonCalibrationResult").textContent=JSON.stringify(r,null,2);status("合成闭环：训练 ΔE00 "+r.training_before.toFixed(4)+" → "+r.training_after.toFixed(4)+"；留出 "+r.holdout_before.toFixed(4)+" → "+r.holdout_after.toFixed(4)+" · 非原厂数据")
});

$("nikonMixedFit").onclick=()=>run(async()=>{
 const r=await invoke("nikon_mixed_fit");
 calibrationTable(["系数","初始","已知目标","反求候选","范围归一化误差"],r.coefficients.map(v=>[v.field,v.initial.toFixed(6),v.target.toFixed(6),v.fitted.toFixed(6),v.normalized_range_error.toFixed(6)]));
 $("nikonCalibrationResult").textContent=JSON.stringify(r,null,2);status("混合参数：训练 ΔE00 "+r.training_before.toFixed(4)+" → "+r.training_after.toFixed(4)+"；留出 "+r.holdout_before.toFixed(4)+" → "+r.holdout_after.toFixed(4)+" · 非原厂数据")
});
$("nikonConfigCompare").onclick=()=>run(async()=>{
 const r=await invoke("nikon_config_compare");if(!r){status("已取消候选配置对照");return}
 calibrationTable(["模式","平均 ΔE00","中位 ΔE00","平均区域 RMSE"],r.report.results.map(v=>[v.mode,v.summary.mean_patch_delta_e00_d65.toFixed(5),v.summary.median_patch_delta_e00_d65.toFixed(5),v.summary.mean_region_rgb_rmse.toFixed(6)]));
 $("nikonCalibrationResult").textContent=JSON.stringify(r.report,null,2);status("候选对照 ΔE00 变化 "+r.report.delta_e00_change.toFixed(5)+" · 未启用 · "+(r.saved?"已另存":"未保存"))
});

$("nikonAdaptiveFit").onclick=()=>run(async()=>{
 const r=await invoke("nikon_adaptive_fit");
 calibrationTable(["系数","目标","细化候选","范围归一化误差","局部响应 RMS"],r.coefficients.map((v,i)=>[v.field,v.target.toFixed(7),v.fitted.toFixed(7),v.normalized_range_error.toFixed(6),r.identifiability.response_rms[i].toFixed(6)]));
 $("nikonCalibrationResult").textContent=JSON.stringify(r,null,2);status("训练 ΔE00 "+r.training_before.toFixed(5)+" → "+r.coarse_training_after.toFixed(5)+" → "+r.training_after.toFixed(5)+" · 局部秩 "+r.identifiability.rank+"/4 · 合成数据")
});

$("nikonRobustness").onclick=()=>run(async()=>{
 const r=await invoke("nikon_robustness");
 calibrationTable(["扰动","训练 ΔE00 前/后","扰动留出 前/后","干净留出 前/后","最大系数范围误差"],r.cases.map(v=>[v.disturbance,v.training_before.toFixed(5)+" → "+v.training_after.toFixed(5),v.observed_holdout_before.toFixed(5)+" → "+v.observed_holdout_after.toFixed(5),v.clean_holdout_before.toFixed(5)+" → "+v.clean_holdout_after.toFixed(5),(100*v.max_normalized_coefficient_error).toFixed(3)+"%"]));
 $("nikonCalibrationResult").textContent=JSON.stringify(r,null,2);status("三组确定性合成扰动实验完成 · 非原厂噪声标定")
});

$("nikonExtendedResponse").onclick=()=>run(async()=>{
 const r=await invoke("nikon_extended_response");calibrationTable(["系数","默认","下界","上界","端点 RMS"],r.rows.map(v=>[v.field,v.default,v.bounds[0],v.bounds[1],v.endpoint_rms.toFixed(6)]));
 $("nikonCalibrationResult").textContent=JSON.stringify(r,null,2);status("扩展响应 "+r.responsive+"/"+r.fields+" · 合成测试")
});
async function extendedFit(huber){
 const r=await invoke("nikon_extended_fit",{huber});if(!r){status("已取消扩展拟合");return}
 const p=r.report;calibrationTable(["数据集","默认平均 ΔE00","候选平均 ΔE00"],[["训练",p.training_before.toFixed(5),p.training_after.toFixed(5)],["留出",p.holdout_before.toFixed(5),p.holdout_after.toFixed(5)]]);
 $("nikonCalibrationResult").textContent=JSON.stringify(p,null,2);status("扩展拟合 "+p.training_evaluations+" 次 · "+(huber?"Huber":"均值")+" · 候选未启用")
}
$("nikonExtendedFit").onclick=()=>run(()=>extendedFit(false));
$("nikonExtendedHuber").onclick=()=>run(()=>extendedFit(true));

$("nikonExtendedSynthetic").onclick=()=>run(async()=>{
 const r=await invoke("nikon_extended_synthetic");
 calibrationTable(["系数","默认","目标","候选","范围误差","局部响应 RMS"],r.coefficients.map((v,i)=>[v.field,v.default.toFixed(7),v.target.toFixed(7),v.fitted.toFixed(7),(100*v.normalized_range_error).toFixed(3)+"%",r.identifiability.response_rms[i].toFixed(6)]));
 $("nikonCalibrationResult").textContent=JSON.stringify(r,null,2);status("13 系数合成训练 ΔE00 "+r.training_before.toFixed(5)+" → "+r.training_after.toFixed(5)+" · 留出 "+r.holdout_before.toFixed(5)+" → "+r.holdout_after.toFixed(5)+" · 局部秩 "+r.identifiability.rank+"/13")
});

$("nikonCoupledFit").onclick=()=>run(async()=>{
 const r=await invoke("nikon_coupled_fit");
 calibrationTable(["系数","目标","粗搜误差","细化候选","细化误差"],r.coefficients.map((v,i)=>[v.field,v.target.toFixed(7),(100*r.coarse_errors[i].normalized_range_error).toFixed(3)+"%",v.fitted.toFixed(7),(100*v.normalized_range_error).toFixed(3)+"%"]));
 $("nikonCalibrationResult").textContent=JSON.stringify(r,null,2);status("联合细化训练 ΔE00 "+r.coarse_training_after.toFixed(5)+" → "+r.training_after.toFixed(5)+" · 留出 "+r.coarse_holdout_after.toFixed(5)+" → "+r.holdout_after.toFixed(5)+" · 合成")
});
$("nikonLossComparison").onclick=()=>run(async()=>{
 const r=await invoke("nikon_loss_comparison");
 calibrationTable(["目标函数","扰动训练 ΔE00","干净留出 ΔE00","训练评价次数"],r.cases.map(v=>[v.objective,v.training_after.toFixed(6),v.clean_holdout_after.toFixed(6),v.training_evaluations]));
 $("nikonCalibrationResult").textContent=JSON.stringify(r,null,2);status("同一异常色块数据两种目标对照完成 · 不自动选择候选")
});
controls();

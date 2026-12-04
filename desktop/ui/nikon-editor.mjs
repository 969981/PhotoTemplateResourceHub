const $=id=>document.getElementById(id);
const invoke=(name,args={})=>window.__TAURI__.core.invoke(name,args);
let review=null,busy=false,inputs=[];
const base=[["sharpening","锐化",-3,9,.25],["mid_range_sharpening","中等范围锐化",-5,5,.25],["clarity","清晰度",-5,5,.25],["contrast","对比度",-100,100,1],["highlights","高光",-100,100,1],["shadows","阴影",-100,100,1],["whites","白色",-100,100,1],["blacks","黑色",-100,100,1],["saturation","饱和度",-100,100,1]];
const channels=[["red","红色"],["orange","橙色"],["yellow","黄色"],["green","绿色"],["cyan","青色"],["blue","蓝色"],["purple","紫色"],["magenta","洋红色"]];
const tones=[["highlights","高光"],["midtones","中间调"],["shadows","阴影"]];
const status=s=>{$("nikonStatus").textContent=s};
const editable=()=>review?.recipe.semantic_status==="flexible_color";
function controls(){for(const id of ["nikonOpen","nikonClose","nikonApply","nikonReset","nikonSave","nikonJson","nikonXmp"])$(id).disabled=busy||(!["nikonOpen","nikonClose"].includes(id)&&!review)||(id==="nikonApply"&&!editable());for(const f of inputs)f.input.disabled=busy||f.inactive}
async function run(fn){if(busy)return;busy=true;controls();try{await fn()}catch(e){status(String(e))}finally{busy=false;controls()}}
function section(title){const el=document.createElement("section"),h=document.createElement("h3");h.textContent=title;el.append(h);$("nikonFields").append(el);return el}
function field(el,label,group,key,value,min,max,step){const row=document.createElement("label"),span=document.createElement("span"),input=document.createElement("input");span.textContent=label;input.type=typeof value==="number"||value===null?"number":"text";if(input.type==="number"){input.min=min;input.max=max;input.step=step}input.value=value??"";const inactive=value===null;input.disabled=inactive;input.placeholder=inactive?"不适用":"";row.append(span,input);el.append(row);inputs.push({input,group,key,value,inactive});}
function render(){const r=review.recipe;inputs=[];$("nikonFields").replaceChildren();$("nikonInfo").textContent=review.file_name+" · "+r.format+" "+r.version+" · "+r.semantic_status+" · "+(review.dirty?"草稿已修改":"原始状态");$("nikonRaw").textContent=JSON.stringify(r,null,2);
 if(!editable()){const el=section("经典模式 · 只读");const p=document.createElement("pre");p.textContent=JSON.stringify(r.classic??{},null,2);el.append(p);controls();return}
 const basic=section("基础参数");field(basic,"预设名称","name","name",r.name);for(const [k,label,min,max,step] of base)field(basic,label,"parameters",k,r.parameters[k],min,max,step);
 if(r.comment!==undefined)field(basic,"备注（原有容量内）","comment","comment",r.comment);
 for(const [k,label] of channels){const el=section(label+" · 颜色混合器");for(const [p,n] of [["hue","色相"],["chroma","色度"],["brightness","亮度"]])field(el,n,"colors","blender."+k+"."+p,r.color_blender?.[k]?.[p]??null,-100,100,1)}
 for(const [k,label] of tones){const el=section(label+" · 色彩分级");for(const [p,n] of [["hue","色相"],["chroma","色度"],["brightness","亮度"]])field(el,n,"colors","grading."+k+"."+p,r.color_grading?.[k]?.[p]??null,p==="hue"?0:-100,p==="hue"?360:100,1)}
 const mix=section("色彩分级 · 全局");field(mix,"混合","colors","grading.blending",r.color_grading?.blending??null,0,100,1);field(mix,"平衡","colors","grading.balance",r.color_grading?.balance??null,-100,100,1);
 if(r.curve){const el=section("色调曲线 · 原始只读");const p=document.createElement("p");p.textContent=r.curve.point_count+" 控制点 / 257 LUT 项；基础色调互斥字段已禁用";el.append(p);}
 controls()
}
function request(){const result={parameters:{},colors:{}};for(const f of inputs){if(f.inactive)continue;const v=f.input.type==="number"?f.input.valueAsNumber:f.input.value;if(v===f.value)continue;if(f.input.type==="number"&&(!Number.isFinite(v)||!f.input.checkValidity()))throw Error("参数无效："+f.key);if(f.group==="name"||f.group==="comment")result[f.group]=v;else result[f.group][f.key]=v;}return result}
function pending(){const r=request();return Object.keys(r.parameters).length||Object.keys(r.colors).length||r.name!==undefined||r.comment!==undefined}
$("nikonOpenPanel").onclick=()=>$("nikonDialog").showModal();
$("nikonClose").onclick=()=>{if(!busy)$("nikonDialog").close()};
$("nikonOpen").onclick=()=>run(async()=>{if(review&&(review.dirty||pending())&&!confirm("放弃当前草稿并打开其他预设？"))return;const r=await invoke("nikon_open");if(r){review=r;render();status("已读取原始预设")}});
$("nikonApply").onclick=()=>run(async()=>{review=await invoke("nikon_edit",{token:review.token,request:request()});render();status("已应用至内存草稿 · 原文件未修改")});
$("nikonReset").onclick=()=>run(async()=>{review=await invoke("nikon_reset",{token:review.token});render();status("已恢复原始参数")});
async function save(format){if(pending())throw Error("请先应用待修改参数");if(format==="xmp"&&!confirm("确认接受近似 XMP 转换及不支持字段丢失？"))return;const ok=await invoke("nikon_save",{token:review.token,format,bake:$("nikonBake").checked});status(ok?"已另存新文件":"已取消保存")}
$("nikonSave").onclick=()=>run(()=>save(review.recipe.format.toLowerCase()));
$("nikonJson").onclick=()=>run(()=>save("json"));
$("nikonXmp").onclick=()=>run(()=>save("xmp"));
controls();

export function orderedIndices(result,mode=""){
 const index=new Map(result.entries.map((e,i)=>[e.sha256,i]));
 const order=[],seen=new Set();
 for(const g of result.clusters){
  if(mode&&g.mode!==mode)continue;
  for(const id of g.members){
   const i=index.get(id);if(i===undefined||seen.has(i)||result.entries[i].mode!==g.mode)throw Error("invalid group membership");
   seen.add(i);order.push(i);
  }
 }
 const expected=result.entries.filter(e=>!mode||e.mode===mode).length;
 if(order.length!==expected)throw Error("incomplete group membership");
 return order;
}

export function landmarkProjection(result,mode){
 if(!mode)throw Error("select a single mode");
 const ids=orderedIndices(result,mode).sort((a,b)=>a-b);
 if(!ids.length)return {points:[],anchors:[],max:0};
 let a=ids[0],b=a,max=0;
 for(let k=0;k<ids.length;k++)for(let l=k+1;l<ids.length;l++){
  const i=ids[k],j=ids[l],d=result.matrix[i][j];
  if(!Number.isFinite(d)||d<0)throw Error("invalid same-mode distance");
  if(d>max){a=i;b=j;max=d}
 }
 const points=ids.map(i=>{const x=result.matrix[a][i],y=result.matrix[b][i];if(!Number.isFinite(x)||!Number.isFinite(y))throw Error("invalid landmark distance");return {index:i,x,y}});
 return {points,anchors:[a,b],max};
}

export function heatColor(distance,limit=0.15){
 if(distance===null)return [110,116,126];
 if(!Number.isFinite(distance)||distance<0||!Number.isFinite(limit)||limit<=0)throw Error("invalid heatmap value");
 const t=Math.min(1,distance/limit);
 return [Math.round(20+220*t),Math.round(68+168*t),Math.round(130+113*t)];
}

export function hitCell(x,y,width,height,n){
 if(!Number.isInteger(n)||n<=0||width<=0||height<=0||!Number.isFinite(x)||!Number.isFinite(y)||x<0||y<0||x>=width||y>=height)return null;
 return [Math.floor(y/height*n),Math.floor(x/width*n)];
}

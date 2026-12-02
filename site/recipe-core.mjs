// Project-authored display-referred global color recipes. Not a camera or film simulation.
const clamp=x=>Math.min(1,Math.max(0,x));
const valid=(v,a,b)=>typeof v==='number'&&Number.isFinite(v)&&v>=a&&v<=b;
export function validateRecipe(r){
 const p=r?.parameters;
 if(!p||!valid(p.exposure,-2,2)||!valid(p.contrast,.2,2)||!valid(p.saturation,0,2)||!valid(p.lift,0,.25))throw Error('invalid recipe scalar');
 for(const [key,a,b] of [['gain',.5,1.5],['shadows',-.2,.2],['highlights',-.2,.2]])if(!Array.isArray(p[key])||p[key].length!==3||!p[key].every(x=>valid(x,a,b)))throw Error('invalid recipe vector '+key);
 return p;
}
export function transform(rgb,p){
 const exposure=2**p.exposure;
 let v=rgb.map(x=>clamp((x*exposure-.5)*p.contrast+.5));
 const y=.2126*v[0]+.7152*v[1]+.0722*v[2];
 // Smooth tonal weights, then contrast-preserving lift and channel gain.
 const shadow=(1-y)**2, highlight=y*y;
 return v.map((x,i)=>clamp((y+(x-y)*p.saturation)*(1-p.lift)*p.gain[i]+p.lift+p.shadows[i]*shadow+p.highlights[i]*highlight));
}
export function generateRecipe(r,n=33){
 const p=validateRecipe(r);if(![17,33,65].includes(n))throw Error('unsupported resolution');
 const data=new Float32Array(n*n*n*3);let i=0;
 for(let b=0;b<n;b++)for(let g=0;g<n;g++)for(let red=0;red<n;red++){
  const v=transform([red/(n-1),g/(n-1),b/(n-1)],p);
  for(const x of v)data[i++]=x;
 }
 return {n,min:[0,0,0],max:[1,1,1],data};
}
export function serializeCube(lut){
 const lines=['LUT_3D_SIZE '+lut.n,'DOMAIN_MIN 0 0 0','DOMAIN_MAX 1 1 1'];
 for(let i=0;i<lut.data.length;i+=3)lines.push([lut.data[i],lut.data[i+1],lut.data[i+2]].map(x=>x.toFixed(6)).join(' '));
 return lines.join('\n')+'\n';
}

// Project-authored display-referred global color recipes. Not a camera or film simulation.
const clamp=x=>Math.min(1,Math.max(0,x));
const valid=(v,a,b)=>typeof v==='number'&&Number.isFinite(v)&&v>=a&&v<=b;
export function validateRecipe(r){
 const p=r?.parameters;
 if(!p||!valid(p.exposure,-2,2)||!valid(p.contrast,.2,2)||!valid(p.saturation,0,2)||!valid(p.lift,0,.25))throw Error('invalid recipe scalar');
 for(const [key,a,b] of [['gain',.5,1.5],['shadows',-.2,.2],['highlights',-.2,.2]])if(!Array.isArray(p[key])||p[key].length!==3||!p[key].every(x=>valid(x,a,b)))throw Error('invalid recipe vector '+key);
 if(p.curves!==undefined){
  if(!p.curves||typeof p.curves!=='object'||Array.isArray(p.curves))throw Error('invalid curves');
  for(const [k,points] of Object.entries(p.curves)){
   if(!['all','r','g','b'].includes(k)||!Array.isArray(points)||points.length<2||points.length>32||points.some(a=>!Array.isArray(a)||a.length!==2||!a.every(x=>valid(x,0,1)))||points[0][0]!==0||points.at(-1)[0]!==1||points.some((a,i)=>i>0&&a[0]<=points[i-1][0]))throw Error('invalid curve '+k);
  }
 }
 if(p.hsl!==undefined&&(!Array.isArray(p.hsl)||p.hsl.length>12||p.hsl.some(b=>!b||!valid(b.center,0,360)||!valid(b.width,1,180)||!valid(b.hue,-45,45)||!valid(b.saturation,-1,1)||!valid(b.lightness,-.3,.3))))throw Error('invalid HSL bands');
 if(p.skin_protection!==undefined&&!valid(p.skin_protection,0,1))throw Error('invalid skin protection');
 return p;
}
const smooth=x=>{x=clamp(x);return x*x*(3-2*x)};
const hueDistance=(a,b)=>Math.abs(((a-b+540)%360)-180);
const luma=v=>.2126*v[0]+.7152*v[1]+.0722*v[2];
export function curveValue(x,points){
 if(!points)return x;
 for(let i=1;i<points.length;i++){const [b,y]=points[i];if(x<=b){const [a,z]=points[i-1];return z+(y-z)*(x-a)/(b-a);}}
 return points.at(-1)[1];
}
export function rgbToHsl(v){
 const max=Math.max(...v),min=Math.min(...v),d=max-min,l=(max+min)/2;
 if(d<1e-12)return [0,0,l];
 const h=max===v[0]?(v[1]-v[2])/d:max===v[1]?2+(v[2]-v[0])/d:4+(v[0]-v[1])/d;
 return [(h*60+360)%360,d/(1-Math.abs(2*l-1)),l];
}
export function hslToRgb([h,s,l]){
 const c=(1-Math.abs(2*l-1))*s,hh=((h%360)+360)%360/60,x=c*(1-Math.abs(hh%2-1)),m=l-c/2;
 const a=hh<1?[c,x,0]:hh<2?[x,c,0]:hh<3?[0,c,x]:hh<4?[0,x,c]:hh<5?[x,0,c]:[c,0,x];
 return a.map(v=>clamp(v+m));
}
export function adjustHsl(rgb,bands){
 if(!bands?.length)return rgb;
 const [h,s,l]=rgbToHsl(rgb);if(s<1e-8)return rgb;
 let dh=0,ds=0,dl=0;
 for(const b of bands){const w=smooth(1-hueDistance(h,b.center)/b.width);dh+=w*b.hue;ds+=w*b.saturation;dl+=w*b.lightness;}
 return hslToRgb([h+dh,clamp(s*(1+ds)),clamp(l+dl)]);
}
export function skinWeight(rgb){
 const [h,s,l]=rgbToHsl(rgb);
 return smooth(1-hueDistance(h,28)/35)*smooth((s-.08)/.14)*smooth((.85-s)/.22)*smooth((l-.08)/.17)*smooth((.98-l)/.17);
}
export function transform(rgb,p){
 const exposure=2**p.exposure;
 let v=rgb.map(x=>clamp((x*exposure-.5)*p.contrast+.5));
 const y=.2126*v[0]+.7152*v[1]+.0722*v[2];
 // Smooth tonal weights, then contrast-preserving lift and channel gain.
 const shadow=(1-y)**2, highlight=y*y;
 v=v.map((x,i)=>clamp((y+(x-y)*p.saturation)*(1-p.lift)*p.gain[i]+p.lift+p.shadows[i]*shadow+p.highlights[i]*highlight));
 if(p.curves)v=v.map((x,i)=>curveValue(curveValue(x,p.curves.all),p.curves[['r','g','b'][i]]));
 v=adjustHsl(v,p.hsl);
 if(p.skin_protection){
  const w=p.skin_protection*skinWeight(rgb),delta=luma(v)-luma(rgb);
  v=v.map((x,i)=>clamp(x*(1-w)+clamp(rgb[i]+delta)*w));
 }
 return v;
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

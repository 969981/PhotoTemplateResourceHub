// Geometry and presentation only; all persisted values are validated by nikon-core.
export const CHANNEL_HUES={red:0,orange:30,yellow:60,green:120,cyan:180,blue:240,purple:285,magenta:330};
export function wheelPoint(hue,chroma){
 const angle=(Number.isFinite(hue)?hue:0)*Math.PI/180;
 const r=Math.max(0,Math.min(100,Number.isFinite(chroma)?chroma:0))/100;
 return [50+50*r*Math.cos(angle),50+50*r*Math.sin(angle)];
}
export function wheelValue(x,y,previousHue=0){
 if(!Number.isFinite(x)||!Number.isFinite(y))throw new Error("invalid wheel coordinates");
 const r=Math.hypot(x,y);
 const hue=r<1e-9?((Math.round(previousHue)%360)+360)%360:((Math.round(Math.atan2(y,x)*180/Math.PI)%360)+360)%360;
 return [hue,Math.round(Math.min(1,r)*100)];
}
export function sliderBackground(channel,field){
 const h=CHANNEL_HUES[channel]??0;
 if(field==="hue")return "linear-gradient(90deg,"+[h-60,h,h+60].map(v=>"hsl("+v+" 85% 53%)").join(",")+")";
 if(field==="chroma")return "linear-gradient(90deg,#7d7d7d,hsl("+h+" 55% 52%),hsl("+h+" 100% 50%))";
 return "linear-gradient(90deg,hsl("+h+" 70% 12%),hsl("+h+" 80% 50%),hsl("+h+" 80% 88%))";
}

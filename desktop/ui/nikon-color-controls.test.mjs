import test from "node:test";
import assert from "node:assert/strict";
import {wheelPoint,wheelValue,sliderBackground} from "./nikon-color-controls.mjs";
test("cardinal hue, radius clamp, signed chroma display",()=>{
 assert.deepEqual(wheelValue(1,0),[0,100]);assert.deepEqual(wheelValue(0,1),[90,100]);
 assert.deepEqual(wheelValue(-1,0),[180,100]);assert.deepEqual(wheelValue(0,-1),[270,100]);
 assert.deepEqual(wheelValue(2,0),[0,100]);assert.deepEqual(wheelValue(0,0,245),[245,0]);
 assert.deepEqual(wheelPoint(0,-50),[50,50]);assert.deepEqual(wheelPoint(0,100),[100,50]);
 assert.throws(()=>wheelValue(NaN,0));
});
test("wheel roundtrip and channel-specific gradients",()=>{
 for(const h of [0,1,30,90,179,240,359])for(const c of [10,50,100]){
  const [x,y]=wheelPoint(h,c);assert.deepEqual(wheelValue((x-50)/50,(y-50)/50),[h,c]);
 }
 assert.notEqual(sliderBackground("red","hue"),sliderBackground("blue","hue"));
});

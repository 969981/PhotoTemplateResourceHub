import test from "node:test";
import assert from "node:assert/strict";
import {orderedIndices,landmarkProjection,heatColor,hitCell} from "./nikon-style-map.mjs";
const mock={"entries":[{"sha256":"a","mode":"flex"},{"sha256":"b","mode":"flex"},{"sha256":"c","mode":"flex"},{"sha256":"d","mode":"classic"}],"clusters":[{"mode":"flex","members":["b","a"]},{"mode":"flex","members":["c"]},{"mode":"classic","members":["d"]}],"matrix":[[0,0.02,0.1,null],[0.02,0,0.08,null],[0.1,0.08,0,null],[null,null,null,0]]};
test("group ordered matrix and mode isolation",()=>{assert.deepEqual(orderedIndices(mock),[1,0,2,3]);assert.deepEqual(orderedIndices(mock,"classic"),[3]);assert.throws(()=>orderedIndices({...mock,clusters:[]}));});
test("landmark coordinates are original distances",()=>{const r=landmarkProjection(mock,"flex");assert.deepEqual(r.anchors,[0,2]);assert.equal(r.max,.1);assert.deepEqual(r.points[1],{index:1,x:.02,y:.08});assert.equal(landmarkProjection(mock,"classic").max,0);assert.throws(()=>landmarkProjection(mock,""));});
test("heatmap null and endpoints, hit test",()=>{assert.deepEqual(heatColor(null),[110,116,126]);assert.deepEqual(heatColor(0),[20,68,130]);assert.deepEqual(heatColor(.3),[240,236,243]);assert.deepEqual(hitCell(299,0,300,300,3),[0,2]);assert.equal(hitCell(300,0,300,300,3),null);});

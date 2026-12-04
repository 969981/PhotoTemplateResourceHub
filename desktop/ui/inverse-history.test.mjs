import test from "node:test";
import assert from "node:assert/strict";
import {EditHistory} from "./edit-history.mjs";
test("inverse parameters and residual strength form a single immutable undo step",()=>{
 const h=new EditHistory(50);
 const s={parameters:{exposure:0,curves:{r:[[0,0],[.5,.5],[1,1]]}},strength:100};
 h.reset(s);
 s.parameters.curves.r[1][1]=.7;s.strength=42;
 assert.equal(h.record(s),true);
 s.parameters.curves.r[1][1]=.9;
 const old=h.undo();assert.equal(old.parameters.curves.r[1][1],.5);assert.equal(old.strength,100);
 const next=h.redo();assert.equal(next.parameters.curves.r[1][1],.7);assert.equal(next.strength,42);
 next.parameters.curves.r[1][1]=.1;
 assert.equal(h.current.parameters.curves.r[1][1],.7);
 h.undo();assert.equal(h.record({parameters:{exposure:1},strength:75}),true);
 assert.equal(h.redo(),null);
});
test("history keeps at most fifty steps and resets on source change",()=>{
 const h=new EditHistory(50);h.reset({parameters:{exposure:0},strength:100});
 for(let i=1;i<=60;i++)h.record({parameters:{exposure:i/60},strength:100});
 assert.equal(h.past.length,50);
 for(let i=0;i<50;i++)assert.notEqual(h.undo(),null);
 assert.equal(h.undo(),null);
 h.reset({parameters:{exposure:0},strength:100});
 assert.equal(h.undo(),null);assert.equal(h.redo(),null);
});

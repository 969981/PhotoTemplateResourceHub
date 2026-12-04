// Bounded immutable snapshots, no photo or file payload.
export class EditHistory {
 constructor(limit=50){this.limit=limit;this.reset({changes:{},shape:null})}
 reset(state){this.current=structuredClone(state);this.past=[];this.future=[]}
 record(next){if(JSON.stringify(next)===JSON.stringify(this.current))return false;this.past.push(this.current);if(this.past.length>this.limit)this.past.shift();this.current=structuredClone(next);this.future=[];return true}
 undo(){if(!this.past.length)return null;this.future.push(this.current);this.current=this.past.pop();return structuredClone(this.current)}
 redo(){if(!this.future.length)return null;this.past.push(this.current);this.current=this.future.pop();return structuredClone(this.current)}
}

// Experimental operator-owned adapter for NEW compact-capable runtime artifacts.
// Explicit operator configuration only. Old proofs keep the old pinned adapter.
import fs from 'node:fs';
import {createHash} from 'node:crypto';
import {pathToFileURL} from 'node:url';
const [wasmFile,bridgeFile,wasmDigest,bridgeDigest]=process.argv.slice(2);
const hash=b=>'sha256:'+createHash('sha256').update(b).digest('hex');
const stable=v=>JSON.stringify(sort(v));
function sort(v){if(Array.isArray(v))return v.map(sort);if(v&&typeof v==='object')return Object.fromEntries(Object.keys(v).sort().map(k=>[k,sort(v[k])]));return v;}
let code='runtime_unavailable';
try{
 const bytes=fs.readFileSync(wasmFile),bridge=fs.readFileSync(bridgeFile);
 if(hash(bytes)!==wasmDigest||hash(bridge)!==bridgeDigest)throw Error('Pinned runtime/bridge bytes differ');
 let size=0;const chunks=[];
 for await(const chunk of process.stdin){size+=chunk.length;if(size>32*1024*1024)throw Error('Replay input exceeds bound');chunks.push(chunk);}
 const input=JSON.parse(Buffer.concat(chunks).toString('utf8'));
 const api=await import(pathToFileURL(bridgeFile).href);await api.default({module_or_path:bytes});
 if(typeof api.pull_experimental_controlled_racing_replay_json!=='function'||typeof api.complete_experimental_controlled_racing_replay_json!=='function')throw Error('Runtime lacks compact replay transport');
 code='replay_mismatch';
 const parse=raw=>{const r=JSON.parse(raw);if(r.error)throw Error(r.error);return r;};
 const start=parse(api.start_experimental_controlled_racing_session_json(input.requestJson,input.catalogBundleJson,input.timelineJson,input.configJson));
 const orders=input.energyOrders??[];
 let index=0,energy=0,output;
 for(let pulls=0;pulls<100000;pulls++){
  const next=parse(api.pull_experimental_controlled_racing_replay_json(start.handle));
  if(next.kind==='decision'){
   const record=input.history[index++];
   if(!record||record.observation_digest!==next.observation_digest)throw Error('Regenerated observation digest differs');
   const result=parse(api.propose_experimental_controlled_racing_session_json(start.handle,JSON.stringify(record.applied.proposal)));
   if(stable(result.receipt)!==stable(record.applied))throw Error('Regenerated receipt differs');
  }else if(next.kind==='batch'){
   if(next.schema_version!=='pitgun.racing-control-replay-pull/v1'||next.batch!==undefined)throw Error('Unexpected replay transport');
   const order=orders[energy];
   if(order&&next.energy_gate_v5&&stable(order.gate)===stable(next.energy_gate_v5)){
    const result=parse(api.propose_experimental_controlled_racing_session_json(start.handle,JSON.stringify({energy_v5:order})));
    if(stable(result.energy_v5)!==stable(order))throw Error('Energy receipt differs');
    energy++;
   }
   if(!next.complete)continue;
   if(energy!==orders.length)throw Error('Unmatched energy order');
   if(index!==input.history.length)throw Error('Extra service history');
   const completed=parse(api.complete_experimental_controlled_racing_replay_json(start.handle));
   if(completed.schema_version!=='pitgun.racing-control-replay-completion/v1'||!completed.native_evidence)throw Error('Missing compact replay evidence');
   output=completed.native_evidence;break;
  }else throw Error('Unexpected control response');
 }
 if(!output)throw Error('Replay pull bound exceeded');
 const encoded=JSON.stringify({ok:true,evidence:output});if(Buffer.byteLength(encoded)>65536){code='runtime_unavailable';throw Error('Compact replay evidence exceeds bound');}
 process.stdout.write(encoded);
}catch(error){process.stdout.write(JSON.stringify({ok:false,code,error:String(error.message).slice(0,160)}));}

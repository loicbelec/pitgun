// Exact native/WASM whole-car qualification. Never publishes a race.
import fs from 'node:fs/promises';import path from 'node:path';import {createHash}from'node:crypto';import{execFileSync}from'node:child_process';import{pathToFileURL}from'node:url';import{gzipSync,gunzipSync}from'node:zlib';
const[framework,binary,wasmDir,cache]=process.argv.slice(2);if(!cache)throw Error('FRAMEWORK BINARY WASM_DIR CACHE required');
const here=path.join(framework,'experiments/five_era_release_v1'),catalog=path.join(framework,'catalogs/racing/v1.10.7');
const hash=v=>'sha256:'+createHash('sha256').update(v).digest('hex');const read=async p=>JSON.parse(await fs.readFile(p,'utf8'));
const canonical=x=>Array.isArray(x)?'['+x.map(canonical).join(',')+']':x&&typeof x==='object'?'{'+Object.keys(x).sort().map(k=>JSON.stringify(k)+':'+canonical(x[k])).join(',')+'}':JSON.stringify(x);
const write=async(p,x)=>{await fs.mkdir(path.dirname(p),{recursive:true});await fs.writeFile(p+'.tmp',JSON.stringify(x,null,2)+'\n');await fs.rename(p+'.tmp',p)};
const matrix=await read(path.join(here,'portable-matrix-v1.json'));if(matrix.length!==28)throw Error('Frozen28-case scope changed');
const bytes=await fs.readFile(path.join(wasmDir,'pitgun_racing_simulator_bg.wasm'));
const pins={source:execFileSync('git',['rev-parse','HEAD'],{cwd:framework,encoding:'utf8'}).trim(),binary:hash(await fs.readFile(binary)),wasm:hash(bytes),files:{}};
for(const p of['portable-matrix-v1.json','PORTABLE_ACCEPTANCE.md','run_portable.mjs'])pins.files[p]=hash(await fs.readFile(path.join(here,p)));
pins.files.profile=hash(await fs.readFile(path.join(catalog,'simulation/qualified-career/profile-v1.json')));
await fs.mkdir(cache,{recursive:true});try{if(canonical(await read(path.join(cache,'pins.json')))!==canonical(pins))throw Error('Changed frozen pins')}catch(e){if(e.code!=='ENOENT')throw e;await write(path.join(cache,'pins.json'),pins)}
await fs.writeFile(path.join(wasmDir,'package.json'),'{"type":"module"}\n');const api=await import(pathToFileURL(path.join(wasmDir,'pitgun_racing_simulator.js')));await api.default({module_or_path:bytes});
const index=await read(path.join(catalog,'simulation/index.json'));const bundle=JSON.stringify({manifest:await fs.readFile(path.join(catalog,'catalog.json'),'utf8'),release_identity:await fs.readFile(path.join(catalog,'release.json'),'utf8'),simulation_index:JSON.stringify(index),presentation_index:await fs.readFile(path.join(catalog,'presentation/index.json'),'utf8'),resources:await Promise.all(index.resources.map(async r=>({path:r.path,contents:await fs.readFile(path.join(catalog,r.path),'utf8')})))});
const rows=[],summaries=[];let calls=0;
function firstDifference(a,b,p=''){if(canonical(a)===canonical(b))return null;if(a&&b&&typeof a==='object'&&typeof b==='object'){for(const k of new Set([...Object.keys(a),...Object.keys(b)])){const d=firstDifference(a[k],b[k],p+'/'+k);if(d)return d}}return {path:p,native:a,wasm:b}}
for(let i=0;i<matrix.length;i++){
 const c=matrix[i],file=path.join(cache,'rows',String(i).padStart(3,'0')+'.json.gz');let row;
 try{row=JSON.parse(gunzipSync(await fs.readFile(file)))}catch(e){if(e.code!=='ENOENT')throw e;
  const input=path.join(cache,'request.json'),wire=JSON.stringify(c.request);await fs.writeFile(input,wire);
  const start=performance.now();const native=JSON.parse(execFileSync('/usr/bin/nice',['-n','15',binary,input,c.actor],{encoding:'utf8',maxBuffer:64*1024*1024,env:{...process.env,PITGUN_QUALIFICATION_CATALOG_VERSION:'1.10.7'}}));const nativeWallMs=performance.now()-start;
  if(native.counterfactual_fuel_kg!==null)throw Error('Actual candidate must not override fuel');
  const t=performance.now();const wasm=JSON.parse(api.diagnose_qualified_racing_car_json(wire,bundle,c.actor));if(wasm.error)throw Error(wasm.error);
  row={case:c,native:native.diagnostic,wasm,nativeWallMs,wasmWallMs:performance.now()-t,memory:process.memoryUsage()};await fs.mkdir(path.dirname(file),{recursive:true});await fs.writeFile(file,gzipSync(JSON.stringify(row)));calls++;
 }
 if(canonical(row.case)!==canonical(c))throw Error('Changed cached case');
 const difference=firstDifference(row.native,row.wasm);
 const summary={id:c.id,exact:!difference,finished:row.native.outcome?.ok===true,timeS:row.native.outcome?.time_s,nativeWallMs:row.nativeWallMs,wasmWallMs:row.wasmWallMs,rss:row.memory.rss,resultDigest:row.native.outcome?.result_digest};summaries.push(summary);rows.push(row);await write(path.join(cache,'progress.json'),{complete:false,done:i+1,total:matrix.length,last:summary,calls});console.log(JSON.stringify(summary));
 if(difference){await write(path.join(cache,'failure.json'),{id:c.id,difference});throw Error('Native/WASM mismatch: '+JSON.stringify(difference))}
 if(!summary.finished)throw Error('Incomplete case '+c.id);
 if(c.repeat_of){const original=rows.find(r=>r.case.id===c.repeat_of);if(canonical(original.native)!==canonical(row.native))throw Error('Nonexact fresh repeat '+c.id)}
}
await write(path.join(cache,'summary.json'),{passed:true,attempts:rows.length,exactRepeatedCases:matrix.filter(c=>c.repeat_of).length,pins,summaries,nativeCallsThisInvocation:calls,publicAdmission:false});await write(path.join(cache,'progress.json'),{complete:true,done:rows.length,total:matrix.length,calls});console.log('PASS exact whole-car native/WASM matrix');

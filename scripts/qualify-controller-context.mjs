// Local candidate only: no HTTP, model, signing key, public service or game storage.
import fs from 'node:fs/promises';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {createHash} from 'node:crypto';
import {execFileSync} from 'node:child_process';
import assert from 'node:assert/strict';

const [pkgArg,probeArg,outArg,legacyBridgeArg,legacyWasmArg]=process.argv.slice(2);
if(!pkgArg||!probeArg||!outArg||![5,7].includes(process.argv.length))throw Error('Usage: node scripts/qualify-controller-context.mjs CANDIDATE_PKG NATIVE_PROBE NEW_OR_EMPTY_OUTPUT [LEGACY_BRIDGE LEGACY_WASM]');
const root=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'..');
const pkg=path.resolve(pkgArg),probe=path.resolve(probeArg),out=path.resolve(outArg);
await fs.mkdir(out,{recursive:true});
if((await fs.readdir(out)).length)throw Error('Output must be empty');
const bytes=await fs.readFile(path.join(pkg,'pitgun_racing_simulator_bg.wasm'));
const hash=value=>'sha256:'+createHash('sha256').update(value).digest('hex');
const runtimeDigest=hash(bytes),bridgeFile=path.join(pkg,'pitgun_racing_simulator.js');
const bridge=await fs.readFile(bridgeFile);
const module=await import('data:text/javascript;base64,'+bridge.toString('base64'));
await module.default({module_or_path:bytes});
assert.equal(typeof module.read_experimental_controlled_racing_context_json,'function');
const parse=raw=>{const value=JSON.parse(raw);if(value.error)throw Error(value.error);return value;};
const catalogRoot=path.join(root,'catalogs/racing/v1.10.7');
const read=async name=>JSON.parse(await fs.readFile(path.join(catalogRoot,name),'utf8'));
const manifest=await read('catalog.json'),release=await read('release.json'),simulation=await read('simulation/index.json'),presentation=await read('presentation/index.json');
const resources=await Promise.all(simulation.resources.map(async resource=>({path:resource.path,contents:await fs.readFile(path.join(catalogRoot,resource.path),'utf8')})));
const catalogBundleJson=JSON.stringify({manifest:JSON.stringify(manifest),release_identity:JSON.stringify(release),simulation_index:JSON.stringify(simulation),presentation_index:JSON.stringify(presentation),resources});
const authored=JSON.parse(await fs.readFile(path.join(root,'experiments/qualified_career_v1/native-reference-v1.json'),'utf8')).vectors[0].request;
const records=[];let legacyInput;
const executionId='019b0000-0000-7000-8000-000000000001'; // local fixture only
const save=(name,value)=>fs.writeFile(path.join(out,name),JSON.stringify(value,null,2)+'\n',{flag:'wx'});
for(const scenario of [
 {id:'events-only',interval:null,planned:false,pit:true,expected:[]},
 {id:'every-three',interval:3,planned:false,pit:true,expected:[3]},
 {id:'every-lap',interval:1,planned:false,pit:true,expected:[1,2,3,4]},
 {id:'merged-planned-review',interval:1,planned:true,pit:true,expected:[1,2,3,4]},
 {id:'no-planned-stop',interval:1,planned:false,pit:false,expected:[1,2,3,4]},
]) {
 const request=structuredClone(authored);request.input.laps=5;request.input.hz=5;request.hz=5;
 request.input.competitors=request.input.competitors.filter(c=>c.is_player);
 request.input.competitors[0].stint_strategy=scenario.pit?{stints:[{tire_id:'soft',laps:3},{tire_id:'medium',laps:2}],pit_laps:[3]}:{stints:[{tire_id:'soft',laps:5}],pit_laps:[]};
 request.input.pit_strategy={player_pit_laps:scenario.pit?[3]:[]};
 const prepared=parse(module.prepare_qualified_career_request_json(JSON.stringify(request),catalogBundleJson));
 const config={execution_id:'local-context-qualification',runtime_digest:runtimeDigest,physics:'pitgun.local-qualified-career/v1',decision_laps:[],allowed_tire_ids:['hard','medium','soft'],
  service_windows:{schema_version:'pitgun.racing-service-window/v1',closing_margin_us:5000000},
  strategy_observation:{schema_version:'pitgun.racing-strategy-observation/v1'},
  controller_context:{schema_version:'pitgun.racing-controller-context-policy/v1',history_laps:3},
  consultation:{schema_version:'pitgun.racing-consultation-policy/v1',cadence:scenario.interval===null?{kind:'events_only'}:{kind:'every_laps',interval:scenario.interval}},
  ...(scenario.planned?{planned_stop_reviews:{schema_version:'pitgun.racing-planned-stop-review/v1'}}:{})};
 const input={requestJson:JSON.stringify(prepared),catalogBundleJson,timelineJson:JSON.stringify({schema_version:'pitgun.racing-driver-instruction-timeline/v1',events:[]}),configJson:JSON.stringify(config)};
 if(scenario.id==='events-only')legacyInput=input;
 const inputFile=path.join(out,scenario.id+'-input.json');await save(scenario.id+'-input.json',input);
 const native=JSON.parse(execFileSync(probe,[inputFile],{encoding:'utf8',timeout:120000,maxBuffer:8*1024*1024}));
 await save(scenario.id+'-native.json',native);
 assert.equal(native.native_replay_matches,true);
 const start=parse(module.start_experimental_controlled_racing_session_json(input.requestJson,input.catalogBundleJson,input.timelineJson,input.configJson));
 const contexts=[],boundaries=[],observations=[],consultationObservations=[],consultationEnvelopes=[];let completion;
 const current=()=>parse(module.read_experimental_controlled_racing_context_json(start.handle));
 const shared=()=>parse(module.read_experimental_controlled_racing_observation_json(start.handle,executionId));
 assert.equal(current().context,null);
 assert.equal(shared().observation,null);
 try {
  for(let pulls=0;pulls<10000;pulls++) {
   const step=parse(module.pull_experimental_controlled_racing_replay_json(start.handle));
   const read=current();assert.deepEqual(current(),read);
   if(read.context&&contexts.at(-1)?.measurement.lap!==read.context.measurement.lap){
    contexts.push(read.context);const value=shared();assert.deepEqual(shared(),value);
    assert.deepEqual(value.observation.payload,read.context);observations.push(value.observation);
   }
   if(read.context) {
    assert.ok(read.context.recent_laps.length<=3);
    assert.ok(read.context.recent_laps.every(row=>row.end_at_us<=read.context.observed_at_us&&row.lap<=read.context.measurement.lap));
    assert.ok(Buffer.byteLength(JSON.stringify(read.context))<8192);
   }
   if(step.kind==='decision') {
    const o=step.observation;boundaries.push(o);
    const projected=parse(module.read_experimental_controlled_racing_consultation_json(start.handle,executionId));
    assert.deepEqual(projected.observation.metadata.source_records,[step.observation_digest]);
    consultationObservations.push(projected.observation);
    consultationEnvelopes.push(projected);
    assert.deepEqual(parse(module.pull_experimental_controlled_racing_replay_json(start.handle)),step);
    assert.deepEqual(current(),read);
    assert.equal(o.context.measurement.lap,o.completed_laps);
    assert.equal(o.context.observed_at_us,o.window.opened_at_us);
    const proposal={version:o.version,run_digest:o.run_digest,decision_sequence:o.decision_sequence,completed_laps:o.completed_laps,observation_digest:step.observation_digest,
     idempotency_key:'context-'+o.decision_sequence,source:{kind:'reference_controller'},action:{kind:'keep_plan'},decision_at_us:o.window.opened_at_us};
    parse(module.propose_experimental_controlled_racing_session_json(start.handle,JSON.stringify(proposal)));
   }else if(step.complete) {completion=parse(module.complete_experimental_controlled_racing_replay_json(start.handle));break;}
  }
 }finally{if(!completion)parse(module.release_experimental_controlled_racing_session_json(start.handle));}
 assert.ok(completion,'Candidate run must complete');
 await save(scenario.id+'-compact-evidence.json',completion.native_evidence??null);
 assert.deepEqual(contexts.map(c=>c.measurement.lap),[1,2,3,4,5]);
 assert.deepEqual(boundaries.map(o=>o.completed_laps),scenario.expected);
 // Portable qualified physics must retain these exact native context values,
 // histories and full observation bindings, not merely rounded display labels.
 assert.deepEqual(contexts,native.contexts);
 assert.deepEqual(boundaries,native.boundaries);
 assert.deepEqual(observations,native.observations);
 assert.deepEqual(consultationObservations,native.consultation_observations);
 assert.ok(completion.native_evidence?.output?.standings?.length===10,'Compact replay must return actual governed evidence');
 assert.ok(completion.native_evidence.telemetry_summary,'Compact replay must retain its telemetry summary');
 assert.deepEqual(completion.native_evidence,native.native_evidence,'Governed native/WASM evidence must match, not absent presentation fields');
 assert.match(native.native_full_result_digest,/^sha256:[0-9a-f]{64}$/);
 if(scenario.pit) {
  const after=contexts[2].measurement;
  assert.equal(after.completed_lap_tire_id,'soft');assert.equal(after.state_tire_id,'medium');
  assert.equal(after.state_phase,'after_lap_and_service');assert.equal(after.tire_wear_fraction,0);
 }
 if(scenario.planned)assert.deepEqual(boundaries[0].context.review_reasons,['scheduled_cadence','planned_stop_review']);
 const report={id:scenario.id,contexts,observations,consultationEnvelopes,consultedAfterLaps:boundaries.map(o=>o.completed_laps),
  contextValuesExactNativeWasm:true,observationBindingsExactNativeWasm:true,sharedEnvelopeExactNativeWasm:true,nativeReplayMatches:true,
  nativeFullResultDigest:native.native_full_result_digest,projectedEvidence:completion.native_evidence,
  projectedEvidenceDigest:hash(JSON.stringify(completion.native_evidence)),governedEvidenceExactNativeWasm:true,
  maxContextBytes:Math.max(...contexts.map(c=>Buffer.byteLength(JSON.stringify(c))))};
 records.push(report);await save(scenario.id+'-wasm.json',report);
 console.log('PASS context/cadence',scenario.id,report.consultedAfterLaps);
}
assert.equal(new Set(records.filter(r=>r.id!=='no-planned-stop').map(r=>r.nativeFullResultDigest)).size,1,'Cadence must not change native Keep physics');
assert.equal(new Set(records.filter(r=>r.id!=='no-planned-stop').map(r=>r.projectedEvidenceDigest)).size,1,'Cadence must not change WASM Keep evidence');
let retainedRuntime;
if(legacyBridgeArg&&legacyWasmArg) {
 const oldBytes=await fs.readFile(path.resolve(legacyWasmArg));
 const oldBridge=await fs.readFile(path.resolve(legacyBridgeArg));
 const old=await import('data:text/javascript;base64,'+oldBridge.toString('base64'));
 await old.default({module_or_path:oldBytes});
 const cfg=JSON.parse(legacyInput.configJson);delete cfg.controller_context;delete cfg.consultation;
 cfg.runtime_digest=hash(oldBytes);
 const start=parse(old.start_experimental_controlled_racing_session_json(legacyInput.requestJson,catalogBundleJson,legacyInput.timelineJson,JSON.stringify(cfg)));
 let completion;
 try {
  for(let pulls=0;pulls<10000;pulls++) {
   const step=parse(old.pull_experimental_controlled_racing_replay_json(start.handle));
   assert.notEqual(step.kind,'decision','No old consultation was configured');
   if(step.complete){completion=parse(old.complete_experimental_controlled_racing_replay_json(start.handle));break;}
  }
 }finally{if(!completion)parse(old.release_experimental_controlled_racing_session_json(start.handle));}
 assert.ok(completion);
 assert.ok(completion.native_evidence?.output?.standings?.length===10,'Frozen compact replay must return actual evidence');
 assert.deepEqual(completion.native_evidence,records[0].projectedEvidence,'New observation/cadence implementation must preserve frozen governed Keep evidence');
 retainedRuntime={runtimeDigest:hash(oldBytes),bindingsDigest:hash(oldBridge),projectedEvidenceDigest:hash(JSON.stringify(completion.native_evidence)),candidateKeepEvidenceIdentical:true};
}
const report={schema:'pitgun.controller-context-qualification/v1',passed:true,scope:'Local candidate, five laps/fixed nine rivals, no model/service permission/publication or new physics calibration',runtimeDigest,bindingsDigest:hash(bridge),nativeProbeDigest:hash(await fs.readFile(probe)),
 catalogVersion:'1.10.7',governedEvidenceExactNativeWasm:records.every(r=>r.governedEvidenceExactNativeWasm),records,
 retainedRuntime,providerCalls:0,remoteServiceCalls:0};
await save('report.json',report);console.log('PASS candidate context qualification:',path.join(out,'report.json'));

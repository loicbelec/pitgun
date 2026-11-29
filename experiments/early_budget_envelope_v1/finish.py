#!/usr/bin/env python3
"""Finish an already complete frozen campaign, publish evidence, clean build caches.

No cleanup is attempted on a partial or failed orchestration. A REFINE physical
finding is a completed audit, not an infrastructure failure or runtime admission.
"""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[1]
spec=importlib.util.spec_from_file_location('envelope',HERE/'run.py')
r=importlib.util.module_from_spec(spec);spec.loader.exec_module(r)


def allocated(path):
    return int(subprocess.check_output(['du','-sk',str(path)],text=True).split()[0])*1024


def free(path):
    s=os.statvfs(path);return s.f_bavail*s.f_frsize


def native_snapshot(cache,output):
    files=[]
    for era in [1,2]:
        f=cache/f'era{era}'
        files.extend(p for p in (f/'native').glob('*.json'))
        files.extend(p for p in (f/'journal').iterdir() if p.is_file())
        files.append(f/'results.json.gz')
    files.append(output)
    return {str(p):(r.legacy.sha(p),p.stat().st_mtime_ns) for p in files}


def cleanup(plan, report, frozen_binary):
    root=ROOT.parents[1]
    allowed={root/'framework/target/debug',root/'work/racing-control-boundary/target'}
    wanted={Path(p) for p in plan['paths']}
    if not wanted<=allowed:raise ValueError('cleanup outside reviewed build-cache allowlist')
    if not all(p.is_dir() and not p.is_symlink() and p.resolve()==p for p in wanted):raise ValueError('missing/redirected cleanup target')
    for p in wanted:
        tag=p.parent/'CACHEDIR.TAG' if p.name=='debug' else p/'CACHEDIR.TAG'
        if not tag.is_file() or 'Signature: 8a477f597d28d172789f06886806bc55' not in tag.read_text():
            raise ValueError('not a Cargo cache directory')
    # Preserve every live executable/build, plus all frozen study executables.
    lines=subprocess.check_output(['ps','-axo','pid=,command='],text=True).splitlines()
    other=[line for line in lines if int(line.split(None,1)[0]) not in [os.getpid(),os.getppid()]]
    for line in other:
        command=line.split(None,1)[1] if len(line.split(None,1))>1 else ''
        if any(str(p)+'/' in command for p in wanted):raise RuntimeError('cleanup target referenced by active process: '+line)
        first=Path(command.split()[0]).name if command.split() else ''
        if first in ['cargo','rustc','rustdoc']:raise RuntimeError('active compiler: defer cleanup')
    before_free=free(root); before={str(p):allocated(p) for p in sorted(wanted)}
    frozen_sha=r.legacy.sha(frozen_binary)
    state={'schema':'pitgun.build-cache-cleanup/v1','status':'prepared','free_before_bytes':before_free,
           'allocated_before_bytes':before,'preserved':'Frozen executables, sources, results, catalogs, local service targets, personal data and Docker untouched.'}
    r.legacy.write(report,state)
    for p in sorted(wanted):
        if p.resolve()!=p or p not in allowed:raise ValueError('cleanup path changed')
        shutil.rmtree(p)
    os.sync()
    after_free=free(root)
    if r.legacy.sha(frozen_binary)!=frozen_sha:raise ValueError('frozen executable changed')
    state.update(status='completed',free_after_bytes=after_free,observed_free_delta_bytes=after_free-before_free,
                 removed_allocated_bytes=sum(before.values()),frozen_executable_sha256=frozen_sha)
    r.legacy.write(report,state)
    return state


def main():
    p=argparse.ArgumentParser()
    for name in ['binary','cache','output','cleanup-plan']:p.add_argument('--'+name,type=Path,required=True)
    p.add_argument('--publish',action='store_true');args=p.parse_args()
    progress=r.legacy.load(args.cache/'progress.json')
    if not progress.get('complete'):raise ValueError('campaign is not complete; no cleanup')
    plan=r.legacy.load(HERE/'plan-v1.json')
    archives={era:r.legacy.load(args.cache/f'era{era}/results.json.gz') for era in [1,2]}
    result=r.review(archives,plan)
    if result!=r.legacy.load(args.output) or result['attempts']!=564:raise ValueError('final review mismatch')
    # Re-run the real entry point; forbid all child computation and check files.
    before=native_snapshot(args.cache,args.output)
    original_argv=sys.argv;original_throttle=r.throttle.limited_run
    r.throttle.limited_run=lambda *a,**k: (_ for _ in ()).throw(AssertionError('native call on completed resume'))
    try:
        sys.argv=['run.py','--binary',str(args.binary),'--cache',str(args.cache),'--output',str(args.output)]
        r.main()
    finally:
        sys.argv=original_argv;r.throttle.limited_run=original_throttle
    if native_snapshot(args.cache,args.output)!=before:raise ValueError('completed-cache bytes/mtime changed')
    resume={'schema':'pitgun.early-envelope-resume/v1','nativeCalls':0,'checkedFiles':len(before),'identicalBytesAndMtimes':True}
    results=HERE/'results';results.mkdir(exist_ok=True)
    for era in [1,2]:
        shutil.copyfile(args.cache/f'era{era}/results.json.gz',results/f'era{era}-v1.json.gz')
        shutil.copyfile(args.cache/f'era{era}/resolutions.json.gz',results/f'resolutions-era{era}-v1.json.gz')
    r.legacy.write(results/'review-v1.json',result);r.legacy.write(results/'resume-v1.json',resume)
    decision={'schema':'pitgun.early-budget-envelope-decision/v1','status':result['status'],'source_commit':archives[1]['provenance']['source_commit'],
              'attempts':result['attempts'],'completed_gp':result['completed_gp'],'accepted_laps':result['accepted_laps'],
              'runtime_admitted':False,'artifacts':{f.name:r.legacy.sha(f) for f in sorted(results.iterdir()) if f.is_file()}}
    r.legacy.write(HERE/'decision-v1.json',decision)
    lines=['# Early I/II budget-envelope audit V1','',f"Frozen source `{decision['source_commit']}`. **{result['status']}**.",
           f"{result['attempts']} native attempts, {result['completed_gp']} complete GP, {result['accepted_laps']} accepted laps.",
           f"Historical bridges: {result['exact_historical_bridges']}; independent repeats: {result['exact_repeats']}.",
           f"Measured native CPU: {100*result['cpu']['observed_core_fraction']:.2f}% of one core averaged over throttled child wall time.",
           '','## Competitive results','','| Era / circuit / budget | Best two rivals | Concentrated player | Best sampled player |', '|---|---|---:|---:|']
    for g in result['groups']:
        ranks=[x['position'] for x in g['players'] if x['position'] is not None]
        conc=next(x['position'] for x in g['players'] if x['recipe']=='concentrated')
        lines.append(f"| {g['group']} | {', '.join(g['rival_order'][:2])} | {conc} | {min(ranks) if ranks else 'unclassified'} |")
    lines+=['','## Findings and boundary','',f"Retained acceptance failures: {len(result['failures'])}; numerical/accounting failures: {len(result['numerical_failures'])}.",
            'Full details, temperature/fuel extrema, case IDs, rank/gap and measured CPU are in `results/review-v1.json`.',
            'Any REFINE outcome remains a failure of the declared cohort; no threshold or property is retuned retrospectively.',
            'All integer caps have structural checks and native representative resolution; complete GP coverage is four selected caps per era, not every setup.',
            'These are field-table preparations with common floors, not every actual co-owned HQ configuration. Five player recipes do not prove optimality.',
            'Pending shared tire/cooling, local game/native-WASM/Authority/Verifier/catalog admission remains open. No deployment or save change.',
            '','## Build-cache cleanup','']
    try:
        clean=cleanup(r.legacy.load(args.cleanup_plan),args.cache/'cleanup-result.json',args.binary)
        lines.append(f"Removed {clean['removed_allocated_bytes']/1e9:.2f} GB of measured allocated build-cache data; observed filesystem free-space increase {clean['observed_free_delta_bytes']/1e9:.2f} GB.")
    except Exception as exc:
        clean={'status':'deferred','reason':str(exc)};r.legacy.write(args.cache/'cleanup-result.json',clean)
        lines.append('Cleanup deferred by an active-process/path safety check; see private operational report.')
    lines.append('Frozen native executables, calibration evidence, source, local services and Docker volumes are preserved.')
    (HERE/'RESULTS_V1.md').write_text('\n'.join(lines)+'\n')
    state={'status':'completed','reviewStatus':result['status'],'runningCampaigns':False,'attemptedGP':result['attempts'],
           'completedGP':result['completed_gp'],'acceptedLaps':result['accepted_laps'],'runtimeAdmitted':False,
           'cleanup':clean,'report':str(HERE/'RESULTS_V1.md')}
    state['publication']='pending' if args.publish else 'not-requested'
    r.legacy.write(args.cache/'FINISHED.json',state)
    if args.publish:
        status=subprocess.check_output(['git','status','--porcelain'],cwd=ROOT,text=True).splitlines()
        outside=[line for line in status if not line[3:].startswith('experiments/early_budget_envelope_v1/')]
        if outside:raise ValueError('unrelated worktree edits; retain reports without automatic commit: '+str(outside))
        subprocess.run(['git','add','experiments/early_budget_envelope_v1'],cwd=ROOT,check=True)
        subprocess.run(['git','commit','-m','analysis(racing): retain low-load early budget-envelope audit and cleanup results'],cwd=ROOT,check=True)
        state['reportCommit']=subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip()
        subprocess.run(['git','push','origin','analysis/era3-joint-preparation-v1'],cwd=ROOT,check=True)
        url='https://github.com/loicbelec/pitgun/blob/analysis/era3-joint-preparation-v1/experiments/early_budget_envelope_v1/RESULTS_V1.md'
        note=f"## Overnight low-load budget audit — {result['status']}\n\n564 native attempts; {result['completed_gp']} complete GP. "
        note+=f"Native average CPU {100*result['cpu']['observed_core_fraction']:.2f}% of one core. "
        note+=f"Exact historical bridges {result['exact_historical_bridges']} and independent repeats {result['exact_repeats']}; completed-cache resume adds zero native calls. "
        note+=f"Acceptance findings are retained, not retuned into a pass. [Full report and remaining boundaries]({url}). "
        note+='Current game, public catalog and deployments unchanged. Keep open.\n\n---\n\n## Earlier milestone\n\n'
        for n in [420,445,496]:
            old=json.loads(subprocess.check_output(['gh','issue','view',str(n),'--repo','loicbelec/pitgun','--json','body'],text=True))['body']
            f=args.cache/f'github-issue-{n}.md';f.write_text(note+old)
            subprocess.run(['gh','issue','edit',str(n),'--repo','loicbelec/pitgun','--body-file',str(f)],check=True)
        old=json.loads(subprocess.check_output(['gh','pr','view','497','--repo','loicbelec/pitgun','--json','body'],text=True))['body']
        f=args.cache/'github-pr-497.md';f.write_text(note+old)
        subprocess.run(['gh','pr','edit','497','--repo','loicbelec/pitgun','--body-file',str(f)],check=True)
    state['publication']='completed' if args.publish else 'not-requested'
    r.legacy.write(args.cache/'FINISHED.json',state)
    print(json.dumps(state),flush=True)


if __name__=='__main__':main()

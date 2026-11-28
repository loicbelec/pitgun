#!/usr/bin/env python3
"""Single preregistered follow-up after the retained V1 REFINE result."""
import argparse
import fcntl
import hashlib
import importlib.util
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
spec = importlib.util.spec_from_file_location('frozen_transient_v1', ROOT / 'experiments/era3_thermal_transient_v1/screen.py')
screen = importlib.util.module_from_spec(spec)
spec.loader.exec_module(screen)
legacy = screen.legacy


def main():
    p = argparse.ArgumentParser()
    for k in ['binary', 'cache', 'output']:
        p.add_argument('--' + k, type=Path, required=True)
    args = p.parse_args();path = HERE / 'plan-v1.json';plan = legacy.load(path)
    if legacy.load(ROOT / plan['parent_decision'])['status'] != 'REFINE':
        raise ValueError('follow-up requires retained V1 REFINE')
    plan['retained_files'] = dict(plan['retained_files'])
    for f in list(HERE.glob('*.py')) + [path]:
        plan['retained_files'][str(f.relative_to(ROOT))] = legacy.sha(f)
    matrix, labels = screen.design(plan);args.cache.parent.mkdir(parents=True, exist_ok=True)
    with (args.cache.parent / 'native-worker.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        worker = screen.Router(args.binary, args.cache / 'native', plan)
        if worker.identity['binary_sha256'] != plan['native_binary_sha256']:
            raise ValueError('wrong frozen executable')
        digest = hashlib.sha256(legacy.encoded(matrix)).hexdigest()
        if args.output.exists():
            old = legacy.load(args.output)
            if old['source_matrix_sha256'] != digest or old['provenance']['identity'] != worker.identity:
                raise ValueError('cannot overwrite a different archive')
        pre = screen.preflight(worker, plan, matrix, labels)
        # The V1 helper's metadata constant describes its54-case matrix. All
        # actual resolution/receipt checks are reused; record this18-case matrix.
        pre['resolved_unique'] = sum(not m['fresh'] for m in matrix)
        legacy.write(args.cache / 'preflight.json', pre)
        journal = legacy.EraJournal(args.cache / 'journal', worker.cache, worker.identity, matrix)
        progress = legacy.advance_batch(worker, journal, matrix, args.cache / 'progress.json', 11, 1800.)
        worker.verify()
        if not progress['complete']:
            print({k: v for k, v in progress.items() if k != 'timings'}, flush=True);return
        if not args.output.exists():
            journal.export(args.output, {'schema': 'pitgun.era3-thermal-transient-followup/v2', 'plan': legacy.load(path),
                'provenance': worker.pin, 'preflight': pre, 'source_matrix_sha256': digest})
        elif legacy.load(args.output)['journal_sha256'] != legacy.sha(journal.path):
            raise ValueError('archive journal differs')
        result = screen.review(legacy.load(args.output))
        result['schema'] = 'pitgun.era3-thermal-transient-followup-review/v2'
        dest = args.output.parent / 'transient-review-v2.json'
        if not dest.exists() or legacy.load(dest) != result:
            legacy.write(dest, result)
        print({k: result[k] for k in ['status', 'numerical_pass', 'new_native_gp', 'eligible', 'selected']}, flush=True)


if __name__ == '__main__': main()

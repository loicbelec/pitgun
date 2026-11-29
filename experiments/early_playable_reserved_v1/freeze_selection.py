#!/usr/bin/env python3
"""Freeze the selection only after independently reconstructing development review."""
import argparse
import importlib.util
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location('early_reserve', HERE/'run.py')
r = importlib.util.module_from_spec(spec)
spec.loader.exec_module(r)


def freeze(archive_path, review_path, output_path, joint_archive_path=None, joint_review_path=None):
    selected = r.validated_selection(archive_path, review_path, joint_archive_path, joint_review_path)
    if output_path.exists():
        if r.legacy.load(output_path) != selected:
            raise ValueError('selection already frozen; never overwrite after opening reserve')
    else:
        r.legacy.write(output_path, selected)
    return selected


def main():
    p = argparse.ArgumentParser()
    for name in ['archive', 'review', 'output']:
        p.add_argument('--'+name, type=Path, required=True)
    for name in ['joint-archive', 'joint-review']:
        p.add_argument('--'+name, type=Path)
    args = p.parse_args()
    selected = freeze(args.archive, args.review, args.output, args.joint_archive, args.joint_review)
    print('Frozen three contexts; reserved seed remains unopened:', selected['reserved_seed'])


if __name__ == '__main__':
    main()

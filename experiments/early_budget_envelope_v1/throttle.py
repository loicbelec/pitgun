"""Single-child POSIX duty limiter; transport scheduling never enters physics."""
import os
import resource
import signal
import subprocess
import tempfile
import time


def limited_run(argv, *, active_s=.05, idle_s=.20, timeout_s=7200.):
    """Run one nice(15) child, with 50 ms runnable / 200 ms stopped by default.

    Stdout/stderr use files so a stopped parent cannot deadlock on a full pipe.
    All exceptional exits terminate and reap the child, including while stopped.
    CPU time is measured from reaped children; this caller starts no others.
    """
    if not (0 < active_s <= .1 and idle_s >= 4 * active_s and timeout_s > 0):
        raise ValueError('require at most 20% requested single-core duty')
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    started = time.monotonic()
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        observed_nice = None
        child = subprocess.Popen(['/usr/bin/nice', '-n', '15', *map(str, argv)],
                                 stdout=out, stderr=err, start_new_session=True)
        try:
            def signal_group(sig):
                try:
                    os.killpg(child.pid, sig)
                except (ProcessLookupError, PermissionError):
                    # macOS can report a vanished process group as EPERM while
                    # the short-lived child is exiting. Confirm/reap its exit.
                    child.wait(timeout=.2)
            signal_group(signal.SIGSTOP)
            while child.poll() is None:
                if time.monotonic() - started > timeout_s:
                    raise TimeoutError('limited child wall timeout')
                signal_group(signal.SIGCONT)
                time.sleep(active_s)
                if child.poll() is None:
                    try:
                        observed_nice = os.getpriority(os.PRIO_PROCESS, child.pid)
                    except ProcessLookupError:
                        child.wait(timeout=.2)
                    if child.poll() is None:
                        signal_group(signal.SIGSTOP)
                time.sleep(idle_s)
            child.wait()
        finally:
            if child.poll() is None:
                try:
                    os.killpg(child.pid, signal.SIGKILL)
                except (ProcessLookupError, PermissionError):
                    if child.poll() is None:
                        try:
                            child.kill()
                        except ProcessLookupError:
                            pass
                child.wait()
        wall = time.monotonic() - started
        after = resource.getrusage(resource.RUSAGE_CHILDREN)
        cpu = (after.ru_utime + after.ru_stime) - (before.ru_utime + before.ru_stime)
        out.seek(0); err.seek(0)
        return {'returncode': child.returncode, 'stdout': out.read().decode(),
                'stderr': err.read().decode(), 'wall_s': wall, 'child_cpu_s': cpu,
                'observed_core_fraction': cpu / wall, 'requested_core_fraction': .2,
                'nice': 15, 'observed_nice': observed_nice, 'active_s': active_s, 'idle_s': idle_s}

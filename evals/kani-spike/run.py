#!/usr/bin/env python3
"""Run each harness and check that the answer is the one a trustworthy adapter needs."""

import json
import os
from pathlib import Path
import resource
import signal
import subprocess
import sys
import time

EXPECTED = {
    "equal_clamp": "bounded",
    "clamp_without_its_assumption": "counterexample",
    "overflowing_midpoint": "counterexample",
    "equal_digit_sum": "bounded",
    "digit_sum_with_too_small_a_bound": "unknown",
    "hard_mul_mod": "unknown",
}
LIMIT = int(os.environ.get("SPIKE_TIMEOUT", "300"))


def verdict(code, text):
    if "Failed Checks: unwinding assertion" in text:
        return "unknown"
    if code == 0 and "VERIFICATION:- SUCCESSFUL" in text and "0 successfully verified" not in text:
        return "bounded"
    if "VERIFICATION:- FAILED" in text and "Failed Checks: assertion failed" in text:
        return "counterexample"
    return "unknown"


def run(name):
    started = time.monotonic()
    child = subprocess.Popen(["cargo", "kani", "--harness", f"checks::{name}", "--exact"],
                             stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                             start_new_session=True, cwd=Path(__file__).parent)
    try:
        text, _ = child.communicate(timeout=LIMIT)
        answer, stopped = verdict(child.returncode, text), False
    except subprocess.TimeoutExpired:
        os.killpg(child.pid, signal.SIGKILL)
        text, _ = child.communicate()
        answer, stopped = "unknown", True
    print(text[-4000:])
    return {"harness": name, "answer": answer, "expected": EXPECTED[name], "timed_out": stopped,
            "exit": child.returncode, "seconds": round(time.monotonic() - started, 1),
            "peak_mb_so_far": resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss // 1024}


rows = [run(name) for name in EXPECTED]
print(json.dumps(rows, indent=1))
lines = ["| Harness | Answer | Expected | Seconds | Peak MB so far |", "| --- | --- | --- | --- | --- |"]
lines += ["| {harness} | {answer} | {expected} | {seconds} | {peak_mb_so_far} |".format(**r) for r in rows]
if path := os.environ.get("GITHUB_STEP_SUMMARY"):
    with open(path, "a", encoding="utf-8") as out:
        out.write("\n".join(lines) + "\n")
sys.exit(any(r["answer"] != r["expected"] for r in rows))

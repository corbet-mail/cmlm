#!/usr/bin/env python3
"""Self-test of tools/cmlm-metrics-apply against a stub of Stalwart's JMAP answers. Run: python3 -I tests/metrics-apply.test.py
Proves: equal settings and a 200 endpoint change nothing; equal settings and a failing endpoint reload; different settings are set, reloaded and the endpoint is probed; the password never appears in the output."""
import importlib.machinery
import importlib.util
import io
import os
import sys
from contextlib import redirect_stdout

sys.dont_write_bytecode = True
here = os.path.dirname(os.path.abspath(__file__))
fails = 0


def load(tool):
    path = os.path.join(here, "..", "tools", tool)
    spec = importlib.util.spec_from_loader(tool, importlib.machinery.SourceFileLoader(tool, path))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


def check(what, ok, detail=""):
    global fails
    print(("ok    " if ok else "FAIL  ") + what)
    if not ok:
        fails += 1
        print("      " + str(detail))


def run(m):
    buf = io.StringIO()
    with redirect_stdout(buf):
        try:
            m.main()
        except SystemExit as e:
            return buf.getvalue(), e.code
    return buf.getvalue(), None


def done():
    if fails:
        print(f"{fails} self-test(s) failed", file=sys.stderr)
        sys.exit(1)
    print("all self-tests passed")

os.environ["STALWART_URL"] = "https://stalwart.example.invalid:8443/"
os.environ["STALWART_RECOVERY_ADMIN"] = "x:y"
os.environ["METRICS_PASSWORD"] = "pw-secret-value"
m = load("cmlm-metrics-apply")
check("URL", m.URL == "https://stalwart.example.invalid:8443/jmap/", m.URL)
SAME = {"prometheus": {"@type": "Enabled", "authUsername": "metrics"}, "metricsPolicy": "include", "metrics": {k: True for k in m.INCLUDE}}


def stub(cur, codes):
    log = []
    codes = list(codes)

    def call(admin, method, args):
        log.append(method if method != "x:Action/set" else "reload")
        if method == "x:Metrics/get":
            return {"list": [cur]}
        if method == "x:Metrics/set":
            return {"updated": {"singleton": {}}}
        if method == "x:Action/set":
            return {"created": {"r": {}}}
        raise AssertionError(method)
    m.call = call
    m.endpoint_status = lambda pw: codes.pop(0)
    return log


log = stub(SAME, [200]); out, code = run(m)
check("same and answering: unchanged", "metrics: unchanged" in out and log == ["x:Metrics/get"], (out, log))
log = stub(SAME, [404, 200]); out, code = run(m)
check("same but 404: reloaded", "metrics: reloaded" in out and "reload" in log, (out, log))
log = stub({}, [200]); out, code = run(m)
check("different: updated and reloaded", "metrics: updated" in out and "x:Metrics/set" in log and "reload" in log, (out, log))
check("the password is not printed", "pw-secret-value" not in out, out)
done()

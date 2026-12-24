#!/usr/bin/env python3
"""Compares tools/cmlm-metrics-apply with the Rust program of the same name against a local fake server: requests,
output, exit code. Needs python3, openssl and `cargo build`. Run from the repository: python3 equivalence/run.py"""

import copy
import os
import re
import sys

sys.dont_write_bytecode = True
here = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, here)
from fake import Compare, Fake, basic, certificate  # noqa: E402

compare = Compare(os.path.dirname(here))
tmp = compare.tmp
NAME = "cmlm-metrics-apply"
ADMIN = "admin:pa:ss word"
PASSWORD = "metrics-pw-0123"
source = open(os.path.join(compare.repo, "tools", NAME)).read()
INCLUDE = sorted(re.findall(r'"([^"]+)"', source[source.index("INCLUDE = sorted(["):source.index("])", source.index("INCLUDE = sorted(["))]))
SAME = {"prometheus": {"@type": "Enabled", "authUsername": "metrics", "authSecret": {"@type": "Value", "secret": "****"}}, "metricsPolicy": "include", "metrics": {m: True for m in INCLUDE}}
ca = certificate(tmp, "ca")
leaf = certificate(tmp, "leaf", ca=ca)


def server(current, statuses, refuse=(), error=(), strip=(), empty=False):
    state = {"current": copy.deepcopy(current), "statuses": list(statuses)}

    def answer(method, args):
        if method in error:
            return "error", {"type": "forbidden", "description": "not allowed here"}
        if method in strip:
            return method, {}
        if method == "x:Metrics/get":
            return method, {"list": [] if empty else [state["current"]], "state": "1"}
        if method == "x:Metrics/set":
            if "set" in refuse:
                return method, {"notUpdated": {"singleton": {"type": "invalidProperties", "description": "bad value", "properties": ["metrics"]}}}
            state["current"] = args["update"]["singleton"]
            return method, {"updated": {"singleton": None}}
        if method == "x:Action/set":
            if "reload" in refuse:
                return method, {"notCreated": {"r": {"type": "serverFail"}}}
            return method, {"created": {"r": {"id": "x"}}}
        raise AssertionError(method)

    def status(authorization):
        if authorization != basic("metrics:" + PASSWORD):
            return 401
        return state["statuses"].pop(0) if len(state["statuses"]) > 1 else state["statuses"][0]

    return answer, status


def case(name, current=SAME, statuses=(200,), expect_code=0, expect=None, env=None, drop=(), runs=1, tls=None, fault=None, errors="same", **kw):
    results = {}
    for which, command in compare.programs(NAME).items():
        answer, status = server(current, statuses, **kw)
        fake = Fake(answer, get=status, fault=fault, tls=tls)
        e = {"STALWART_URL": fake.url + "/", "STALWART_CA": ca[0], "STALWART_RECOVERY_ADMIN": ADMIN, "METRICS_PASSWORD": PASSWORD}
        e.update(env or {})
        for k in drop:
            del e[k]
        out = []
        for _ in range(runs):
            fake.posts = 0
            out.append(compare.run(command, e))
        fake.stop()
        results[which] = (out, fake.log)
    (py, py_log), (rs, rs_log) = results["python"], results["rust"]
    problems = []
    for i, ((pc, po, pe), (rc, ro, re_)) in enumerate(zip(py, rs)):
        if pc != rc:
            problems.append(f"run {i}: exit {pc} python, {rc} rust: {pe[-300:]!r} {re_!r}")
        if po != ro:
            problems.append(f"run {i}: stdout {po!r} python, {ro!r} rust")
        # error lines are compared by their beginning: the values after it are JSON in the Rust program
        if errors == "same" and pe.split(": ")[:2] != re_.split(": ")[:2]:
            problems.append(f"run {i}: stderr {pe!r} python, {re_!r} rust")
        if errors == "any" and bool(pe) != bool(re_):
            problems.append(f"run {i}: stderr {pe[-200:]!r} python, {re_!r} rust")
        if any(s in ro + re_ for s in ("pa:ss", "Basic ", PASSWORD)):
            problems.append("a secret is printed")
    if py_log != rs_log:
        problems.append(f"requests differ:\n      py {py_log}\n      rs {rs_log}")
    if py[-1][0] != expect_code:
        problems.append(f"expected exit {expect_code}, python gave {py[-1][0]}: {py[-1][2][-300:]!r}")
    if expect is not None and expect not in py[-1][1] + py[-1][2]:
        problems.append(f"expected {expect!r} in {py[-1][1]!r} {py[-1][2][-300:]!r}")
    compare.report(name, problems)


case("declared and answering: unchanged", expect="metrics: unchanged (%d types)" % len(INCLUDE))
case("declared, endpoint 404: reloaded", statuses=(404, 200), expect="metrics: reloaded")
case("declared, endpoint stays 404", statuses=(404,), expect_code=1, expect="metrics: the endpoint answers 404 after ReloadSettings")
case("declared, endpoint 500 then 200", statuses=(500, 200), expect="metrics: reloaded")
case("endpoint answers 204: not live", statuses=(204,), expect_code=1, expect="answers 204")
for what, current in [("empty object", {}), ("disabled", dict(SAME, prometheus={"@type": "Disabled"})), ("other user", dict(SAME, prometheus={"@type": "Enabled", "authUsername": "x"})),
                      ("exclude policy", dict(SAME, metricsPolicy="exclude")), ("one type missing", dict(SAME, metrics={m: True for m in INCLUDE[1:]})),
                      ("one type more", dict(SAME, metrics={**SAME["metrics"], "zz.more": True})), ("one type off", dict(SAME, metrics={**SAME["metrics"], INCLUDE[0]: False})),
                      ("prometheus null", dict(SAME, prometheus=None, metrics=None))]:
    case(f"{what}: updated", current=current, expect="metrics: updated (%d types)" % len(INCLUDE))
case("an extra type that is off: still declared", current=dict(SAME, metrics={**SAME["metrics"], "zz.more": False}), expect="metrics: unchanged")
case("second run after an update: unchanged", current={}, runs=2, expect="metrics: unchanged")
case("no singleton", empty=True, expect_code=1, expect="metrics: the singleton x:Metrics does not exist")
case("update refused", current={}, refuse=("set",), expect_code=1, expect="metrics: not updated: invalidProperties bad value ['metrics']")
case("reload refused after the update", current={}, refuse=("reload",), expect_code=1, expect="metrics: ReloadSettings refused: serverFail ")
case("reload refused, unchanged settings", statuses=(404,), refuse=("reload",), expect_code=1, expect="ReloadSettings refused")
case("endpoint still wrong after the update", current={}, statuses=(404,), expect_code=1, expect="answers 404 after the update and ReloadSettings")
for method in ("x:Metrics/get", "x:Metrics/set", "x:Action/set"):
    case(f"method error on {method}", current={}, error=(method,), expect_code=1, expect=f"metrics: {method} failed: forbidden not allowed here")
case("get answers without list", strip=("x:Metrics/get",), expect_code=1, errors="any")
for fault in (401, 403, 500, 503, 429, "half", "close", "garbage"):
    case(f"server fault on the first request: {fault}", fault=lambda n, m, f=fault: f, expect_code=1, errors="any")
case("half an answer to the update: not repeated", current={}, fault=lambda n, m: "half" if m == "x:Metrics/set" else None, expect_code=1, errors="any")
case("server away", env={"STALWART_URL": "http://127.0.0.1:9"}, expect_code=1, errors="any")
for missing in ("STALWART_URL", "STALWART_RECOVERY_ADMIN", "METRICS_PASSWORD"):
    case(f"{missing} not set", drop=(missing,), expect_code=1, errors="any", expect=missing)
for empty in ("STALWART_RECOVERY_ADMIN", "METRICS_PASSWORD"):
    case(f"{empty} empty", env={empty: ""}, expect_code=1, expect="metrics: a credential is empty")
case("TLS with the CA of the variable", tls=leaf, expect="metrics: unchanged")
case("TLS under another CA: refused", tls=leaf, env={"STALWART_CA": certificate(tmp, "stranger")[0]}, expect_code=1, errors="any")
case("CA file missing", env={"STALWART_CA": tmp + "/no-such-file"}, expect_code=1, errors="any")

# The one intended difference: a password that changed in the Secret. The Python program never writes it.
for which, command in compare.programs(NAME).items():
    answer, status = server(SAME, (401, 401, 200))
    fake = Fake(answer, get=lambda authorization: status(authorization))
    code, out, err = compare.run(command, {"STALWART_URL": fake.url, "STALWART_CA": ca[0], "STALWART_RECOVERY_ADMIN": ADMIN, "METRICS_PASSWORD": PASSWORD})
    fake.stop()
    writes = [r for r in fake.log if r[0] == "POST" and r[4]["methodCalls"][0][0] == "x:Metrics/set"]
    wanted = (1, 0, "answers 401 after ReloadSettings") if which == "python" else (0, 1, "metrics: updated")
    compare.report(f"changed password, {which}", [] if (code, len(writes)) == wanted[:2] and wanted[2] in out + err else [f"{code} {out!r} {err[-200:]!r}"])
compare.finish()

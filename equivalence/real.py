#!/usr/bin/env python3
"""The same comparison against a throwaway Stalwart server: each program gets a fresh server, the outputs and the
settings they leave behind are compared.
CML_TEST_STALWART=<server> CML_TEST_STALWART_CLI=<stalwart-cli> python3 equivalence/real.py"""

import os
import sys

sys.dont_write_bytecode = True
here = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, here)
from fake import ADMIN, Compare, Stalwart, certificate, engines  # noqa: E402

compare = Compare(os.path.dirname(here))
tmp = compare.tmp
ca = certificate(tmp, "ca")

for number, (server, cli, label) in enumerate(engines()):
    seen = {}
    for which, command in compare.programs("cmlm-metrics-apply").items():
        mail = Stalwart(server, cli, os.path.join(tmp, f"{number}-{which}"))
        env = {"STALWART_URL": mail.url, "STALWART_CA": ca[0], "STALWART_RECOVERY_ADMIN": ADMIN, "METRICS_PASSWORD": "first-password-123"}
        outputs = [compare.run(command, env), compare.run(command, env)]
        # the password of the Secret changes: the settings look the same, the endpoint answers 401
        outputs += [compare.run(command, dict(env, METRICS_PASSWORD="second-password-456"))]
        state = mail.call("x:Metrics/get", {"ids": ["singleton"]})["list"][0]
        seen[which] = (outputs, state)
        mail.stop()
    problems = []
    # Intended difference in the third run: only the Rust program writes the changed password.
    python, rust = seen["python"][0].pop(), seen["rust"][0].pop()
    if python[0] != 1 or "answers 401" not in python[2] or rust != (0, "metrics: updated (52 types)\n", ""):
        problems.append(f"changed password: python {python}, rust {rust}")
    if seen["python"] != seen["rust"]:
        problems.append(f"python {seen['python']}\n      rust   {seen['rust']}")
    compare.report(f"{label}: update, unchanged, changed password", problems)
compare.finish()

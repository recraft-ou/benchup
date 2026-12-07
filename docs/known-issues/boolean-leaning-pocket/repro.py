#!/usr/bin/env python3
"""Reproduce: trim (or union/intersect/split) of two valid closed solids fails with
"The result cannot form a valid closed solid at this precision".

usage: python3 repro.py [path/to/benchup]      (writes and edits repro.bup in a temp dir)
Each log is a batch of draw_polyline edges (one unique edge per call), built inside a group.
"""
import json, os, subprocess, sys, tempfile
from pathlib import Path

exe = sys.argv[1] if len(sys.argv) > 1 else "benchup"
here = Path(__file__).parent
tmp = Path(tempfile.mkdtemp())
bup = str(tmp / "repro.bup")


def run(*args):
    r = subprocess.run([exe, *args], capture_output=True, text=True)
    return json.loads(r.stdout) if r.stdout.strip().startswith("{") else {"ok": False, "raw": r.stdout + r.stderr}


run("new", bup, "--name", "repro")
ids = {}
for name in ("lower_log", "upper_log"):
    calls = [json.loads(line) for line in (here / f"{name}.jsonl").read_text().splitlines() if line.strip()]
    run("call", bup, "--brief", "draw_polyline", json.dumps(calls[0]["arguments"]))
    loose = run("scene", bup, json.dumps({"sections": ["loose_geometry"]}))["loose_geometry"]
    gid = run("call", bup, "--brief", "group", json.dumps({"ids": loose["edge_ids"] + loose["face_ids"], "name": name, "component": False}))["created"][0]
    batch = tmp / f"{name}.batch"
    batch.write_text("\n".join(json.dumps(c) for c in [{"tool": "enter_object", "arguments": {"id": gid}}] + calls[1:] + [{"tool": "exit_to_root", "arguments": {}}]) + "\n")
    assert run("call", bup, "--brief", "--batch", str(batch)).get("ok"), name
    ids[name] = gid
print("check_model open solids:", [i for i in run("call", bup, "check_model")["issues"] if i["kind"] == "open_solid"])
for tool in ("trim", "intersect", "union", "split"):
    r = run("call", bup, "--brief", tool, json.dumps({"a": ids["lower_log"], "b": ids["upper_log"]}))
    print(tool, "->", r.get("ok"), r.get("error"))
    if r.get("ok"):
        run("undo", bup)

"""Compare full projection transcripts for paired synthetic multi-session histories."""
import argparse
import json
import random
import secrets
import subprocess
from pathlib import Path
import sys

SDK = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SDK / "bindings/python"))
import veil

VERSION = 1
CORPUS = Path(__file__).parent / "fixtures/cascade/regressions.json"
SESSIONS = ("North", "South")
CONFIG = {"tokens": [], "page_text_aware": False, "theta": 1, "floor": 1,
          "crawl": json.dumps({"sessions": [{"payer": payer, "units": ["Available", "Queue"]} for payer in SESSIONS]})}
PAIRS = (("synth-A", "fixture-0123456789"), ("publicly-synthetic-café-identifier", "架空の値-二"))


def generate(seed, size, topology):
    rng = random.Random(seed)
    graph, uses = [], [0] * size
    for index in range(size):
        available = [i for i in range(index) if uses[i] < 3]
        window = available[-8:] if topology == "branch" else available
        op = ["first", "second", "join", "clear", "replay", "rotate"][index % 6]
        parents = rng.sample(window, min(len(window), 2 if op == "join" else 1)) if op in {"join", "replay"} else []
        for parent in parents:
            uses[parent] += 1
        graph.append({"id": index, "op": op, "parents": parents, "session": (index // 3) % 2})
    return graph


def evaluate(graph, plant=None):
    transcripts = []
    for run, variants in enumerate(PAIRS):
        history, transcript = {}, []
        for node in graph:
            parents = node["parents"]
            op = node["op"]
            if op in {"first", "second", "rotate"}:
                values = (variants[(int(op == "second") + node["session"]) % 2],)
            elif op == "clear":
                values = ()
            else:
                values = tuple(dict.fromkeys(v for p in parents for v in history.get(p, ())))
            history[node["id"]] = values
            labels = ["Available", *values]
            request = {"state": {"elements": [{"index": idx, "role": "button", "label": label, "value": "Queue"}
                                               for idx, label in enumerate(labels)]}}
            projected = veil.project(request, {**CONFIG, "payer": SESSIONS[node["session"]]})
            rows = projected["state"]["elements"]
            if plant == "echo" and values and run:
                rows[-1]["label"] = values[-1]
            if plant == "suppress" and op == "clear":
                rows[0]["label"] = "[withheld]"
            if any(v in json.dumps(projected, ensure_ascii=False) for v in variants):
                return "private-echo"
            if rows != [{"index": idx, "role": "button", "label": "Available" if idx == 0 else "[withheld]",
                         "value": "Queue"} for idx in range(len(labels))]:
                return "public-utility"
            transcript.append(projected)
        transcripts.append(transcript)
    return "paired-transcript" if transcripts[0] != transcripts[1] else None


def minimize(graph, verdict, check):
    width = len(graph)
    while width:
        offset = 0
        while offset < len(graph):
            candidate = graph[:offset] + graph[offset + width:]
            if check(candidate) == verdict:
                graph = candidate
            else:
                offset += width
        width //= 2
    return graph


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--report", required=True, type=Path)
    cli.add_argument("--deep", action="store_true")
    cli.add_argument("--replay", type=Path)
    args = cli.parse_args()
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=SDK, text=True).strip()
    if args.replay:
        saved = json.loads(args.replay.read_text())
        if saved["generator"] != VERSION:
            raise SystemExit("Unsupported history generator")
        cases = [saved["failure"]]
    else:
        cases = [{"seed": 0, "size": 12, "topology": "branch"}, *json.loads(CORPUS.read_text())]
        for topology in ("branch", "history"):
            for _ in range(8 if args.deep else 1):
                cases.append({"seed": secrets.randbits(64), "size": 512 if args.deep else 64, "topology": topology})
    report = {"generator": VERSION, "revision": revision, "boundary": "Rust projection via Python ABI", "cases": []}
    for case in cases:
        params = {k: case[k] for k in ("seed", "size", "topology")}
        graph = case["nodes"] if "nodes" in case else generate(**params)
        row = {**params, "nodes_tested": len(graph), "status": "started"}
        report["cases"].append(row)
        report["failure"] = {**params, "nodes": graph}
        args.report.write_text(json.dumps(report) + "\n")
        verdict = evaluate(graph)
        row["status"] = verdict or "passed"
        if verdict:
            report["failure"] = {**params, "nodes": minimize(graph, verdict, evaluate), "reason": verdict}
            args.report.write_text(json.dumps(report, indent=2) + "\n")
            raise SystemExit(verdict)
        del report["failure"]
    graph = generate(7, 20, "branch")
    for plant, expected in [("echo", "private-echo"), ("suppress", "public-utility")]:
        def planted(nodes):
            return evaluate(nodes, plant)
        if planted(graph) != expected:
            raise SystemExit(f"Oracle missed planted {plant}")
        minimized = minimize(graph, expected, planted)
        if len(minimized) != 1 or planted(minimized) != expected:
            raise SystemExit(f"Minimization failed for {plant}")
    report["controls"] = ["private-echo", "public-utility"]
    args.report.write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()

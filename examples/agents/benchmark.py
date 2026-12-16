"""Run a paired Feta engineering benchmark and save the answers for replay."""
import argparse
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import subprocess


def run(server, options, records, output):
    def request(operation, **args):
        print(json.dumps({"op": operation, "args": args}), file=server.stdin, flush=True)
        reply = json.loads(server.stdout.readline())
        if not reply["ok"]:
            raise RuntimeError(reply["error"])
        return reply["result"]

    # An offline control validates the scoring path. It is not an AI result.
    targets = [{"backend": "worker", "model": model} for model in options.worker]
    data = {"records": records, "newTrials": []}

    def checkpoint():
        output.seek(0)
        json.dump(data, output, indent=2)
        output.write("\n")
        output.truncate()
        output.flush()

    if records:
        # Validate a singleton against itself before making any paid calls.
        request("compare_benchmarks", records=records if len(records) > 1 else records * 2)
    checkpoint()
    for _ in range(options.repeat):
        for target in targets or [{"backend": "reference"}]:
            result = request("benchmark_agent", seed=options.seed, **target)
            records.append(result["record"])
            data["newTrials"].append({
                "at": datetime.now(timezone.utc).isoformat(), "report": result,
            })
            checkpoint()
    if len(records) >= 2:
        data["comparison"] = request("compare_benchmarks", records=records)
        checkpoint()
    return data


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", type=Path)
    parser.add_argument("output", type=Path, help="New JSON file")
    parser.add_argument("--worker", action="append", default=[], metavar="ALIAS",
                        help="Invoke this configured model once per repeat. May incur API charges.")
    parser.add_argument("--repeat", type=int, default=1)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--previous", type=Path, help="Earlier report for the same seed")
    args = parser.parse_args()
    records = []
    if args.previous:
        records = json.loads(args.previous.read_text(encoding="utf-8"))["records"]
        if any(row["seed"] != args.seed or row["suite"] != "feta-engineering-v1"
               for row in records):
            parser.error("previous records must use the same suite and seed")
    if not (0 <= args.seed <= 4294967295):
        parser.error("seed must fit an unsigned 32-bit integer")
    if args.repeat < 1 or len(records) + args.repeat * max(len(args.worker), 1) > 64:
        parser.error("choose a positive repeat count and at most 64 total records")
    if args.worker and not os.environ.get("FETA_SPECIALIST_WORKER"):
        parser.error("--worker requires FETA_SPECIALIST_WORKER")
    # Reserve the path before any model requests so an existing result never
    # causes paid work to run without a destination.
    with args.output.open("x", encoding="utf-8") as output:
        with subprocess.Popen([args.feta.resolve(), "serve"], text=True,
                              env=dict(os.environ, FETA_UPDATE_CHECK="0"),
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
            data = run(server, args, records, output)
    for trial in data["newTrials"]:
        result = trial["report"]
        print(result["model"], result["scorePercent"], "%", result["passed"], "/", result["total"])


if __name__ == "__main__":
    main()

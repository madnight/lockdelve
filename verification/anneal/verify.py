#!/usr/bin/env python3
"""Verify the production Rust policies as independent Anneal selected units."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--receipts", required=True, type=Path)
    args = parser.parse_args()
    args.receipts = args.receipts.resolve()
    here = Path(__file__).resolve().parent
    rust_file = here.parents[1] / "src" / "verification_policy.rs"
    rust = rust_file.read_bytes()
    policies = json.loads((here / "policies.json").read_text())
    template = (here / "Spec.lean.in").read_text()
    args.receipts.mkdir(parents=True, exist_ok=True)
    for symbol in policies:
        if (args.receipts / f"{symbol}.json").exists():
            parser.error("use a new receipt directory; refusing to overwrite previous results")
    if (args.receipts / "source-sha256.txt").exists():
        parser.error("use a new receipt directory")
    for symbol, policy in policies.items():
        spec = template
        for row, expected in zip(("FF", "FT", "TF", "TT"), policy["expected"], strict=True):
            if type(expected) is not bool:
                raise ValueError(f"{symbol}: non-boolean output")
            spec = spec.replace(f"@{row}@", str(expected).lower())
        with tempfile.TemporaryDirectory(prefix="lockdelve-anneal-") as directory:
            root = Path(directory)
            (root / rust_file.name).write_bytes(rust)
            (root / "Spec.lean").write_text(spec)
            shutil.copyfile(here / "Proof.lean", root / "Proof.lean")
            request = {
                "schema_version": 1,
                "compilation": {
                    "source_root": ".",
                    "crate_root": rust_file.name,
                    "crate_name": "lockdelve_policy",
                    "source_files": [rust_file.name],
                },
                "scope": {"kind": "selected_unit", "roots": [symbol]},
                "proof": {
                    "source_root": ".",
                    "sources": [
                        {"module": "Spec", "path": "Spec.lean", "role": "specification"},
                        {"module": "Proof", "path": "Proof.lean", "role": "proof"},
                    ],
                },
            }
            (root / "request.json").write_text(json.dumps(request))
            subprocess.run(
                ["cargo", "anneal", "verify", "--request", str(root / "request.json"),
                 "--receipt-out", str(args.receipts / f"{symbol}.json")],
                cwd=root,
                check=True,
            )
    (args.receipts / "source-sha256.txt").write_text(
        f"{hashlib.sha256(rust).hexdigest()}  src/{rust_file.name}\n"
    )


if __name__ == "__main__":
    main()

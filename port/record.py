#!/usr/bin/env -S python3 -I
"""Records what the functions of TcNo return, for one Rust file, on Linux and on Windows.

    port/record.py <Rust file> <Go package> [--count N]

For example `port/record.py paths.rs internal/paths`. The inputs are generated, taken from TcNo's own
tests, and read from port/inputs/<unit>.jsonl. The recordings go to crates/core/tests/cases/.
"""
import argparse
import collections
import concurrent.futures
import json
import os
import pathlib
import shutil
import subprocess
import sys

PORT = pathlib.Path(__file__).resolve().parent
REPO = PORT.parent
CASES = REPO / "crates/core/tests/cases"
SYSTEMS = ("linux", "windows")


def run(*command, **options):
    return subprocess.run(command, check=True, text=True, stdout=subprocess.PIPE, **options).stdout.strip()


def original():
    """The clone of TcNo. Only the main checkout has it, and all worktrees share it."""
    main_checkout = pathlib.Path(run("git", "-C", REPO, "rev-parse", "--path-format=absolute", "--git-common-dir")).parent
    folder = main_checkout / "reference/tcno"
    if not (folder / "go.mod").exists():
        sys.exit(f"{folder} is missing. port/README.md tells how to clone it.")
    return folder


def recorded_names(rust_file, package):
    """The public functions to record. Private ones have a door, whose name begins with Port."""
    names = []
    for line in (PORT / "keep.txt").read_text(encoding="utf-8").splitlines():
        if line.startswith("#"):
            continue
        go_file, _, name, _, target = line.split("\t")
        if target == rust_file and go_file.rpartition("/")[0] == package:
            names.append(name if name[0].isupper() else f"Port{name[0].upper()}{name[1:]}")
    return names


def record(system, work, package, inputs, count):
    """Runs rust-anything in the sandbox and returns the lines of its recording."""
    folder = work / "record" / package / system
    if folder.exists():
        shutil.rmtree(folder)
    folder.mkdir(parents=True)
    source = original()
    copy = folder / "tcno"
    copy.mkdir()
    run("cp", "-r", "--reflink=auto", source / "go.mod", source / "go.sum", source / "internal", copy)
    shutil.copytree(PORT / "doors", copy, dirs_exist_ok=True)
    options = ["--count", str(count)]
    if inputs.exists():
        shutil.copy(inputs, folder / "inputs.jsonl")
        options += ["--inputs", f"/work/record/{package}/{system}/inputs.jsonl"]
    inside = f"/work/record/{package}/{system}"
    script = f"""
        rust-anything bridge {inside}/tcno {package}/doors.go -o {inside}/bridge
        rust-anything record {inside}/bridge --from-tests {" ".join(options)} -- go test ./{package}/
    """
    environment = os.environ | {"GOOS": system, "CGO_ENABLED": "1" if system == "linux" else "0"}
    log = folder / "log.txt"
    with log.open("w") as out:
        done = subprocess.run([PORT / "sandbox.sh", work, "bash", "-ec", script], env=environment, stdout=out, stderr=out)
    if done.returncode != 0:
        sys.exit(f"The recording for {system} failed:\n{log.read_text()[-3000:]}\nWhole log: {log}")
    return (folder / "bridge/cases.jsonl").read_text(encoding="utf-8").splitlines()


def without_folder(line, case):
    """Cuts the folder off the file name that tells where a case comes from."""
    file = case.get("from", {}).get("file", "")
    return line.replace(json.dumps(file), json.dumps(file.rpartition("/")[2])) if "/" in file else line


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("rust_file")
    parser.add_argument("package")
    parser.add_argument("--count", type=int, default=200, help="generated inputs per function")
    options = parser.parse_args()

    names = recorded_names(options.rust_file, options.package)
    if not names:
        sys.exit(f"port/keep.txt has no function of {options.package} for {options.rust_file}")
    unit = options.rust_file.removesuffix(".rs").replace("/", "_")
    work = pathlib.Path(os.environ.get("RASWITCHER_WORK") or run(PORT / "work-folder.sh"))
    inputs = PORT / f"inputs/{unit}.jsonl"

    with concurrent.futures.ThreadPoolExecutor() as pool:
        results = list(pool.map(lambda system: record(system, work, options.package, inputs, options.count), SYSTEMS))

    CASES.mkdir(exist_ok=True)
    for system, lines in zip(SYSTEMS, results):
        cases = [(line, json.loads(line)) for line in lines]
        kept = [(line, case) for line, case in cases if case["fn"] in names]
        file = CASES / f"{unit}.{system}.jsonl"
        file.write_text("".join(without_folder(line, case) + "\n" for line, case in kept), encoding="utf-8")
        counts = collections.Counter(case["fn"] for _, case in kept)
        print(f"{file.relative_to(REPO)}: {len(kept)} cases", dict(counts))
        for name in names:
            if name not in counts:
                print(f"NOT RECORDED: {name}. It needs a door in port/doors/{options.package}/")


main()

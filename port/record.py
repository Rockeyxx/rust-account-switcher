#!/usr/bin/env -S python3 -I
"""Records what the functions of TcNo return, for one Rust file, on Linux and on Windows.

    port/record.py <Rust file> [--count N]

For example `port/record.py paths.rs`. The inputs are generated, taken from TcNo's own tests, and
read from port/inputs/<unit>.jsonl. The recordings go to crates/core/tests/cases/. It prints which
functions could not be recorded, and why. port/README.md has the whole way.
"""
import argparse
import collections
import concurrent.futures
import dataclasses
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys

PORT = pathlib.Path(__file__).resolve().parent
REPO = PORT.parent
CUT = PORT / "work"
CASES = REPO / "crates/core/tests/cases"
GO_FOR = {system: {"GOOS": system, "CGO_ENABLED": "0"} for system in ("linux", "windows")}
AT_ONCE = 4  # Every recording starts Go's compiler, which uses several cores and much RAM.


@dataclasses.dataclass
class Package:
    """What one Go package adds to the Rust file on one system."""

    path: str
    system: str
    any_file: str  # rust-anything wants one file of the package and then takes all of them
    names: dict  # function of keep.txt -> public function that gets recorded, or None
    wanted: set  # what gets recorded: the values of `names`, and doors that stand for no single function
    other: list  # public functions that belong to other Rust files
    only_inputs: set  # their generated inputs are left out
    absent: set  # functions of keep.txt that this system does not have


def json_lines(file):
    # Not `splitlines`, because it also splits at rare characters that stand inside of a text.
    return file.read_text(encoding="utf-8").removesuffix("\n").split("\n")


def functions(files):
    """The functions without a receiver, with the comment above each one."""
    found = {}
    for file in files:
        for match in re.finditer(r"^((?://.*\n)*)func (\w+)[(\[]", file.read_text(encoding="utf-8"), re.M):
            found[match[2]] = match[1]
    return found


def kept_functions(rust_file):
    kept = collections.defaultdict(list)
    for line in (PORT / "keep.txt").read_text(encoding="utf-8").splitlines():
        if not line.startswith("#"):
            go_file, _, name, _, target = line.split("\t")
            if target == rust_file:
                kept[go_file.rpartition("/")[0]].append((go_file.rpartition("/")[2], name))
    if not kept:
        sys.exit(f"port/keep.txt has no function for {rust_file}")
    return dict(sorted(kept.items()))


def read_packages(kept, unit, system):
    # Go knows which files belong to a system. This does not run anything of TcNo.
    listed = subprocess.run(
        ["go", "list", "-e", "-f", "{{.Dir}}\t{{join .GoFiles \"\t\"}}", *(f"./{path}" for path in kept)],
        cwd=CUT, env=os.environ | GO_FOR[system], capture_output=True, text=True, check=True).stdout
    go_files = {pathlib.Path(folder): names for folder, *names in (line.split("\t") for line in listed.splitlines())}

    packages = []
    for path, names in kept.items():
        folder = CUT / path
        files = [folder / name for name in go_files.get(folder, []) if name]
        all_functions = functions(files)
        public = {name: comment for name, comment in all_functions.items() if name[0].isupper()}
        by_hand = functions(file for file in files if file.name.startswith(f"doors_{unit}"))
        chosen = {}
        # TcNo has another function with the same name for Linux if keep.txt names a file for Windows.
        # Only a door written by hand can ask for that one.
        built = {file.name for file in files}
        absent = {name for file, name in names if file not in built}
        for _, name in names:
            door = f"Port{name[0].upper()}{name[1:]}"
            found = by_hand if name in absent else public
            chosen[name] = door if door in found else name if name in found else None
        wanted = {*chosen.values(), *(name for name in by_hand if name.startswith("Port"))} - {None}
        packages.append(Package(
            path, system, files[0].name if files else "", chosen, wanted,
            other=[name for name in public if name not in wanted],
            only_inputs={name for name, comment in public.items() if "//port:only-inputs" in comment},
            absent=absent,
        ))
    return packages


@dataclasses.dataclass
class Recording:
    lines: list
    log: str


def record(work, unit, package):
    """Runs rust-anything in the sandbox, in a copy of its own, because it changes TcNo's files."""
    if not package.wanted:
        return Recording([], "")
    # One name for all of it, because a Go package can be in the folder of another one.
    inside = f"record/{unit}/{package.system}/{str(package.path).replace('/', '-')}"
    folder = work / inside
    if folder.exists():
        shutil.rmtree(folder)
    folder.mkdir(parents=True)
    # On Btrfs and XFS both copies share their data, so this writes almost nothing to the disk.
    subprocess.run(["cp", "-r", "--reflink=auto", CUT, folder / "tcno"], check=True)
    file = PORT / f"inputs/{unit}.jsonl"
    inputs = json_lines(file) if file.exists() else []
    # An empty line for the inputs of other packages, so that the line numbers stay right.
    inputs = [line if line and json.loads(line)["fn"] in package.wanted else "" for line in inputs]
    (folder / file.name).write_text("".join(line + "\n" for line in inputs), encoding="utf-8")

    commands = [
        ["rust-anything", "bridge", f"/work/{inside}/tcno", f"{package.path}/{package.any_file}", "-o", f"/work/{inside}/bridge"]
        + [part for name in package.other for part in ("--keep", f"{name}: belongs to another Rust file")],
        ["rust-anything", "record", f"/work/{inside}/bridge", "--count", str(options.count), "--from-tests",
         "--inputs", f"/work/{inside}/{unit}.jsonl", "--", "go", "test", f"./{package.path}/"],
    ]
    log = folder / "log.txt"
    with log.open("w") as out:
        for command in commands:
            done = subprocess.run([PORT / "sandbox.sh", work, *command],
                                  env=os.environ | GO_FOR[package.system], stdout=out, stderr=out)
            if done.returncode != 0:
                text = log.read_text(encoding="utf-8")
                if "must stay in Go: " in text:
                    return Recording([], text)
                sys.exit(f"{package.path} could not be recorded for {package.system}:\n{text[-3000:]}\nWhole log: {log}")
    lines = [line for line in json_lines(folder / "bridge/cases.jsonl") if line]
    return Recording(lines, log.read_text(encoding="utf-8"))


def without_folder(line, case):
    """Cuts the folder off the file name that tells where a case comes from."""
    file = case.get("from", {}).get("file", "")
    return line.replace(json.dumps(file), json.dumps(re.split(r"[/\\]", file)[-1]))


def write(unit, system, recordings):
    kept, counts = [], collections.Counter()
    for package, recording in recordings:
        for line in recording.lines:
            case = json.loads(line)
            if case["fn"] in package.wanted and ("from" in case or case["fn"] not in package.only_inputs):
                kept.append(without_folder(line, case))
                counts[case["fn"]] += 1
    file = CASES / f"{unit}.{system}.jsonl"
    if kept:
        file.write_text("".join(line + "\n" for line in kept), encoding="utf-8")
    else:
        file.unlink(missing_ok=True)
    print(f"{file.relative_to(REPO)}: {len(kept)} cases", dict(counts))
    return counts


def report_gaps(recordings, counts):
    """A function that is not compared must never go unnoticed."""
    for package, recording in recordings:
        for name, public in package.names.items():
            if counts[public]:
                continue
            if name in package.absent:
                reason = "this system does not have it"
            elif public is None:
                reason = "it is a method, so its door is written by hand"
            else:
                found = re.search(rf"^- `{public}` stays in Go: (.*)$", recording.log, re.M) or re.search(
                    rf"\b{public} \((.+?)\)(?=, \w+ \(|$)", recording.log, re.M)
                reason = found[1] if found else "no input fits it"
            print(f"NOT RECORDED on {package.system}: {package.path} {name}: {reason}")


def main():
    unit = options.rust_file.removesuffix(".rs").replace("/", "_")
    kept = kept_functions(options.rust_file)
    subprocess.run([PORT / "cut.sh", "--if-old"], check=True)
    work = pathlib.Path(os.environ.get("RASWITCHER_WORK")
                        or subprocess.check_output([PORT / "work-folder.sh"], text=True).strip())

    with concurrent.futures.ThreadPoolExecutor(AT_ONCE) as pool:
        packages = {system: read_packages(kept, unit, system) for system in GO_FOR}
        running = {system: [pool.submit(record, work, unit, package) for package in packages[system]] for system in GO_FOR}
        recordings = {system: [(package, job.result()) for package, job in zip(packages[system], running[system])]
                      for system in GO_FOR}

    CASES.mkdir(exist_ok=True)
    for system in GO_FOR:
        report_gaps(recordings[system], write(unit, system, recordings[system]))


parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
parser.add_argument("rust_file")
parser.add_argument("--count", type=int, default=200, help="generated inputs per function")
options = parser.parse_args()
main()

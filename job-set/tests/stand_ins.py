"""What the job set fetches, builds and calls, made on this computer: no network, no model."""

import contextlib
import importlib.util
import io
import json
import os
import pathlib
import signal
import subprocess
import sys
import tempfile
import unittest
import zipfile
from typing import Any
from unittest import mock

import bench
import run

GIT = {**os.environ, **bench.IDENTITY, "GIT_CONFIG_GLOBAL": os.devnull}

# Plays Claude Code: it answers each prompt as the stream of a session does. The first time it also
# runs the shell command given for that need, and reports the roj calls a good session makes.
CLAUDE = """#!{python}
import json, subprocess, sys
if "--version" in sys.argv:
    sys.exit(print("9.8.7 (stand-in)"))
acts = json.loads({acts!r})
for count, line in enumerate(sys.stdin):
    need = json.loads(line)["message"]["content"].removeprefix("/roj ")
    act = acts.get(need)
    if act == "crash":
        sys.exit(3)
    if act is not None:
        subprocess.run(act, shell=True, check=True)
    calls = ["roj route x", "roj handoff check"] if act is not None or count else []
    use = [{{"type": "tool_use", "name": "Bash", "input": {{"command": c}}}} for c in calls]
    print("not JSON")
    message = {{"id": f"m{{count}}", "content": use}}
    print(json.dumps({{"type": "assistant", "message": message}}))
    usage = dict(inputTokens=70, cacheReadInputTokens=20, cacheCreationInputTokens=6)
    usage["outputTokens"] = 4
    result = {{"type": "result", "result": "the licence test fails", "total_cost_usd": 0.25}}
    print(json.dumps({{**result, "modelUsage": {{"model-x": usage}}}}), flush=True)
"""

ROJ = """#!/bin/sh
case $1 in
  starter) mkdir -p "$ROJ_HOME" ;;
  setup) mkdir -p .claude ;;
  handoff) echo 'handoff: offered' ;;
esac
"""


def program(path: pathlib.Path, text: str) -> pathlib.Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
    path.chmod(0o755)
    return path


def git(where: pathlib.Path, *args: str) -> None:
    subprocess.run(["git", *args], cwd=where, env=GIT, check=True, capture_output=True)


def upstream(into: pathlib.Path) -> pathlib.Path:
    """A project with a tag for each commit that jobs.json names. Each hidden test fails until the
    change it came with, as in the project that the jobs are from."""
    package = into / "src/humanize"
    package.mkdir(parents=True)
    (into / "tests").mkdir()
    (package / "__init__.py").write_text("")
    for name in ("LICENCE", "README.md"):
        (into / name).write_text("2016\n")
    (into / ".gitignore").write_text("src/humanize/_version.py\n")
    modules = ("filesize", "lists", "number", "time")
    git(into, "init", "-q", "-b", "main")
    for job in bench.JOBS["jobs"].values():
        for module in modules:
            (package / f"{module}.py").write_text("fixed = False\n")
            (into / f"tests/test_{module}.py").write_text(
                f"import humanize.{module}\n\n\ndef test_it_loads():\n"
                f"    assert humanize.{module}\n"
            )
        git(into, "add", "-A")
        git(into, "commit", "-q", "--allow-empty", "-m", "base")
        git(into, "tag", "-f", job["base"])
        for test, commit in job["hidden"].items():
            module = pathlib.Path(test).stem.removeprefix("test_")
            (package / f"{module}.py").write_text("fixed = True\n")
            (into / test).write_text(
                f"from humanize import {module}\n\n\ndef test_it_is_fixed():\n"
                f"    assert {module}.fixed\n"
            )
            git(into, "commit", "-qam", "change")
            git(into, "tag", commit)
    return into


def package(folder: pathlib.Path) -> str:
    """Stands in for the packages from PyPI. It lends the scratch Python the pytest that runs now,
    and knows the one option that pytest-benchmark adds."""
    lender = importlib.util.find_spec("pytest")
    assert lender is not None and lender.origin is not None
    wheel = folder / "lent-1-py3-none-any.whl"
    info = "lent-1.dist-info"
    files = {
        "lent.pth": str(pathlib.Path(lender.origin).parent.parent) + "\n",
        "lent.py": "def pytest_addoption(parser):\n"
        "    parser.addoption('--benchmark-disable', action='store_true')\n",
        f"{info}/METADATA": "Metadata-Version: 2.1\nName: lent\nVersion: 1\n",
        f"{info}/WHEEL": "Wheel-Version: 1.0\nRoot-Is-Purelib: true\nTag: py3-none-any\n",
        f"{info}/entry_points.txt": "[pytest11]\nlent = lent\n",
    }
    files[f"{info}/RECORD"] = "".join(f"{name},,\n" for name in files)
    with zipfile.ZipFile(wheel, "w") as archive:
        for name, text in files.items():
            archive.writestr(name, text)
    return str(wheel)


class Offline(unittest.TestCase):
    """Points run.py at the stand-ins, and at a scratch checkout of roj for what it writes."""

    def setUp(self) -> None:
        here = tempfile.TemporaryDirectory()
        self.addCleanup(here.cleanup)
        self.here = pathlib.Path(here.name).resolve()
        self.scratch = self.here / "scratch"
        self.scratch.mkdir()
        self.out = self.here / "out"
        self.said = io.StringIO()
        packages = {
            "upstream": str(upstream(self.here / "upstream")),
            "packages": [package(self.here)],
        }
        bin_first = f"{self.here / 'bin'}{os.pathsep}{os.environ['PATH']}"
        self.use(mock.patch.object(tempfile, "tempdir", str(self.scratch)))
        self.use(mock.patch.dict(bench.JOBS, packages))
        # It puts back every variable, also the one that --check sets and leaves.
        self.use(mock.patch.dict(os.environ, PATH=bin_first))
        self.use(contextlib.redirect_stdout(self.said))
        self.use(contextlib.redirect_stderr(self.said))

        self.roj = self.here / "roj"
        skill = self.roj / "crates/roj-core/embedded/skill.md"
        skill.parent.mkdir(parents=True)
        skill.write_text("the skill\n")
        git(self.roj, "init", "-q")
        git(self.roj, "add", "-A")
        git(self.roj, "commit", "-qm", "roj")
        self.use(mock.patch.object(run, "REPO", self.roj))
        self.use(mock.patch.object(run, "HERE", self.roj))
        target = json.dumps({"target_directory": str(self.here / "target")})
        program(self.here / "target/release/roj", ROJ)
        cargo = f"#!/bin/sh\n[ $1 = build ] || echo '{target}'\n"
        program(self.here / "bin/cargo", cargo)
        for one in (signal.SIGTERM, signal.SIGHUP):
            self.addCleanup(signal.signal, one, signal.getsignal(one))

    def use(self, change: contextlib.AbstractContextManager[object]) -> None:
        change.__enter__()
        self.addCleanup(change.__exit__, None, None, None)

    def start(self, *words: str) -> int:
        """Runs run.py with these words after its name."""
        with mock.patch.object(sys, "argv", ["run.py", *words]):
            return run.main()

    def claude(self, acts: dict[str, str]) -> str:
        """A Claude Code that does the given shell command for each job or guard named. One that
        "crash"es ends at once."""
        needs = {
            bench.jobs_and_guards()[name]["need"]: act for name, act in acts.items()
        }
        text = CLAUDE.format(python=sys.executable, acts=json.dumps(needs))
        return str(program(self.here / "claude", text))

    def report(self) -> dict[str, Any]:
        found: dict[str, Any] = json.loads((self.out / "report.json").read_text())
        return found

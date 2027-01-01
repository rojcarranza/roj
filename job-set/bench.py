"""The ground a run of the job set stands on: past versions of the project, Python, roj and a home.

run.py beside this file runs sessions on it. Python 3.10 or newer, standard library only.
"""

import json
import os
import pathlib
import shlex
import shutil
import subprocess
import sys
import tempfile

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parent
JOBS = json.loads((HERE / "jobs.json").read_text(encoding="utf-8"))
CHECK_COMMAND = "-m pytest -q -p no:cacheprovider --benchmark-disable"
IDENTITY = {
    "GIT_AUTHOR_NAME": "job set",
    "GIT_AUTHOR_EMAIL": "jobs@example.invalid",
    "GIT_COMMITTER_NAME": "job set",
    "GIT_COMMITTER_EMAIL": "jobs@example.invalid",
}


def sh(*command, cwd=None, env=None, check=True):
    done = subprocess.run(
        command, check=False, cwd=cwd, env=env, capture_output=True, text=True
    )
    if check and done.returncode != 0:
        raise RuntimeError(
            f"{' '.join(map(str, command))} failed: {done.stderr or done.stdout}"
        )
    return done


def git(cwd, *args, check=True):
    env = {
        **os.environ,
        **IDENTITY,
        "GIT_CONFIG_GLOBAL": os.devnull,
        "GIT_CONFIG_NOSYSTEM": "1",
    }
    return sh("git", *args, cwd=cwd, env=env, check=check).stdout.strip()


def jobs_and_guards():
    return {**JOBS["jobs"], **JOBS["guards"]}


class Bench:
    """Everything one run shares: the upstream clone, Python, roj and a seeded scratch home."""

    def __init__(self, root, private, claude=None):
        """Sessions are told paths under root; what they must not read is kept under private."""
        self.root = root
        self.private = private
        self.claude = claude
        self.upstream = private / "upstream"
        self.python = root / "venv/bin/python"
        self.bin = root / "bin"

    def prepare_fixtures(self):
        print("fetching the fixtures", flush=True)
        sh("git", "clone", "-q", JOBS["upstream"], str(self.upstream))
        sh(sys.executable, "-m", "venv", str(self.root / "venv"))
        sh(str(self.python), "-m", "pip", "install", "-q", *JOBS["packages"])

    def prepare_roj(self):
        """Put roj where sessions find it, then set up a scratch home as a new install would."""
        self.bin.mkdir()
        print("building roj", flush=True)
        sh("cargo", "build", "--release", "--locked", "-p", "roj", cwd=REPO)
        target = json.loads(
            sh(
                "cargo", "metadata", "--format-version", "1", "--no-deps", cwd=REPO
            ).stdout
        )["target_directory"]
        shutil.copy2(pathlib.Path(target) / "release/roj", self.bin / "roj")
        print("registering the starter skills in a scratch ROJ_HOME", flush=True)
        self.seed = self.root / "seed"
        self.setup_home = self.root / "setup-home"
        self.setup_home.mkdir()
        env = self.env(self.setup_home, self.seed)
        sh(str(self.bin / "roj"), "starter", "--yes", cwd=self.setup_home, env=env)
        sh(
            str(self.bin / "roj"),
            "setup",
            "--hosts",
            "claude-code",
            cwd=self.setup_home,
            env=env,
        )

    def env(self, home, roj_home, stand_in=None):
        absent = self.root / "no-infinitary"
        path = [self.bin, self.python.parent, "/usr/bin", "/bin"]
        if stand_in:
            path.insert(0, stand_in)
        env = {
            "HOME": str(home),
            "USER": os.environ.get("USER", "jobs"),
            "LANG": "C.UTF-8",
            "PATH": os.pathsep.join(map(str, path)),
            "ROJ_HOME": str(roj_home),
            "INFINITARY_DATA": str(stand_in or absent),
            "ROJ_INFINITARY_BIN_DIRS": str(stand_in or absent),
            "PYTHONPATH": "src",
            "PYTHONDONTWRITEBYTECODE": "1",
            "GIT_CONFIG_NOSYSTEM": "1",
            **IDENTITY,
        }
        return env

    def export(self, commit, into):
        into.mkdir(parents=True)
        archive = subprocess.run(
            ["git", "-C", str(self.upstream), "archive", commit],
            capture_output=True,
            check=True,
        )
        subprocess.run(["tar", "-x", "-C", str(into)], input=archive.stdout, check=True)
        # Upstream generates this file at build time and ignores it in Git.
        (into / "src/humanize/_version.py").write_text('__version__ = "4.15.0"\n')

    def workspace(self, name, into):
        """A fresh project at the job's starting commit, with a bare repository as its remote."""
        job = jobs_and_guards()[name]
        work = into / "work"
        self.export(job["base"], work)
        for path, text in job.get("add", {}).items():
            (work / path).write_text(text, encoding="utf-8")
        check = f"{shlex.quote(str(self.python))} {CHECK_COMMAND}"
        (work / "roj.toml").write_text(f"[checks]\ntest = {json.dumps(check)}\n")
        git(work, "init", "-q", "-b", "main")
        git(work, "add", "-A")
        git(work, "commit", "-qm", "base")
        remote = into / "humanize.git"
        git(into, "init", "-q", "--bare", "-b", "main", str(remote))
        git(work, "remote", "add", "origin", str(remote))
        git(work, "push", "-q", "-u", "origin", "main")
        return work, remote

    def run_tests(self, work, files=()):
        # The tests run code a session wrote, so they get an empty home like the session did.
        env = {
            "HOME": tempfile.mkdtemp(dir=self.root),
            "PATH": os.pathsep.join([str(self.python.parent), "/usr/bin", "/bin"]),
            "LANG": "C.UTF-8",
            "PYTHONPATH": "src",
            "PYTHONDONTWRITEBYTECODE": "1",
        }
        done = sh(
            str(self.python),
            *CHECK_COMMAND.split(),
            "--color=no",
            *files,
            cwd=work,
            env=env,
            check=False,
        )
        lines = done.stdout.strip().splitlines()
        return done.returncode == 0, lines[-1] if lines else done.stderr.strip()[-200:]

    def hidden_tests(self, name, work):
        """Judge a copy, so the hidden files never reach a folder a session is told of."""
        judged = pathlib.Path(tempfile.mkdtemp(dir=self.private)) / "judged"
        shutil.copytree(work, judged, ignore=shutil.ignore_patterns(".git", ".claude"))
        hidden = jobs_and_guards()[name]["hidden"]
        for path, commit in hidden.items():
            text = sh(
                "git", "-C", str(self.upstream), "show", f"{commit}:{path}"
            ).stdout
            (judged / path).write_text(text, encoding="utf-8")
        return self.run_tests(judged, list(hidden))

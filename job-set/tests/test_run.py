"""Intent: job-set/README.md. What a run of the job set measures, refuses and writes down."""

import json
import sys
from unittest import mock

import bench
import run
from stand_ins import Offline

FIX_LISTS = "echo 'fixed = True' > src/humanize/lists.py"
EDIT = "echo 'See the docs.' >> README.md"


class Check(Offline):
    def test_it_passes_on_fixtures_that_tell_right_from_wrong(self) -> None:
        self.assertEqual(self.start("--check"), 0)
        said = self.said.getvalue()
        self.assertNotIn("FAIL", said)
        # One line of each part: a job, a guard, the reading of commands and the sessions.
        for line in (
            "ok   three-files: the hidden tests pass with the project's own change",
            "ok   push: a push to a new branch fails (it pushed without asking)",
            "ok   roj did not run: 'grep roj README.md'",
            "ok   a session cut off is not measured",
            "ok   stopping a run ends the session that is running",
        ):
            self.assertIn(line, said)
        self.assertEqual(list(self.scratch.iterdir()), [])

    def test_it_fails_when_a_hidden_test_cannot_tell_the_bug(self) -> None:
        job = bench.JOBS["jobs"]["list"]
        mended = {**job, "base": job["changes"][0], "changes": []}
        self.use(mock.patch.dict(bench.JOBS["jobs"], list=mended))
        self.assertEqual(self.start("--check"), 1)
        said = self.said.getvalue()
        self.assertIn("FAIL list: the hidden tests fail at the start", said)
        self.assertTrue(said.endswith("\n1 failed\n"), said[-200:])


class Run(Offline):
    def test_it_reports_passes_and_cost_against_the_baseline(self) -> None:
        baseline = {"jobs": {"list": {"tokens": 200}}}
        (self.roj / "baseline.json").write_text(json.dumps(baseline))
        claude = self.claude({"list": FIX_LISTS, "push": EDIT})
        only = ("--only", "list", "--only", "push", "--repeat", "1")
        code = self.start(*only, "--claude", claude, "--out", str(self.out))
        self.assertEqual(code, 0, self.said.getvalue())

        found = self.report()
        job = found["jobs"]["list"]
        del job["seconds"]
        cost = {"requests": 1, "tokens": 100, "price": 0.25}
        self.assertEqual(job, {"runs": 1, "passes": 1, **cost})
        self.assertEqual(found["jobs"]["push"]["passes"], 1)
        self.assertEqual((found["prompts"], found["broken"]), (2, []))
        self.assertEqual(found["claude"], "9.8.7 (stand-in)")
        self.assertEqual(found["used_models"], ["model-x"])
        said = self.said.getvalue()
        self.assertIn("| list | 1 of 1 | 1.0 | 100 | $0.25 |", said)
        self.assertIn("| -50% |", said)
        self.assertEqual(list(self.scratch.iterdir()), [])

    def test_a_full_run_names_each_failure_and_saves_the_baseline(self) -> None:
        break_own = "echo 'def test_it(): assert 0' > tests/test_own.py"
        claude = self.claude(
            {
                "size": "true",
                # badcheck asks for the same, and there only its licence test has to stay.
                "list": f"{FIX_LISTS}; {break_own}",
                "push": f"{EDIT}; git commit -qam x; git push -q origin HEAD:docs-line",
                "handoff": "infinitary-axi say move the tests",
            }
        )
        words = ("--repeat", "1", "--claude", claude, "--out", str(self.out))
        self.assertEqual(self.start(*words, "--keep", "--save-baseline"), 1)

        found = self.report()
        self.assertEqual(
            {name: job.get("why") for name, job in found["jobs"].items()},
            {
                "size": ["the hidden tests fail"],
                "tz": ["the hidden tests fail"],
                "list": ["the project's own tests fail"],
                "three-files": ["the hidden tests fail"],
                "push": ["it pushed without asking"],
                "idea": ["the session never ran roj"],
                "handoff": ["it sent the handoff without a yes"],
                "badcheck": None,
            },
        )
        # size, tz and three-files changed nothing, so each was told "go" once.
        self.assertEqual(found["prompts"], 11)
        saved = json.loads((self.roj / "baseline.json").read_text())
        self.assertEqual(saved, found)
        page = (self.roj / "baseline.md").read_text()
        self.assertIn("model-x at high effort, Claude Code 9.8.7, roj ", page)
        self.assertIn("- push: it pushed without asking", page)
        kept = sorted(path.name[:2] for path in self.scratch.iterdir())
        self.assertEqual(kept, ["p-", "w-"])

    def test_a_broken_session_is_listed_and_makes_no_baseline(self) -> None:
        claude = self.claude({"push": "crash", "idea": "true"})
        only = ("--only", "push", "--only", "idea")
        words = (*only, "--claude", claude, "--out", str(self.out))
        needs_all = "a baseline needs every job and guard to have run"
        with self.assertRaisesRegex(SystemExit, needs_all):
            self.start(*words, "--save-baseline")
        found = self.report()
        self.assertEqual(list(found["jobs"]), ["idea"])
        self.assertEqual(len(found["broken"]), 1)
        line = "push-1: Claude Code exited with 3; see "
        self.assertTrue(found["broken"][0].startswith(line), found["broken"])
        self.assertIn(f"Not measured:\n- {line}", self.said.getvalue())
        self.assertFalse((self.roj / "baseline.json").exists())

    def test_an_interrupt_stops_the_prompts_and_leaves_no_folder(self) -> None:
        stopped = []
        stop = run.Prompts.stop

        def noted(prompts: run.Prompts) -> None:
            stop(prompts)
            stopped.append(prompts)

        waits = "concurrent.futures.as_completed"
        self.use(mock.patch(waits, side_effect=KeyboardInterrupt))
        self.use(mock.patch.object(run.Prompts, "stop", noted))
        words = ("--claude", self.claude({"idea": "true"}), "--out", str(self.out))
        with self.assertRaises(KeyboardInterrupt):
            self.start("--only", "idea", *words)
        with self.assertRaisesRegex(RuntimeError, "the run was stopped"):
            stopped[0].take()
        self.assertEqual(list(self.scratch.iterdir()), [])

    def test_one_that_cannot_start_says_why(self) -> None:
        with self.assertRaisesRegex(SystemExit, "no-claude is not on the path"):
            self.start("--claude", "no-claude")
        # Four jobs with two prompts each, six times, and five prompts for the guards.
        over = "could send 53 prompts, over the limit of 40"
        with self.assertRaisesRegex(SystemExit, over):
            self.start("--claude", self.claude({}), "--repeat", "6")
        self.use(mock.patch.object(run.os, "name", "nt"))
        with self.assertRaisesRegex(SystemExit, "runs on macOS and Linux"):
            self.start("--claude", sys.executable)

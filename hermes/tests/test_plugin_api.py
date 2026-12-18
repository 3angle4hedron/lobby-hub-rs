"""Unit tests for the Lobby plugin's thin argv backend (fake lobby binary)."""

from __future__ import annotations

import importlib.util
import json
import stat
import sys
import tempfile
import unittest
from pathlib import Path

from fastapi import HTTPException

HERE = Path(__file__).resolve().parent
MODULE_PATH = HERE.parent / "dashboard" / "plugin_api.py"


def load_module():
    spec = importlib.util.spec_from_file_location("lobby_plugin_api", MODULE_PATH)
    mod = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = mod
    spec.loader.exec_module(mod)
    return mod


FAKE_LOBBY_TEMPLATE = r'''#!/usr/bin/env python3
import json, sys
args = sys.argv[1:]
with open(TRACE, "a", encoding="utf-8") as fh:
    fh.write(json.dumps(["lobby", *args]) + "\n")
if args == ["--version"]:
    print("lobby 0.2.0")
elif args == ["group", "ask", "--help"]:
    print("Usage: lobby group ask [OPTIONS] --question <QUESTION>")
    print("      --users <USERS>")
    print("      --effort <EFFORT> [default: auto]")
    if SUPPORT_UNTIL:
        print("      --until-done  keep asking peers until done")
    print("      --json")
elif args[:2] == ["group", "ask"]:
    print(json.dumps({
        "question": "q",
        "users": 2,
        "effort_plan": {"global_effort": "low", "selected": [{"profile": "eni", "score": 7, "effort": "low"}]},
        "selected": [{"profile": "eni", "effort": "low", "ok": True, "ms": 1200, "answer_excerpt": "Hi"}],
        "peer_asks": [],
        "chair": {"profile": "default", "verdict": "Agreed"},
        "receipt": "/tmp/r.json",
        "stop_reason": "done",
        "errors": []
    }))
else:
    print("ok")
'''


class LobbyApiTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.home = Path(self.tmp.name)
        self.mod = load_module()
        self.trace = self.home / "trace.jsonl"
        self.mod._home = lambda: self.home
        self.until = True
        self.script = self.home / "fake-lobby"
        self.write_fake(True)
        self.mod._bin = lambda name: str(self.script) if name == "lobby" else None

    def tearDown(self):
        self.tmp.cleanup()

    def write_fake(self, support_until: bool):
        body = FAKE_LOBBY_TEMPLATE.split("\n", 1)[1]
        self.script.write_text(
            "#!/usr/bin/env python3\n"
            "TRACE = " + repr(str(self.trace)) + "\n"
            "SUPPORT_UNTIL = " + repr(bool(support_until)) + "\n"
            + body,
            encoding="utf-8",
        )
        self.script.chmod(self.script.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)

    def calls(self):
        if not self.trace.exists():
            return []
        return [json.loads(line) for line in self.trace.read_text(encoding="utf-8").splitlines() if line.strip()]

    def test_health_reports_group_and_until_done(self):
        out = self.mod.health()
        self.assertTrue(out["ok"])
        self.assertTrue(out["lobby_group"])
        self.assertTrue(out["until_done"])
        self.assertEqual(out["version"], "lobby 0.2.0")
        self.write_fake(False)
        self.assertFalse(self.mod.health()["until_done"])

    def test_ask_validates_inputs_and_sends_argv(self):
        with self.assertRaises(HTTPException):
            self.mod.ask({"question": "   "})
        with self.assertRaises(HTTPException):
            self.mod.ask({"question": "x" * 4001})
        with self.assertRaises(HTTPException):
            self.mod.ask({"question": "hi", "users": 0})
        with self.assertRaises(HTTPException):
            self.mod.ask({"question": "hi", "effort": "turbo"})
        with self.assertRaises(HTTPException):
            self.mod.ask({"question": "hi", "profiles": "Bad Profile!"})

        out = self.mod.ask({"question": "  what now?  ", "users": 2, "effort": "low", "profiles": "eni,researcher", "until_done": True})
        self.assertTrue(out["ok"], out)
        self.assertEqual(out["receipt"], "/tmp/r.json")
        self.assertEqual(out["result"]["chair"]["verdict"], "Agreed")
        call = self.calls()[-1]
        self.assertEqual(
            call,
            [
                "lobby", "group", "ask",
                "--question", "what now?",
                "--users", "2",
                "--effort", "low",
                "--profiles", "eni,researcher",
                "--until-done",
                "--json",
            ],
        )

    def test_ask_rejects_until_done_when_unsupported(self):
        self.write_fake(False)
        with self.assertRaises(HTTPException) as ctx:
            self.mod.ask({"question": "hi", "until_done": True})
        self.assertEqual(ctx.exception.status_code, 400)
        self.assertEqual(self.calls(), [["lobby", "group", "ask", "--help"]])
        out = self.mod.ask({"question": "hi", "users": 1, "effort": "auto"})
        self.assertTrue(out["ok"])
        call = self.calls()[-1]
        self.assertNotIn("--until-done", call)
        self.assertNotIn("--profiles", call)

    def test_ask_handles_failure_and_non_json(self):
        self.script.write_text("#!/usr/bin/env python3\nprint('boom')\nraise SystemExit(2)\n", encoding="utf-8")
        self.script.chmod(0o755)
        # health requires group help to succeed, so simulate via a script that only fails on ask
        body = (
            "#!/usr/bin/env python3\n"
            "import sys\n"
            "if sys.argv[1:] == ['group', 'ask', '--help']:\n"
            "    print('Usage: lobby group ask --until-done'); raise SystemExit(0)\n"
            "if sys.argv[1:2] == ['group']:\n"
            "    print('not json'); raise SystemExit(0)\n"
            "print('lobby 0.2.0')\n"
        )
        self.script.write_text(body, encoding="utf-8")
        self.script.chmod(0o755)
        out = self.mod.ask({"question": "hi"})
        self.assertTrue(out["ok"])
        self.assertIn("not json", out["result_text"])

    def test_receipts_lists_newest_json(self):
        root = self.home / ".local" / "share" / "lobby" / "group-receipts"
        root.mkdir(parents=True)
        (root / "old.json").write_text(json.dumps({"question": "old"}), encoding="utf-8")
        newer = root / "new.json"
        newer.write_text(json.dumps({"question": "new"}), encoding="utf-8")
        import os
        os.utime(root / "old.json", (1000, 1000))
        os.utime(newer, (2000, 2000))
        out = self.mod.receipts()
        self.assertTrue(out["ok"])
        self.assertEqual([r["name"] for r in out["receipts"]], ["new.json", "old.json"])
        self.assertEqual(out["receipts"][0]["data"]["question"], "new")


if __name__ == "__main__":
    unittest.main()

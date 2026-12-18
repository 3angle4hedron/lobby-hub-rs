"""Lobby dashboard plugin — thin argv glue over the installed `lobby` binary.

Mounted at /api/plugins/lobby/. Validates a fixed field set, calls
`lobby group ask --json` with argv (never a shell), and lists saved receipts.
No group logic lives here.
"""

from __future__ import annotations

import json
import re
import shutil
import subprocess
from pathlib import Path
from typing import Any

from fastapi import APIRouter, HTTPException

router = APIRouter()

TIMEOUT_HEALTH = 30
TIMEOUT_ASK = 180
MAX_QUESTION_CHARS = 4000
MIN_USERS = 1
MAX_USERS = 64
EFFORTS = ("auto", "low", "medium", "high")
MAX_PROFILE_NAME_LEN = 64
MAX_RECEIPTS = 10
MAX_RECEIPT_BYTES = 1024 * 1024

_PROFILE_RE = re.compile(r"^[a-z0-9_-]{1,64}$")


def _home() -> Path:
    return Path.home()


def _bin(name: str) -> str | None:
    if name != "lobby":
        return None
    found = shutil.which("lobby")
    if found:
        return found
    candidate = _home() / ".local" / "bin" / "lobby"
    return str(candidate) if candidate.is_file() else None


def _bad(detail: str) -> None:
    raise HTTPException(status_code=400, detail=detail)


def _run(argv: list[str], timeout: int) -> dict[str, Any]:
    try:
        cp = subprocess.run(
            argv,
            capture_output=True,
            text=True,
            timeout=timeout,
            shell=False,
            stdin=subprocess.DEVNULL,
        )
    except FileNotFoundError:
        return {"ok": False, "error": f"binary not installed: {argv[0]}", "returncode": None, "stdout": "", "stderr": ""}
    except subprocess.TimeoutExpired:
        return {"ok": False, "error": f"timed out after {timeout}s", "returncode": None, "stdout": "", "stderr": ""}
    except OSError as exc:
        return {"ok": False, "error": f"could not run {argv[0]}: {exc}", "returncode": None, "stdout": "", "stderr": ""}
    return {
        "ok": cp.returncode == 0,
        "returncode": cp.returncode,
        "stdout": (cp.stdout or "")[:60000],
        "stderr": (cp.stderr or "")[:4000],
    }


def _run_bin(args: list[str], timeout: int) -> dict[str, Any]:
    binary = _bin("lobby")
    if binary is None:
        return {"ok": False, "error": "lobby binary not installed", "returncode": None, "stdout": "", "stderr": ""}
    return _run([binary, *args], timeout)


def _text(proc: dict[str, Any]) -> str:
    out = (proc.get("stdout") or "").strip()
    err = (proc.get("stderr") or "").strip()
    return out + ("\n" + err if out and err else "") if out and err else (out or err or str(proc.get("error") or ""))


def _group_help() -> dict[str, Any]:
    proc = _run_bin(["group", "ask", "--help"], TIMEOUT_HEALTH)
    text = _text(proc)
    return {"ok": bool(proc.get("ok")), "help": text, "until_done": "--until-done" in text or "until_done" in text}


def _profiles_dir() -> Path:
    return _home() / ".hermes" / "profiles"


def _receipts_dir() -> Path:
    return _home() / ".local" / "share" / "lobby" / "group-receipts"


def _profile_names() -> list[str]:
    root = _profiles_dir()
    if not root.is_dir():
        return []
    return [p.name for p in sorted(root.iterdir()) if p.is_dir() and not p.name.startswith(".")]


@router.get("/health")
def health() -> dict[str, Any]:
    binary = _bin("lobby")
    if binary is None:
        return {"ok": False, "error": "lobby binary not installed"}
    ver = _run([binary, "--version"], TIMEOUT_HEALTH)
    help_proc = _group_help()
    return {
        "ok": bool(help_proc.get("ok")),
        "binary": binary,
        "version": (ver.get("stdout") or ver.get("stderr") or "").strip(),
        "lobby_group": bool(help_proc.get("ok")),
        "until_done": bool(help_proc.get("until_done")),
        "profiles": _profile_names(),
    }


@router.get("/profiles")
def profiles() -> dict[str, Any]:
    return {"ok": True, "profiles": _profile_names()}


def _validate_profiles(value: Any) -> str:
    if value is None or value == "":
        return ""
    if not isinstance(value, str):
        _bad("profiles must be 'auto', 'all' or a comma-separated list of profile names")
    value = value.strip()
    if value.lower() in ("", "auto"):
        return ""
    if value.lower() == "all":
        return "all"
    names: list[str] = []
    for raw in value.split(","):
        name = raw.strip()
        if not name:
            continue
        if not _PROFILE_RE.fullmatch(name) or len(name) > MAX_PROFILE_NAME_LEN:
            _bad(f"invalid profile name {name!r} (^[a-z0-9_-]+$, max {MAX_PROFILE_NAME_LEN})")
        if name not in names:
            names.append(name)
    if not names:
        _bad("profiles must be 'auto', 'all' or a non-empty list")
    return ",".join(names)


@router.post("/ask")
def ask(payload: dict[str, Any] | None = None) -> dict[str, Any]:
    body = payload or {}
    question = body.get("question")
    if not isinstance(question, str):
        _bad("question is required")
    question = question.strip()
    if not question:
        _bad("question must not be empty")
    if len(question) > MAX_QUESTION_CHARS:
        _bad(f"question is too long (max {MAX_QUESTION_CHARS} characters)")

    users = body.get("users", 1)
    if isinstance(users, str):
        try:
            users = int(users.strip())
        except ValueError:
            _bad("users must be a whole number")
    if isinstance(users, bool) or not isinstance(users, int) or not (MIN_USERS <= users <= MAX_USERS):
        _bad(f"users must be between {MIN_USERS} and {MAX_USERS}")

    effort = body.get("effort", "auto")
    if not isinstance(effort, str) or effort.strip().lower() not in EFFORTS:
        _bad("effort must be auto, low, medium or high")
    effort = effort.strip().lower()

    profiles_arg = _validate_profiles(body.get("profiles"))
    until_done = body.get("until_done", False)
    if not isinstance(until_done, bool):
        _bad("until_done must be true or false")

    help_proc = _group_help()
    if not help_proc.get("ok"):
        return {"ok": False, "error": "lobby group ask is not available in this lobby binary", "text": help_proc.get("help", "")}
    supports_until_done = bool(help_proc.get("until_done"))
    if until_done and not supports_until_done:
        _bad("this lobby binary does not support --until-done; update lobby-multiplayer-rs or uncheck until done")

    argv = [
        "group",
        "ask",
        "--question",
        question,
        "--users",
        str(users),
        "--effort",
        effort,
    ]
    if profiles_arg:
        argv += ["--profiles", profiles_arg]
    if until_done and supports_until_done:
        argv.append("--until-done")
    argv.append("--json")

    proc = _run_bin(argv, TIMEOUT_ASK)
    if not proc.get("ok"):
        detail = _text(proc) or "lobby group ask failed"
        if len(detail) > 2000:
            detail = detail[:2000] + "…"
        return {"ok": False, "error": detail, "returncode": proc.get("returncode"), "until_done_supported": supports_until_done}

    stdout = (proc.get("stdout") or "").strip()
    try:
        result: Any = json.loads(stdout) if stdout else None
    except ValueError:
        return {
            "ok": True,
            "result": None,
            "result_text": stdout[:60000],
            "warning": "lobby printed non-JSON output",
            "until_done_supported": supports_until_done,
        }
    if result is None or not isinstance(result, dict):
        return {"ok": True, "result": result, "result_text": stdout[:60000], "until_done_supported": supports_until_done}
    receipt = result.get("receipt") or result.get("receipt_path") or ""
    return {
        "ok": True,
        "result": result,
        "receipt": receipt if isinstance(receipt, str) else "",
        "until_done_supported": supports_until_done,
    }


@router.get("/receipts")
def receipts() -> dict[str, Any]:
    root = _receipts_dir()
    if not root.is_dir():
        return {"ok": True, "receipts_dir": str(root), "receipts": []}
    items: list[tuple[int, str, Path]] = []
    try:
        for entry in root.iterdir():
            if not entry.is_file() or entry.is_symlink():
                continue
            try:
                mtime = int(entry.stat().st_mtime)
            except OSError:
                continue
            items.append((mtime, entry.name, entry))
    except OSError as exc:
        return {"ok": False, "error": f"cannot read receipts dir: {exc}", "receipts": []}
    items.sort(key=lambda item: (-item[0], item[1]))
    out: list[dict[str, Any]] = []
    for mtime, name, path in items[:MAX_RECEIPTS]:
        data: Any = None
        try:
            if path.stat().st_size <= MAX_RECEIPT_BYTES:
                data = json.loads(path.read_text(encoding="utf-8-sig"))
        except (OSError, ValueError):
            data = None
        out.append({"name": name, "modified": mtime, "data": data})
    return {"ok": True, "receipts_dir": str(root), "receipts": out}

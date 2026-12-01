#!/usr/bin/env python3
"""
Crabigator's statusline for Claude Code.

Crabigator starts Claude Code with this script as its statusline. Claude Code
gives a statusline the one thing its hooks and transcript never say: the size
of the context window. The script saves how full that window is for
crabigator, then runs the statusline the user set up (if any) with the same
input, so the statusline looks exactly as it always does.

The user's statusline is looked up on every run, in Claude Code's order
(.claude/settings.local.json, .claude/settings.json, then the user's
settings.json), so a statusline changed during the session still shows.
"""

# Keep `dict | None` hints from running, so macOS's Python 3.9 can load this.
from __future__ import annotations

import json
import os
import subprocess
import sys
import time
from datetime import datetime
from pathlib import Path

# A statusline command with both of these is this script, never the user's.
OWN_MARKERS = ("crabigator", "statusline.py")


def context_usage(data: dict) -> dict | None:
    """Tokens in the context window and its size, as Claude Code counts them
    for its own percent (input, cache writes and cache reads)."""
    window = data.get("context_window")
    if not isinstance(window, dict):
        return None
    limit = window.get("context_window_size")
    if not isinstance(limit, (int, float)) or limit <= 0:
        return None
    used = window.get("total_input_tokens")
    if not isinstance(used, (int, float)):
        usage = window.get("current_usage")
        if isinstance(usage, dict):
            used = sum(
                usage.get(key) or 0
                for key in (
                    "input_tokens",
                    "cache_creation_input_tokens",
                    "cache_read_input_tokens",
                )
            )
        else:
            used = 0
    return {"used": int(used), "limit": int(limit)}


def _parse_epoch(value) -> int | None:
    if isinstance(value, (int, float)) and value > 0:
        n = int(value)
        return n // 1000 if n > 10_000_000_000 else n
    if isinstance(value, str) and value.strip():
        try:
            text = value.strip()
            if text.endswith("Z"):
                text = text[:-1] + "+00:00"
            return int(datetime.fromisoformat(text).timestamp())
        except ValueError:
            return None
    return None


def _rate_window(raw: dict | None, default_minutes: int) -> dict | None:
    if not isinstance(raw, dict):
        return None
    pct = raw.get("used_percentage")
    if not isinstance(pct, (int, float)):
        pct = raw.get("used_percent")
    if not isinstance(pct, (int, float)):
        return None
    out = {"used_percent": float(pct), "window_minutes": default_minutes}
    resets = _parse_epoch(raw.get("resets_at"))
    if resets is not None:
        out["resets_at"] = resets
    return out


def usage_snapshot(data: dict) -> dict | None:
    """Rate limits, spend, and token breakdown reported to Claude's statusline."""
    out: dict = {}
    limits = data.get("rate_limits")
    if isinstance(limits, dict):
        five_h = _rate_window(limits.get("five_hour"), 300)
        seven_d = _rate_window(limits.get("seven_day"), 10080)
        if five_h is not None:
            out["five_hour"] = five_h
        if seven_d is not None:
            out["seven_day"] = seven_d

    cost = data.get("cost")
    if isinstance(cost, dict):
        usd = cost.get("total_cost_usd")
        if isinstance(usd, (int, float)):
            out["session_cost_usd"] = float(usd)

    window = data.get("context_window")
    if isinstance(window, dict):
        for src, dst in (
            ("total_input_tokens", "total_input_tokens"),
            ("total_output_tokens", "total_output_tokens"),
        ):
            val = window.get(src)
            if isinstance(val, (int, float)) and val >= 0:
                out[dst] = int(val)
        cur = window.get("current_usage")
        if isinstance(cur, dict):
            for src, dst in (
                ("input_tokens", "last_uncached_input_tokens"),
                ("cache_read_input_tokens", "last_cache_read_tokens"),
                ("cache_creation_input_tokens", "last_cache_write_tokens"),
            ):
                val = cur.get(src)
                if isinstance(val, (int, float)) and val >= 0:
                    out[dst] = int(val)

    return out if out else None


def save_usage(session_id: str, data: dict):
    """Write the session's usage.json, updating the cache-TTL anchor only when
    token or spend numbers change."""
    snap = usage_snapshot(data)
    session_dir = Path(f"/tmp/crabigator-{session_id}")
    if not session_id or snap is None or not session_dir.is_dir():
        return
    path = session_dir / "usage.json"
    prev = None
    try:
        prev = json.loads(path.read_text())
    except (OSError, ValueError):
        prev = None

    activity_keys = (
        "session_cost_usd",
        "total_input_tokens",
        "total_output_tokens",
        "last_uncached_input_tokens",
        "last_cache_read_tokens",
        "last_cache_write_tokens",
    )
    if (
        isinstance(prev, dict)
        and isinstance(prev.get("last_api_activity_at"), (int, float))
        and all(prev.get(k) == snap.get(k) for k in activity_keys)
    ):
        snap["last_api_activity_at"] = prev["last_api_activity_at"]
    elif any(snap.get(k) for k in activity_keys):
        snap["last_api_activity_at"] = time.time()

    payload = json.dumps(snap, sort_keys=True)
    try:
        if path.read_text() == payload:
            return
    except OSError:
        pass
    tmp = session_dir / f"usage.json.{os.getpid()}.tmp"
    tmp.write_text(payload)
    os.replace(tmp, path)


def save_context(session_id: str, data: dict):
    """Write the session's context.json, only when it changes."""
    usage = context_usage(data)
    session_dir = Path(f"/tmp/crabigator-{session_id}")
    if not session_id or usage is None or not session_dir.is_dir():
        return
    path = session_dir / "context.json"
    payload = json.dumps(usage)
    try:
        if path.read_text() == payload:
            return
    except OSError:
        pass
    tmp = session_dir / f"context.json.{os.getpid()}.tmp"
    tmp.write_text(payload)
    os.replace(tmp, path)


def is_own(command: str) -> bool:
    return all(marker in command for marker in OWN_MARKERS)


def user_statusline(data: dict) -> str | None:
    """The command of the statusline the user set up, or None."""
    workspace = data.get("workspace") if isinstance(data.get("workspace"), dict) else {}
    project = Path(workspace.get("project_dir") or data.get("cwd") or os.getcwd())
    config_dir = Path(os.environ.get("CLAUDE_CONFIG_DIR") or Path.home() / ".claude")
    for path in (
        project / ".claude" / "settings.local.json",
        project / ".claude" / "settings.json",
        config_dir / "settings.json",
    ):
        try:
            settings = json.loads(path.read_text())
        except (OSError, ValueError):
            continue
        line = settings.get("statusLine") if isinstance(settings, dict) else None
        if not isinstance(line, dict):
            continue
        command = line.get("command")
        if line.get("type", "command") != "command" or not isinstance(command, str):
            return None
        if not command.strip() or is_own(command):
            return None
        return command
    return None


def main() -> int:
    raw = sys.stdin.buffer.read()
    try:
        data = json.loads(raw or b"{}")
    except ValueError:
        data = {}
    if not isinstance(data, dict):
        data = {}
    try:
        session_id = os.environ.get("CRABIGATOR_SESSION_ID", "")
        save_context(session_id, data)
        save_usage(session_id, data)
    except Exception:
        pass  # The user's statusline still shows.
    command = user_statusline(data)
    if command is None:
        return 0
    sys.stdout.flush()
    try:
        return subprocess.run(command, shell=True, input=raw).returncode
    except OSError:
        return 0


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""Overlord external agent adapter for OpenCode (stateless CLI).

stdin:  {"pane": "%12", "pid": 123, "cwd": "...", "config": {}, "now_ms": 0, "screen": {...}?}
stdout: one Observation object; {} when the pane runs no OpenCode session this adapter can vouch for.

Reads only: the pane's process tree under /proc, and the session database
(~/.local/share/opencode/opencode.db, or $OPENCODE_DB) opened read-only.
Session id and busy/idle state come from the session row whose directory is the
pane's working directory. On OpenCode 1.x (session table, no busy/idle columns)
this adapter reports nothing, since busy/idle is in-memory only there.
"""
import json
import os
import sqlite3
import sys


def read(path):
    try:
        with open(path) as f:
            return f.read()
    except OSError:
        return ""


def db_path(env=None):
    """The session database path, resolved the way OpenCode resolves it.

    $OPENCODE_DB wins, else $XDG_DATA_HOME/opencode/opencode.db, else the
    channel file opencode-<channel>.db under that directory.
    """
    env = os.environ if env is None else env
    if env.get("OPENCODE_DB"):
        return env["OPENCODE_DB"]
    data = env.get("XDG_DATA_HOME") or os.path.join(os.path.expanduser("~"), ".local", "share")
    folder = os.path.join(data, "opencode")
    default = os.path.join(folder, "opencode.db")
    if os.path.exists(default):
        return default
    try:
        names = sorted(n for n in os.listdir(folder) if n.startswith("opencode-") and n.endswith(".db"))
    except OSError:
        return default
    return os.path.join(folder, names[0]) if names else default


def opencode_pid(pid, depth=3):
    """The pane's OpenCode process: `pid` or a descendant whose name is `opencode`."""
    comm = read(f"/proc/{pid}/comm").strip()
    argv = read(f"/proc/{pid}/cmdline").split("\0")[0]
    if comm.startswith("opencode") or os.path.basename(argv).startswith("opencode"):
        return pid
    if depth == 0:
        return None
    for child in read(f"/proc/{pid}/task/{pid}/children").split():
        found = opencode_pid(int(child), depth - 1)
        if found:
            return found
    return None


def session_rows(db, directory):
    """Top-level, unarchived sessions in `directory`, newest first.

    Returns (rows, has_busy_columns). Only v2 sessions carry time_busy/time_idle;
    a v1 database reads as no busy columns and the caller reports nothing.
    """
    if not os.path.exists(db):
        return None, False
    try:
        con = sqlite3.connect(f"file:{db}?mode=ro", uri=True, timeout=2)
        try:
            tables = {r[0] for r in con.execute("SELECT name FROM sqlite_master WHERE type='table'")}
            if "session_v2" in tables:
                table, busy = "session_v2", True
            elif "session" in tables:
                table, busy = "session", False
            else:
                return None, False
            if busy:
                rows = con.execute(
                    "SELECT id, time_created, time_busy, time_idle FROM session_v2"
                    " WHERE directory = ? AND parent_id IS NULL AND time_archived IS NULL"
                    " ORDER BY time_created DESC",
                    (directory,),
                ).fetchall()
            else:
                rows = []
            return rows, busy
        finally:
            con.close()
    except sqlite3.Error:
        return None, False


def state_of(rows):
    """(state, state_at_ms, started_ms, finished_ms) from the newest row.

    Uses the same projector rule as OpenCode itself: a session runs while
    time_busy is after time_idle.
    """
    sid, created, busy, idle = rows[0]
    running = busy is not None and busy > (idle if idle is not None else -1)
    at = max([t for t in [busy, idle] if t is not None], default=created)
    if running:
        return sid, "working", at, created, None
    return sid, "idle", at, created, idle if idle is not None else at


def main():
    req = json.load(sys.stdin)
    pid = opencode_pid(int(req.get("pid", 0)))
    if not pid:
        print("{}")
        return
    rows, busy = session_rows(db_path(), req.get("cwd", ""))
    if not rows or not busy:
        print("{}")
        return
    sid, state, at, started, finished = state_of(rows)
    obs = {
        "agent_id": "opencode",
        "state": state,
        "session_id": sid,
        # Exact only when the pane tree holds an OpenCode process and exactly
        # one session row claims this directory; the database itself names no
        # pane or pid, so ambiguity reports approximate.
        "exact": len(rows) == 1,
        "pending_questions": 0,
    }
    if at:
        obs["state_at"] = at // 1000
        if state == "idle":
            obs["task"] = {"started_at": started // 1000, "finished_at": finished // 1000}
    print(json.dumps(obs))


if __name__ == "__main__":
    main()

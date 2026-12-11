#!/usr/bin/env python3
"""Overlord external agent adapter for Muse Code (stateless CLI).

stdin:  {"pane": "%12", "pid": 123, "cwd": "...", "config": {}, "now_ms": 0, "screen": {...}?}
stdout: one Observation object; {} when the pane runs no Muse session this adapter can vouch for.

Reads only: /proc/<pid>/{comm,fd,task/*/children}, Muse's session registry entry and
session log of the session the process itself holds open, and the pane title.
"""
import json
import os
import subprocess
import sys

LOG_TAIL = 1024 * 1024
PROMPT = "❯"  # the marker that begins Muse's input row; a space follows

# The empty composer shows one of these rotating hints with the default
# colours, so it cannot be told from a draft by dimness. An exact match with
# the cursor resting at the start counts as clear; any other text is a draft.
HINTS = (
    "Type @ to search and insert workspace file paths",
    "Start a message with ! to run a shell command yourself",
    "Paste an image with Ctrl+V — file paths and URLs work too",
    "Press Alt+V to dictate instead of typing",
    "Tab queues or steers while a run is active",
    "Press ? on an empty composer to see keyboard shortcuts",
    "Press Ctrl+O to expand collapsed tool output",
    "/side asks a quick question without touching this thread",
    "/goal pins a session objective with a progress bar",
    "/resume reopens a past session (--last for the latest)",
    "Ask to 'use a workflow' to fan out parallel agents on big tasks",
    "Say 'use a workflow' to fan out agents on big tasks",
    "Ask to monitor a running build or log and get pinged on changes",
    "/agent opens the subagent command center",
    "/tasks shows workflows, subagents and terminals in one place",
    "/loop 10m <prompt> schedules a recurring prompt",
    "Ctrl+B sends the selected task to the background queue",
    "/skills browses ready-made skills for repeatable procedures",
    "/plugins marketplace installs new commands and skills",
    "/effort adjusts reasoning depth vs speed",
    "/usage shows this session's token usage",
    "/export saves the conversation to a text file",
)


def read(path):
    try:
        with open(path) as f:
            return f.read()
    except OSError:
        return ""


def muse_pid(pid, depth=3):
    """The pane's Muse process: `pid` or a descendant whose name starts with `muse`."""
    if read(f"/proc/{pid}/comm").startswith("muse"):
        return pid
    if depth == 0:
        return None
    for child in read(f"/proc/{pid}/task/{pid}/children").split():
        found = muse_pid(int(child), depth - 1)
        if found:
            return found
    return None


def held_files(pid):
    paths = []
    try:
        for fd in os.listdir(f"/proc/{pid}/fd"):
            try:
                paths.append(os.readlink(f"/proc/{pid}/fd/{fd}"))
            except OSError:
                pass
    except OSError:
        pass
    return paths


def session_of(pid):
    """(session id, session log) of the registry entry the process holds open and that
    names this pid. Both must agree, or nothing is reported."""
    held = held_files(pid)
    for path in held:
        if not os.path.dirname(path).endswith("/muse/sessions") or not path.endswith(".json"):
            continue
        try:
            entry = json.loads(read(path))
        except ValueError:
            continue
        sid = entry.get("session_id")
        if not sid or entry.get("process_generation_hint") != f"pid={pid}":
            continue
        locks = [p for p in held if p.endswith(f"/{sid}/.session.lock")]
        log = os.path.join(os.path.dirname(locks[0]), "session.jsonl") if locks else None
        return sid, log
    return None, None


def log_state(log):
    """(turn open, waiting for the user, time of the last such event in ms) from the log tail."""
    turn_open, waiting, at, started = None, False, None, None
    if not log:
        return turn_open, waiting, at, started
    try:
        with open(log, "rb") as f:
            f.seek(0, os.SEEK_END)
            f.seek(max(0, f.tell() - LOG_TAIL))
            lines = f.read().decode("utf-8", "replace").splitlines()
    except OSError:
        return turn_open, waiting, at, started
    for line in lines:
        if "user_intent.accepted" not in line and "terminal" not in line and "_prompt_" not in line:
            continue
        try:
            rec = json.loads(line)
        except ValueError:
            continue
        kind = rec.get("payload_type")
        payload = rec.get("payload") or {}
        event = (payload.get("event") or {}).get("kind", "")
        if kind == "runtime.user_intent.accepted":
            turn_open, waiting = True, False
            started = rec.get("recorded_at", 0) // 1000 or None
        elif kind == "runtime.session" and payload.get("kind") == "run":
            if event == "terminal":
                turn_open, waiting = False, False
                duration = (payload.get("event") or {}).get("turn_duration_ms")
                ended = rec.get("recorded_at", 0) // 1000
                if started is None and isinstance(duration, int) and 0 <= duration <= ended:
                    started = ended - duration
            elif event.endswith("_prompt_requested"):
                waiting = True
            elif event.endswith("_prompt_settled"):
                waiting = False
            else:
                continue
        else:
            continue
        at = rec.get("recorded_at", 0) // 1000 or at
    return turn_open, waiting, at, started


def title_spins(pane):
    """Muse prefixes the pane title with a braille spinner while a turn runs."""
    try:
        out = subprocess.run(
            [os.environ.get("OVERLORD_TMUX", "tmux"), "display-message", "-p", "-t", pane, "#{pane_title}"],
            capture_output=True, text=True, timeout=2,
        ).stdout
    except (OSError, subprocess.SubprocessError):
        return True  # unknown: do not claim idle
    return not out or 0x2800 <= ord(out[0]) <= 0x28FF


def apply_sgr(params, dim):
    parts = params.split(";")
    i = 0
    while i < len(parts):
        p = parts[i]
        if p in ("", "0", "22"):
            dim = False
        elif p == "2":
            dim = True
        elif p in ("38", "48", "58") and i + 1 < len(parts):
            i += {"5": 2, "2": 4}.get(parts[i + 1], 0)
        i += 1
    return dim


def row_cells(text, y):
    """Characters of row `y` of an ANSI capture, each with whether it is drawn dim."""
    cells, dim, row, i = [], False, 0, 0
    while i < len(text):
        c = text[i]
        if c == "\n":
            if row == y:
                break
            row += 1
        elif c == "\x1b" and i + 1 < len(text) and text[i + 1] == "[":
            j = i + 2
            while j < len(text) and not ("\x40" <= text[j] <= "\x7e"):
                j += 1
            if j < len(text) and text[j] == "m":
                dim = apply_sgr(text[i + 2:j], dim)
            i = j
        elif c == "\x1b" and i + 1 < len(text) and text[i + 1] == "]":
            j = i + 2
            while j < len(text) and text[j] != "\x07" and text[j - 1:j + 1] != "\x1b\\":
                j += 1
            i = j
        elif c == "\x1b":
            i += 1
        elif row == y:
            cells.append((c, dim))
        i += 1
    return cells


def _normalize(s):
    return s.casefold().replace("ctrl+alt(option)+b", "ctrl+b")


HINTS_NORM = frozenset(_normalize(h) for h in HINTS)


def input_clear(screen):
    """True when the cursor rests right after the prompt marker with nothing
    behind it but dim text, blanks, or an empty-composer hint; False for a
    draft, a menu, a dialog or any other row."""
    cursor = screen.get("cursor") or {}
    cells = row_cells(screen.get("text", ""), cursor.get("y", -1))
    if len(cells) < 2:
        return False
    marker, gap, rest = cells[0][0], cells[1][0], cells[2:]
    if marker != PROMPT or gap != " " or cursor.get("x") != 2:
        return False
    typed = "".join(c for c, dim in rest if not dim).strip()
    return not typed or _normalize(typed) in HINTS_NORM


def main():
    req = json.load(sys.stdin)
    pid = muse_pid(int(req.get("pid", 0)))
    sid, log = session_of(pid) if pid else (None, None)
    if not sid:
        print("{}")
        return
    turn_open, waiting, at, started = log_state(log)
    if waiting:
        state = "needs_you"
    elif turn_open is not False or title_spins(req["pane"]):
        state = "working"
    else:
        state = "idle"
    obs = {
        "agent_id": "muse",
        "state": state,
        "session_id": sid,
        "exact": True,
        "pending_questions": 1 if waiting else 0,
    }
    if at:
        obs["state_at"] = at
        if state == "idle" and started:
            obs["task"] = {"started_at": started, "finished_at": at}
    if isinstance(req.get("screen"), dict):
        obs["input_clear"] = input_clear(req["screen"])
    print(json.dumps(obs))


if __name__ == "__main__":
    main()

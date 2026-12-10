"""Boundary checks for the OpenCode observer; run with python3 -m unittest discover -s extensions/opencode."""
import json
import os
import sqlite3
import tempfile
import unittest

import observe


def make_db(path, v2=True, rows=()):
    con = sqlite3.connect(path)
    con.execute("DROP TABLE IF EXISTS session_v2")
    con.execute("DROP TABLE IF EXISTS session")
    if v2:
        con.execute(
            "CREATE TABLE session_v2 (id TEXT PRIMARY KEY, directory TEXT, parent_id TEXT,"
            " time_created INTEGER, time_busy INTEGER, time_idle INTEGER, time_archived INTEGER)"
        )
    else:
        con.execute(
            "CREATE TABLE session (id TEXT PRIMARY KEY, directory TEXT, parent_id TEXT,"
            " time_created INTEGER, time_updated INTEGER, time_archived INTEGER)"
        )
    for row in rows:
        con.execute(f"INSERT INTO {['session', 'session_v2'][v2]} VALUES ({','.join('?' * len(row))})", row)
    con.commit()
    con.close()


class ObservationTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp()
        self.db = os.path.join(self.dir, "opencode.db")

    def test_busy_and_idle_come_from_the_busy_idle_timestamps(self):
        make_db(self.db, rows=[("ses_a", "/work", None, 1000, 9000, 2000, None)])
        rows, busy = observe.session_rows(self.db, "/work")
        self.assertTrue(busy)
        self.assertEqual(observe.state_of(rows), ("ses_a", "working", 9000, 1000, None))
        make_db(self.db, rows=[("ses_a", "/work", None, 1000, 2000, 9000, None)])
        rows, busy = observe.session_rows(self.db, "/work")
        self.assertEqual(observe.state_of(rows), ("ses_a", "idle", 9000, 1000, 9000))

    def test_child_and_archived_sessions_are_ignored(self):
        make_db(
            self.db,
            rows=[
                ("ses_child", "/work", "ses_a", 3000, 9000, None, None),
                ("ses_archived", "/work", None, 4000, 9000, None, 5000),
                ("ses_live", "/work", None, 2000, 9000, None, None),
            ],
        )
        rows, _ = observe.session_rows(self.db, "/work")
        self.assertEqual([row[0] for row in rows], ["ses_live"])

    def test_v1_database_reports_no_state(self):
        make_db(self.db, v2=False, rows=[("ses_a", "/work", None, 1000, 9000, None)])
        rows, busy = observe.session_rows(self.db, "/work")
        self.assertFalse(busy)
        self.assertEqual(rows, [])

    def test_missing_database_is_not_vouched_for(self):
        rows, busy = observe.session_rows(os.path.join(self.dir, "absent.db"), "/work")
        self.assertIsNone(rows)
        self.assertFalse(busy)

    def test_database_path_honours_opencode_db_and_xdg(self):
        env = {"OPENCODE_DB": "/explicit/opencode.db"}
        self.assertEqual(observe.db_path(env), "/explicit/opencode.db")
        folder = os.path.join(self.dir, "data", "opencode")
        os.makedirs(folder)
        path = os.path.join(folder, "opencode.db")
        with open(path, "w"):
            pass
        self.assertEqual(observe.db_path({"XDG_DATA_HOME": os.path.join(self.dir, "data")}), path)
        os.remove(path)
        channel = os.path.join(folder, "opencode-nightly.db")
        with open(channel, "w"):
            pass
        self.assertEqual(observe.db_path({"XDG_DATA_HOME": os.path.join(self.dir, "data")}), channel)


if __name__ == "__main__":
    unittest.main()

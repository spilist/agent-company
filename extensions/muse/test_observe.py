"""Boundary checks for the Muse observer; run with python3 -m unittest discover -s extensions/muse."""
import json
import os
import tempfile
import unittest

import observe


class ObservationTest(unittest.TestCase):
    def test_long_turn_terminal_has_timing_without_start_in_tail(self):
        record = {"payload_type": "runtime.session", "recorded_at": 2_000_000,
                  "payload": {"kind": "run", "event": {"kind": "terminal", "turn_duration_ms": 500}}}
        with tempfile.NamedTemporaryFile(mode="w", delete=False) as log:
            json.dump(record, log)
            name = log.name
        try:
            self.assertEqual(observe.log_state(name), (False, False, 2000, 1500))
        finally:
            os.unlink(name)

    def test_draft_that_matches_tip_is_not_clear(self):
        screen = {"cursor": {"x": 2, "y": 0}, "text": "❯ Type @ to search and insert workspace file paths"}
        self.assertFalse(observe.input_clear(screen))
        screen["text"] = "❯ \x1b[2msuggestion\x1b[0m"
        self.assertTrue(observe.input_clear(screen))


if __name__ == "__main__":
    unittest.main()

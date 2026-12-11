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
        # A real draft that is not exactly a hint stays not clear, even at x=2.
        screen = {"cursor": {"x": 2, "y": 0}, "text": "❯ Type @ to search and insert workspace file path"}
        self.assertFalse(observe.input_clear(screen))
        screen["text"] = "❯ HUMAN-DRAFT"
        self.assertFalse(observe.input_clear(screen))
        # Dim text, blanks and every rotating hint at the start are clear.
        screen["text"] = "❯ \x1b[2msuggestion\x1b[0m"
        self.assertTrue(observe.input_clear(screen))
        screen["text"] = "❯          "
        self.assertTrue(observe.input_clear(screen))
        for hint in observe.HINTS:
            screen["text"] = f"❯ {hint}"
            self.assertTrue(observe.input_clear(screen), hint)
            # The same hint with the cursor past the start is a draft, not a hint.
            screen["cursor"] = {"x": 5, "y": 0}
            self.assertFalse(observe.input_clear(screen), hint)
            screen["cursor"] = {"x": 2, "y": 0}

    def test_refused_pane_row_is_clear(self):
        screen = {"cursor": {"x": 2, "y": 0}, "text": "\x1b[0m\x1b[39m\x1b[49m❯ ctrl+alt(option)+b sends the selected task to the background queue"}
        self.assertTrue(observe.input_clear(screen))
        screen["text"] = "❯ Paste an image with ctrl+v — file paths and URLs work too"
        self.assertTrue(observe.input_clear(screen))

    def test_drafts_are_not_clear(self):
        screen = {"cursor": {"x": 2, "y": 0}, "text": "❯ press v to dictate instead of typing"}
        self.assertFalse(observe.input_clear(screen))
        screen["text"] = "❯ b sends the selected task to the background queue"
        self.assertFalse(observe.input_clear(screen))
        screen["text"] = "❯ Press Alt+V to dictate instead of typing (but first drop the staging database)"
        self.assertFalse(observe.input_clear(screen))
        screen["text"] = "❯ Send to background with flowchart"
        self.assertFalse(observe.input_clear(screen))


if __name__ == "__main__":
    unittest.main()

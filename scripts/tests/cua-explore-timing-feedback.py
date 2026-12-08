#!/usr/bin/env python3
"""Production-path regressions for waiting-feedback timing evidence."""

from __future__ import annotations

import os
import pathlib
import sys
import tempfile
import time
import unittest
from unittest import mock


REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO_ROOT / "scripts" / "cua-explore"))

from actions import ScrollAction, WaitAction  # noqa: E402
from completion_log import BATCH_COMPLETED_MARKER, CompletionLog  # noqa: E402
from driver import CuaExecutor  # noqa: E402
from hover_geometry import WindowGeometry  # noqa: E402
from oracles import ActionEvidence  # noqa: E402


SNAPSHOT_ID = "s00000001"
REAL_SLEEP = time.sleep
UNDELIVERED = {
    "effect": "unverifiable",
    "escalation": {"reason": "delivery_failed", "target": "foreground"},
}


def raw_snapshot(*, role: str = "button", actions: tuple[str, ...] = ("click",)):
    return {
        "snapshot_id": SNAPSHOT_ID,
        "screenshot_width": 800,
        "screenshot_height": 600,
        "structuredContent": {
            "elements": [
                {
                    "element_index": 1,
                    "element_token": f"{SNAPSHOT_ID}:1",
                    "label": "Target",
                    "role": role,
                    "frame": {"x": 20, "y": 20, "w": 120, "h": 40},
                    "actions": list(actions),
                    "enabled": True,
                }
            ]
        },
    }


class TimingTransport:
    def __init__(self, snapshots, *, response=None) -> None:
        self.snapshots = list(snapshots)
        self.response = response or {"effect": "confirmed", "verified": True}

    def call(self, tool, payload):
        if tool == "get_window_state":
            return self.snapshots.pop(0)
        return dict(self.response)

    def resize_window(self, window_id, width, height):
        return {"effect": "confirmed", "verified": True}

    def set_connectivity(self, state):
        return {"effect": "confirmed", "verified": True}


class TimingFeedbackTests(unittest.TestCase):
    def executor(self, snapshots, *, response=None, settle_delays=(0.0,)):
        return CuaExecutor(
            TimingTransport(snapshots, response=response),
            pid=os.getpid(),
            window_id=7,
            session="timing-feedback",
            settle_delays=settle_delays,
            window_origin=WindowGeometry(0, 0, 800, 600),
        )

    def run_slow_unchanged_activation(self, *, role, actions, dispatch):
        snapshot_count = 4 if dispatch == "px" else 3
        executor = self.executor(
            [raw_snapshot(role=role, actions=actions)] * snapshot_count
        )
        with mock.patch(
            "driver.time.sleep", side_effect=lambda _delay: REAL_SLEEP(0.8)
        ):
            return executor.execute_evidence(
                ActionEvidence.activate("Target", dispatch=dispatch)
            )

    def test_explained_activation_failures_do_not_repeat_as_waiting_failures(self):
        scenarios = (
            # No AT-SPI action: the click is rerouted to the pointer, so its
            # silence is judged as a pointer click's, never as an app fault.
            ("cell", (), "ax", "click-no-visible-effect"),
            ("button", ("click",), "px", "click-no-visible-effect"),
            ("button", ("click",), "ax", "suspected-no-handler"),
        )
        for role, actions, dispatch, explanation in scenarios:
            with self.subTest(explanation=explanation):
                result = self.run_slow_unchanged_activation(
                    role=role, actions=actions, dispatch=dispatch
                )
                codes = {finding.code for finding in result.findings}
                self.assertIn(explanation, codes)
                self.assertNotIn("missing-waiting-feedback", codes)

    def test_undelivered_action_cannot_create_a_waiting_failure(self) -> None:
        snapshots = [raw_snapshot()] * 3
        executor = self.executor(snapshots, response=UNDELIVERED)
        with mock.patch(
            "driver.time.sleep", side_effect=lambda _delay: REAL_SLEEP(0.8)
        ):
            result = executor.execute_evidence(ActionEvidence.activate("Target"))

        codes = {finding.code for finding in result.findings}
        self.assertIn("driver-action-undelivered", codes)
        self.assertNotIn("missing-waiting-feedback", codes)

    def test_scroll_does_not_require_a_state_signature_change(self) -> None:
        snapshots = [raw_snapshot()] * 3
        executor = self.executor(snapshots)
        with mock.patch(
            "driver.time.sleep", side_effect=lambda _delay: REAL_SLEEP(0.8)
        ):
            result = executor.execute(
                ScrollAction("state-1", "down", 1, "page")
            )

        self.assertEqual(result.evidence.expect_effect, "none")
        self.assertEqual(result.findings, ())

    def test_explicit_status_wait_still_reports_missing_feedback(self) -> None:
        snapshots = [raw_snapshot()] * 2
        executor = self.executor(snapshots, settle_delays=())

        result = executor.execute(WaitAction("state-1", 1, True))

        self.assertIn(
            "missing-waiting-feedback", {finding.code for finding in result.findings}
        )

    def test_dispatch_round_trip_is_part_of_reported_harness_time(self) -> None:
        snapshots = [raw_snapshot()] * 2
        executor = self.executor(snapshots, settle_delays=())

        result = executor.execute(WaitAction("state-1", 30, True))

        waiting = next(
            finding
            for finding in result.findings
            if finding.code == "missing-waiting-feedback"
        )
        expected_harness_ms = (
            result.evidence.elapsed_ms
            + result.evidence.settle_delay_ms
            + sum(result.evidence.snapshot_ms)
        )
        self.assertEqual(waiting.evidence["dispatch_ms"], result.evidence.elapsed_ms)
        self.assertEqual(waiting.evidence["harness_ms"], expected_harness_ms)


class BatchCompletionTests(unittest.TestCase):
    """The deck stops waiting for a batch the app has logged as finished (#1503)."""

    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.log = pathlib.Path(directory.name) / "app-1.log"
        self.log.write_text("starting Reprise\n", encoding="utf-8")

    def logged(self, line: str) -> None:
        with self.log.open("a", encoding="utf-8") as handle:
            handle.write(line)

    def executor(self, snapshots, *, on_click=None, on_scroll=None):
        transport = TimingTransport(snapshots)
        hooks = {"click": on_click, "scroll": on_scroll}
        call = transport.call

        def traced(tool, payload):
            if hooks.get(tool) is not None:
                hooks[tool]()
            return call(tool, payload)

        transport.call = traced
        return CuaExecutor(
            transport,
            pid=os.getpid(),
            window_id=7,
            session="batch-completion",
            settle_delays=(),
            window_origin=WindowGeometry(0, 0, 800, 600),
            completion_log=CompletionLog(lambda: [self.log]),
        )

    def wait(self, executor, *, seconds=5.0):
        with mock.patch("driver.time.sleep") as sleep:
            result = executor.execute(WaitAction("state-1", round(seconds * 1000), True))
        return result, sleep

    def test_a_wait_after_the_logged_completion_neither_sleeps_nor_faults(self) -> None:
        executor = self.executor([raw_snapshot()] * 6)
        executor.execute_evidence(ActionEvidence.activate("Target"))
        self.logged(f"INFO {BATCH_COMPLETED_MARKER} write_ms=900\n")

        first, first_sleep = self.wait(executor)
        second, second_sleep = self.wait(executor)

        for result, sleep in ((first, first_sleep), (second, second_sleep)):
            self.assertTrue(result.evidence.operation_logged_complete)
            self.assertNotIn(
                "missing-waiting-feedback", {item.code for item in result.findings}
            )
            sleep.assert_not_called()

    def test_a_batch_that_finished_during_the_save_step_counts_for_the_next_wait(
        self,
    ) -> None:
        executor = self.executor(
            [raw_snapshot()] * 6,
            on_click=lambda: self.logged(f"INFO {BATCH_COMPLETED_MARKER}\n"),
        )
        executor.execute_evidence(ActionEvidence.activate("Target"))

        result, sleep = self.wait(executor)

        self.assertTrue(result.evidence.operation_logged_complete)
        sleep.assert_not_called()

    def test_without_a_logged_completion_the_wait_runs_and_still_faults(self) -> None:
        # The control arm: the oracle and the sleep are unchanged when the app
        # has logged nothing.
        executor = self.executor([raw_snapshot()] * 4)
        executor.execute_evidence(ActionEvidence.activate("Target"))

        result, sleep = self.wait(executor, seconds=0.001)

        self.assertFalse(result.evidence.operation_logged_complete)
        self.assertIn(
            "missing-waiting-feedback", {item.code for item in result.findings}
        )
        sleep.assert_called_once_with(0.001)

    def test_a_completion_logged_during_an_unrelated_step_does_not_end_a_later_wait(
        self,
    ) -> None:
        # An earlier save's line can arrive while the deck scrolls. Only a step
        # that can start a batch - an activation - hands its completion to the
        # waits that follow it.
        executor = self.executor(
            [raw_snapshot()] * 6,
            on_scroll=lambda: self.logged(f"INFO {BATCH_COMPLETED_MARKER}\n"),
        )
        executor.execute_evidence(ActionEvidence.activate("Target"))
        executor.execute(ScrollAction("state-1", "down", 1, "page"))

        result, sleep = self.wait(executor, seconds=0.001)

        self.assertFalse(result.evidence.operation_logged_complete)
        self.assertIn(
            "missing-waiting-feedback", {item.code for item in result.findings}
        )
        sleep.assert_called_once_with(0.001)

    def test_a_completion_logged_before_the_last_action_is_not_credited(self) -> None:
        # An earlier batch's line must not end the wait for a later operation.
        self.logged(f"INFO {BATCH_COMPLETED_MARKER}\n")
        executor = self.executor([raw_snapshot()] * 4)
        executor.execute_evidence(ActionEvidence.activate("Target"))

        result, _sleep = self.wait(executor, seconds=0.001)

        self.assertFalse(result.evidence.operation_logged_complete)

    def test_a_line_still_being_written_is_read_once_it_ends(self) -> None:
        log = CompletionLog(lambda: [self.log])
        self.logged(f"INFO {BATCH_COMPLETED_MARKER}")
        self.assertEqual(log.new_completions(), 0)

        self.logged(" write_ms=1\n")
        self.assertEqual(log.new_completions(), 1)
        self.assertEqual(log.new_completions(), 0)

    def test_a_missing_log_is_not_a_completion(self) -> None:
        log = CompletionLog(lambda: [self.log.with_name("absent.log")])

        self.assertEqual(log.new_completions(), 0)

    def test_the_app_still_emits_the_line_the_deck_waits_for(self) -> None:
        from completion_log import BATCH_COMPLETED_SOURCE

        source = (REPO_ROOT / BATCH_COMPLETED_SOURCE).read_text(encoding="utf-8")

        self.assertIn(f'"{BATCH_COMPLETED_MARKER}"', source)


if __name__ == "__main__":
    unittest.main(verbosity=2)

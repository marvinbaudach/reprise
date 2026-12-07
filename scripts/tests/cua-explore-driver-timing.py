#!/usr/bin/env python3
"""Driver field set, timing evidence and executor tests for cua-explore."""

import pathlib
import sys
import time
import unittest


REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
EXPLORE_ROOT = REPO_ROOT / "scripts" / "cua-explore"
sys.path.insert(0, str(EXPLORE_ROOT))

from protocol import ActionGateway, load_mission  # noqa: E402
from oracles import (  # noqa: E402
    ActionEvidence,
    OracleEngine,
    element_flag,
    normalize_snapshot,
)
from driver import CuaExecutor  # noqa: E402
from hover_geometry import WindowGeometry  # noqa: E402
from cua_explore_snapshots import (  # noqa: E402
    driver_element,
    element,
    raw_snapshot,
    snapshot,
)


class DriverFieldSetTests(unittest.TestCase):
    """The oracle must not invent findings from fields the driver never sends."""

    def setUp(self) -> None:
        self.engine = OracleEngine()
        self.raw = {
            "structuredContent": {
                "elements": [
                    driver_element(
                        0, "Reprise", "frame", 200, 50, 1200, 800,
                        depth=0, parent_index=None,
                    ),
                    driver_element(7, "Add filter", "button", 260, 110, 96, 34),
                    driver_element(9, "Music", "row", 220, 200, 400, 28),
                    driver_element(
                        11, "Save", "button", 900, 700, 80, 30, enabled=False
                    ),
                ]
            }
        }

    def _snapshot(self):
        return normalize_snapshot(self.raw, state_id="probe", captured_ms=0)

    def test_absent_visible_key_falls_back_to_the_declared_default(self) -> None:
        elements = {element.label: element for element in self._snapshot().elements}

        self.assertTrue(elements["Add filter"].visible)
        self.assertTrue(elements["Add filter"].enabled)
        self.assertFalse(elements["Save"].enabled)

    def test_absent_focus_and_selection_keys_stay_false(self) -> None:
        elements = {element.label: element for element in self._snapshot().elements}

        self.assertFalse(elements["Add filter"].focused)
        self.assertFalse(elements["Add filter"].selected)

    def test_a_real_driver_snapshot_produces_no_findings(self) -> None:
        findings = self.engine.inspect_snapshot(self._snapshot())

        self.assertEqual([finding.code for finding in findings], [])

    def test_an_element_outside_the_window_is_still_reported(self) -> None:
        self.raw["structuredContent"]["elements"].append(
            driver_element(13, "Off window", "button", 1500, 110, 60, 34)
        )

        findings = self.engine.inspect_snapshot(self._snapshot())

        self.assertEqual(
            [finding.code for finding in findings], ["invisible-actionable"]
        )


class BooleanStateTests(unittest.TestCase):
    def test_a_direct_boolean_wins(self) -> None:
        self.assertFalse(element_flag({"visible": False}, "visible", True))
        self.assertTrue(element_flag({"visible": True}, "visible", False))

    def test_a_present_states_list_decides(self) -> None:
        self.assertTrue(
            element_flag({"states": ["visible", "enabled"]}, "visible", False)
        )
        self.assertFalse(
            element_flag({"states": ["enabled"]}, "visible", True)
        )

    def test_a_direct_boolean_outranks_the_states_list(self) -> None:
        self.assertFalse(
            element_flag({"visible": False, "states": ["visible"]}, "visible", True)
        )

    def test_neither_key_nor_states_falls_back_to_the_default(self) -> None:
        self.assertTrue(element_flag({}, "visible", True))
        self.assertFalse(element_flag({}, "selected", False))

    def test_an_empty_states_list_carries_no_information(self) -> None:
        self.assertTrue(element_flag({"states": []}, "visible", True))
        self.assertFalse(element_flag({"states": []}, "selected", False))


class SlowRoundTripTransport:
    """A driver whose get_window_state costs real time, like the CLI does."""

    def __init__(self, round_trip_seconds=0.06):
        self.round_trip_seconds = round_trip_seconds
        self.calls = []

    def call(self, tool, payload):
        self.calls.append(tool)
        if tool == "get_window_state":
            time.sleep(self.round_trip_seconds)
            return raw_snapshot([
                        driver_element(
                            0, "Reprise", "frame", 0, 0, 800, 600,
                            depth=0, parent_index=None,
                        ),
                        driver_element(4, "Music", "button", 10, 10, 90, 30),
                    ])
        return {"effect": "confirmed", "verified": True}

    def resize_window(self, window_id, width, height):
        return {"effect": "unverifiable"}

    def set_connectivity(self, state):
        return {"effect": "confirmed"}

    def wmctrl_geometry(self, window_id):
        raise AssertionError("not used")


class DriverTimingEvidenceTests(unittest.TestCase):
    """The driver must hand the oracles its own cost, or nothing is subtracted."""

    def _run_step(self, settle_delays):
        transport = SlowRoundTripTransport()
        executor = CuaExecutor(
            transport,
            pid=1,
            window_id=2,
            session="test",
            settle_delays=settle_delays,
        )
        return executor._execute(
            None, ActionEvidence.connectivity("online")
        )

    def test_the_requested_settle_time_is_reported(self) -> None:
        result = self._run_step((0.02, 0.03))

        self.assertEqual(result.evidence.settle_delay_ms, 50)

    def test_every_snapshot_after_dispatch_is_measured(self) -> None:
        result = self._run_step((0.01, 0.01))

        # after-snapshot plus one per settle sample, and none of them free.
        self.assertEqual(len(result.evidence.snapshot_ms), 3)
        self.assertTrue(all(value > 0 for value in result.evidence.snapshot_ms))

    def test_a_quiet_app_produces_no_timing_findings_through_the_real_path(
        self,
    ) -> None:
        result = self._run_step((0.01, 0.02, 0.03))

        codes = {finding.code for finding in result.findings}
        self.assertNotIn("main-loop-stall", codes)
        self.assertNotIn("missing-waiting-feedback", codes)
        self.assertNotIn("slow-visible-feedback", codes)

    def test_the_reported_observation_time_still_holds_the_raw_wall_time(self) -> None:
        result = self._run_step((0.05,))

        harness = result.evidence.settle_delay_ms + sum(result.evidence.snapshot_ms)
        self.assertGreaterEqual(result.evidence.observation_ms, harness - 5)


class TimingAttributionTests(unittest.TestCase):
    """Timing oracles must judge the app, never the harness's own cost."""

    # Shape measured in a real run: one cua-driver round-trip costs ~470 ms
    # (subprocess spawn, tree walk, PNG), and the settle schedule sleeps
    # 100 + 250 + 500 = 850 ms on purpose.
    REAL_SNAPSHOTS = (472, 467, 481, 495)
    REAL_SETTLE_MS = 850

    def setUp(self) -> None:
        self.engine = OracleEngine()
        self.state = snapshot([element(1, "Music", visible=True)])

    def _codes(self, **evidence):
        defaults = {
            "kind": "activate",
            "target_label": "Music",
            "expect_effect": "required",
            "elapsed_ms": 5,
            "observation_ms": 2765,
            "first_change_ms": None,
            "settle_delay_ms": self.REAL_SETTLE_MS,
            "snapshot_ms": self.REAL_SNAPSHOTS,
            "snapshot_ms_before_first_change": 0,
            "sample_gaps_ms": self.REAL_SNAPSHOTS[1:],
        }
        defaults.update(evidence)
        findings = self.engine.analyze(
            ActionEvidence(**defaults), self.state, self.state, settled=(self.state,)
        )
        return [finding.code for finding in findings]

    def test_the_drivers_own_round_trip_is_not_a_main_loop_stall(self) -> None:
        self.assertNotIn("main-loop-stall", self._codes())

    def test_a_sample_far_above_the_steps_own_baseline_is_a_stall(self) -> None:
        codes = self._codes(
            snapshot_ms=(472, 467, 481, 1400),
            sample_gaps_ms=(467, 481, 1400),
            response_gaps=(
                {"gap_ms": 467, "app_cpu_ms": 0, "host_load_1m": 2.0},
                {"gap_ms": 481, "app_cpu_ms": 0, "host_load_1m": 2.0},
                {"gap_ms": 1400, "app_cpu_ms": 200, "host_load_1m": 2.0},
            ),
        )

        self.assertIn("main-loop-stall", codes)

    def test_the_stall_evidence_reports_the_excess_not_the_wall_time(self) -> None:
        findings = self.engine.analyze(
            ActionEvidence(
                kind="activate",
                target_label="Music",
                expect_effect="required",
                observation_ms=2765,
                first_change_ms=None,
                settle_delay_ms=self.REAL_SETTLE_MS,
                snapshot_ms=(470, 1400),
                snapshot_ms_before_first_change=0,
                sample_gaps_ms=(1400,),
                response_gaps=(
                    {"gap_ms": 1400, "app_cpu_ms": 200, "host_load_1m": 2.0},
                ),
            ),
            self.state,
            self.state,
            settled=(self.state,),
        )
        stall = next(item for item in findings if item.code == "main-loop-stall")

        self.assertEqual(stall.evidence["gap_samples"][0]["excess_ms"], 930)
        self.assertEqual(stall.evidence["baseline_ms"], 470)

    def test_the_harnesss_own_waiting_is_not_missing_feedback(self) -> None:
        self.assertNotIn("missing-waiting-feedback", self._codes())

    def test_an_app_that_really_keeps_us_waiting_is_still_reported(self) -> None:
        # 850 ms of deliberate sleep plus 1915 ms of round-trips leaves the app
        # itself accountable for a full second here.
        codes = self._codes(kind="type", observation_ms=3800)

        self.assertIn("missing-waiting-feedback", codes)

    def test_an_explicit_wait_still_demands_a_visible_status(self) -> None:
        codes = self._codes(kind="wait", expect_status=True, observation_ms=900)

        self.assertIn("missing-waiting-feedback", codes)

    def test_feedback_first_seen_after_our_own_blind_time_is_not_late(self) -> None:
        # The change was noticed 500 ms in, but 470 ms of that was one snapshot
        # during which we structurally could not have seen anything.
        codes = self._codes(first_change_ms=500, snapshot_ms_before_first_change=470)

        self.assertNotIn("slow-visible-feedback", codes)

    def test_feedback_the_app_really_delayed_is_still_reported(self) -> None:
        codes = self._codes(first_change_ms=1400, snapshot_ms_before_first_change=470)

        self.assertIn("slow-visible-feedback", codes)

    def test_a_change_seen_immediately_after_dispatch_is_never_late(self) -> None:
        codes = self._codes(first_change_ms=8, snapshot_ms_before_first_change=0)

        self.assertNotIn("slow-visible-feedback", codes)


class FakeTransport:
    def __init__(self, snapshots):
        self.snapshots = list(snapshots)
        self.calls = []

    def call(self, tool, payload):
        self.calls.append((tool, dict(payload)))
        if tool == "get_window_state":
            return self.snapshots.pop(0)
        return {"effect": "confirmed", "verified": True}

    def resize_window(self, window_id, width, height):
        self.calls.append(("resize_window", {"window_id": window_id, "width": width, "height": height}))
        return {"effect": "unverifiable"}

    def set_connectivity(self, state):
        self.calls.append(("set_connectivity", {"state": state}))
        return {"effect": "confirmed"}


class CuaExecutorTests(unittest.TestCase):
    def test_action_is_bracketed_and_uses_token_from_fresh_pre_action_snapshot(self) -> None:
        initial = raw_snapshot([element(3, "Music")])
        fresh = raw_snapshot([element(9, "Music")])
        after = raw_snapshot([element(12, "Music", selected=True)])
        transport = FakeTransport([initial, fresh, after])
        executor = CuaExecutor(
            transport, pid=44, window_id=77, session="test", settle_delays=()
        )
        observation = executor.observe()
        action = ActionGateway(
            load_mission(EXPLORE_ROOT / "missions" / "first-time-exploration.json")
        ).accept(
            {
                "schema_version": 1,
                "state_id": observation["state_id"],
                "kind": "activate",
                "target": {"label": "Music"},
            },
            observation,
        )

        result = executor.execute(action)

        self.assertEqual(
            [tool for tool, _payload in transport.calls],
            ["get_window_state", "get_window_state", "click", "get_window_state"],
        )
        self.assertEqual(transport.calls[2][1]["element_token"], "s00000001:9")
        self.assertNotIn("element_index", transport.calls[2][1])
        self.assertEqual(result.before.state_id, "state-2")
        self.assertEqual(result.after.state_id, "state-3")

    def test_pointer_dispatch_uses_visible_frame_center(self) -> None:
        snapshots = [
            raw_snapshot([element(4, "Retry", x=20, y=30, w=120, h=40)]),
            raw_snapshot([element(5, "Retry", x=20, y=30, w=120, h=40)]),
            raw_snapshot([
                        element(6, "Retry", x=20, y=30, w=120, h=40, selected=True)
                    ]),
        ]
        transport = FakeTransport(snapshots)
        executor = CuaExecutor(
            transport,
            pid=44,
            window_id=77,
            session="test",
            settle_delays=(),
            # These fixtures state frames in window coordinates already, so the
            # window sits at the origin; a pixel click needs it either way.
            window_origin=WindowGeometry(0, 0, 800, 600),
        )
        action = ActionEvidence.activate("Retry", dispatch="px")

        executor.execute_evidence(action)

        click_payload = next(payload for tool, payload in transport.calls if tool == "click")
        self.assertEqual((click_payload["x"], click_payload["y"]), (80.0, 50.0))

    def test_unchanged_semantic_activation_is_classified_as_missing_handler(self) -> None:
        unchanged = raw_snapshot([element(4, "Retry")])
        transport = FakeTransport([unchanged, unchanged])
        executor = CuaExecutor(
            transport, pid=44, window_id=77, session="test", settle_delays=()
        )

        result = executor.execute_evidence(ActionEvidence.activate("Retry"))

        self.assertIn("suspected-no-handler", {finding.code for finding in result.findings})

    def test_pointer_noop_is_probed_semantically_to_distinguish_occlusion(self) -> None:
        before = raw_snapshot([element(4, "Retry", x=20, y=30, w=120, h=40)])
        after_pointer = raw_snapshot([element(5, "Retry", x=20, y=30, w=120, h=40)])
        after_ax = raw_snapshot([
                    element(6, "Retry", x=20, y=30, w=120, h=40, selected=True)
                ])
        transport = FakeTransport([before, after_pointer, after_ax])
        executor = CuaExecutor(
            transport,
            pid=44,
            window_id=77,
            session="test",
            settle_delays=(),
            window_origin=WindowGeometry(0, 0, 800, 600),
        )

        result = executor.execute_evidence(
            ActionEvidence.activate("Retry", dispatch="px")
        )

        self.assertEqual(
            [tool for tool, _payload in transport.calls],
            ["get_window_state", "click", "get_window_state", "click", "get_window_state"],
        )
        self.assertIn("suspected-occlusion", {finding.code for finding in result.findings})

    def test_planned_settle_delay_is_not_reported_as_a_main_loop_stall(self) -> None:
        unchanged = raw_snapshot([element(4, "Retry")])
        transport = FakeTransport([unchanged, unchanged, unchanged])
        executor = CuaExecutor(
            transport, pid=44, window_id=77, session="test", settle_delays=(0.26,)
        )

        result = executor.execute_evidence(
            ActionEvidence.activate("Retry", expect_effect="idempotent")
        )

        codes = {finding.code for finding in result.findings}
        self.assertNotIn("main-loop-stall", codes)
        self.assertNotIn("missing-waiting-feedback", codes)
        self.assertLess(result.evidence.elapsed_ms, 250)


if __name__ == "__main__":
    unittest.main()

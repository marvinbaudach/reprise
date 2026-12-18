#!/usr/bin/env python3
"""Display-free tests for hover geometry, protocol, driver and runner dispatch."""

from __future__ import annotations

import json
import pathlib
import sys
import tempfile
import unittest


REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
EXPLORE_ROOT = REPO_ROOT / "scripts" / "cua-explore"
TEST_ROOT = REPO_ROOT / "scripts" / "tests"
sys.path.insert(0, str(EXPLORE_ROOT))
sys.path.insert(0, str(TEST_ROOT))

from cua_explore_png import write_png  # noqa: E402
from actions import HoverAction  # noqa: E402
from driver import CuaExecutor, DriverError, hover_preflight  # noqa: E402
from hover_geometry import (  # noqa: E402
    WindowGeometry,
    element_center,
    park_point,
    resolve_window_origin,
    to_screenshot_point,
    to_screenshot_rect,
)
from protocol import ActionGateway, ContractError, load_mission  # noqa: E402
from runner import prepare_hover, write_gtk_animation_settings  # noqa: E402


class GeometryTransport:
    def __init__(self, response, fallback=None):
        self.response = response
        self.fallback = fallback
        self.calls = []

    def call(self, tool, payload):
        self.calls.append((tool, dict(payload)))
        return self.response

    def wmctrl_geometry(self, window_id):
        self.calls.append(("wmctrl_geometry", window_id))
        if isinstance(self.fallback, Exception):
            raise self.fallback
        return self.fallback


class HoverGeometryTests(unittest.TestCase):
    def test_window_origin_prefers_the_list_windows_record(self) -> None:
        transport = GeometryTransport(
            {
                "windows": [
                    {"window_id": 77, "x": 30, "y": 40, "width": 800, "height": 600}
                ]
            },
            fallback=AssertionError("fallback should not be used"),
        )

        geometry = resolve_window_origin(transport, pid=44, window_id=77)

        self.assertEqual(geometry, WindowGeometry(30, 40, 800, 600))
        self.assertNotIn("wmctrl_geometry", [call[0] for call in transport.calls])

    def test_window_origin_falls_back_to_wmctrl_geometry(self) -> None:
        expected = WindowGeometry(11, 22, 900, 700)
        transport = GeometryTransport({"windows": []}, fallback=expected)

        self.assertEqual(
            resolve_window_origin(transport, pid=44, window_id=77), expected
        )

    def test_window_origin_failure_is_a_driver_error_not_a_silent_zero(self) -> None:
        transport = GeometryTransport(
            {"windows": []}, fallback=DriverError("wmctrl did not find the window")
        )

        with self.assertRaises(DriverError):
            resolve_window_origin(transport, pid=44, window_id=77)

    def test_the_pointer_target_is_the_element_centre_in_screen_coordinates(
        self,
    ) -> None:
        # Element frames are already screen coordinates: the root element and a
        # child at the window's top-left corner report the same x/y. Adding the
        # window origin again put the pointer one window offset away.
        point = element_center({"x": 60, "y": 80, "width": 100, "height": 100})

        self.assertEqual(point, (110.0, 130.0))

    def test_the_comparison_rectangle_drops_the_window_origin(self) -> None:
        # The screenshot is the window crop, anchored at (0, 0).
        rect = to_screenshot_rect(
            {"x": 60, "y": 80, "width": 100, "height": 100},
            WindowGeometry(30, 40, 800, 600),
        )

        self.assertEqual(rect, (30.0, 40.0, 100.0, 100.0))

    def test_a_screen_point_translates_into_the_same_screenshot_space(self) -> None:
        point = to_screenshot_point((110.0, 130.0), WindowGeometry(30, 40, 800, 600))

        self.assertEqual(point, (80.0, 90.0))

    def test_an_incomplete_frame_is_a_driver_error_not_a_silent_zero(self) -> None:
        for frame in ({"x": 1, "y": 2, "width": 3}, {"x": 1, "y": 2, "w": 0, "h": 9}):
            with self.subTest(frame=frame):
                with self.assertRaises(DriverError):
                    element_center(frame)

    def test_park_point_sits_inside_the_window_but_outside_any_element(self) -> None:
        geometry = WindowGeometry(30, 40, 800, 600)

        self.assertEqual(park_point(geometry), (32.0, 42.0))


class HoverProtocolTests(unittest.TestCase):
    def setUp(self) -> None:
        self.observation = {
            "schema_version": 1,
            "state_id": "state-1",
            "actionable_labels": ["Target", "Delete Target"],
        }

    def test_hover_action_is_rejected_when_the_mission_lacks_the_capability(self) -> None:
        mission = load_mission(
            EXPLORE_ROOT / "missions" / "first-time-exploration.json"
        )

        with self.assertRaisesRegex(ContractError, "action kind is not allowed"):
            ActionGateway(mission).accept(self._action("Target"), self.observation)

    def test_hover_action_requires_an_actionable_target(self) -> None:
        gateway = ActionGateway(self._hover_mission())

        with self.assertRaisesRegex(ContractError, "not actionable"):
            gateway.accept(self._action("Missing"), self.observation)

    def test_hover_action_rejects_unknown_fields(self) -> None:
        gateway = ActionGateway(self._hover_mission())

        with self.assertRaisesRegex(ContractError, "unknown action field"):
            gateway.accept({**self._action("Target"), "dispatch": "px"}, self.observation)

    def test_hover_action_respects_the_forbidden_target_words(self) -> None:
        gateway = ActionGateway(self._hover_mission())

        with self.assertRaisesRegex(ContractError, "forbidden target"):
            gateway.accept(self._action("Delete Target"), self.observation)

    def _action(self, label: str):
        return {
            "schema_version": 1,
            "state_id": "state-1",
            "kind": "hover",
            "target": {"label": label},
        }

    def _hover_mission(self):
        raw = json.loads(
            (EXPLORE_ROOT / "missions" / "first-time-exploration.json").read_text()
        )
        raw["capabilities"].append("hover")
        raw["oracles"].append("hover-affordance")
        with tempfile.TemporaryDirectory() as directory:
            path = pathlib.Path(directory) / "mission.json"
            path.write_text(json.dumps(raw), encoding="utf-8")
            return load_mission(path)


class RecordingHoverTransport:
    def __init__(self, pixel_values=(27, 27, 27, 27), fail_tool=None):
        self.pixel_values = list(pixel_values)
        self.fail_tool = fail_tool
        self.calls = []
        self.cursor = (80.0, 90.0)

    def call(self, tool, payload):
        self.calls.append((tool, dict(payload)))
        if tool == self.fail_tool:
            raise DriverError("driver stopped")
        if tool == "move_cursor":
            self.cursor = float(payload["x"]), float(payload["y"])
            return {"effect": "unverifiable", "route": "global_input"}
        if tool == "get_window_state":
            output = payload.get("screenshot_out_file")
            if output:
                value = self.pixel_values.pop(0)
                write_png(
                    pathlib.Path(output),
                    140,
                    140,
                    [[(value, value, value)] * 140 for _ in range(140)],
                )
            return {
                "screenshot_width": 140,
                "screenshot_height": 140,
                "structuredContent": {
                    "elements": [
                        {
                            "element_index": 7,
                            "label": "Target",
                            "role": "button",
                            "actions": ["click"],
                            "enabled": True,
                            "visible": True,
                            "frame": {"x": 60, "y": 80, "w": 100, "h": 100},
                        }
                    ]
                },
            }
        if tool == "get_cursor_position":
            return {"source": "x11", "x": self.cursor[0], "y": self.cursor[1]}
        return {"effect": "confirmed", "verified": True}

    def resize_window(self, _window_id, _width, _height):
        return {"effect": "confirmed"}

    def set_connectivity(self, _state):
        return {"effect": "confirmed"}


class HoverDriverTests(unittest.TestCase):
    def test_execute_hover_disables_the_agent_cursor_once_per_executor(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            transport = RecordingHoverTransport()
            executor = self._executor(transport, pathlib.Path(directory))

            executor.execute(HoverAction("state-1", "Target"))
            executor.execute(HoverAction("state-2", "Target"))

        disables = [call for call in transport.calls if call[0] == "set_agent_cursor_enabled"]
        self.assertEqual(len(disables), 1)
        self.assertFalse(disables[0][1]["enabled"])

    def test_execute_hover_parks_the_pointer_before_the_baseline_snapshot(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            transport = RecordingHoverTransport()
            self._executor(transport, pathlib.Path(directory)).execute(
                HoverAction("state-1", "Target")
            )

        tools = [tool for tool, _payload in transport.calls]
        first_park = tools.index("move_cursor")
        baseline = tools.index("get_window_state")
        self.assertLess(first_park, baseline)
        self.assertEqual(transport.calls[first_park][1]["scope"], "desktop")

    def test_execute_hover_returns_the_pointer_to_the_park_point(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            transport = RecordingHoverTransport()
            self._executor(transport, pathlib.Path(directory)).execute(
                HoverAction("state-1", "Target")
            )

        moves = [payload for tool, payload in transport.calls if tool == "move_cursor"]
        self.assertEqual((moves[0]["x"], moves[0]["y"]), (32.0, 42.0))
        self.assertEqual(moves[-1], moves[0])

    def test_execute_hover_aims_at_the_element_centre_without_re_adding_the_origin(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory() as directory:
            transport = RecordingHoverTransport()
            self._executor(transport, pathlib.Path(directory)).execute(
                HoverAction("state-1", "Target")
            )

        moves = [payload for tool, payload in transport.calls if tool == "move_cursor"]
        # Window at (30, 40); element frame (60, 80, 100, 100) in screen
        # coordinates, so the centre is (110, 130) - not (140, 170).
        self.assertEqual((moves[1]["x"], moves[1]["y"]), (110.0, 130.0))

    def test_execute_hover_records_a_finding_when_nothing_changed(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            transport = RecordingHoverTransport()
            result = self._executor(transport, pathlib.Path(directory)).execute(
                HoverAction("state-1", "Target")
            )

        self.assertIn("hover-affordance-missing", {item.code for item in result.findings})

    def test_hover_preflight_fails_loudly_when_the_driver_stops_answering(self) -> None:
        transport = RecordingHoverTransport(fail_tool="get_cursor_position")

        with self.assertRaisesRegex(
            DriverError, "hover dispatch is unsafe on this driver build"
        ):
            hover_preflight(
                transport,
                pid=44,
                window_id=77,
                session="test",
                origin=WindowGeometry(30, 40, 800, 600),
            )

    def _executor(self, transport, evidence_dir):
        return CuaExecutor(
            transport,
            pid=44,
            window_id=77,
            session="test",
            evidence_dir=evidence_dir,
            settle_delays=(),
            hover_geometry=WindowGeometry(30, 40, 800, 600),
        )


class HoverRunnerTests(unittest.TestCase):
    def test_runner_writes_a_gtk_settings_file_when_animations_are_disabled(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)

            path = write_gtk_animation_settings(root, "off")

            self.assertEqual(
                path.read_text(encoding="utf-8"),
                "[Settings]\ngtk-enable-animations=0\n",
            )

    def test_runner_runs_the_hover_preflight_before_the_action_loop(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            transport = RecordingHoverTransport()

            geometry, cursor = prepare_hover(
                transport,
                pid=44,
                window_id=77,
                session="test",
                evidence_dir=pathlib.Path(directory),
                window={"width": 800, "height": 600},
                origin_override=(30, 40),
            )

            self.assertEqual(geometry, WindowGeometry(30, 40, 800, 600))
            # The cursor measurement runs once per launch, before any hover.
            self.assertIn("cursor_in_screenshot", cursor)
            # The cursor probe runs first; the read-move-read proof is the tail.
            self.assertEqual(
                [tool for tool, _payload in transport.calls[-3:]],
                ["get_cursor_position", "move_cursor", "get_cursor_position"],
            )
            evidence = json.loads(
                (pathlib.Path(directory) / "hover-preflight.json").read_text(
                    encoding="utf-8"
                )
            )
            self.assertTrue(evidence["verified"])
            self.assertEqual(evidence["tolerance_px"], 3.0)
            move_payload = transport.calls[-2][1]
            self.assertEqual(set(move_payload), {"scope", "x", "y"})


if __name__ == "__main__":
    unittest.main()

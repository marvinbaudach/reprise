#!/usr/bin/env python3
"""Three oracle faults that appeared with cua-driver 0.73.1, from recorded output.

`fixtures/cua073-music-landing.json` and `fixtures/cua073-my-stats-search-disabled.json`
are cua-driver 0.73.1 `get_window_state` responses from the 2026-12-06 run (seed 11,
release build); each fixture's `_source` and `_note` say what was cut from it.

  * the hover oracle compared an unscaled rectangle against a screenshot the driver
    had shrunk by `frame_scale`;
  * the section-search audit read a disabled search toggle as an offered
    search;
  * the explorer re-activated `Music` forever, because every 0.73 response carries
    fresh stamps and so no two states ever shared a signature.
"""

from __future__ import annotations

import copy
import json
import pathlib
import sys
import tempfile
import unittest
from dataclasses import replace


REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
EXPLORE_ROOT = REPO_ROOT / "scripts" / "cua-explore"
TEST_ROOT = REPO_ROOT / "scripts" / "tests"
FIXTURES = TEST_ROOT / "fixtures"
LANDING = FIXTURES / "cua073-music-landing.json"
MY_STATS = FIXTURES / "cua073-my-stats-search-disabled.json"
sys.path.insert(0, str(EXPLORE_ROOT))
sys.path.insert(0, str(TEST_ROOT))

from agents.agent_core import AgentSession, observation_to_trace  # noqa: E402
from cua_explore_lens import with_renamed_search_lens  # noqa: E402
from cua_explore_png import write_png  # noqa: E402
from driver import CuaExecutor  # noqa: E402
from explorer import DeterministicExplorer  # noqa: E402
from hover_geometry import WindowGeometry, snapshot_frame_scale  # noqa: E402
from hover_oracle import analyze_hover  # noqa: E402
from oracles import normalize_snapshot  # noqa: E402
from protocol import load_mission  # noqa: E402
from runner import _trace_from_observations  # noqa: E402
from ui_vocabulary import (  # noqa: E402
    SEARCH_TOGGLE_LABEL,
    invocable_actions,
    unknown_action_names,
)
from workload_audit import ActionTrace, _audit_hover_sweep, _audit_section_search  # noqa: E402


def load(path: pathlib.Path) -> dict:
    return with_renamed_search_lens(json.loads(path.read_text(encoding="utf-8")))


class StampingTransport:
    """Answers get_window_state with one recording, stamped afresh on every call.

    A 0.73 response differs from the one before it in `snapshot_id`, `capture_id`,
    every `element_token` and `walk_elapsed_ms` even when the window is untouched
    (compare step-0002-before and step-0003-before of the recorded run).
    """

    def __init__(self, raw: dict) -> None:
        self.raw = raw
        self.calls = 0

    def call(self, tool, payload):
        if tool != "get_window_state":
            return {"effect": "confirmed", "verified": True}
        self.calls += 1
        old = self.raw["snapshot_id"]
        new = f"s{self.calls:08x}"
        text = json.dumps(self.raw).replace(old, new)
        stamped = json.loads(text)
        stamped["walk_elapsed_ms"] = 500 + self.calls
        return stamped

    def resize_window(self, *args):
        return {}

    def set_connectivity(self, state):
        return {}

    def wmctrl_geometry(self, window_id):
        return None


def observe(raw: dict) -> dict:
    executor = CuaExecutor(
        StampingTransport(copy.deepcopy(raw)),
        pid=1,
        window_id=2,
        session="recorded",
        settle_delays=(),
    )
    return executor.observe()


class HoverRectangleScaleTests(unittest.TestCase):
    """The retained PNGs are the driver's shrunken screenshots."""

    # Holds the play button both where it really is and where an unscaled
    # rectangle would put it; the real screenshot is 1356x848.
    WIDTH = 830
    HEIGHT = 980

    def setUp(self) -> None:
        raw = load(LANDING)
        bounds = raw["window_bounds"]
        self.origin = WindowGeometry(
            bounds["x"], bounds["y"], bounds["width"], bounds["height"]
        )
        self.scale = snapshot_frame_scale(raw)
        self.button = next(
            item
            for item in raw["elements"]
            if item.get("label") == "Play (Space)" and item.get("role") == "button"
        )

    def _analyze(self, *, frame_scale: float, hovered_box: tuple[int, int, int, int]):
        left, top, width, height = hovered_box
        rows_before = [[(30, 30, 30)] * self.WIDTH for _ in range(self.HEIGHT)]
        rows_after = [list(row) for row in rows_before]
        for y in range(top, top + height):
            for x in range(left, left + width):
                rows_after[y][x] = (120, 120, 120)
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            write_png(root / "before.png", self.WIDTH, self.HEIGHT, rows_before)
            write_png(root / "after.png", self.WIDTH, self.HEIGHT, rows_after)
            return analyze_hover(
                root / "before.png",
                root / "after.png",
                self.button,
                origin=self.origin,
                exclude_cursor=False,
                frame_scale=frame_scale,
            )

    def _scaled_box(self) -> tuple[int, int, int, int]:
        frame = self.button["frame"]
        return (
            round((frame["x"] - self.origin.x) * self.scale),
            round((frame["y"] - self.origin.y) * self.scale),
            round(frame["w"] * self.scale),
            round(frame["h"] * self.scale),
        )

    def test_the_recording_is_a_shrunken_screenshot(self) -> None:
        self.assertAlmostEqual(self.scale, 0.8475)

    def test_a_hover_change_in_the_scaled_rectangle_counts(self) -> None:
        findings = self._analyze(frame_scale=self.scale, hovered_box=self._scaled_box())

        self.assertEqual([finding.code for finding in findings], [])

    def test_the_same_change_missed_the_unscaled_rectangle(self) -> None:
        # Control arm: this is the 0.33-era call, and it blames the app.
        findings = self._analyze(frame_scale=1.0, hovered_box=self._scaled_box())

        self.assertEqual(
            [finding.code for finding in findings], ["hover-affordance-missing"]
        )

    def test_a_change_outside_the_scaled_rectangle_still_reports_missing(self) -> None:
        left, top, width, height = self._scaled_box()
        findings = self._analyze(
            frame_scale=self.scale, hovered_box=(left + width + 20, top, width, height)
        )

        self.assertEqual(
            [finding.code for finding in findings], ["hover-affordance-missing"]
        )


class DisabledSearchToggleTests(unittest.TestCase):
    def setUp(self) -> None:
        self.music = observe(load(LANDING))
        self.my_stats = observe(load(MY_STATS))

    def test_the_recording_holds_a_disabled_toggle(self) -> None:
        toggle = next(
            item
            for item in load(MY_STATS)["elements"]
            if item.get("label") == SEARCH_TOGGLE_LABEL
        )

        self.assertIs(toggle["enabled"], False)
        self.assertEqual(toggle["role"], "toggle button")

    def test_an_enabled_toggle_is_offered_and_a_disabled_one_is_not(self) -> None:
        action = {"kind": "activate", "target_label": "My Stats"}

        offered = _trace_from_observations(action, self.my_stats, self.music)
        withheld = _trace_from_observations(action, self.music, self.my_stats)

        self.assertIn(SEARCH_TOGGLE_LABEL, offered.after_actionable_labels)
        self.assertNotIn(SEARCH_TOGGLE_LABEL, withheld.after_actionable_labels)

    def test_the_agents_own_trace_agrees_with_the_runners(self) -> None:
        action = {"kind": "activate", "target": {"label": "My Stats"}}

        trace = observation_to_trace(self.music, self.my_stats, action)

        self.assertNotIn(SEARCH_TOGGLE_LABEL, trace.after_actionable_labels)
        self.assertIn("Music", trace.after_actionable_labels)

    def test_the_section_search_audit_reads_a_disabled_toggle_as_unavailable(
        self,
    ) -> None:
        action = {"kind": "activate", "target_label": "My Stats"}
        trace = _trace_from_observations(action, self.music, self.my_stats)

        result = _audit_section_search(
            {"route_tokens": {}, "unsupported": ["My Stats"]}, [trace], {}
        )

        self.assertTrue(trace.state_changed)
        self.assertEqual(result["unsupported_search_disabled"], {"My Stats": True})

    def test_the_section_search_audit_fails_when_the_toggle_is_still_offered(
        self,
    ) -> None:
        action = {"kind": "activate", "target_label": "My Stats"}
        trace = _trace_from_observations(action, self.my_stats, self.music)

        result = _audit_section_search(
            {"route_tokens": {}, "unsupported": ["My Stats"]}, [trace], {}
        )

        self.assertIn(SEARCH_TOGGLE_LABEL, trace.after_actionable_labels)
        self.assertEqual(result["unsupported_search_disabled"], {"My Stats": False})

    def test_the_agent_notes_no_fake_search_affordance_for_a_disabled_toggle(
        self,
    ) -> None:
        session = AgentSession(seed=11)
        action = {"kind": "activate", "target": {"label": "My Stats"}}

        session._evaluate_transition_assertions(
            self.music, self.my_stats, action, None
        )

        self.assertNotIn(
            "agent-fake-search-affordance", {note.code for note in session.notes}
        )
        # Control arm: the same note still fires when the toggle is offered.
        session = AgentSession(seed=11)
        session._evaluate_transition_assertions(self.music, self.music, action, None)
        self.assertIn(
            "agent-fake-search-affordance", {note.code for note in session.notes}
        )


class ExplorerTargetChoiceTests(unittest.TestCase):
    EXPLORATION_STEPS = 11

    def setUp(self) -> None:
        self.mission = load_mission(EXPLORE_ROOT / "missions" / "first-time-exploration.json")
        self.raw = load(LANDING)

    def test_untouched_states_share_one_signature_despite_fresh_stamps(self) -> None:
        transport = StampingTransport(copy.deepcopy(self.raw))
        first = normalize_snapshot(transport.call("get_window_state", {}), state_id="a", captured_ms=0)
        second = normalize_snapshot(transport.call("get_window_state", {}), state_id="b", captured_ms=0)

        self.assertNotEqual(first.elements[1].actions, ())
        self.assertEqual(first.content_signature, second.content_signature)

    def test_a_changed_state_has_another_signature(self) -> None:
        changed = copy.deepcopy(self.raw)
        first = normalize_snapshot(self.raw, state_id="a", captured_ms=0)
        next(item for item in changed["elements"] if item.get("label") == "Queue")[
            "selected"
        ] = True

        self.assertNotEqual(
            first.content_signature,
            normalize_snapshot(changed, state_id="b", captured_ms=0).content_signature,
        )

    def test_the_explorer_does_not_activate_music_again_in_an_unchanged_state(
        self,
    ) -> None:
        executor = CuaExecutor(
            StampingTransport(copy.deepcopy(self.raw)),
            pid=1,
            window_id=2,
            session="recorded",
            settle_delays=(),
        )
        explorer = DeterministicExplorer(self.mission, 11)

        labels = []
        for _ in range(self.EXPLORATION_STEPS):
            action = explorer.propose(executor.observe())
            if action["kind"] == "activate":
                labels.append(action["target"]["label"])

        self.assertEqual(labels.count("Music"), 1)
        self.assertGreaterEqual(len(set(labels)), 8)


class ExplorerRevisitTests(unittest.TestCase):
    def test_a_section_seen_on_one_page_is_not_activated_again_on_the_next(self) -> None:
        mission = load_mission(EXPLORE_ROOT / "missions" / "first-time-exploration.json")
        explorer = DeterministicExplorer(mission, 11)
        recorded = observe(load(LANDING))

        labels = []
        for index in range(6):
            page = {**recorded, "state_signature": f"page-{index % 3}", "state_id": f"s{index}"}
            action = explorer.propose(page)
            labels.append(action["target"]["label"])

        # The landing page has Music selected, so it is never activated at all.
        self.assertEqual(labels.count("Music"), 0)
        self.assertEqual(labels.count("Queue"), 1)
        self.assertEqual(len(set(labels)), 6)


    def test_the_explorer_leaves_the_window_chrome_alone(self) -> None:
        mission = load_mission(EXPLORE_ROOT / "missions" / "first-time-exploration.json")
        explorer = DeterministicExplorer(mission, 11)
        recorded = observe(load(LANDING))
        self.assertTrue({"Close", "Minimise", "Maximise"} <= set(recorded["actionable_labels"]))

        labels = set()
        for index in range(11):
            page = {**recorded, "state_signature": f"page-{index}", "state_id": f"s{index}"}
            action = explorer.propose(page)
            labels.add(action["target"]["label"])

        self.assertEqual(labels & {"Close", "Minimise", "Maximise"}, set())


class ScrollSweepPageTests(unittest.TestCase):
    """Free exploration no longer parks on Music, so the sweep goes back to it."""

    def setUp(self) -> None:
        self.mission = load_mission(EXPLORE_ROOT / "missions" / "first-time-exploration.json")
        self.observation = observe(load(LANDING))

    def _first_workload_action(self, observation: dict) -> dict:
        explorer = DeterministicExplorer(self.mission, 11)
        action = explorer._next_workload_action("state", observation)
        assert action is not None
        return action

    def test_the_sweep_starts_on_the_music_list_when_it_is_selected(self) -> None:
        self.assertTrue(
            any(e["label"] == "Music" and e["selected"] for e in self.observation["elements"])
        )
        self.assertEqual(self._first_workload_action(self.observation)["kind"], "scroll")

    def test_the_sweep_returns_to_music_from_another_page(self) -> None:
        elsewhere = copy.deepcopy(self.observation)
        for element in elsewhere["elements"]:
            if element["label"] == "Music":
                element["selected"] = False

        action = self._first_workload_action(elsewhere)

        self.assertEqual(action["kind"], "activate")
        self.assertEqual(action["target"], {"label": "Music"})


class HoverSweepVisitTests(unittest.TestCase):
    WORKLOAD = {"kind": "hover-sweep", "sections": ["Music"], "min_targets_per_section": 1}

    def _audit(self, *, selected: tuple[str, ...]) -> dict:
        traces = [
            ActionTrace(
                action={"kind": "activate", "target_label": "Music"},
                after_selected_labels=selected,
                state_changed=False,
            ),
            ActionTrace(action={"kind": "hover", "target_label": "Shuffle"}),
        ]
        return _audit_hover_sweep(self.WORKLOAD, traces, {})

    def test_activating_the_page_already_showing_still_counts_as_a_visit(self) -> None:
        self.assertTrue(self._audit(selected=("Music",))["complete"])

    def test_an_activation_that_changed_nothing_and_selected_nothing_does_not(self) -> None:
        self.assertFalse(self._audit(selected=())["complete"])


class RestartWorkloadTests(unittest.TestCase):
    def setUp(self) -> None:
        mission = load_mission(EXPLORE_ROOT / "missions" / "first-time-exploration.json")
        self.explorer = DeterministicExplorer(mission, 11)
        self.explorer._workload_index = 1  # the restart workload
        self.observation = observe(load(LANDING))

    def test_the_selected_section_is_not_activated_again_before_the_search(self) -> None:
        first = self.explorer._next_workload_action("state", self.observation)

        self.assertEqual((first["kind"], first["target"]["label"]), ("activate", "Show search"))

    def test_another_page_goes_back_to_the_section_first(self) -> None:
        elsewhere = copy.deepcopy(self.observation)
        for element in elsewhere["elements"]:
            element["selected"] = element["selected"] and element["label"] != "Music"

        first = self.explorer._next_workload_action("state", elsewhere)

        self.assertEqual((first["kind"], first["target"]["label"]), ("activate", "Music"))


class CollapsedSidebarWorkloadTests(unittest.TestCase):
    """Free exploration may have collapsed the sidebar, which hides every section."""

    def setUp(self) -> None:
        self.mission = load_mission(EXPLORE_ROOT / "missions" / "first-time-exploration.json")
        self.open = observe(load(LANDING))
        self.collapsed = {
            **self.open,
            "actionable_labels": [
                label for label in self.open["actionable_labels"] if label != "Music"
            ],
            "elements": [e for e in self.open["elements"] if e["label"] != "Music"],
        }

    def _labels(self, workload_index: int, *observations: dict) -> list[tuple]:
        explorer = DeterministicExplorer(self.mission, 11)
        explorer._workload_index = workload_index
        actions = [explorer._next_workload_action("state", item) for item in observations]
        return [(item["kind"], item.get("target", {}).get("label")) for item in actions]

    def test_the_sidebar_is_opened_before_the_section_is_asked_for(self) -> None:
        elsewhere = copy.deepcopy(self.open)
        for element in elsewhere["elements"]:
            element["selected"] = element["selected"] and element["label"] != "Music"
        for index in (0, 1):  # scroll-sweep, restart
            with self.subTest(workload=self.mission.workloads[index]["kind"]):
                self.assertEqual(
                    self._labels(index, self.collapsed, elsewhere),
                    [("activate", "Toggle sidebar"), ("activate", "Music")],
                )

    def test_a_section_already_showing_is_not_activated_after_the_sidebar_opened(self) -> None:
        self.assertEqual(
            self._labels(0, self.collapsed, self.open),
            [("activate", "Toggle sidebar"), ("scroll", None)],
        )

    def test_the_toggle_is_tried_once_per_workload(self) -> None:
        self.assertEqual(
            self._labels(0, self.collapsed, self.collapsed),
            [("activate", "Toggle sidebar"), ("activate", "Music")],
        )

    def test_a_hover_sweep_opens_the_sidebar_before_it_counts_its_sections(self) -> None:
        workload = {"kind": "hover-sweep", "sections": ["Music"], "min_targets_per_section": 1}
        explorer = DeterministicExplorer(replace(self.mission, workloads=(workload,)), 11)

        first = explorer._next_workload_action("state", self.collapsed)
        explorer._next_workload_action("state", self.open)

        self.assertEqual(
            (first["kind"], first["target"]["label"]), ("activate", "Toggle sidebar")
        )
        self.assertEqual(explorer._hover_planned_sections, 2)


class ActionVocabularyTests(unittest.TestCase):
    """Every action name the 0.73 recording carries is classified."""

    def setUp(self) -> None:
        self.elements = load(LANDING)["elements"]

    def test_no_recorded_name_is_left_unclassified(self) -> None:
        names = {name for item in self.elements for name in unknown_action_names(item.get("actions"))}

        self.assertEqual(names, set())

    def test_headings_and_the_position_slider_offer_nothing_to_invoke(self) -> None:
        for item in self.elements:
            if item.get("role") in {"heading", "slider", "tree grid", "group"}:
                with self.subTest(role=item["role"], label=item.get("label")):
                    self.assertEqual(invocable_actions(item.get("actions")), ())

    def test_buttons_keep_their_click(self) -> None:
        clickable = [
            item
            for item in self.elements
            if item.get("role") in {"button", "toggle button"}
            and item.get("label")
            and item.get("actions")
        ]

        self.assertGreater(len(clickable), 10)
        self.assertTrue(all(invocable_actions(item.get("actions")) == ("click",) for item in clickable))

    def test_a_source_card_header_stays_invocable(self) -> None:
        # Measured on the same run: the card's header button carries `activate`.
        self.assertEqual(invocable_actions(["activate"]), ("activate",))
        self.assertEqual(unknown_action_names(["activate", "clear"]), ())


if __name__ == "__main__":
    unittest.main()

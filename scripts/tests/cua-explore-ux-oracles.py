#!/usr/bin/env python3
"""UX oracle and deterministic explorer tests for cua-explore."""

import dataclasses
import json
import pathlib
import sys
import unittest


REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
EXPLORE_ROOT = REPO_ROOT / "scripts" / "cua-explore"
FIXTURES = REPO_ROOT / "scripts" / "tests" / "fixtures"
sys.path.insert(0, str(EXPLORE_ROOT))

from protocol import load_mission  # noqa: E402
from oracles import ActionEvidence, Frame, OracleEngine  # noqa: E402
from explorer import DeterministicExplorer  # noqa: E402
from cua_explore_snapshots import element, snapshot  # noqa: E402
from oracles import normalize_snapshot  # noqa: E402


class UxOracleTests(unittest.TestCase):
    def setUp(self) -> None:
        self.engine = OracleEngine()

    def test_click_without_handler_is_distinct_from_occlusion(self) -> None:
        before = snapshot([element(1, "Retry")])
        after = snapshot([element(2, "Retry")], state_id="after")

        no_handler = self.engine.analyze(
            ActionEvidence.activate("Retry", dispatch="ax", effect="suspected_noop"),
            before,
            after,
        )
        occluded = self.engine.analyze(
            ActionEvidence.activate(
                "Retry", dispatch="px", effect="unverifiable", ax_probe_changed=True
            ),
            before,
            after,
        )

        self.assertIn("suspected-no-handler", {finding.code for finding in no_handler})
        self.assertIn("suspected-occlusion", {finding.code for finding in occluded})

    def test_actionable_element_outside_window_is_reported(self) -> None:
        state = snapshot([element(1, "Hidden Save", x=1300, y=20)])

        findings = self.engine.inspect_snapshot(state)

        self.assertIn("invisible-actionable", {finding.code for finding in findings})

    def test_an_action_inside_an_open_popup_is_visible(self) -> None:
        # A popover is its own window and its list can outgrow the main one.
        state = dataclasses.replace(
            snapshot([element(1, "Genre", x=300, y=900)]),
            popups=(Frame(250, 850, 200, 200),),
        )

        self.assertEqual(self.engine.inspect_snapshot(state), [])

    def test_an_action_outside_window_and_popup_is_still_reported(self) -> None:
        state = dataclasses.replace(
            # Beside the window, so it is not scrolled content below the fold.
            snapshot([element(1, "Genre", x=1500, y=300)]),
            popups=(Frame(250, 850, 200, 200),),
        )

        self.assertEqual(
            [finding.code for finding in self.engine.inspect_snapshot(state)],
            ["invisible-actionable"],
        )

    def test_an_action_only_grazing_a_popup_edge_is_still_reported(self) -> None:
        # Centre membership, not overlap: x 1250-1350 touches the popup at 1330-1530
        # but its centre is outside it, and it is beside the window.
        state = dataclasses.replace(
            snapshot([element(1, "Genre", x=1250, y=100, w=100)]),
            popups=(Frame(1330, 50, 200, 200),),
        )

        self.assertEqual(
            [finding.code for finding in self.engine.inspect_snapshot(state)],
            ["invisible-actionable"],
        )

    def test_an_off_screen_action_is_reported_once_across_steps(self) -> None:
        state = snapshot([element(1, "Hidden Save", x=1300, y=20)])
        other = snapshot(
            [element(1, "Hidden Save", x=1300, y=20), element(2, "Hidden Undo", x=1300, y=60)],
            state_id="later",
        )

        first = self.engine.inspect_snapshot(state)
        second = self.engine.inspect_snapshot(state)
        third = self.engine.inspect_snapshot(other)

        self.assertEqual(len(first), 1)
        self.assertEqual(second, [])
        self.assertEqual(
            [finding.evidence["element"] for finding in third], ["button|Hidden Undo|0"]
        )

    def test_a_default_selection_in_a_freshly_opened_panel_is_not_a_misroute(
        self,
    ) -> None:
        before = snapshot([element(1, "Toggle info panel")])
        after = snapshot(
            [
                element(1, "Toggle info panel"),
                element(2, "Up Next", role="row", selected=True),
            ],
            state_id="after",
        )

        findings = self.engine.analyze(
            ActionEvidence.activate("Toggle info panel", effect="confirmed"),
            before,
            after,
        )

        self.assertNotIn("misrouted-click", {finding.code for finding in findings})

    def test_an_existing_node_that_takes_the_activation_is_still_a_misroute(
        self,
    ) -> None:
        before = snapshot([element(1, "Play"), element(2, "Pause")])
        after = snapshot(
            [element(1, "Play"), element(2, "Pause", focused=True)], state_id="after"
        )

        findings = self.engine.analyze(
            ActionEvidence.activate("Play", effect="confirmed"), before, after
        )

        self.assertIn("misrouted-click", {finding.code for finding in findings})

    def test_a_control_scrolled_below_the_fold_is_not_invisible(self) -> None:
        # Verbatim from the 0.1.388 deck (hover-affordance-sweep, seed 29): the
        # window spans y 150-1150 and "Show more top tracks" sits at y=1160 inside
        # the My Stats scroller. It was reported on 25 consecutive steps.
        raw = json.loads(
            (FIXTURES / "deck-2026-12-07-stats-below-fold.json").read_text(
                encoding="utf-8"
            )
        )
        state = normalize_snapshot(raw, state_id="s", captured_ms=0)

        self.assertEqual(self.engine.inspect_snapshot(state), [])

    def test_a_control_below_the_window_with_no_scroller_is_still_invisible(
        self,
    ) -> None:
        # The control arm of the fold rule: a dialog's Save button or a bottom
        # action bar pushed past the window bottom has no scroller around it.
        page = element(1, "Dialog", role="group", x=0, y=0, w=1200, h=1000, parent_index=0)
        save = element(2, "Save", x=100, y=900, parent_index=1)
        state = snapshot([page, save])

        findings = self.engine.inspect_snapshot(state)

        self.assertEqual([item.code for item in findings], ["invisible-actionable"])

    def test_a_control_below_the_window_inside_a_scroll_pane_is_scrolled_content(
        self,
    ) -> None:
        pane = element(1, "List", role="scroll pane", x=0, y=0, w=1200, h=800, parent_index=0)
        item = element(2, "Show more", x=100, y=900, parent_index=1)
        state = snapshot([pane, item])

        self.assertEqual(self.engine.inspect_snapshot(state), [])

    def test_a_control_right_of_the_window_is_still_invisible_when_nothing_scrolls_it(
        self,
    ) -> None:
        # The control arm of the fold rule: only a vertical overflow that stays
        # within the window's own columns is scrolled content.
        state = snapshot([element(1, "Hidden Save", x=1500, y=900)])

        findings = self.engine.inspect_snapshot(state)

        self.assertEqual([item.code for item in findings], ["invisible-actionable"])

    def test_a_row_click_that_changes_nothing_visible_is_unobservable_not_dead(
        self,
    ) -> None:
        # AT-SPI reports a list row's `selected` as null, so selecting it leaves
        # the state signature alone (#1503): nothing visible changed, which is not
        # evidence that nothing happened.
        rows = [element(1, "Track A", role="row", actions=[]), element(2, "Track B", role="row", actions=[])]
        before = snapshot(rows)
        after = snapshot(
            [element(3, "Track A", role="row", actions=[]), element(4, "Track B", role="row", actions=[])],
            state_id="after",
        )

        findings = self.engine.analyze(
            ActionEvidence.activate("Track B", dispatch="px", effect="unverifiable"),
            before,
            after,
        )

        self.assertEqual([item.code for item in findings], ["row-selection-unobservable"])
        self.assertEqual(findings[0].severity, "info")

    def test_a_silent_row_click_does_not_owe_waiting_feedback_either(self) -> None:
        rows = [element(1, "Track A", role="row", actions=[])]
        before = snapshot(rows)
        after = snapshot([element(2, "Track A", role="row", actions=[])], state_id="after")

        findings = self.engine.analyze(
            ActionEvidence.activate(
                "Track A",
                dispatch="px",
                effect="unverifiable",
                first_change_ms=None,
                observation_ms=5000,
            ),
            before,
            after,
        )

        self.assertEqual([item.code for item in findings], ["row-selection-unobservable"])

    def test_a_row_that_offers_an_action_is_expected_to_react_to_a_click(self) -> None:
        # Control arm: a row with an invocable action (it opens or navigates) that
        # does nothing is not a selection the tree hides.
        before = snapshot([element(1, "Open me", role="row")])
        after = snapshot([element(2, "Open me", role="row")], state_id="after")

        findings = self.engine.analyze(
            ActionEvidence.activate("Open me", dispatch="px", effect="unverifiable"),
            before,
            after,
        )

        self.assertEqual([item.code for item in findings], ["click-no-visible-effect"])

    def test_only_a_pointer_click_on_a_row_can_be_a_plain_selection(self) -> None:
        # Control arm: the same silent row reached over the accessibility route.
        before = snapshot([element(1, "Track A", role="row", actions=[])])
        after = snapshot(
            [element(2, "Track A", role="row", actions=[])], state_id="after"
        )

        findings = self.engine.analyze(
            ActionEvidence.activate("Track A", dispatch="ax", effect="unverifiable"),
            before,
            after,
        )

        self.assertNotIn("row-selection-unobservable", {item.code for item in findings})

    def test_a_button_click_that_changes_nothing_is_still_reported(self) -> None:
        # The control arm: only a row's silence is unobservable.
        before = snapshot([element(1, "Refresh")])
        after = snapshot([element(2, "Refresh")], state_id="after")

        findings = self.engine.analyze(
            ActionEvidence.activate("Refresh", dispatch="px", effect="unverifiable"),
            before,
            after,
        )

        self.assertEqual([item.code for item in findings], ["click-no-visible-effect"])

    def test_a_snapshot_without_screenshot_dimensions_is_judged_by_the_window(
        self,
    ) -> None:
        # The settling probes are fetched without screenshot_out_file, so they
        # carry no screenshot_width/height. Reading that as a 0x0 window turned
        # every visible control into an "outside the visible window" error.
        state = snapshot(
            [element(1, "Add filter", x=260, y=110, visible=True)],
            width=None,
            height=None,
            window=(200, 50, 1200, 800),
        )

        findings = self.engine.inspect_snapshot(state)

        self.assertEqual([finding.code for finding in findings], [])

    def test_the_window_rectangle_is_read_in_screen_coordinates(self) -> None:
        # Element frames are screen coordinates: a child at the top-left window
        # corner reports the window's own origin. Comparing them against the
        # screenshot size would call the right-hand half of the window invisible.
        state = snapshot(
            [
                element(1, "Sidebar", x=200, y=50, visible=True),
                element(2, "Right edge", x=1350, y=60, visible=True),
            ],
            width=1200,
            height=800,
            window=(200, 50, 1200, 800),
        )

        findings = self.engine.inspect_snapshot(state)

        self.assertEqual([finding.code for finding in findings], [])

    def test_an_element_beyond_the_window_rectangle_is_still_reported(self) -> None:
        state = snapshot(
            [element(1, "Hidden Save", x=1500, y=60, visible=True)],
            width=1200,
            height=800,
            window=(200, 50, 1200, 800),
        )

        findings = self.engine.inspect_snapshot(state)

        self.assertEqual(
            [finding.code for finding in findings], ["invisible-actionable"]
        )

    def test_a_snapshot_without_any_geometry_is_not_judged(self) -> None:
        state = snapshot(
            [element(1, "Add filter", x=260, y=110, visible=True)],
            width=None,
            height=None,
            window=None,
        )

        findings = self.engine.inspect_snapshot(state)

        self.assertEqual([finding.code for finding in findings], [])

    def test_layout_shift_during_an_explicit_idle_probe_is_uninvited(self) -> None:
        before = snapshot(
            [element(1, "Search", x=900, y=10), element(2, "Track A", role="row", y=100)]
        )
        after = snapshot(
            [element(3, "Search", x=900, y=10), element(4, "Track A", role="row", y=100)],
            state_id="after",
        )
        settled_late = snapshot(
            [element(5, "Search", x=900, y=28), element(6, "Track A", role="row", y=124)],
            state_id="late",
        )

        findings = self.engine.analyze(
            ActionEvidence(kind="wait", expect_effect="none"),
            before,
            after,
            settled=[after, settled_late],
        )

        layout = [finding for finding in findings if finding.code == "uninvited-layout-shift"]
        self.assertEqual(len(layout), 1)
        self.assertEqual(layout[0].severity, "warning")

    def test_downward_scroll_catches_opposite_motion_and_lost_selection(self) -> None:
        before = snapshot(
            [
                element(1, "Track A", role="row", y=100, selected=True),
                element(2, "Track B", role="row", y=140),
            ]
        )
        after = snapshot(
            [
                element(3, "Track A", role="row", y=180, selected=False),
                element(4, "Track B", role="row", y=220),
            ],
            state_id="after",
        )

        findings = self.engine.analyze(
            ActionEvidence.scroll("down", amount=1, by="page"), before, after
        )
        codes = {finding.code for finding in findings}

        self.assertIn("wrong-scroll-direction", codes)
        self.assertIn("scroll-lost-selection", codes)

    def test_slow_action_without_status_is_a_warning_not_a_hard_verdict(self) -> None:
        before = snapshot([element(1, "Refresh")])
        after = snapshot([element(2, "Refresh")], state_id="after")

        findings = self.engine.analyze(
            ActionEvidence(
                kind="type",
                target_label="Refresh",
                effect="confirmed",
                elapsed_ms=5,
                observation_ms=1400,
                first_change_ms=None,
            ),
            before,
            after,
        )
        waiting = [finding for finding in findings if finding.code == "missing-waiting-feedback"]

        self.assertEqual(len(waiting), 1)
        self.assertEqual(waiting[0].severity, "warning")
        self.assertFalse(waiting[0].blocks_gate)

    def test_offline_transition_keeps_local_music_reachable(self) -> None:
        before = snapshot([element(1, "Music"), element(2, "Podcasts")])
        after = snapshot([element(3, "Podcasts")], state_id="after")

        findings = self.engine.analyze(
            ActionEvidence.connectivity("offline"), before, after
        )

        self.assertIn("offline-broke-local-music", {finding.code for finding in findings})

    def test_offline_continuity_uses_the_settled_projected_state(self) -> None:
        before = snapshot([element(1, "Music"), element(2, "Podcasts")])
        immediate = snapshot(
            [element(3, "Music"), element(4, "Podcasts")], state_id="immediate"
        )
        projected = snapshot([element(5, "Podcasts")], state_id="projected")

        findings = self.engine.analyze(
            ActionEvidence.connectivity("offline"),
            before,
            immediate,
            settled=[immediate, projected],
        )

        self.assertIn("offline-broke-local-music", {finding.code for finding in findings})

    def test_progress_surface_prevents_missing_waiting_false_positive(self) -> None:
        before = snapshot([element(1, "Refresh")])
        after = snapshot(
            [element(2, "Refresh"), element(3, "Scanning library", role="progress bar")],
            state_id="after",
        )

        findings = self.engine.analyze(
            ActionEvidence.activate(
                "Refresh", effect="confirmed", elapsed_ms=1400, first_change_ms=None
            ),
            before,
            after,
        )

        self.assertNotIn("missing-waiting-feedback", {finding.code for finding in findings})

    def test_expected_resize_does_not_use_the_settled_layout_shift_oracle(self) -> None:
        before = snapshot([element(1, "Search", x=900, y=10)])
        after = snapshot([element(2, "Search", x=500, y=10)], state_id="after", width=720)

        findings = self.engine.analyze(
            ActionEvidence(kind="resize"), before, after, settled=[]
        )

        self.assertNotIn("uninvited-layout-shift", {finding.code for finding in findings})


class DeterministicExplorerTests(unittest.TestCase):
    def setUp(self) -> None:
        self.mission = load_mission(
            EXPLORE_ROOT / "missions" / "first-time-exploration.json"
        )
        self.observation = {
            "schema_version": 1,
            "state_id": "state-1",
            "actionable_labels": [
                "Music",
                "Queue",
                "Search all fields",
                "Delete Library",
            ],
            "state_signature": "alpha",
        }

    def test_same_seed_and_history_produce_the_same_action(self) -> None:
        left = DeterministicExplorer(self.mission, seed=42)
        right = DeterministicExplorer(self.mission, seed=42)

        self.assertEqual(left.propose(self.observation), right.propose(self.observation))

    def test_explorer_never_activates_destructive_or_forbidden_targets(self) -> None:
        explorer = DeterministicExplorer(self.mission, seed=7)
        actions = []
        observation = dict(self.observation)
        for index in range(12):
            observation["state_id"] = f"state-{index}"
            observation["state_signature"] = f"state-{index % 3}"
            actions.append(explorer.propose(observation))

        activated = {
            action.get("target", {}).get("label")
            for action in actions
            if action.get("kind") == "activate"
        }
        self.assertNotIn("Delete Library", activated)
        self.assertTrue({"Music", "Queue"} & activated)

    def test_a_section_row_that_is_already_selected_is_not_activated(self) -> None:
        # The app opens on Music. Activating the row that is already selected
        # changes nothing and was booked as a suspected-no-handler at step 1.
        explorer = DeterministicExplorer(self.mission, seed=7)
        observation = {
            **self.observation,
            "actionable_labels": ["Music", "Queue"],
            "elements": [
                {"label": "Music", "selected": True},
                {"label": "Queue", "selected": False},
            ],
        }

        action = explorer.propose(observation)

        self.assertEqual(action["kind"], "activate")
        self.assertEqual(action["target"]["label"], "Queue")

    def test_pointer_mission_uses_real_pixel_dispatch(self) -> None:
        mission = load_mission(
            EXPLORE_ROOT / "missions" / "pointer-layout-reachability.json"
        )
        explorer = DeterministicExplorer(mission, seed=7)
        observation = {
            "schema_version": 1,
            "state_id": "state-1",
            "actionable_labels": ["Retry"],
            "state_signature": "alpha",
        }

        action = explorer.propose(observation)

        self.assertEqual(action["kind"], "activate")
        self.assertEqual(action["dispatch"], "px")

    @staticmethod
    def _pointer_element(label, *, actions, trusted):
        return {
            "label": label,
            "role": "push button",
            "actions": actions,
            "geometry_trusted": trusted,
            "frame": {"x": 0, "y": 0, "width": 1200, "height": 800},
        }

    def _pointer_observation(self, elements):
        return {
            "schema_version": 1,
            "state_id": "state-1",
            "actionable_labels": [item["label"] for item in elements],
            "state_signature": "alpha",
            "elements": elements,
        }

    def test_pointer_mission_never_clicks_a_placeholder_frame(self) -> None:
        mission = load_mission(
            EXPLORE_ROOT / "missions" / "pointer-layout-reachability.json"
        )
        explorer = DeterministicExplorer(mission, seed=7)
        observation = self._pointer_observation(
            [self._pointer_element("Retry", actions=["click"], trusted=False)]
        )

        action = explorer.propose(observation)

        # Its frame is the window-origin placeholder, so the semantic route is
        # the only one that can reach the element it names.
        self.assertEqual(action["target"], {"label": "Retry"})
        self.assertEqual(action["dispatch"], "ax")

    def test_pointer_mission_skips_a_placeholder_target_it_has_no_action_for(
        self,
    ) -> None:
        mission = load_mission(
            EXPLORE_ROOT / "missions" / "pointer-layout-reachability.json"
        )
        explorer = DeterministicExplorer(mission, seed=7)
        observation = self._pointer_observation(
            [
                self._pointer_element("Ghost", actions=[], trusted=False),
                self._pointer_element("Solid", actions=[], trusted=True),
            ]
        )

        actions = [explorer.propose(observation) for _ in range(2)]

        self.assertEqual(actions[0]["target"], {"label": "Solid"})
        self.assertEqual(actions[0]["dispatch"], "px")
        self.assertNotIn(
            "Ghost",
            [item.get("target", {}).get("label") for item in actions],
        )
        skipped = [
            item for item in explorer.dispatch_policy["targets"] if item.get("skipped")
        ]
        self.assertEqual([item["target"] for item in skipped], ["Ghost"])
        # Nothing was dispatched on a different route, so none is claimed.
        self.assertEqual(explorer.dispatch_policy["declared"], "px")
        self.assertEqual(explorer.dispatch_policy["effective"], "px")

    def test_builtin_mission_schedules_every_declared_workload_before_finish(self) -> None:
        explorer = DeterministicExplorer(self.mission, seed=7)
        actions = []
        for index in range(40):
            action = explorer.propose(
                {
                    "schema_version": 1,
                    "state_id": f"state-{index}",
                    "actionable_labels": ["Music", "Queue"],
                    "state_signature": f"signature-{index}",
                }
            )
            actions.append(action)
            if action["kind"] == "finish":
                break

        completed = [
            action["workload_index"]
            for action in actions
            if action["kind"] == "complete-workload"
        ]
        self.assertEqual(completed, list(range(len(self.mission.workloads))))
        self.assertIn("restart", {action["kind"] for action in actions})
        self.assertEqual(actions[-1]["kind"], "finish")

    def test_offline_mission_requires_a_reasoning_agent_and_audited_checkpoints(self) -> None:
        mission = load_mission(EXPLORE_ROOT / "missions" / "offline-recovery.json")
        self.assertIn("complete-workload", mission.capabilities)
        self.assertEqual(
            mission.workloads[0]["source_tokens"],
            {
                "Podcasts": "PODCAST_ONLY_NEEDLE",
                "YouTube": "YOUTUBE_ONLY_NEEDLE",
                "Radio": "RADIO_ONLY_NEEDLE",
            },
        )


if __name__ == "__main__":
    unittest.main()

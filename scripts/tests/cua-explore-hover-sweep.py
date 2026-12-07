#!/usr/bin/env python3
"""Display-free tests for the hover affordance sweep: protocol, explorer, audit, mission."""

from __future__ import annotations

import dataclasses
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

from explorer import (  # noqa: E402
    CURRENT_VIEW_SECTION,
    DeterministicExplorer,
    MAX_HOVER_TARGETS_PER_SECTION,
)
from protocol import ContractError, load_mission  # noqa: E402
from section_handles import section_handle  # noqa: E402
from workload_audit import ActionTrace, audit_action_workload  # noqa: E402


class HoverSweepProtocolTests(unittest.TestCase):
    def test_hover_sweep_workload_rejects_an_empty_section_list(self) -> None:
        raw = self._mission_raw()
        raw["workloads"][0]["sections"] = []

        with self.assertRaisesRegex(ContractError, "sections must be a non-empty list"):
            self._load(raw)

    def test_hover_sweep_workload_rejects_unknown_fields(self) -> None:
        raw = self._mission_raw()
        raw["workloads"][0]["surprise"] = True

        with self.assertRaisesRegex(ContractError, "unknown hover-sweep workload field"):
            self._load(raw)

    def _mission_raw(self):
        return json.loads(
            (EXPLORE_ROOT / "missions" / "hover-affordance-sweep.json").read_text(
                encoding="utf-8"
            )
        )

    def _load(self, raw):
        with tempfile.TemporaryDirectory() as directory:
            path = pathlib.Path(directory) / "mission.json"
            path.write_text(json.dumps(raw), encoding="utf-8")
            return load_mission(path)


class HoverSweepExplorerTests(unittest.TestCase):
    def setUp(self) -> None:
        self.mission = load_mission(
            EXPLORE_ROOT / "missions" / "hover-affordance-sweep.json"
        )
        self.explorer = DeterministicExplorer(self.mission, 1)

    def test_hover_sweep_explorer_activates_every_section_before_hovering_it(self) -> None:
        actions = self._drive(
            [self._element("First"), self._element("Second", x=40)]
        )
        workload = self.mission.workloads[0]

        for section in workload["sections"]:
            handle = section_handle(workload, self.mission.fixture_tokens, section)
            activate = next(
                index
                for index, action in enumerate(actions)
                if action["kind"] == "activate"
                and action["target"]["label"] == handle
            )
            hovers = [
                index
                for index, action in enumerate(actions)
                if action["kind"] == "hover"
                and action.get("section_for_test") == section
            ]
            self.assertTrue(hovers)
            self.assertLess(activate, min(hovers))

    def test_hover_sweep_explorer_hovers_only_actionable_enabled_visible_elements(self) -> None:
        actions = self._drive(
            [
                self._element("Good"),
                self._element("Disabled", enabled=False),
                self._element("Hidden", visible=False),
                self._element("Passive", actionable=False),
                self._element("Row", role="row"),
            ]
        )

        labels = {action["target"]["label"] for action in actions if action["kind"] == "hover"}
        # Rows answer softly; disabled, hidden and passive elements are skipped.
        self.assertEqual(labels, {"Good", "Row"})

    def test_hover_sweep_explorer_caps_targets_per_section(self) -> None:
        elements = [self._element(f"Button {index}", y=index) for index in range(40)]

        actions = self._drive(elements)

        limit = self.explorer.hover_budget_per_section(
            len(self.mission.workloads[0]["sections"]) + 1
        )
        self.assertLessEqual(limit, MAX_HOVER_TARGETS_PER_SECTION)
        for entry in self.explorer.hover_coverage:
            self.assertLessEqual(entry["hovered"], limit)
        self.assertEqual(self.explorer.hover_coverage[0]["hovered"], limit)

    def test_hover_sweep_explorer_accepts_the_drivers_own_role_spelling(self) -> None:
        # Measured: cua-driver reports "push button" where the mission lists
        # "button". Matching the mission list literally produced 0 hovers.
        actions = self._drive(
            [
                self._element("Shuffle", role="push button"),
                self._element("Play (Space)", role="push button", y=20),
            ]
        )

        labels = {
            action["target"]["label"] for action in actions if action["kind"] == "hover"
        }
        self.assertEqual(labels, {"Shuffle", "Play (Space)"})

    def test_hover_sweep_explorer_skips_elements_without_measured_geometry(self) -> None:
        actions = self._drive(
            [
                self._element("Solid", role="push button"),
                self._element("Placeholder", role="push button", y=20, geometry=False),
            ]
        )

        labels = {
            action["target"]["label"] for action in actions if action["kind"] == "hover"
        }
        self.assertEqual(labels, {"Solid"})

    def test_hover_sweep_explorer_records_what_it_covered_and_what_it_left(
        self,
    ) -> None:
        elements = [
            self._element(f"Button {index}", role="push button", y=index)
            for index in range(40)
        ]
        elements.append(
            self._element("Placeholder", role="push button", y=99, geometry=False)
        )

        self._drive(elements)

        first = self.explorer.hover_coverage[0]
        self.assertEqual(first["section"], CURRENT_VIEW_SECTION)
        limit = self.explorer.hover_budget_per_section(
            len(self.mission.workloads[0]["sections"]) + 1
        )
        self.assertEqual(first["candidates"], 40)
        self.assertEqual(first["hovered"], limit)
        self.assertEqual(first["skipped_budget"], 40 - limit)
        self.assertEqual(first["skipped_without_geometry"], 1)

    def _propose_until_hover(self, observation):
        for index in range(self.mission.budgets.actions):
            action = self.explorer.propose(
                {**observation, "state_id": f"s-{index}", "state_signature": f"sig-{index}"}
            )
            if action["kind"] == "hover":
                return action
        self.fail("the sweep never proposed a hover")

    def test_a_queued_hover_whose_label_vanished_is_dropped_and_counted(self) -> None:
        elements = [
            self._element(label, role="push button", y=index)
            for index, label in enumerate(("Alpha", "Bravo", "Charlie"))
        ]
        labels = [item["label"] for item in elements]
        observation = {"elements": elements, "actionable_labels": labels}
        first = self._propose_until_hover(observation)
        self.assertEqual(first["target"]["label"], "Alpha")

        # Bravo disappears (a popover closed, a row was replaced) while it waits.
        shrunk = {
            "elements": elements,
            "actionable_labels": [label for label in labels if label != "Bravo"],
        }
        second = self.explorer.propose({**shrunk, "state_id": "s-x", "state_signature": "x"})

        self.assertEqual(second["kind"], "hover")
        self.assertEqual(second["target"]["label"], "Charlie")
        entry = self.explorer.hover_coverage[0]
        self.assertEqual(entry["skipped_vanished"], 1)
        self.assertEqual(entry["hovered"], 2)
        self.assertEqual(entry["candidates"], 3)

    def test_a_queue_that_vanished_completely_moves_on_to_the_next_section(self) -> None:
        elements = [
            self._element("Alpha", role="push button", y=0),
            self._element("Bravo", role="push button", y=1),
        ]
        observation = {"elements": elements, "actionable_labels": ["Alpha", "Bravo"]}
        self._propose_until_hover(observation)
        # Bravo is still queued and nothing on screen is reachable any more. The
        # sweep carries on to its next section; it neither hovers a ghost nor
        # falls back to free exploration.
        workload = self.mission.workloads[0]
        handle = section_handle(workload, self.mission.fixture_tokens, workload["sections"][0])
        gone = {"elements": [], "actionable_labels": [handle]}

        action = self.explorer.propose({**gone, "state_id": "s-y", "state_signature": "y"})

        self.assertEqual(action["kind"], "activate")
        self.assertEqual(action["target"]["label"], handle)
        self.assertEqual(self.explorer.hover_coverage[0]["skipped_vanished"], 1)
        self.assertEqual(self.explorer.hover_coverage[0]["hovered"], 1)

    def test_a_small_budget_lowers_the_cap_instead_of_overrunning(self) -> None:
        mission = dataclasses.replace(
            self.mission,
            budgets=dataclasses.replace(self.mission.budgets, actions=30),
        )
        explorer = DeterministicExplorer(mission, 1)
        sections = len(mission.workloads[0]["sections"])

        self.assertLess(explorer.hover_budget_per_section(sections), 28)
        self.assertGreaterEqual(explorer.hover_budget_per_section(sections), 1)

    def test_the_coverage_reaches_the_evidence(self) -> None:
        from report import RunReport

        elements = [
            self._element(f"Button {index}", role="push button", y=index)
            for index in range(40)
        ]
        self._drive(elements)

        with tempfile.TemporaryDirectory() as directory:
            output = pathlib.Path(directory)
            report = RunReport(
                output,
                mission_id="hover-affordance-sweep",
                profile="mixed-sources-128",
                seed=1,
                commit="abc",
            )
            report.set_hover_coverage(self.explorer.hover_coverage)
            summary = report.write()

            # Entry view plus seven sections, each capped by the budget.
            limit = self.explorer.hover_budget_per_section(
                len(self.mission.workloads[0]["sections"]) + 1
            )
            self.assertEqual(summary["hover_candidates"], 40 * 8)
            self.assertEqual(summary["hover_reached"], limit * 8)
            written = (output / "report.md").read_text(encoding="utf-8")
            self.assertIn("Hover coverage", written)
            self.assertIn("0 vanished before the hover", written)

    def _drive(self, elements):
        """Go through propose(), the way the runner does.

        Calling the private workload method directly used to hide the warm-up
        gate and let these tests pass while a real run never reached a hover.
        """
        workload = self.mission.workloads[0]
        sections = list(workload["sections"])
        # The accessible name that opens each section: its own, except where the
        # mission maps it to a fixture token (Playlists opens through a playlist).
        handles = {
            section_handle(workload, self.mission.fixture_tokens, section): section
            for section in sections
        }
        actions = []
        current_section = None
        observation = {
            "state_id": "s-0",
            "state_signature": "sig-0",
            "elements": elements,
            "actionable_labels": [item["label"] for item in elements] + list(handles),
        }
        for index in range(self.mission.budgets.actions):
            action = self.explorer.propose(observation)
            self.assertIsNotNone(action)
            if action["kind"] == "activate" and action["target"]["label"] in handles:
                current_section = handles[action["target"]["label"]]
            if action["kind"] == "hover":
                action = {**action, "section_for_test": current_section}
            actions.append(action)
            observation = {
                **observation,
                "state_id": f"s-{index + 1}",
                "state_signature": f"sig-{index + 1}",
            }
            if action["kind"] == "finish":
                break
        return actions

    def _element(
        self,
        label,
        *,
        role="button",
        x=10,
        y=10,
        enabled=True,
        visible=True,
        actionable=True,
        geometry=True,
    ):
        return {
            "label": label,
            "role": role,
            "enabled": enabled,
            "visible": visible,
            "actionable": actionable,
            "geometry_trusted": geometry,
            "frame": {"x": x, "y": y, "width": 20, "height": 20},
        }


class HoverSweepAuditTests(unittest.TestCase):
    def test_hover_sweep_audit_requires_one_measured_hover_per_section(self) -> None:
        workload = self._workload(minimum=1)
        traces = [
            self._activate("Music"),
            self._hover("Play", ("hover-unmeasurable",)),
        ]

        audit = audit_action_workload(0, workload, traces)

        self.assertFalse(audit["complete"])
        self.assertEqual(audit["hovered_per_section"]["Music"], 1)
        self.assertEqual(audit["measured_per_section"]["Music"], 0)

    def test_hover_sweep_audit_names_element_and_section_for_every_finding(self) -> None:
        workload = self._workload(minimum=1)
        traces = [
            self._activate("Music"),
            self._hover("Play", ("hover-affordance-missing",)),
        ]

        audit = audit_action_workload(0, workload, traces)

        self.assertTrue(audit["complete"])
        self.assertEqual(
            audit["hover_findings"],
            [
                {
                    "section": "Music",
                    "label": "Play",
                    "role": "button",
                    "codes": ["hover-affordance-missing"],
                }
            ],
        )

    def _workload(self, minimum):
        return {
            "kind": "hover-sweep",
            "sections": ["Music"],
            "min_targets_per_section": minimum,
            "roles": ["button"],
        }

    def _activate(self, section):
        return ActionTrace(
            action={"kind": "activate", "target_label": section},
            state_changed=True,
        )

    def _hover(self, label, codes):
        return ActionTrace(
            action={"kind": "hover", "target_label": label},
            after_roles=((label, "button"),),
            finding_codes=codes,
        )


class HoverSweepMissionTests(unittest.TestCase):
    def test_hover_sweep_mission_validates_and_is_listed_by_the_runner(self) -> None:
        mission = load_mission(
            EXPLORE_ROOT / "missions" / "hover-affordance-sweep.json"
        )

        self.assertEqual(mission.mission_id, "hover-affordance-sweep")
        self.assertEqual(mission.agent, "optional")


if __name__ == "__main__":
    unittest.main()

#!/usr/bin/env python3
"""Mission, gateway, fixture-profile, external-agent and replay tests for cua-explore."""

import json
import pathlib
import sys
import tempfile
import unittest
from unittest import mock


REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
EXPLORE_ROOT = REPO_ROOT / "scripts" / "cua-explore"
sys.path.insert(0, str(EXPLORE_ROOT))

from protocol import ActionGateway, ContractError, load_mission  # noqa: E402
import fixtures  # noqa: E402
from fixtures import FixtureError, build_plan, validate_scratch_root  # noqa: E402
from agent_adapter import AgentError, ExternalAgent  # noqa: E402
from report import RunReport, confirm_findings, minimize_actions  # noqa: E402
from runner import app_launch_argv  # noqa: E402


class AppLaunchArgvTests(unittest.TestCase):
    def test_app_launch_argv_keeps_a_private_network_namespace(self) -> None:
        argv = app_launch_argv(pathlib.Path("/fixture/reprise"))

        self.assertIn("--net", argv)

    def test_app_launch_argv_does_not_map_root_because_dbus_external_auth_rejects_it(
        self,
    ) -> None:
        argv = app_launch_argv(pathlib.Path("/fixture/reprise"))

        self.assertIn("--map-current-user", argv)
        self.assertNotIn("--map-root-user", argv)

    def test_app_launch_argv_puts_the_binary_after_the_argument_separator(self) -> None:
        binary = pathlib.Path("/fixture/reprise")
        argv = app_launch_argv(binary)

        self.assertEqual(argv[-2:], ["--", str(binary)])


class MissionContractTests(unittest.TestCase):
    def setUp(self) -> None:
        self.mission_path = EXPLORE_ROOT / "missions" / "large-library-stress.json"

    def test_large_library_mission_pins_stress_and_batch_boundaries(self) -> None:
        mission = load_mission(self.mission_path)

        self.assertEqual(mission.profile, "stress-100k")
        self.assertEqual(mission.persona, "experienced library power user")
        self.assertEqual(mission.budgets.actions, 130)
        self.assertIn("feedback", mission.oracles)
        self.assertIn("layout-shift", mission.oracles)
        self.assertIn("pointer-reachability", mission.oracles)
        workloads = {workload["kind"]: workload for workload in mission.workloads}
        self.assertEqual(workloads["batch-edit"]["selection_count"], 512)
        self.assertGreaterEqual(workloads["sort-cycle"]["repetitions"], 20)
        self.assertGreaterEqual(len(workloads["combined-filter"]["facets"]), 3)

    def test_unknown_mission_fields_fail_closed(self) -> None:
        raw = json.loads(self.mission_path.read_text(encoding="utf-8"))
        raw["shell"] = "rm -rf /"
        with tempfile.TemporaryDirectory() as directory:
            path = pathlib.Path(directory) / "mission.json"
            path.write_text(json.dumps(raw), encoding="utf-8")
            with self.assertRaisesRegex(ContractError, "unknown mission field"):
                load_mission(path)

    def test_a_restart_that_keeps_the_search_needs_a_known_search_token(self) -> None:
        source = EXPLORE_ROOT / "missions" / "first-time-exploration.json"
        for token in (None, "NO_SUCH_TOKEN"):
            raw = json.loads(source.read_text(encoding="utf-8"))
            restart = next(item for item in raw["workloads"] if item["kind"] == "restart")
            restart["search_token"] = token
            with self.subTest(token=token), tempfile.TemporaryDirectory() as directory:
                path = pathlib.Path(directory) / "mission.json"
                path.write_text(json.dumps(raw), encoding="utf-8")
                with self.assertRaisesRegex(ContractError, "restart search"):
                    load_mission(path)

    def test_every_supplied_mission_has_a_valid_persona_contract(self) -> None:
        missions = [load_mission(path) for path in sorted((EXPLORE_ROOT / "missions").glob("*.json"))]

        self.assertEqual(
            {mission.mission_id for mission in missions},
            {
                "first-time-exploration",
                "hover-affordance-sweep",
                "large-library-stress",
                "offline-recovery",
                "pointer-layout-reachability",
                "section-search-isolation",
            },
        )
        self.assertTrue(all(mission.persona for mission in missions))


class ActionGatewayTests(unittest.TestCase):
    def setUp(self) -> None:
        self.mission = load_mission(
            EXPLORE_ROOT / "missions" / "first-time-exploration.json"
        )
        self.gateway = ActionGateway(self.mission)
        self.observation = {
            "schema_version": 1,
            "state_id": "state-4",
            "actionable_labels": ["Music", "Search all fields", "Retry"],
        }

    def test_semantic_action_is_bound_to_the_fresh_observation(self) -> None:
        action = self.gateway.accept(
            {
                "schema_version": 1,
                "state_id": "state-4",
                "kind": "activate",
                "target": {"label": "Music"},
                "dispatch": "ax",
                "expect_effect": "required",
            },
            self.observation,
        )

        self.assertEqual(action.target_label, "Music")
        self.assertEqual(action.dispatch, "ax")

    def test_stale_or_unknown_targets_are_rejected(self) -> None:
        for state_id, label, message in [
            ("state-3", "Music", "stale observation"),
            ("state-4", "Delete Library", "not actionable"),
        ]:
            with self.subTest(state_id=state_id, label=label):
                with self.assertRaisesRegex(ContractError, message):
                    self.gateway.accept(
                        {
                            "schema_version": 1,
                            "state_id": state_id,
                            "kind": "activate",
                            "target": {"label": label},
                        },
                        self.observation,
                    )

    def test_forbidden_destructive_targets_are_rejected_for_external_agents(self) -> None:
        observation = {
            **self.observation,
            "actionable_labels": [*self.observation["actionable_labels"], "Delete Library"],
        }
        with self.assertRaisesRegex(ContractError, "forbidden target"):
            self.gateway.accept(
                {
                    "schema_version": 1,
                    "state_id": "state-4",
                    "kind": "activate",
                    "target": {"label": "Delete Library"},
                },
                observation,
            )

    def test_text_actions_accept_fixture_tokens_not_raw_text_or_urls(self) -> None:
        accepted = self.gateway.accept(
            {
                "schema_version": 1,
                "state_id": "state-4",
                "kind": "type",
                "target": {"label": "Search all fields"},
                "fixture_token": "SEARCH_NEEDLE",
            },
            self.observation,
        )
        self.assertEqual(accepted.fixture_token, "SEARCH_NEEDLE")

        for unsafe in [
            {"text": "anything"},
            {"fixture_token": "https://outside.example"},
            {"fixture_token": "SHELL_COMMAND"},
        ]:
            action = {
                "schema_version": 1,
                "state_id": "state-4",
                "kind": "type",
                "target": {"label": "Search all fields"},
                **unsafe,
            }
            with self.assertRaises(ContractError):
                self.gateway.accept(action, self.observation)

    def test_budget_exhaustion_fails_closed(self) -> None:
        self.gateway._accepted_actions = self.mission.budgets.actions
        with self.assertRaisesRegex(ContractError, "action budget exhausted"):
            self.gateway.accept(
                {
                    "schema_version": 1,
                    "state_id": "state-4",
                    "kind": "finish",
                    "reason": "done",
                },
                self.observation,
            )


class FixtureProfileTests(unittest.TestCase):
    def test_stress_profile_combines_a_large_catalog_with_real_batch_files(self) -> None:
        plan = build_plan("stress-100k")

        self.assertEqual(plan.track_count, 100_000)
        self.assertEqual(plan.writable_track_count, 512)
        self.assertTrue(plan.generated_metadata_only)
        self.assertIn("genre", plan.metadata_dimensions)
        self.assertIn("rating", plan.metadata_dimensions)

    def test_writable_profile_keeps_every_batch_target_disposable(self) -> None:
        plan = build_plan("writable-512")

        self.assertEqual(plan.track_count, 512)
        self.assertEqual(plan.writable_track_count, 512)
        self.assertTrue(plan.all_paths_disposable)

    def test_fixture_root_rejects_existing_and_real_user_locations(self) -> None:
        for unsafe in [
            pathlib.Path.home() / "Music",
            pathlib.Path.home() / ".local" / "share" / "reprise",
            REPO_ROOT,
        ]:
            with self.subTest(path=unsafe):
                with self.assertRaises(FixtureError):
                    validate_scratch_root(unsafe)

        with tempfile.TemporaryDirectory(prefix="reprise-cua-explore-existing-") as directory:
            with self.assertRaisesRegex(FixtureError, "already exists"):
                validate_scratch_root(pathlib.Path(directory))

        unsafe_child = REPO_ROOT / "reprise-cua-explore-unsafe"
        with self.assertRaisesRegex(FixtureError, "protected"):
            validate_scratch_root(unsafe_child)

    def test_fixture_root_inside_a_checkout_under_the_scratch_cache_is_protected(self) -> None:
        # Throwaway clones live under ~/.cache/reprise-scratch/, so the checkout
        # itself sits inside an approved scratch base there.
        with mock.patch.object(fixtures, "CACHE_SCRATCH_BASE", REPO_ROOT.parent):
            with self.assertRaisesRegex(FixtureError, "protected"):
                validate_scratch_root(REPO_ROOT / "reprise-cua-explore-unsafe")

            sibling = REPO_ROOT.parent / "reprise-cua-explore-sibling-of-checkout"
            self.assertEqual(validate_scratch_root(sibling), sibling.resolve())

        own_scratch = fixtures.WORKTREE_SCRATCH_BASE / "reprise-cua-explore-own"
        self.assertEqual(validate_scratch_root(own_scratch), own_scratch.resolve())


class ExternalAgentTests(unittest.TestCase):
    def test_jsonl_agent_receives_a_bounded_task_and_returns_one_action(self) -> None:
        program = (
            "import json,sys; request=json.loads(sys.stdin.readline()); "
            "print(json.dumps({'schema_version':1,'state_id':"
            "request['observation']['state_id'],'kind':'finish','reason':'done'}), flush=True)"
        )
        with ExternalAgent([sys.executable, "-c", program], timeout_seconds=1) as agent:
            action = agent.propose(
                {"id": "bounded", "goal": "Explore", "budgets": {"actions": 2}},
                {"state_id": "state-9", "actionable_labels": []},
                [],
            )

        self.assertEqual(action["state_id"], "state-9")
        self.assertEqual(action["kind"], "finish")

    def test_external_agent_receives_the_disposable_home(self) -> None:
        program = (
            "import json,os,sys; request=json.loads(sys.stdin.readline()); "
            "print(json.dumps({'state_id':request['observation']['state_id'],"
            "'home':os.environ.get('HOME')}), flush=True)"
        )
        with tempfile.TemporaryDirectory() as directory:
            private_home = pathlib.Path(directory)
            with ExternalAgent(
                [sys.executable, "-c", program],
                timeout_seconds=1,
                private_home=private_home,
            ) as agent:
                action = agent.propose(
                    {"id": "bounded"}, {"state_id": "state-9"}, []
                )

        self.assertEqual(action["home"], str(private_home))
        self.assertNotEqual(action["home"], str(pathlib.Path.home()))

    def test_malformed_or_silent_agent_fails_closed(self) -> None:
        malformed = "import sys; sys.stdin.readline(); print('not-json', flush=True)"
        with ExternalAgent([sys.executable, "-c", malformed], timeout_seconds=1) as agent:
            with self.assertRaisesRegex(AgentError, "invalid JSON"):
                agent.propose({"id": "bounded"}, {"state_id": "s"}, [])

        silent = "import sys,time; sys.stdin.readline(); time.sleep(1)"
        with ExternalAgent([sys.executable, "-c", silent], timeout_seconds=0.05) as agent:
            with self.assertRaisesRegex(AgentError, "timed out"):
                agent.propose({"id": "bounded"}, {"state_id": "s"}, [])


class ReplayAndReportTests(unittest.TestCase):
    def test_confirmation_requires_the_same_finding_in_two_fresh_profiles(self) -> None:
        finding = {
            "code": "suspected-no-handler",
            "severity": "error",
            "evidence": {"target": "Retry"},
        }

        self.assertEqual(confirm_findings([[finding], []]), [])
        confirmed = confirm_findings([[finding], [finding]])
        self.assertEqual([item["code"] for item in confirmed], ["suspected-no-handler"])
        self.assertEqual(confirmed[0]["confirmations"], 2)

    def test_delta_minimizer_keeps_only_actions_required_to_reproduce(self) -> None:
        actions = [
            {"kind": "activate", "target": "Music"},
            {"kind": "scroll", "direction": "down"},
            {"kind": "trigger-layout-bug"},
            {"kind": "scroll", "direction": "up"},
        ]

        minimized = minimize_actions(
            actions,
            reproduces=lambda candidate: any(
                action["kind"] == "trigger-layout-bug" for action in candidate
            ),
        )

        self.assertEqual(minimized, [{"kind": "trigger-layout-bug"}])

    def test_report_writes_json_markdown_and_jsonl_without_real_paths(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            output = pathlib.Path(directory)
            report = RunReport(
                output,
                mission_id="first-time-exploration",
                profile="mixed-128",
                seed=42,
                commit="abc123",
            )
            report.add_step(
                action={"kind": "activate", "target": {"label": "Retry"}},
                before_state="state-1",
                after_state="state-2",
                findings=[
                    {
                        "code": "suspected-no-handler",
                        "severity": "error",
                        "confidence": 0.9,
                        "summary": "Retry did not react.",
                        "evidence": {"target": "Retry"},
                        "blocks_gate": True,
                    }
                ],
            )
            report.write()

            summary = json.loads((output / "summary.json").read_text())
            markdown = (output / "report.md").read_text()
            trajectory = (output / "trajectory.jsonl").read_text()

        self.assertEqual(summary["mission_id"], "first-time-exploration")
        self.assertEqual(summary["finding_counts"]["error"], 1)
        self.assertIn("suspected-no-handler", markdown)
        self.assertIn('"before_state":"state-1"', trajectory)
        self.assertNotIn(str(pathlib.Path.home()), json.dumps(summary) + markdown + trajectory)


if __name__ == "__main__":
    unittest.main()

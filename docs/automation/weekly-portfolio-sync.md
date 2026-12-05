# Weekly Reprise project-page refresh

The intended schedule is Monday at 07:30 in `Europe/Zurich`. The ready-to-install crontab
fragment lives in `docs/automation/reprise-portfolio-sync.cron`; the runner itself remains safe
to invoke manually for validation. A successful run creates a local review branch and never
pushes it. The file and runner names still say "portfolio" for historical reasons; the job
maintains the project page.

Keep the public-facing Reprise Showroom (`showroom/`) and the developer README current with
the committed state of the project. Work autonomously in the isolated worktree below:

- Reprise: `{{REPRISE_WORKTREE}}`

Read Reprise's `AGENTS.md`, the section "AJ. Showroom (public site)" of `docs/ux-rules.md`,
`showroom/DESIGN.md` and recent Git history completely before editing. Treat the committed
`main` snapshot as ground truth; never use remembered figures or changes from another working
tree.

## What the Showroom is

The Showroom is the project page of Reprise. It presents the app to people who might use, test
or contribute to it, in this order: hero, film, features, design details, install, automation,
get involved, under the hood, footer. It follows rules SHOW-23 and SHOW-24 in
`docs/ux-rules.md`, and `showroom/tests/project-page.test.mjs` enforces both. This job must
never weaken either rule, and a change that turns one of those tests red is wrong.

- **SHOW-23:** the page is about the project and its sections run in the order above. The
  install section links the Flatpak repository and the Android release, and the get-involved
  section links feedback, translation and beginner issues.
- **SHOW-24:** the page speaks about the project, not about its author or its process. It
  carries no author name, no first person, no line counts and no case study of how the project
  was built. The use of AI assistance is stated once, in one plain sentence under "Under the
  hood", and nowhere else.

The engineering-portfolio material that SHOW-23 replaced (gate wall, pipeline figure, tempo
timeline, line census, performance ledger, quality case study, methodology footer) does not
come back, in any form and under any name. Do not add a CV, an author profile, an
engineering-process narrative or a figure that exists to show how much work went into the
project. Do not align the page with any document outside this repository.

## What to refresh

Review the page against the committed code. Change it only where the product has materially
changed: a feature that shipped, a feature that was removed, an install route that changed, a
renamed link target. Every claim on the page must map to shipped behaviour, a committed test
or a release. Do not describe planned work as shipped.

The page is a pitch, not a changelog. A newly landed feature enters it as one line in an
existing feature list, never as a new paragraph, and only when it is worth more than the line it
displaces; depth goes inside a `<details>` disclosure. `showroom/tests/project-reading.test.mjs`
enforces a word budget for the prose visible without a disclosure and a length cap per paragraph.

Check the install and get-involved links on every run: the Flatpak repository, the Android
release and the issue labels the page points at must still exist. Remove or repair a link that
no longer resolves instead of keeping it. Where the sandbox allows network access, check them
live; otherwise report the link check as not run rather than guessing.

The film and its duration badge describe the published encode under
`showroom/public/media/showreel/`. Do not re-cut, re-encode or replace the film in this job; the
sound scripts are kept under `scripts/showreel/trailer/` for a maintainer to run by hand.

## Screenshots

Refresh the screenshots as part of every run, not only the prose. Compare every screenshot under
`showroom/public/media/showroom/` and every screenshot embedded in the page against the current
build, retake the ones that no longer match what ships, and add a shot whenever a shipped UI
highlight has no picture yet. The page should show the current highlights, not the state of an
earlier week.

Treat the player as the fastest-ageing screenshot: its layout, visualizer, and controls keep
changing, so assume a committed player shot is stale until it has been checked against the current
build in that run. A wrong player screenshot misrepresents the product more than a missing one —
if no retake is possible in a run, remove the outdated shot instead of keeping it.

Screenshots must come from a real run after a native GNOME visual pass, keep useful Markdown alt
text, and never be fabricated or reconstructed. Do not screenshot real music, a real library, or
user data; use the isolated test profile with the generated demo library. Keep the existing size
ladder for every capture; `showroom/tests/capture-ladder.test.mjs` checks it.

## Developer README

The public showroom and developer README are English only. Do not create or restore `README.de.md`,
translated showroom pages, or translated showroom graphics; their review cost is
not justified by the target audience. Product translations continue to live in the gettext
catalogs.

Keep architecture goals narrow. They describe thin native frontends for additional platforms that
reuse the portable core, plus MCP and CLI adapters over the same tested application layer.
Use natural prose for these goals. Do not classify product features, experiments, packaging, or release
work as architecture goals; mention such work in its own product or delivery context only when it is
material and supported by committed evidence.

Maintain `README.md` as the single English developer README. Keep it a compact
developer-facing product story and technical entry point to the Reprise repository: make the
product worth building, expose meaningful contribution seams, and support the pitch with enforced
architecture and engineering evidence.
Do not copy the Showroom's feature list, an exhaustive feature inventory, or a speculative
roadmap there. Keep the file within its tested length budget,
use one architecture visual, explain the three crate boundaries, provide current build and gate
commands, and route deeper evidence to `TESTING.md`, `docs/ux-rules.md`, and `docs/showcase.md`.
Prefer a table only for exact repeated mappings such as crate ownership; use prose or short lists
for everything else. A changing test count, source-line total, or benchmark table belongs in the
showcase evidence, not in the developer entry point. The README states these figures for
developers; the Showroom never does (SHOW-24).

Performance evidence defaults to a compact comparison table that names the workload, before and
after values, effect, and material trade-off. Use a visual only when it explains a relationship the
table cannot, such as `full scan + temporary sort → partial index scan`; do not use a large KPI-card
graphic that merely repeats the same figures with less context.

Do not rerun host-sensitive performance benchmarks as part of this weekly task. Change benchmark
figures only when a newer accepted report is committed on `main`, and retain its workload,
measurement method, and limitations. Do not fabricate screenshots, benchmark results, feature
status, or architecture details.

## Checks to run before committing

- `scripts/check-ux-traceability.sh`, because SHOW-23 and SHOW-24 are `[active]` rules with
  rule-named tests.
- `scripts/check-project-quality.sh --showroom`, which lints, type-checks and builds the page and
  runs the whole Showroom suite, including `project-page.test.mjs` and
  `project-reading.test.mjs`.
- `scripts/tests/readme-showcase.sh` when `README.md` changed.
- `scripts/tests/weekly-portfolio-sync.sh` when this file changed.
- `scripts/check-merge-readiness.sh` on the clean branch, as `docs/agents/branching.md` requires.
  If a sandbox cannot run it, run the gates above directly and record which one was unavailable.

## Safety and completion

- Never access real music, Reprise's real database, user accounts, credentials, or the live GUI.
  Headless runs follow the isolation recipe in `AGENTS.md`.
- Work only in the worktree named above and leave every other repository untouched.
- Do not push, publish, or open a pull request from the sandbox. The run ends with committed
  work on a local review branch; the maintainer pushes it and opens the pull request into `dev`
  by following `docs/agents/branching.md`. Write the commit message as an English prose subject
  that states what changed on the page, in the style of a squash-merged pull request title.
- Preserve unrelated changes and avoid speculative product claims.
- If the page needs no factual update, leave it unchanged and do not create an empty commit.
- Finish with the worktree clean and report evidence, changes, the checks that ran with their
  exit codes, and any honest deferrals.

# Prepare nested builds and enforce offline Cargo tests

Status: IMPLEMENTED (approved, delivery pending)

Implementation requires explicit owner approval of this plan. Only the plan and
read-only baseline assessment are in scope before approval.

## Purpose / big picture

A contributor starting with an empty build directory should be able to run
`make test` without a timed test compiling its dependencies or Cargo contacting
a registry after dependency preparation. A missing server should produce an
immediate error with a repair command. A failed fetch or warm-up must stop the
affected suite. Concordat, the shared repository auditor, should identify
missing preparation and unsafe Cargo invocations wherever its rules apply.

## Conformance basis

The four requirements come from the requested audit follow-up and the
instruction to prefer Concordat. No dedicated roadmap item, design revision, or
architectural decision record was identified. Leave the roadmap unchanged.
Follow [AGENTS.md](../../AGENTS.md), the
[developers' guide](../developers-guide.md), and the
[documentation style guide](../documentation-style-guide.md).

- R1 removes server compilation during tests. EP-M1 proves prebuilt launch and
  failure without a fallback.
- R2 makes Cargo test and supporting build commands explicitly offline after a
  locked fetch. R3 passes `CARGO_NET_OFFLINE=true` to their descendants. EP-M2
  proves both at the process boundary.
- R4 covers ordering, failure, inheritance, and missing binaries throughout
  EP-M1 to EP-M3. EP-M3 proves reuse of the prepared dependencies.
- Concordat owns static policy in all three milestones. Use its findings and
  the behavioural evidence below together for acceptance.

## Context and orientation

The baseline is mxd `92855bb011d588a7ea10f2948e28cae27f194df2`. A fetch fills
Cargo's shared source cache. A warm-up actually builds the dependencies in the
target directory used by a later test. The two operations solve different
problems.

The [Makefile](../../Makefile) already runs the real
[UI test](../../tests/rstest-bdd-ui/tests/ui.rs) before the timed pass. It
exercises two passing fixtures and one diagnostic via `trybuild` 1.0.122. That
crate runs Cargo offline for fixture builds and separately invokes
`metadata --no-deps`. It can clean and rebuild the fixture package each time.
Recompiling these examples is necessary. Recompiling dependencies is the
failure. A top-level `cargo test --no-run` cannot prepare this nested tree.

[Nextest setup](../../.config/nextest.toml) delegates direct and coverage runs
to Make with inherited flags. Make sets `NESTED_BUILDS_PREPARED` to avoid a
second warm-up. Bare `cargo test` bypasses nextest. Most outer test recipes
omit offline flags. Validator builds, Loom, and coverage require separate
attention because they can run independently of `make test`.

The [server harness](../../test-util/src/server/mod.rs) can still call
`cargo_run_command`. The usual callers in `tests/common.rs`,
`test-util/src/wireframe_bdd_world.rs`, and `validator/src/harness.rs` already
support passing a binary. Review `test-util/src/server/{env,target}.rs`,
`validator/src/server_binary.rs`, and all `TestServer` constructors together.

Use these reference snapshots as patterns, without depending on their tools or
repositories at test time.

- [ortho-config Makefile][ortho] runs real nested workloads and lets nextest
  setup inherit coverage flags. Keep mxd's smaller, single UI workload.
- [rstest-bdd Makefile][bdd] separates fetching from offline passes and
  prepares each distinct build configuration. Its [nextest setup][setup]
  illustrates preparation scoped to the consuming tests. Reuse the principle of
  rejecting missing or stale preparation. mxd has no separate Cargo fixture
  lockfiles requiring a second dependency catalogue.

The historical plan for issue 63 recorded nine product files against eight
allowed, although 370 net lines fitted its 400-line allowance after excluding
the plan. It missed documentation scope. No comparable repeated increases were
found for nested builds. The estimates below include callers, workflow tests,
and guidance separately.

[ortho]: https://github.com/leynos/ortho-config/blob/55c3d87fe/Makefile
[bdd]: https://github.com/leynos/rstest-bdd/blob/cc8c34c92/Makefile
[setup]: https://github.com/leynos/rstest-bdd/blob/cc8c34c92/.config/nextest.toml

## Surprises & discoveries

The first EP-M1 lint pass rejected standard filesystem metadata. Reuse
`fixture_fs::metadata` across backends to preserve link handling and errors.

On 2026-12-26 the enrolled checkout (`.concordat`) produced the following
results with Concordat `1c4b7b9cd511bd168d8682b816fc35842410a088`. The commands
below are read-only. Advisory findings can exit successfully.

- `nested-cargo-cold-build` returned nine indeterminate `EN-001` findings.
  Makefile line 318 adds shared prerequisites separately from the recipes. The
  reader could not establish ordering for any of the nine suites.
- `nested-cargo-test-builds` reported `NC-011` for the undeclared trybuild
  invocation at `tests/rstest-bdd-ui/tests/ui.rs:13`. Three `EN-001` findings
  concern shell children in `test-util/src/postgres/subprocess_tests.rs` (lines
  27 and 142) and `test-util/src/postgres/worker_install.rs` (line 229). These
  exercise deadlines, output cleanup, and file creation modes. Inspection found
  no compilation there. Retain the findings as separate evidence.
- `nested-cargo-offline-tests`, `nested-cargo-ci-wiring`, and
  `nested-cargo-nextest` returned compliant. The first result coexists with a
  library fallback to Cargo and online-capable outer commands. Its test-scope
  analysis cannot establish the complete process environment.

## Constraints

Keep production behaviour, database features, existing test coverage, compiler
admission, shared Cargo cache, and timeouts intact. Preserve `GATE_RUSTFLAGS`,
linker selection, backend, and coverage instrumentation. No registry
installations in tests, retries, global environment mutation, new dependencies,
policy suppressions, or local copies of Concordat rules. Provision pinned tools
and PostgreSQL separately. Offline Cargo does not prohibit loopback server
tests or make every external tool network-free.

Use the ExecPlans skill to maintain this record and Rust router and CodeGraph
for Rust changes. Consult the nextest skill for setup changes. Follow the
repository's sequential gate and commit instructions. Use the existing workflow
test framework for Make behaviour and Rust fixtures for the harness.

## Tolerances (exception triggers)

Measure cumulative additions minus deletions from `92855bb011d5` with
`git diff --numstat 92855bb011d5` after staging new files. Count each whole
file once by the following independent limits. Exclude all ExecPlan files from
both counts. Include generated files in their category.

- Code covers Rust, Python, scripts, and Make logic including tests. Allow
  14 files and 550 net lines, estimated at 11 and 420 plus room for splitting
  fixtures and the preparation guard.
- Configuration covers whole workflow files, nextest, and Concordat metadata.
  Allow six files and 130 net lines, estimated at four and 90 plus two
  independent workflow entry points.
- Documentation covers guides and repository instructions. Allow three files
  and 120 net lines, estimated at two and 90 plus one related reference.

Before exceeding any limit, changing a public signature, editing another
repository, or weakening an invariant, stop, record options and impacts in the
decision log, mark this plan BLOCKED, and obtain approval. Do likewise if a
shared action defeats offline inheritance or an applicable Concordat finding
cannot be resolved truthfully in mxd.

## Verification plan

Model each invocation as locked fetch, offline preparation, then offline
execution. Only successful prerequisites admit the next phase. The server path
separately resolves a prebuilt executable or returns an error. Preparation
belongs to the current run and build configuration. Trust Cargo's offline and
fingerprint semantics, nextest's setup ordering, and the operating system's
child environment inheritance. Check observable consequences of each.

### Concordat evidence

Use an existing Concordat checkout with its environment provisioned. Set
`CONCORDAT_ROOT` to its absolute path. From the mxd root run the following
before changes and at each milestone. Record both revisions and save each JSON
report separately for comparison. Check the verdict and each finding.

```bash
set -eo pipefail
mxd_root=$PWD
reports=$(mktemp -d /tmp/mxd-concordat.XXXXXXXX)
echo "$reports"
(
  cd "$CONCORDAT_ROOT"
  git rev-parse HEAD
  for rule in cold-build offline-tests test-builds ci-wiring nextest
  do
    .venv/bin/concordat artefact rule run "nested-cargo-$rule" \
      --repo "$mxd_root" --format json | tee "$reports/$rule.json"
  done
)
```

Resolve private targets and missing preparation (NC-009 and NC-010), unsafe
spawns and missing fetches (NC-007 and NC-008), and undeclared, unjustified, or
unprepared builders (NC-011 to NC-013). Require no new indeterminate results.
Recheck the three unrelated shell findings against their actual commands and
report them separately if unchanged. Never call an indeterminate verdict
compliant. Retain estate enforcement via enrolment. Do not write a source
scanner, parse Make syntax locally, or duplicate the rules in pytest.

### Behavioural evidence

The following proposed scenarios map to Rust tests beside the server harness
and process tests under `tests/workflow_contracts/`. The feature text is the
specification for those tests. If an existing feature runner fits, use
`tests/features/test_preparation.feature`. Avoid a second runner for Make.

```gherkin
Feature: Run tests using prepared dependencies
  Scenario: A requested server is missing (R1, EP-M1)
    Given a missing explicit binary and an available alternative
    When the harness starts the server
    Then it reports the missing binary and launches neither Cargo nor the alternative

  Scenario: An offline child runs after preparation (R2, R3, EP-M2)
    Given the locked fetch succeeds
    When a test starts a child process
    Then the child observes Cargo offline and the suite completes

  Scenario Outline: Preparation fails (R4, EP-M2 and EP-M3)
    Given the <phase> exits unsuccessfully
    When the UI suite is requested
    Then the command fails and the timed suite never starts

    Examples:
      | phase        |
      | locked fetch |
      | UI warm-up   |

  Scenario: A build configuration changes (R4, EP-M3)
    Given the UI dependencies were prepared for another target directory
    When the UI test runs without matching preparation
    Then it fails before starting trybuild and names the supported command
```

These finite branches need named examples, process observations, and a real
cold-to-warm experiment. Snapshots, benchmarks, property generators, Kani, and
Verus would add little evidence about external process ordering. Keep the
existing compile-pass and compile-fail fixtures and diagnostics intact.

## Plan of work

At each milestone run the focused baseline, add the smallest regression,
observe its intended failure, then implement and rerun. Use temporary strict
expected failures for pytest where appropriate and remove them before green.
Refactor only with passing tests. Record results here before advancing.

### EP-M1 Require a prebuilt server

Exercise the public start path with a valid binary, no binary, an explicit
missing path despite a valid environment alternative, a directory, and an
unlaunchable file. Inject resolution inputs or use child-only environments.
Give an attempted Cargo launch an observable sentinel in a subprocess so the
negative case would catch the old fallback without invoking real Cargo.

Resolve the explicit binary first. Only an absent argument may consult the
existing Cargo binary environment. Propagate lookup and spawn errors with
actionable backend-specific build guidance. Resolve before database setup where
possible and verify no setup on resolution failure. Remove `cargo_run_command`
and obsolete private plumbing. Preserve public signatures and document any
retained compatibility argument. Check validator selection and both wireframe
worlds for paths that could bypass this guarantee.

Run `make test-members`, `make test-sqlite`, `make test-postgres`, and both
validator targets below. Require successful real server startup and cleanup, no
Cargo sentinel on failure, and the expected diagnostic.

### EP-M2 Separate fetching from offline execution

Extend the executable Cargo stand-in in
`tests/workflow_contracts/test_rstest_bdd_ui_gate.py` or its shared fixture.
Run Make with nextest available and unavailable. Observe ordered events, exit
propagation, actual arguments, and a grandchild's environment. Include a failed
fetch and an inherited false offline value. Demonstrate that losing either the
explicit flag or the inherited setting fails its own assertion.

Give each suite one readable Make rule with its fetch dependency attached
directly. Preserve ordering under parallel Make without running gates in
parallel. Include standalone validator server builds and tests, Loom checks and
models, members, fuzz, verification, concurrency, doctests, database suites,
wireframe, and UI preparation and execution. Keep the online-capable
`cargo fetch --locked` outside offline assignments. Scope
`CARGO_NET_OFFLINE=true` to post-fetch commands and pass `--offline --locked`
to supported Cargo build, test, and nextest invocations before any argument
separator. Keep version probes and tool provisioning distinct. Avoid target
variables leaking into Make prerequisites or changing ordinary release builds.

Trace `.github/workflows/ci.yml`, `.github/workflows/coverage-main.yml`,
`loom.yml`, `loom-check.yml`, and `fuzz.yml` in that directory. Cover direct
nextest, validator builds, both coverage backends, and cache preparation. For
opaque shared actions use the step environment and verify the child receives
it. Check the pinned action before choosing inputs. A setup script entered
during a test run must never reopen online access. Any repeated fetch there
must be offline and fail on a missing dependency.

Run `make test-workflow-contracts`, `make test-loom-runner`, `make check-loom`,
and `make test-loom`. Confirm that failures prevent execution and a successful
fetch permits all consumers to run offline. Recheck Concordat's ordering
verdicts. Keep real network calls out of regression tests.

### EP-M3 Demonstrate preparation and reject unprepared runs

Declare the actual UI builder in `.concordat-nested-builds.toml` with
`[[builder]]`, path `tests/rstest-bdd-ui/tests/ui.rs`, subject
`compiler-diagnostics`, and `covered_by = "nextest-setup"`. Verify the selector
covers the binary. Retain the real Make dependency as well.

Keep one preparation per matching pass. Exercise setup with inherited flags,
the Make path with gate flags, and failure before the timed body. A Make marker
on its own cannot prove readiness. Use the existing setup handoff and nextest's
per-run environment file to distinguish preparation from consumption. Bind
readiness to the run, target directory, target triple, profile, features, and
effective flags. Follow rstest-bdd's scoped preparation evidence where needed.
Publish only after success, reject stale evidence, and avoid a global cache
marker. Check the guard before constructing trybuild. A bare unprepared UI
invocation must give the Make command to run. The explicit warm-up itself must
still execute the actual fixtures. Ensure direct nextest setup supplies offline
mode to its tests as well as to preparation.

After fetching, use a fresh target under the worktree's ignored `target/`,
keeping the shared Cargo home and compiler wrappers. For example, run each
command separately from the repository root and capture its output.

```bash
mkdir -p target
ui_root=$(mktemp -d "$PWD/target/ui-audit.XXXXXXXX") || exit 1
ui_target="$ui_root/target"
mkdir -p "$ui_target" "$ui_root/tests"
ln -s "$PWD/tests/rstest-bdd-ui" "$ui_root/tests/rstest-bdd-ui"
make fetch
CARGO_TARGET_DIR="$ui_target" CARGO_NET_OFFLINE=true cargo test --offline --locked -p rstest-bdd-ui-tests --test ui
CARGO_TARGET_DIR="$ui_target" make test-rstest-bdd-ui
NEXTEST_PROFILE=rstest-bdd-ui \
CARGO_TARGET_DIR="$ui_target" CARGO_NET_OFFLINE=true cargo nextest run --offline --locked -p rstest-bdd-ui-tests
```

Expect the first test command to fail with preparation guidance. For the Make
run, separate warm-up and timed compiler evidence using Cargo build logs or
compiler-admission records. Verify dependencies actually compile in preparation
and none compile in the timed body. Confirm the fixture checks still execute.
Repeat observation for direct nextest under its own flags. If diagnostics are
insufficient, collect verbose Cargo traces before claiming reuse. A short
elapsed time or a successful exit alone proves neither. Exercise a changed
target and failed warm-up with synthetic inputs for the handoff. Never start a
real cold dependency build in a timed regression test.

Update `docs/developers-guide.md` and stale instructions in `AGENTS.md`.
Document supported commands, standalone preparation, effective flags, offline
scope, binary selection, failure recovery, and Concordat coverage. Explain that
an arbitrary outer Cargo invocation is controlled by its caller.

## Milestones and plateaus

Each milestone ends with its focused evidence, a Concordat comparison, and the
sequential gates below. Check the approved scope, budgets, documentation, and
remaining risks before committing. EP-M1 leaves server launch independent of
Cargo. EP-M2 closes the online paths. EP-M3 closes the UI preparation contract
and reconciles every finding. No partial milestone establishes all four
requirements.

## Concrete steps

After approval, work from the repository root with its pinned Rust toolchain,
nextest, Make, the documented PostgreSQL tools, and validator prerequisites
available. Check `git status --short` and `git branch --show-current` first.
Use the repository's scrutineer for sequential gates with pipe failure
propagation and distinct logs under `/tmp`. Run the following in order,
including focused commands above where applicable, without concurrent gates.

```bash
make fmt
make check-fmt
make lint
make test
make test-workflow-contracts
make test-validator-sqlite
make test-validator-postgres
make markdownlint
make nixie
git diff --check
```

Inspect the complete staged diff and size counts. Gate each atomic commit, push
over verified SSH, and follow the repository's milestone CI policy.

## Validation and acceptance

Record the failing controls, passing commands, matching build identities,
Concordat findings, and hosted evidence for the candidate revision. Require all
applicable gates to pass. Verify the coverage actions on their actual workflow
runs where available. Distinguish main-only evidence still pending from locally
verified behaviour. Reconcile any design deviation with the owner before
marking the plan complete.

## Risks

A shared action can replace environment variables. A recursive Make can
accidentally pass offline mode to the initial fetch. A reused marker can hide a
cold directory. Exercise each boundary separately. Preserve the existing
nextest timeouts and report queueing separately from compilation.

## Idempotence and recovery

Repeat preparation after a corrected fetch or failed warm-up. Discard only this
run's temporary evidence and owned target directory after inspection. Never
clear the shared cache. Preserve logs and revert the affected atomic commit if
rollback is needed. A failed preparation must leave no usable readiness
evidence.

## Interfaces and dependencies

Keep existing Make targets and test-harness entry points. The only proposed new
interfaces are internal preparation evidence and the standard Concordat builder
declaration. Keep the handoff private to the UI suite and its launchers. Reuse
existing tools and test fixtures.

## Progress

- [x] 2026-12-26 00:56 UTC. Audited mxd and both reference repositories.
- [x] 2026-12-26 00:59 UTC. Recorded the five Concordat baseline verdicts.
- [x] 2026-12-26. Owner explicitly approved implementation.
- [x] EP-M1 baseline passed 29 member tests. The new subprocess control
  failed with `fallback ran for absent` before the harness change.
- [x] EP-M1. Require prebuilt server binaries. Member tests, both database
  suites, both validators, lint, the full test gate and 395 workflow contracts
  passed. The five Concordat reports match the baseline exactly. Staging the
  deleted resolver removed its stale entry from the spelling scan.
- [x] EP-M2. Enforce offline Cargo execution after fetching. Four controls
  failed before the change. All 401 workflow contracts, 18 runner tests,
  `make check-loom` and four Loom models passed afterwards. Removing each
  offline control independently failed its own assertion. The pinned coverage
  environment helper passed offline mode to a child process.
- [x] EP-M3. Verify warm-up reuse. Two direct setup controls failed before
  the change. All 403 workflow contracts passed afterwards. The bare UI test
  failed with preparation guidance. Both traced runs passed four tests.
- [x] Full code gates passed, including both validators. Track final review
  and delivery in the pull request.

## Decision log

- Exercise each Make entry point with inert Cargo. Check validator arguments
  and compare the verifier version with both the real lock and a two-package
  fixture. Keep the subprocess checks for inherited offline mode. Exercise a
  matching receipt with an empty run identifier on the timed path.

- Exercise receipt publication through the full warm-up guard for Make and
  nextest. Reject invalid prerequisites before checking fixtures and prove that
  an unwinding fixture cannot publish a receipt. The existing Make integration
  passes real Rust output through the shell parser.

- Run the prebuilt Cargo script itself in a child with controlled inputs.
  The UI test needs the original build tree on the build host. A constant
  three-field identity must fail. Generate Unicode build strings and input
  values across the existing masks with the standard library.

- Test the Cargo identity directive in the UI suite and the actual environment
  value during warm-up. A constant build identity failed the isolated control.
  Forcing receipt rejection and dropping offline mode each broke the matching
  workflow test. Use existing generated Rust inputs and Python Hypothesis
  without adding a UI dependency. The backend builds already compile the
  internal helper and fixture imports under both feature sets. No public type
  or macro contract changed to warrant another nested trybuild suite.

- Review follow-up. Preserve fixture paths with a sibling link and verify all
  four handoff fields. Inject the fixture action and writer to observe guard
  rejection without compiling anything. Exercise PostgreSQL rejection before
  database setup alongside the existing PostgreSQL utility tests.

- On `33db55f`, the shared-target sequence passed six tests per run.
  Neither timed run rebuilt dependencies. Separate empty-target nextest setup
  reached the global timeout under compiler contention before any test ran.
  Preserve that limit. A review control exposed empty stderr for a mismatched
  receipt. Report the mismatch and repair command before exiting without
  publishing readiness.

- Separate compile checks from receipt publication so a failed fixture cannot
  publish readiness. Check the line boundary with a writer and exercise
  removal, insertion and replacement against an independent inventory,
  including empty and Unicode values. Preserve the documented, ignored manifest
  argument for compatibility. Annotating every unchanged caller would exceed
  the file limit without changing behaviour.

- The hosted assessment requested a direct target handoff. Use Cargo's
  inherited `CARGO_BUILD_TARGET` for direct runs. A subprocess checks the
  selected triple at preparation. Show the selected server filename and
  recovery steps without logging the directory. Exercise all 512 presence
  patterns of nine optional fingerprint inputs and mutate each of the ten keys,
  keeping the run and receipt checks. This bounded property needs no new
  dependency. Repeat both traces on the published candidate and record the
  evidence in the PR to avoid changing the measured revision.

- Hosted SQLite coverage on `027ad13` rejected a valid warm-up. The outer
  coverage command passed `--target-dir target/llvm-cov-target` while trybuild
  used `target/tests/trybuild` via Cargo metadata. Bind readiness to the nested
  build inputs, including the target triple, profile and features from the UI
  package build script. This uses the fourteenth code file. Preserve the
  environment checks and unchanged fixtures.

- EP-M2. Name the root package explicitly and attach fetch to each suite.
  Pass an empty `GATE_RUSTFLAGS` only from nextest setup. This preserves the
  inherited flags and lets Concordat compare the Make passes. The locked
  PostgreSQL tool version lookup uses a single awk rule pair so the reader can
  follow the tool check. Cold-build, offline, CI wiring and nextest now report
  compliant. Only the baseline test-build findings remain. The Loom and fuzz
  workflows already delegate their test steps to Make. The pinned shared action
  at `f84a7def5646` preserves the step environment. Its main-only cache runs
  still require hosted verification.

- 2026-12-26. Resolve the file before database setup and preserve spawn errors.
  Keep `rstest` available for PostgreSQL fixture exports and unit tests. The
  SQLite baseline warned about the unused normal dependency.

- 2026-12-26. Prefer the enrolled Concordat rules and their standard builder
  declaration. Limit local checks to behaviour the static audit cannot prove.
- 2026-12-26. Propose an error for an invalid explicit binary and for direct
  UI tests without preparation. Both prevent silent fallback to cold work.

## Outcomes & retrospective

The first two milestones passed local and hosted checks at `b28f985` and
`7bf036a`. The EP-M3 experiment at the latter revision with the UI changes used
a fresh target and the shared Cargo cache. The first attempt exposed the
fixtures' four parent hops. Repeating with a fresh `target/ui-audit.*/target`
and a sibling link from `tests/rstest-bdd-ui` to the fixture package preserved
the original features and diagnostic.

Tracing `execve` with `strace -f -s 256 -e trace=execve` separated the warm-up
from the timed process without injecting text into compiler diagnostics. The
Make warm-up compiled dependencies including `rstest-bdd`. The direct nextest
setup reused them. The executable matched within each run and differed between
runs. Both timed passes invoked the compiler wrapper only for the generated
package and `trybuild002`. The cold-build, offline, CI wiring and nextest rules
are compliant. The test-build rule is indeterminate only for the three original
shell children, rechecked as sleep, output-limit and file-mode tests. Concordat
recognizes trybuild at file scope, so a function-specific entry was rejected as
stale.

## Artefacts and notes

Keep the five baseline JSON reports and candidate reports with the gate logs.
Record commands, revisions, and any remaining indeterminate findings in this
plan during execution. Do not commit transient logs.

## Revision note

The initial draft incorporates the Concordat preference and the observed limits
of its rules. The owner approved all three milestones on 2026-12-26.

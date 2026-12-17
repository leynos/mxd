.PHONY: help all clean build release fetch test test-doc test-postgres test-sqlite test-wireframe-only test-verification test-fuzz-harness test-rstest-bdd-ui test-rstest-bdd-ui-timeouts validator-sqlite-server validator-postgres-server test-validator-sqlite test-validator-postgres lint lint-postgres lint-sqlite lint-wireframe-only typecheck typecheck-postgres typecheck-sqlite typecheck-wireframe-only fmt check-fmt markdownlint nixie audit rust-audit corpus sqlite postgres sqlite-release postgres-release tlc tlc-handshake spelling test-codescene-boundary test-spelling-gate test-workflow-contracts check-locked test-dependabot-policy test-concurrency test-members check-loom test-loom test-loom-runner warm-postgres check-pgtestkit-tools prepare-nested-builds prepare-rstest-bdd-ui interrogate install-kani kani

export PATH := $(HOME)/.cargo/bin:$(HOME)/.local/bin:$(HOME)/.bun/bin:$(PATH)

APP ?= mxd
CARGO ?= cargo
CARGO_FALLBACK := $(HOME)/.cargo/bin/cargo
CARGO_CMD := $(firstword $(CARGO))
CARGO_PATH := $(shell command -v $(CARGO_CMD) 2>/dev/null)
ifeq ($(CARGO_PATH),)
  ifneq ($(wildcard $(CARGO_FALLBACK)),)
    CARGO := $(CARGO_FALLBACK)
    CARGO_CMD := $(firstword $(CARGO))
    CARGO_PATH := $(shell command -v $(CARGO_CMD) 2>/dev/null)
  endif
endif
CARGO_BIN_DIR := $(if $(CARGO_PATH),$(dir $(CARGO_PATH)))
LOCAL_BIN_DIR := $(HOME)/.local/bin
BUILD_JOBS ?=
# Prefer cargo-nextest when installed, per the estate convention in
# agent-template-rust's template/Makefile.jinja; fall back to cargo test.
TEST_CMD := $(if $(shell $(CARGO) nextest --version 2>/dev/null),nextest run,test)
CLIPPY_FLAGS ?= --workspace --all-targets -- -D warnings
WHITAKER ?= whitaker
WHITAKER_FALLBACK := $(HOME)/.local/bin/whitaker
WHITAKER_CMD := $(firstword $(WHITAKER))
WHITAKER_PATH := $(shell command -v $(WHITAKER_CMD) 2>/dev/null)
ifeq ($(WHITAKER_PATH),)
  ifneq ($(wildcard $(WHITAKER_FALLBACK)),)
    WHITAKER := $(WHITAKER_FALLBACK)
    WHITAKER_CMD := $(firstword $(WHITAKER))
    WHITAKER_PATH := $(shell command -v $(WHITAKER_CMD) 2>/dev/null)
  endif
endif
MDLINT ?= markdownlint-cli2
# `make fmt` and `make check-fmt` call mdtablefix directly. `--git` selects the
# Markdown files Git tracks and `--include-untracked` adds the untracked files
# Git does not ignore, so a new document is formatted before it is staged.
# Both modes need mdtablefix 0.6.0 or later; CI pins the version at the
# install-mdtablefix step.
MDTABLEFIX ?= mdtablefix
# Imported upstream references are immutable; see the migration provenance.
UPSTREAM_BDD_GUIDES := docs/rstest-bdd-users-guide.md docs/rstest-bdd-v0-6-0-migration-guide.md
MDTABLEFIX_SELECT = $(filter-out $(UPSTREAM_BDD_GUIDES),$(shell $(MDTABLEFIX) --list-files --git --include-untracked))
MDTABLEFIX_RULES = --wrap --renumber --breaks --ellipsis --fences
MDLINT_FALLBACK := $(HOME)/.bun/bin/markdownlint-cli2
ifneq ($(wildcard $(MDLINT_FALLBACK)),)
  ifneq ($(shell command -v $(MDLINT) >/dev/null 2>&1; echo $$?),0)
    MDLINT := $(MDLINT_FALLBACK)
  endif
endif
WHITAKER_BIN_DIR := $(if $(WHITAKER_PATH),$(dir $(WHITAKER_PATH)))
TOOL_PATH_PREFIX := $(shell printf '%s\n' "$(CARGO_BIN_DIR)" "$(WHITAKER_BIN_DIR)" "$(LOCAL_BIN_DIR)" | awk 'NF { printf "%s%s", sep, $$0; sep=":" }')
# Put the resolved Cargo, Whitaker and local tool directories ahead of the
# caller's PATH for every recipe, so the Whitaker recipes need no `PATH=` prefix
# of their own: the build-standard rule does not read a prefix with Make
# functions in it as an isolated route.
export PATH := $(TOOL_PATH_PREFIX)$(if $(TOOL_PATH_PREFIX),:)$(PATH)
NIXIE ?= nixie
UV ?= uv
UV_ENV = UV_CACHE_DIR=.uv-cache UV_TOOL_DIR=.uv-tools
RUFF_VERSION ?= 0.15.12
PYYAML_VERSION ?= 6.0.3
TYPOS_CONFIG_BUILDER_VERSION ?= v0.1.3
TYPOS_CONFIG_BUILDER = $(UV_ENV) $(UV) tool run --python 3.14 --from \
	"git+https://github.com/leynos/typos-config-builder.git@$(TYPOS_CONFIG_BUILDER_VERSION)" \
	typos-config-builder
# The tree the gate reads. Overridden only by the gate's own test, which runs
# this very target against a fixture holding a prohibited phrase.
SPELLING_ROOT ?= .
WORKFLOW_CONTRACT_SRCS := $(wildcard tests/workflow_contracts/*.py)
TLC_RUNNER ?= ./scripts/run-tlc.sh
TLC_IMAGE ?= ghcr.io/leynos/mxd/mxd-tlc:latest
RSTEST_TIMEOUT ?= 20
# The build standard (Concordat `rust-build-defaults`): the parallel `rustc`
# frontend and, on Linux, the `mold` linker. An assigned `RUSTFLAGS` replaces
# every `rustflags` source in `.cargo/config.toml`, so each gate recipe that
# assigns it restates both through `GATE_RUSTFLAGS`, keeping any inherited value
# (CI's setup-rust exports one). The Whitaker recipes keep a bare
# `-D warnings`: Whitaker builds its lint driver on another toolchain, which
# must not inherit development flags.
BUILD_HOST_OS := $(shell uname -s)
STANDARD_RUSTFLAGS := -Zthreads=8$(if $(filter Linux,$(BUILD_HOST_OS)), -Clink-arg=-fuse-ld=mold)
# The linker flag is chosen from the host, so a gate that compiles for another
# target would get the wrong one. Refuse that rather than guess; run a
# cross-compiling build with `cargo` directly.
STANDARD_TARGET_GUARD = $(if $(strip $(CARGO_BUILD_TARGET)),$(error the build standard picks `mold` from the host; unset CARGO_BUILD_TARGET, or run cargo directly))
# Cargo gives `CARGO_ENCODED_RUSTFLAGS` precedence over `RUSTFLAGS`, so a gate
# removes it and lets the composed `RUSTFLAGS` govern.
GATE_RUSTFLAGS = $(STANDARD_TARGET_GUARD)env -u CARGO_ENCODED_RUSTFLAGS RUSTFLAGS="$${RUSTFLAGS:+$$RUSTFLAGS }-D warnings $(STANDARD_RUSTFLAGS)"
SQLITE_FEATURES := --features sqlite
POSTGRES_FEATURES := --no-default-features --features "postgres legacy-networking"
TEST_SQLITE_FEATURES := --features "sqlite test-support"
TEST_POSTGRES_FEATURES := --no-default-features --features "postgres test-support legacy-networking"
WIREFRAME_ONLY_FEATURES := --no-default-features --features "sqlite toml test-support"
POSTGRES_TARGET_DIR := target/postgres
# The Loom models: the preemption bound, the model targets, and the list of
# model names a run must report as passed. See "Loom models" in
# docs/developers-guide.md.
LOOM_MAX_PREEMPTIONS ?= 3
LOOM_TARGETS := --test loom_presence --test loom_context
LOOM_EXPECTED := crates/mxd-concurrency/loom-models.txt
LOOM_RUNNER_SRCS := scripts/run_loom_models.py $(wildcard tests/loom_runner/*.py)

# Throwaway install and data directories for the warm-up run, so it never
# touches the cluster directory the tests themselves use.
PG_WARM_DIR ?= $(CURDIR)/.pg-embedded/warm
# pgtestkit stores the cluster password and reuses it, so a cluster directory
# left by one test process refuses the next unless both agree on a password. A
# fixed password for these throwaway local clusters keeps every process in
# agreement.
PG_PASSWORD ?= mxd-embedded-test
# The locked pgtestkit version, read from Cargo.lock without invoking Cargo so
# the tool check works in the fake-host contract tests too.
PGTESTKIT_VERSION := $(shell awk '$$0 == "name = \"pgtestkit\"" { found = 1; next } found && /^version = / { gsub(/"/, "", $$3); print $$3; exit }' Cargo.lock)

all: check-fmt typecheck lint test spelling

help: ## Show available targets
	@grep -E '^[a-zA-Z_-]+:.*?##' $(MAKEFILE_LIST) | \
	awk 'BEGIN {printf "Available targets:\n"} match($$0, /^([a-zA-Z_-]+):[^#]*##[ 	]*(.*)$$/, m) {printf "  %-20s %s\n", m[1], m[2]}'

build: sqlite postgres ## Build debug binaries for sqlite and postgres

release: sqlite-release postgres-release ## Build release binaries for sqlite and postgres

clean: ## Remove build artefacts
	$(CARGO) clean
	rm -rf $(POSTGRES_TARGET_DIR)
	rm -rf .uv-cache .uv-tools

corpus: ## Generate the fuzzing corpus
	$(CARGO) run --bin gen_corpus

fmt: ## Format Rust and Markdown sources
	$(CARGO) fmt --all
	$(MDTABLEFIX) --in-place $(MDTABLEFIX_SELECT) $(MDTABLEFIX_RULES)
	@unset FORCE_COLOR; $(MDLINT) --fix "**/*.md"

check-fmt: ## Verify formatting for Rust and Markdown sources
	$(CARGO) fmt --all -- --check
	$(MDTABLEFIX) --check $(MDTABLEFIX_SELECT) $(MDTABLEFIX_RULES)

check-locked: ## Refuse a lockfile the manifest does not admit
	$(CARGO) metadata --locked --format-version 1 >/dev/null

# Serial: 177 contract tests in 7 s in CI (jobs API, run 48788452287), so xdist's
# worker start-up would cost more than it saves.
test-workflow-contracts: ## Assert the CI workflows place and gate what they claim
	@$(UV_ENV) $(UV) tool run ruff@$(RUFF_VERSION) format --isolated --target-version py313 --check $(WORKFLOW_CONTRACT_SRCS)
	@$(UV_ENV) $(UV) tool run ruff@$(RUFF_VERSION) check --isolated --target-version py313 $(WORKFLOW_CONTRACT_SRCS)
	# The `test_rstest_bdd_ui_timeout_*` modules drive a real nextest over
	# generated fixtures and take minutes, so they belong to
	# `test-rstest-bdd-ui-timeouts` rather than here. Without the exclusion this
	# target would run them on any machine that happens to have nextest
	# installed, which is neither fast nor Rust-free. The ruff checks above
	# still lint them, because they are cheap.
	@PYTHONPATH=tests/workflow_contracts $(UV_ENV) $(UV) run --no-project \
		--python 3.14 --with pytest==9.0.2 --with pyyaml==$(PYYAML_VERSION) \
		--with hypothesis==6.168.5 \
		python -m pytest tests/workflow_contracts -c /dev/null --rootdir=. \
		--ignore-glob='tests/workflow_contracts/test_rstest_bdd_ui_timeout_*.py' \
		-p no:cacheprovider

typecheck: typecheck-postgres typecheck-sqlite typecheck-wireframe-only ## Run cargo check for all feature sets

typecheck-postgres: ## Run cargo check with the postgres backend
	$(CARGO) check $(TEST_POSTGRES_FEATURES)

typecheck-sqlite: ## Run cargo check with the sqlite backend
	$(CARGO) check $(TEST_SQLITE_FEATURES)

typecheck-wireframe-only: ## Run cargo check with legacy networking disabled
	$(CARGO) check $(WIREFRAME_ONLY_FEATURES)

# Interrogate measures docstring presence over every Python file the repository
# owns. Add a new Python directory to INTERROGATE_TARGETS. No `--python` pin: a
# managed interpreter would be downloaded, and a PyO3 build could link it.
INTERROGATE_VERSION ?= 1.7.0
INTERROGATE_TARGETS ?= scripts tests
# Level 2 prints a MISSED row per undocumented definition, which the
# `interrogate` target fails on: the rounded percentage alone passes a lone gap.
INTERROGATE_FLAGS ?= -vv --fail-under 100
# Cargo target directories (build output, generated stubs and the scratch crates
# of nested probes) are not owned by the repository. Interrogate 1.7.0 resolves
# each `--exclude` to an absolute path and skips a file when its path matches
# "<exclude>*" under fnmatch, where `*` also crosses `/`. A pattern must
# therefore end in `/*`: a bare `target` would also skip `target_utils.py`.
# `target/*` prunes the root directory and `*/target/*` a nested crate's.
# `CARGO_TARGET_DIR` and `CARGO_BUILD_TARGET_DIR` are excluded too, with the
# fnmatch metacharacters in their values escaped so that they match literally.
# Limitation: owned Python under a directory literally named `target` would be
# skipped by `*/target/*`, so the recipe fails if Git tracks any such file.
fnmatch_escape = $(subst ?,[?],$(subst *,[*],$(subst [,[[],$(1))))
INTERROGATE_EXCLUDES ?= --exclude 'target/*' --exclude '*/target/*' \
	$(if $(CARGO_TARGET_DIR),--exclude '$(call fnmatch_escape,$(CARGO_TARGET_DIR))/*') \
	$(if $(CARGO_BUILD_TARGET_DIR),--exclude '$(call fnmatch_escape,$(CARGO_BUILD_TARGET_DIR))/*')
INTERROGATE = $(UV) tool run \
	--from 'interrogate==$(INTERROGATE_VERSION)' interrogate

# Interrogate rounds its percentage to one decimal, so `--fail-under 100` alone
# passes a lone gap in a large repository; fail on any MISSED row as well.
interrogate: ## Enforce complete Python docstring coverage
	@owned="$$(git ls-files -- ':(glob)target/**/*.py' ':(glob)**/target/**/*.py' 2>/dev/null)"; \
	  if [ -n "$$owned" ]; then \
	    printf '%s\n' "interrogate: tracked Python under a target/ directory is excluded from the gate; move it:" "$$owned" >&2; \
	    exit 1; \
	  fi
	@report="$$($(INTERROGATE) $(INTERROGATE_FLAGS) $(INTERROGATE_EXCLUDES) $(INTERROGATE_TARGETS))"; \
	  status=$$?; \
	  printf '%s\n' "$$report"; \
	  test "$$status" -eq 0 || exit "$$status"; \
	  if printf '%s\n' "$$report" | grep -q '| *MISSED *|'; then \
	    printf '%s\n' 'interrogate: undocumented definitions remain; see the MISSED rows above' >&2; \
	    exit 1; \
	  fi

lint: interrogate lint-postgres lint-sqlite lint-wireframe-only ## Run Clippy and Whitaker for all feature sets

lint-postgres: ## Run Clippy and Whitaker with the postgres backend
	$(CARGO) clippy $(TEST_POSTGRES_FEATURES) $(CLIPPY_FLAGS)
	env -u CARGO_ENCODED_RUSTFLAGS RUSTFLAGS="-D warnings" CARGO_UNSTABLE_CODEGEN_BACKEND=true CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm $(WHITAKER) --all -- --workspace $(TEST_POSTGRES_FEATURES) --all-targets

lint-sqlite: ## Run Clippy and Whitaker with the sqlite backend
	$(CARGO) clippy $(TEST_SQLITE_FEATURES) $(CLIPPY_FLAGS)
	env -u CARGO_ENCODED_RUSTFLAGS RUSTFLAGS="-D warnings" CARGO_UNSTABLE_CODEGEN_BACKEND=true CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm $(WHITAKER) --all -- --workspace $(TEST_SQLITE_FEATURES) --all-targets

lint-wireframe-only: ## Run Clippy and Whitaker with legacy networking disabled
	$(CARGO) clippy $(WIREFRAME_ONLY_FEATURES) $(CLIPPY_FLAGS)
	env -u CARGO_ENCODED_RUSTFLAGS RUSTFLAGS="-D warnings" CARGO_UNSTABLE_CODEGEN_BACKEND=true CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm $(WHITAKER) --all -- --workspace $(WIREFRAME_ONLY_FEATURES) --all-targets

markdownlint: spelling ## Lint Markdown files and enforce spelling
	$(MDLINT) "**/*.md" "#.uv-cache" "#.uv-tools"

spelling: ## Enforce en-GB-oxendict in tracked text
	$(TYPOS_CONFIG_BUILDER) gate --repository $(SPELLING_ROOT) --scope all

SPELLING_GATE_SRCS := $(wildcard tests/spelling_gate/*.py)

# Serial: 5 tests in 8 s in CI (run 48788452287), so xdist's worker start-up
# would cost more than it saves.
test-spelling-gate: ## Prove the spelling gate rejects a prohibited phrase
	@$(UV_ENV) $(UV) tool run ruff@$(RUFF_VERSION) format --isolated \
		--target-version py313 --check $(SPELLING_GATE_SRCS)
	@$(UV_ENV) $(UV) tool run ruff@$(RUFF_VERSION) check --isolated \
		--target-version py313 $(SPELLING_GATE_SRCS)
	@PYTHONPATH=tests/spelling_gate $(UV_ENV) $(UV) run --no-project \
		--python 3.14 --with pytest==9.0.2 \
		python -m pytest tests/spelling_gate -c /dev/null --rootdir=. \
		-p no:cacheprovider

CODESCENE_BOUNDARY_SRCS := $(wildcard tests/codescene_boundary/*.py)

# Serial: 35 tests in 6 s in CI (run 48788452287), so xdist's worker start-up
# would cost more than it saves.
test-codescene-boundary: ## Assert CodeScene coverage stays owned by main
	@$(UV_ENV) $(UV) tool run ruff@$(RUFF_VERSION) format --isolated \
		--target-version py313 --check $(CODESCENE_BOUNDARY_SRCS)
	@$(UV_ENV) $(UV) tool run ruff@$(RUFF_VERSION) check --isolated \
		--target-version py313 $(CODESCENE_BOUNDARY_SRCS)
	@$(UV_ENV) $(UV) run --no-project --python 3.14 \
		--with pytest==9.0.2 --with pyyaml==$(PYYAML_VERSION) \
		python -m pytest tests/codescene_boundary -c /dev/null --rootdir=. \

DEPENDABOT_POLICY_SRCS := $(wildcard tests/dependabot_policy/*.py)

# Serial: a one-second suite in CI (run 48788452287), so xdist's worker start-up
# would cost more than it saves.
test-dependabot-policy: ## Assert the Dependabot configuration holds what it must
	@$(UV_ENV) $(UV) tool run ruff@$(RUFF_VERSION) format --isolated \
		--target-version py313 --check $(DEPENDABOT_POLICY_SRCS)
	@$(UV_ENV) $(UV) tool run ruff@$(RUFF_VERSION) check --isolated \
		--target-version py313 $(DEPENDABOT_POLICY_SRCS)
	@$(UV_ENV) $(UV) run --no-project --python 3.14 \
		--with pytest==9.0.2 --with pyyaml==$(PYYAML_VERSION) \
		python -m pytest tests/dependabot_policy -c /dev/null --rootdir=. \
		-p no:cacheprovider

nixie: ## Validate Mermaid diagrams
	$(NIXIE) --no-sandbox

audit: rust-audit ## Audit dependencies for known vulnerabilities

rust-audit: ## Audit every Rust manifest for known vulnerabilities
	audited_file=$$(mktemp); \
	skipped_file=$$(mktemp); \
	trap 'rm -f "$$audited_file" "$$skipped_file"' EXIT; \
	find . \
		\( -path '*/target/*' -o -path '*/node_modules/*' -o -path '*/.venv/*' \) -prune -o \
		-name Cargo.toml -exec sh -c 'set -e; audited_file=$$1; skipped_file=$$2; shift; shift; for manifest do \
			manifest_dir=$$(dirname "$$manifest"); \
			if [ ! -f "$$manifest_dir/Cargo.lock" ]; then \
				printf "Skipping Rust manifest without adjacent lockfile %s\n" "$$manifest"; \
				printf . >> "$$skipped_file"; \
				continue; \
			fi; \
			printf "Auditing Rust manifest %s\n" "$$manifest"; \
			if (cd "$$manifest_dir" && $(CARGO) audit); then \
				printf . >> "$$audited_file"; \
			else \
				rc=$$?; \
				printf "VULNERABILITY FAILURE: cargo audit failed for %s (exit %d)\n" "$$manifest" $$rc; \
				exit $$rc; \
			fi; \
		done' sh "$$audited_file" "$$skipped_file" {} +; \
	printf "Audit summary: $$(wc -c < $$audited_file) manifest(s) audited, $$(wc -c < $$skipped_file) manifest(s) skipped (no adjacent Cargo.lock)\n"; \
	if [ ! -s "$$audited_file" ]; then \
		printf "No lockfile-backed Rust manifests were audited\n"; \
		exit 1; \
	fi

tlc: tlc-handshake ## Run all TLA+ model checks

tlc-handshake: ## Run TLC on handshake spec
	TLC_IMAGE=$(TLC_IMAGE) $(TLC_RUNNER) crates/mxd-verification/tla/MxdHandshake.tla

fetch: ## Download the locked dependencies once, so nested cargo runs offline
	$(CARGO) fetch --locked

# The suites run only after the fetch has succeeded, even under `make -j`.
test-postgres test-sqlite test-wireframe-only test-rstest-bdd-ui test-verification test-fuzz-harness test-concurrency test-members test-doc: | fetch

test: fetch test-postgres test-sqlite test-wireframe-only test-rstest-bdd-ui test-verification test-fuzz-harness test-concurrency test-members test-doc ## Run database, wireframe-only, rstest-bdd UI, verification, fuzz-harness, concurrency-kernel, workspace-member, and doc suites

# Note: RSTEST_TIMEOUT is intentionally omitted for postgres tests because
# ClusterGuard is !Send and rstest's timeout feature requires Send. See
# docs/pgtestkit-users-guide.md for the guard contract.
# NEXTEST_PROFILE=postgres selects the profile with headroom for a cold cluster
# start. It does not serialize the run: pgtestkit gives each cluster its own
# data directory, so the tests run at the default parallelism.
# See "Embedded PostgreSQL in tests" in the developers' guide.
test-postgres: check-pgtestkit-tools ## Run tests with the postgres backend
	NEXTEST_PROFILE=postgres PG_PASSWORD="$(PG_PASSWORD)" $(GATE_RUSTFLAGS) $(CARGO) $(TEST_CMD) $(TEST_POSTGRES_FEATURES)

check-pgtestkit-tools: ## Verify pgtestkit and pg_worker match Cargo.lock
	@expected="$(PGTESTKIT_VERSION)"; \
	if [ -z "$$expected" ]; then \
		echo "pgtestkit is missing from Cargo.lock" >&2; \
		exit 1; \
	fi; \
	setup="$$(command -v pgtestkit 2>/dev/null || true)"; \
	if [ -z "$$setup" ]; then \
		echo "pgtestkit not found; run: cargo binstall pgtestkit@$$expected" >&2; \
		exit 1; \
	fi; \
	actual="$$("$$setup" --version 2>/dev/null || true)"; \
	if [ "$$actual" != "pgtestkit $$expected" ]; then \
		echo "pgtestkit version mismatch: Cargo.lock requires pgtestkit $$expected, found '$$actual'; run: cargo binstall pgtestkit@$$expected" >&2; \
		exit 1; \
	fi; \
	if [ -n "$${PG_EMBEDDED_WORKER:-}" ]; then \
		worker="$$PG_EMBEDDED_WORKER"; \
	else \
		worker="$$(command -v pg_worker 2>/dev/null || true)"; \
		if [ -z "$$worker" ]; then \
			echo "pg_worker not found; run: cargo binstall pgtestkit@$$expected" >&2; \
			exit 1; \
		fi; \
		worker_dir="$$(cd "$$(dirname "$$worker")" 2>/dev/null && pwd -P || true)"; \
		setup_dir="$$(cd "$$(dirname "$$setup")" 2>/dev/null && pwd -P || true)"; \
		if [ "$$worker_dir" != "$$setup_dir" ] || [ "$$(basename "$$worker")" != "pg_worker" ]; then \
			echo "pg_worker resolves to $$worker, not beside $$setup; remove the stale worker from PATH or set PG_EMBEDDED_WORKER to the matching pg_worker" >&2; \
			exit 1; \
		fi; \
	fi; \
	if [ ! -x "$$worker" ]; then \
		echo "pg_worker not executable at $$worker; run: cargo binstall pgtestkit@$$expected" >&2; \
		exit 1; \
	fi

warm-postgres: check-pgtestkit-tools ## Download the embedded PostgreSQL binaries into PG_BINARY_CACHE_DIR
	PG_RUNTIME_DIR="$(PG_WARM_DIR)/install" PG_DATA_DIR="$(PG_WARM_DIR)/data" pgtestkit
	test -n "$$(ls -A "$${PG_BINARY_CACHE_DIR:?set PG_BINARY_CACHE_DIR}")"

test-sqlite: ## Run tests with the sqlite backend
	RSTEST_TIMEOUT=$(RSTEST_TIMEOUT) $(GATE_RUSTFLAGS) $(CARGO) $(TEST_CMD) $(TEST_SQLITE_FEATURES)

test-wireframe-only: ## Run tests with legacy networking disabled
	RSTEST_TIMEOUT=$(RSTEST_TIMEOUT) $(GATE_RUSTFLAGS) $(CARGO) $(TEST_CMD) $(WIREFRAME_ONLY_FEATURES)

# Pay for the nested build the trybuild test starts, with no wall-clock cap, so
# the timed test finds the fixture dependency tree built (see
# `.config/nextest.toml`). `make test-rstest-bdd-ui` adds the gate's flags to
# any inherited `RUSTFLAGS`; the nextest setup script that delegates here for a
# direct or coverage run passes `NESTED_WARMUP_INHERIT=1`, so the warm-up builds
# under exactly the flags the caller's nextest run will use (the environment is
# left untouched, so an unset `RUSTFLAGS` stays unset and `.cargo/config.toml`
# applies). A failing warm-up fails with its own error.
WARMUP_ENV = $(if $(NESTED_WARMUP_INHERIT),,$(GATE_RUSTFLAGS) )

prepare-rstest-bdd-ui: | fetch ## Warm the nested trybuild build the rstest-bdd UI test starts
	$(WARMUP_ENV)$(CARGO) test --offline --locked -p rstest-bdd-ui-tests --test ui -- --test-threads=1

prepare-nested-builds: prepare-rstest-bdd-ui ## Warm every nested build the tests start

# The gate always warms under its own flags, whatever the caller's environment
# says: only the delegated setup script may inherit the caller's.
test-rstest-bdd-ui: override NESTED_WARMUP_INHERIT :=
test-rstest-bdd-ui: prepare-nested-builds ## Run compile-time rstest-bdd scenario tests
	# The `rstest-bdd-ui` profile raises the run-wide timeout, which an
	# override cannot do. See "Compile-time scenario contracts" in the
	# developers' guide.
	NESTED_BUILDS_PREPARED=1 NEXTEST_PROFILE=rstest-bdd-ui $(GATE_RUSTFLAGS) $(CARGO) $(TEST_CMD) -p rstest-bdd-ui-tests

# Serial: the 85 s in CI (run 48788452287) is the real nextest runs these tests
# launch, which already use the runner's cores; more pytest workers would only
# contend with them (wireframe measured that loss on two vCPUs).
test-rstest-bdd-ui-timeouts: ## Prove nextest enforces the UI gate's time budget
	# Unlike `test-workflow-contracts`, this target never skips: it exists to
	# show that a real nextest acts on the configured budgets, so a lane without
	# nextest must fail loudly rather than quietly drop the coverage it is here
	# to provide. The probe therefore stays a hard requirement, and it is run
	# through `$(CARGO)` because that is the Cargo the contracts themselves use
	# (`_fixture_env` scrubs the environment but not the toolchain the fixtures
	# are built with). The suite's own skip is disabled here for the same
	# reason: it protects the docs-tooling lane, which this target is not.
	# See "Compile-time scenario contracts" in the developers' guide.
	@$(CARGO) nextest --version || { \
		echo "cargo nextest is required: this target proves nextest enforces" >&2; \
		echo "the UI gate time budget and cannot run without it." >&2; \
		exit 1; }
	@PYTHONPATH=tests/workflow_contracts $(UV_ENV) $(UV) run --no-project \
		--python 3.14 --with pytest==9.0.2 --with pyyaml==$(PYYAML_VERSION) \
		--with hypothesis==6.168.5 \
		python -m pytest tests/workflow_contracts/test_rstest_bdd_ui_timeout_*.py \
		-c /dev/null --rootdir=. -p no:cacheprovider

test-verification: ## Run verification crate tests
	$(GATE_RUSTFLAGS) $(CARGO) $(TEST_CMD) -p mxd-verification

# The root package's runs above select `mxd` alone, and every other member has
# a target of its own (`-p` below, `test-validator-*`) except these two, whose
# tests nothing ran before.
test-members: ## Run the cli-defs and test-util crate tests
	$(GATE_RUSTFLAGS) $(CARGO) $(TEST_CMD) -p cli-defs -p test-util

test-fuzz-harness: ## Run the AFL harness's case-handling tests, which need no AFL runtime
	$(GATE_RUSTFLAGS) $(CARGO) $(TEST_CMD) -p fuzz

test-concurrency: ## Run the shared-state kernels' ordinary tests and doctests
	$(GATE_RUSTFLAGS) $(CARGO) $(TEST_CMD) -p mxd-concurrency
	$(GATE_RUSTFLAGS) $(CARGO) test --doc -p mxd-concurrency

check-loom: ## Lint and compile the Loom models without running them
	RUSTFLAGS="--cfg loom -D warnings" $(CARGO) clippy -p mxd-concurrency --all-targets -- -D warnings
	RUSTFLAGS="--cfg loom -D warnings" $(CARGO) test -p mxd-concurrency --release $(LOOM_TARGETS) --no-run

test-loom: ## Run the Loom models and require every expected model to pass
	LOOM_MAX_PREEMPTIONS=$(LOOM_MAX_PREEMPTIONS) RUSTFLAGS="--cfg loom -D warnings" $(UV_ENV) $(UV) run --script scripts/run_loom_models.py --expected $(LOOM_EXPECTED) -- $(CARGO) test -p mxd-concurrency --release $(LOOM_TARGETS)

# Serial: 9 tests in 8 s in CI (jobs API, run 48707954828), so xdist's worker
# start-up would cost more than it saves.
test-loom-runner: ## Test the Loom model runner script
	@$(UV_ENV) $(UV) tool run ruff@$(RUFF_VERSION) format --isolated --target-version py313 --check $(LOOM_RUNNER_SRCS)
	@$(UV_ENV) $(UV) tool run ruff@$(RUFF_VERSION) check --isolated --target-version py313 $(LOOM_RUNNER_SRCS)
	@PYTHONPATH=scripts $(UV_ENV) $(UV) run --no-project --python 3.14 \
		--with pytest==9.0.2 --with cmd-mox==0.2.0 --with "cyclopts>=4,<5" \
		python -m pytest tests/loom_runner scripts/run_loom_models.py --doctest-modules \
		-c /dev/null --rootdir=. -p no:cacheprovider -p cmd_mox.pytest_plugin

# The shared rust-prover-tools package owns Kani acquisition. CI installs it
# through the shared install-prover-tools action; `install-kani` is the local
# equivalent. The package revision is read from one file, and the Kani build
# from the reviewed pin in tools/kani/snapshot.toml. The snapshot installs under
# `.kani-snapshots` and covers Linux x86_64 only.
override PROVER_TOOLS_REF := $(strip $(shell awk '/^ref:/ { print $$2; exit }' tools/rust-prover-tools/REF))
PROVER_TOOLS ?= $(UV) tool run --python 3.14 \
	--from git+https://github.com/leynos/rust-prover-tools@$(PROVER_TOOLS_REF) prover-tools
KANI_SNAPSHOT_PIN ?= tools/kani/snapshot.toml
# Kani drives `rustc` through the snapshot's own toolchain, so the repository's
# nightly flags (`-Zthreads`, `mold`) neither apply nor are honoured there.
# `kani run` selects that toolchain, so `rustup` never installs the
# repository's own first. The command after `--` is the snapshot's `kani`.
KANI_FLAGS ?= -p mxd

install-kani: ## Install the pinned Kani snapshot (verified against its attestation)
	$(PROVER_TOOLS) kani snapshot install --repo-root . --pin $(KANI_SNAPSHOT_PIN)

kani: ## Run the Kani proof harnesses on the installed Kani snapshot
	RUSTFLAGS="-D warnings" $(PROVER_TOOLS) kani run --repo-root . \
		--snapshot-pin $(KANI_SNAPSHOT_PIN) -- kani $(KANI_FLAGS)

# nextest does not execute doctests; run them separately with the
# default (sqlite) backend, mirroring the template's split.
test-doc: ## Run documentation tests
	$(GATE_RUSTFLAGS) $(CARGO) test --doc --workspace $(TEST_SQLITE_FEATURES)

validator-sqlite-server: ## Build the sqlite wireframe server binary for validator runs
	$(MAKE) APP=mxd-wireframe-server sqlite

validator-postgres-server: ## Build the postgres wireframe server binary for validator runs
	$(MAKE) APP=mxd-wireframe-server postgres

test-validator-sqlite: validator-sqlite-server ## Run the hx validator against the sqlite wireframe server
	MXD_VALIDATOR_SERVER_BINARY=$(CURDIR)/target/debug/mxd-wireframe-server \
		RUSTFLAGS="-D warnings" $(CARGO) test -p validator --features sqlite

test-validator-postgres: validator-postgres-server ## Run the hx validator against the postgres wireframe server
	MXD_VALIDATOR_SERVER_BINARY=$(CURDIR)/$(POSTGRES_TARGET_DIR)/debug/mxd-wireframe-server \
		RUSTFLAGS="-D warnings" $(CARGO) test -p validator --no-default-features --features postgres

sqlite: target/debug/$(APP) ## Build debug sqlite binary

postgres: $(POSTGRES_TARGET_DIR)/debug/$(APP) ## Build debug postgres binary

sqlite-release: target/release/$(APP) ## Build release sqlite binary

postgres-release: $(POSTGRES_TARGET_DIR)/release/$(APP) ## Build release postgres binary

target/debug/$(APP):
	$(CARGO) build $(BUILD_JOBS) --bin $(APP) $(SQLITE_FEATURES)

$(POSTGRES_TARGET_DIR)/debug/$(APP):
	$(CARGO) build $(BUILD_JOBS) --bin $(APP) $(POSTGRES_FEATURES) --target-dir $(POSTGRES_TARGET_DIR)

target/release/$(APP):
	RUSTFLAGS="$${RUSTFLAGS-}" $(CARGO) build $(BUILD_JOBS) --release --bin $(APP) $(SQLITE_FEATURES)

$(POSTGRES_TARGET_DIR)/release/$(APP):
	RUSTFLAGS="$${RUSTFLAGS-}" $(CARGO) build $(BUILD_JOBS) --release --bin $(APP) $(POSTGRES_FEATURES) --target-dir $(POSTGRES_TARGET_DIR)

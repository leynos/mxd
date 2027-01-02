.PHONY: help all clean build release fetch test test-doc test-postgres test-sqlite test-wireframe-only test-verification test-fuzz-harness test-rstest-bdd-ui validator-sqlite-server validator-postgres-server test-validator-sqlite test-validator-postgres lint lint-postgres lint-sqlite lint-wireframe-only typecheck typecheck-postgres typecheck-sqlite typecheck-wireframe-only fmt check-fmt markdownlint nixie audit rust-audit corpus sqlite postgres sqlite-release postgres-release tlc tlc-handshake spelling test-codescene-boundary test-spelling-gate test-workflow-contracts check-locked test-dependabot-policy test-concurrency test-members check-loom test-loom test-loom-runner warm-postgres check-pgtestkit-tools prepare-nested-builds prepare-rstest-bdd-ui interrogate install-kani kani yamllint actionlint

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
# Every uv call goes through the vendored helper, which cleans the environment,
# uses the global uv cache, runs offline first and goes online at most once. See
# https://github.com/leynos/shared-actions/tree/main/uv_gate for the contract.
# Called directly: typos-config-builder at a release tag, which the spelling
# baseline requires.
UV_GATE ?= python3 scripts/uv_gate.py
UV ?= uv
# The helper finds uv on PATH, so a caller's UV=/path/to/uv is honoured by putting
# that uv's directory first on PATH for every recipe.
export PATH := $(if $(findstring /,$(UV)),$(patsubst %/,%,$(dir $(UV))):)$(PATH)
RUFF_VERSION ?= 0.15.12
PYYAML_VERSION ?= 6.0.3
TYPOS_CONFIG_BUILDER_VERSION ?= v0.1.3
TYPOS_CONFIG_BUILDER = $(UV) tool run --python 3.14 --from \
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
# Use the octal double quote so the Make reader can follow the quoted argument.
PGTESTKIT_VERSION := $(shell awk -F '\042' '/^name = \042pgtestkit\042$$/ { version_line = NR + 1 } NR == version_line { print $$2 }' Cargo.lock)
# SHA-256 digests of the official pgtestkit release binaries, shared with the
# runtime worker check in test-util. Contract tests override this path with a
# manifest matching their fake binaries.
PGTESTKIT_RELEASE_CHECKSUMS ?= $(CURDIR)/test-util/src/postgres/pgtestkit-release-checksums.txt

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
	@$(UV_GATE) tool --from ruff@$(RUFF_VERSION) -- ruff format --isolated --target-version py313 --check $(WORKFLOW_CONTRACT_SRCS)
	@$(UV_GATE) tool --from ruff@$(RUFF_VERSION) -- ruff check --isolated --target-version py313 $(WORKFLOW_CONTRACT_SRCS)
	@PYTHONPATH=tests/workflow_contracts $(UV_GATE) tool --python 3.14 --from 'pytest==9.0.2' --with pyyaml==$(PYYAML_VERSION) --with hypothesis==6.168.5 -- pytest tests/workflow_contracts -c /dev/null --rootdir=. \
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
INTERROGATE = $(UV_GATE) tool --from 'interrogate==$(INTERROGATE_VERSION)' -- interrogate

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

lint: interrogate lint-postgres lint-sqlite lint-wireframe-only yamllint actionlint ## Run Clippy and Whitaker for all feature sets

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
	@$(UV_GATE) tool --from ruff@$(RUFF_VERSION) -- ruff format --isolated --target-version py313 --check $(SPELLING_GATE_SRCS)
	@$(UV_GATE) tool --from ruff@$(RUFF_VERSION) -- ruff check --isolated --target-version py313 $(SPELLING_GATE_SRCS)
	@PYTHONPATH=tests/spelling_gate $(UV_GATE) tool --python 3.14 --from 'pytest==9.0.2' -- pytest tests/spelling_gate -c /dev/null --rootdir=. \
		-p no:cacheprovider

CODESCENE_BOUNDARY_SRCS := $(wildcard tests/codescene_boundary/*.py)

# Serial: 35 tests in 6 s in CI (run 48788452287), so xdist's worker start-up
# would cost more than it saves.
test-codescene-boundary: ## Assert CodeScene coverage stays owned by main
	@$(UV_GATE) tool --from ruff@$(RUFF_VERSION) -- ruff format --isolated --target-version py313 --check $(CODESCENE_BOUNDARY_SRCS)
	@$(UV_GATE) tool --from ruff@$(RUFF_VERSION) -- ruff check --isolated --target-version py313 $(CODESCENE_BOUNDARY_SRCS)
	@$(UV_GATE) tool --python 3.14 --from 'pytest==9.0.2' --with pyyaml==$(PYYAML_VERSION) -- pytest tests/codescene_boundary -c /dev/null --rootdir=. \

DEPENDABOT_POLICY_SRCS := $(wildcard tests/dependabot_policy/*.py)

# Serial: a one-second suite in CI (run 48788452287), so xdist's worker start-up
# would cost more than it saves.
test-dependabot-policy: ## Assert the Dependabot configuration holds what it must
	@$(UV_GATE) tool --from ruff@$(RUFF_VERSION) -- ruff format --isolated --target-version py313 --check $(DEPENDABOT_POLICY_SRCS)
	@$(UV_GATE) tool --from ruff@$(RUFF_VERSION) -- ruff check --isolated --target-version py313 $(DEPENDABOT_POLICY_SRCS)
	@$(UV_GATE) tool --python 3.14 --from 'pytest==9.0.2' --with pyyaml==$(PYYAML_VERSION) -- pytest tests/dependabot_policy -c /dev/null --rootdir=. \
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

# Keep the initial fetch online-capable. Only its consumers and their
# descendants inherit offline mode, including Cargo launched by test tools.
test: fetch test-postgres test-sqlite test-wireframe-only test-rstest-bdd-ui test-verification test-fuzz-harness test-concurrency test-members test-doc ## Run database, wireframe-only, rstest-bdd UI, verification, fuzz-harness, concurrency-kernel, workspace-member, and doc suites

# ClusterGuard is !Send, so postgres omits RSTEST_TIMEOUT, which needs Send
# (docs/pgtestkit-users-guide.md). The postgres profile allows cold starts.
# Per-test data directories preserve parallelism. See the developers' guide.
test-postgres: fetch check-pgtestkit-tools ## Run tests with the postgres backend
	CARGO_NET_OFFLINE=true NEXTEST_PROFILE=postgres PG_PASSWORD="$(PG_PASSWORD)" $(GATE_RUSTFLAGS) $(CARGO) $(TEST_CMD) --offline --locked -p mxd $(TEST_POSTGRES_FEATURES)
	CARGO_NET_OFFLINE=true $(GATE_RUSTFLAGS) $(CARGO) test --offline --locked -p test-util --lib --no-default-features --features postgres -- postgres:: server::target::startup::prebuilt_only

check-pgtestkit-tools: ## Verify the pgtestkit version and both release checksums
	@./scripts/verify-pgtestkit-tools.sh "$(PGTESTKIT_VERSION)" "$(PGTESTKIT_RELEASE_CHECKSUMS)"

warm-postgres: ## Download the embedded PostgreSQL binaries into PG_BINARY_CACHE_DIR
	PG_RUNTIME_DIR="$(PG_WARM_DIR)/install" PG_DATA_DIR="$(PG_WARM_DIR)/data" ./scripts/verify-pgtestkit-tools.sh "$(PGTESTKIT_VERSION)" "$(PGTESTKIT_RELEASE_CHECKSUMS)" --warm
	test -n "$$(ls -A "$${PG_BINARY_CACHE_DIR:?set PG_BINARY_CACHE_DIR}")"
	./scripts/verify-pgtestkit-cache.sh --repair "$${PG_BINARY_CACHE_DIR:?set PG_BINARY_CACHE_DIR}" "$(PG_WARM_DIR)/install"
	./scripts/verify-pgtestkit-cache.sh "$${PG_BINARY_CACHE_DIR:?set PG_BINARY_CACHE_DIR}" "$(PG_WARM_DIR)/install"

test-sqlite: fetch ## Run tests with the sqlite backend
	CARGO_NET_OFFLINE=true RSTEST_TIMEOUT=$(RSTEST_TIMEOUT) $(GATE_RUSTFLAGS) $(CARGO) $(TEST_CMD) --offline --locked -p mxd $(TEST_SQLITE_FEATURES)

test-wireframe-only: fetch ## Run tests with legacy networking disabled
	CARGO_NET_OFFLINE=true RSTEST_TIMEOUT=$(RSTEST_TIMEOUT) $(GATE_RUSTFLAGS) $(CARGO) $(TEST_CMD) --offline --locked -p mxd $(WIREFRAME_ONLY_FEATURES)

# Warm trybuild before the timed suite. Make adds the gate flags. Direct and
# coverage runs via .config/nextest.toml pass GATE_RUSTFLAGS= so an unset
# RUSTFLAGS still permits .cargo/config.toml defaults. Propagate warm-up errors.
# Allocate the Make log after fetch. Standalone nextest setup captures stdout.
UI_RUN ?= standalone
UI_RELEASE = $(if $(filter 1,$(MXD_UI_RELEASE)),--release)
override UI_LOG = $(eval override UI_LOG := $(shell mktemp /tmp/mxd-ui.XXXXXXXX))$(or $(UI_LOG),$(error cannot create UI log))
override UI_OUTPUT = $(if $(filter all test test-rstest-bdd-ui,$(or $(MAKECMDGOALS),all)),$(UI_LOG))
prepare-rstest-bdd-ui: | fetch ## Warm the nested trybuild build the rstest-bdd UI test starts
	@trap 'if [ $$? -ne 0 ] && [ -n "$(UI_OUTPUT)" ]; then cat "$(UI_OUTPUT)" >&2; rm -f "$(UI_OUTPUT)"; fi' EXIT && \
	CARGO_NET_OFFLINE=true MXD_UI_WARMUP=1 MXD_UI_RUN="$(or $(UI_OUTPUT),$(UI_RUN))" $(GATE_RUSTFLAGS) $(CARGO) test --offline --locked $(UI_RELEASE) -p rstest-bdd-ui-tests --test ui -- --test-threads=1 --nocapture $(if $(UI_OUTPUT),>"$(UI_OUTPUT)")

prepare-nested-builds: prepare-rstest-bdd-ui ## Warm every nested build the tests start

test-rstest-bdd-ui: fetch prepare-nested-builds ## Run compile-time rstest-bdd scenario tests
	# The `rstest-bdd-ui` profile raises the run-wide timeout, which an
	# override cannot do. See "Compile-time scenario contracts" in the
	# developers' guide.
	@trap 'rm -f "$(UI_LOG)"' EXIT; \
	ready=$$(sh scripts/ui-setup.sh receipt "$(UI_LOG)") || exit 1; \
	CARGO_NET_OFFLINE=true MXD_UI_RUN="$(UI_LOG)" NESTED_BUILDS_PREPARED="$$ready" NEXTEST_PROFILE=rstest-bdd-ui $(GATE_RUSTFLAGS) $(CARGO) $(TEST_CMD) --offline --locked $(UI_RELEASE) -p rstest-bdd-ui-tests

test-verification: fetch ## Run verification crate tests
	CARGO_NET_OFFLINE=true $(GATE_RUSTFLAGS) $(CARGO) $(TEST_CMD) --offline --locked -p mxd-verification

# The root package's runs above select `mxd` alone, and every other member has
# a target of its own (`-p` below, `test-validator-*`) except these two, whose
# tests nothing ran before.
test-members: fetch ## Run the cli-defs and test-util crate tests
	CARGO_NET_OFFLINE=true $(GATE_RUSTFLAGS) $(CARGO) $(TEST_CMD) --offline --locked -p cli-defs -p test-util

test-fuzz-harness: fetch ## Run the AFL harness's case-handling tests, which need no AFL runtime
	CARGO_NET_OFFLINE=true $(GATE_RUSTFLAGS) $(CARGO) $(TEST_CMD) --offline --locked -p fuzz

test-concurrency: fetch ## Run the shared-state kernels' ordinary tests and doctests
	CARGO_NET_OFFLINE=true $(GATE_RUSTFLAGS) $(CARGO) $(TEST_CMD) --offline --locked -p mxd-concurrency
	CARGO_NET_OFFLINE=true $(GATE_RUSTFLAGS) $(CARGO) test --offline --locked --doc -p mxd-concurrency

check-loom: fetch ## Lint and compile the Loom models without running them
	CARGO_NET_OFFLINE=true RUSTFLAGS="--cfg loom -D warnings" $(CARGO) clippy --offline --locked -p mxd-concurrency --all-targets -- -D warnings
	CARGO_NET_OFFLINE=true RUSTFLAGS="--cfg loom -D warnings" $(CARGO) test --offline --locked -p mxd-concurrency --release $(LOOM_TARGETS) --no-run

test-loom: fetch ## Run the Loom models and require every expected model to pass
	CARGO_NET_OFFLINE=true LOOM_MAX_PREEMPTIONS=$(LOOM_MAX_PREEMPTIONS) RUSTFLAGS="--cfg loom -D warnings" $(UV_GATE) script -- scripts/run_loom_models.py --expected $(LOOM_EXPECTED) -- $(CARGO) test --offline --locked -p mxd-concurrency --release $(LOOM_TARGETS)

# Serial: 9 tests in 8 s in CI (jobs API, run 48707954828), so xdist's worker
# start-up would cost more than it saves.
test-loom-runner: ## Test the Loom model runner script
	@$(UV_GATE) tool --from ruff@$(RUFF_VERSION) -- ruff format --isolated --target-version py313 --check $(LOOM_RUNNER_SRCS)
	@$(UV_GATE) tool --from ruff@$(RUFF_VERSION) -- ruff check --isolated --target-version py313 $(LOOM_RUNNER_SRCS)
	@PYTHONPATH=scripts $(UV_GATE) tool --python 3.14 --from 'pytest==9.0.2' --with cmd-mox==0.2.0 --with "cyclopts>=4,<5" -- pytest tests/loom_runner scripts/run_loom_models.py --doctest-modules \
		-c /dev/null --rootdir=. -p no:cacheprovider -p cmd_mox.pytest_plugin

# The shared rust-prover-tools package owns Kani acquisition. CI installs it
# through the shared install-prover-tools action; `install-kani` is the local
# equivalent. The package revision is read from one file, and the Kani build
# from the reviewed pin in tools/kani/snapshot.toml. The snapshot installs under
# `.kani-snapshots` and covers Linux x86_64 only.
override PROVER_TOOLS_REF := $(strip $(shell awk '/^ref:/ { print $$2; exit }' tools/rust-prover-tools/REF))
PROVER_TOOLS ?= $(UV_GATE) tool --python 3.14 --from git+https://github.com/leynos/rust-prover-tools@$(PROVER_TOOLS_REF) -- prover-tools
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
test-doc: fetch ## Run documentation tests
	CARGO_NET_OFFLINE=true $(GATE_RUSTFLAGS) $(CARGO) test --offline --locked --doc --workspace $(TEST_SQLITE_FEATURES)

validator-sqlite-server: fetch ## Build the sqlite wireframe server binary for validator runs
	CARGO_NET_OFFLINE=true $(CARGO) build --offline --locked $(BUILD_JOBS) --bin mxd-wireframe-server $(SQLITE_FEATURES)

validator-postgres-server: fetch ## Build the postgres wireframe server binary for validator runs
	CARGO_NET_OFFLINE=true $(CARGO) build --offline --locked $(BUILD_JOBS) --bin mxd-wireframe-server $(POSTGRES_FEATURES) --target-dir $(POSTGRES_TARGET_DIR)

test-validator-sqlite: validator-sqlite-server ## Run the hx validator against the sqlite wireframe server
	MXD_VALIDATOR_SERVER_BINARY=$(CURDIR)/target/debug/mxd-wireframe-server \
		CARGO_NET_OFFLINE=true RUSTFLAGS="-D warnings" $(CARGO) test --offline --locked -p validator --features sqlite

test-validator-postgres: validator-postgres-server ## Run the hx validator against the postgres wireframe server
	MXD_VALIDATOR_SERVER_BINARY=$(CURDIR)/$(POSTGRES_TARGET_DIR)/debug/mxd-wireframe-server \
		CARGO_NET_OFFLINE=true RUSTFLAGS="-D warnings" $(CARGO) test --offline --locked -p validator --no-default-features --features postgres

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

YAMLLINT ?= yamllint
ACTIONLINT ?= actionlint

# yamllint reads `.yamllint.yml`, which extends `.yamllint-estate.yml`, and
# resolves that path against the working directory, so it runs from the root.
yamllint: ## Lint every tracked YAML file strictly
	git ls-files --cached -- '*.yml' '*.yaml' >/dev/null
	git ls-files -z '*.yml' '*.yaml' | xargs -0 -r $(YAMLLINT) --strict --

actionlint: ## Lint the GitHub Actions workflows, including their shell scripts
	$(ACTIONLINT)

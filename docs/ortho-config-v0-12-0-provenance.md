# OrthoConfig v0.12.0 documentation provenance

The imported documentation is copied byte-for-byte from the
`leynos/ortho-config` repository. The source was fetched from annotated tag
`v0.12.0` and read from the immutable commit below.

| Source                                   | Tag object                                 | Peeled commit                              |
| ---------------------------------------- | ------------------------------------------ | ------------------------------------------ |
| `https://github.com/leynos/ortho-config` | `33317381aeab22b4639aa1733658b1c23e2baa2a` | `00d273c3bf3fa0b8009195c67be354df907c4a41` |

The tag object, peeled commit, and imported file hashes match the values
recorded in issue [#759](https://github.com/leynos/mxd/issues/759). No other
ref was used. The source commit is available at
[`00d273c3bf3fa0b8009195c67be354df907c4a41`](https://github.com/leynos/ortho-config/tree/00d273c3bf3fa0b8009195c67be354df907c4a41).

## Imported files

| Upstream path                     | Destination path                               | SHA-256                                                            |
| --------------------------------- | ---------------------------------------------- | ------------------------------------------------------------------ |
| `docs/users-guide.md`             | `docs/ortho-config-users-guide.md`             | `cf9bfb6f8d1b51a6153cca43d1c3b11d1ce9078a62e1163e7d889772bd5e7eaf` |
| `docs/v0-11-0-migration-guide.md` | `docs/ortho-config-v0-11-0-migration-guide.md` | `b19d19d05c644829585e5e78f7972d7d68487ff35501695890ea4fddad5f98da` |
| `docs/v0-12-0-migration-guide.md` | `docs/ortho-config-v0-12-0-migration-guide.md` | `1df1d8a62835f0208af65ea88121fb4c6a8a2c174bfe1e8a679077a9d77447e1` |

The earlier local users' guide at `docs/ortho-config-users-guide.md` was
replaced. Its previous SHA-256, from the v0.10.0 import, was
`84d1c97b77024224dc9220a12d4b749205d9bb2db54849185da21c969dda5575`. Earlier
imported migration guides remain separate historical records and were not
rewritten.

The upstream changelog was read from `CHANGELOG.md` at the same commit; it is
not imported. Its SHA-256 was
`e900c3409a2533af6abe1e2082bd863e3b88b10d7e34c64213de13bfb3e9e591`.

## Relative-link mapping

The imported files retain their upstream link text and anchors unchanged.
Intra-document anchors continue to resolve in each copy. Cross-document links
inside the upstream `docs/` directory use the following mapping; the source
copies deliberately keep the original relative targets.

| Upstream target                   | Local guide                                                        |
| --------------------------------- | ------------------------------------------------------------------ |
| `docs/users-guide.md`             | [OrthoConfig user's guide](ortho-config-users-guide.md)            |
| `docs/v0-12-0-migration-guide.md` | [v0.12.0 migration guide](ortho-config-v0-12-0-migration-guide.md) |
| `docs/v0-11-0-migration-guide.md` | [v0.11.0 migration guide](ortho-config-v0-11-0-migration-guide.md) |
| `docs/v0-10-0-migration-guide.md` | [v0.10.0 migration guide](ortho-config-v0-10-0-migration-guide.md) |
| `docs/v0-9-0-migration-guide.md`  | [v0.9.0 migration guide](ortho-config-v0-9-0-migration-guide.md)   |

Because the imported files must remain byte-for-byte copies, Markdown rendering
does not rewrite their relative links. The original source names are retained,
so a relative `users-guide.md` link in an imported migration guide would
otherwise open mxd's own `docs/users-guide.md`. For local navigation, use the
following anchor mapping to the OrthoConfig user's guide instead.

| Imported link fragment                                     | Local destination                                                                                                                              |
| ---------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| `#build-the-first-layered-cli`                             | [Build the first layered CLI](ortho-config-users-guide.md#build-the-first-layered-cli)                                                         |
| `#choose-locales`                                          | [Choose locales](ortho-config-users-guide.md#choose-locales)                                                                                   |
| `#collect-bridge-cache-metrics`                            | [Collect bridge-cache metrics](ortho-config-users-guide.md#collect-bridge-cache-metrics)                                                       |
| `#declare-how-a-command-renders-its-output`                | [Declare how a command renders its output](ortho-config-users-guide.md#declare-how-a-command-renders-its-output)                               |
| `#declare-structured-output-and-exit-classes`              | [Declare structured output and exit classes](ortho-config-users-guide.md#declare-structured-output-and-exit-classes)                           |
| `#derive-based-template`                                   | [Derive-based template](ortho-config-users-guide.md#derive-based-template)                                                                     |
| `#give-each-subcommand-its-own-settings`                   | [Give each subcommand its own settings](ortho-config-users-guide.md#give-each-subcommand-its-own-settings)                                     |
| `#give-one-environment-field-its-own-value-parser`         | [Give one environment field its own value parser](ortho-config-users-guide.md#give-one-environment-field-its-own-value-parser)                 |
| `#handle-every-load_first-outcome`                         | [Handle every load_first outcome](ortho-config-users-guide.md#handle-every-load_first-outcome)                                                 |
| `#inject-sources-into-a-subcommand`                        | [Inject sources into a subcommand](ortho-config-users-guide.md#inject-sources-into-a-subcommand)                                               |
| `#keep-profile-values-out-of-generated-documentation`      | [Keep profile values out of generated documentation](ortho-config-users-guide.md#keep-profile-values-out-of-generated-documentation)           |
| `#merge-nested-environment-variables`                      | [Merge nested environment variables](ortho-config-users-guide.md#merge-nested-environment-variables)                                           |
| `#recover-from-missing-required-values`                    | [Recover from missing required values](ortho-config-users-guide.md#recover-from-missing-required-values)                                       |
| `#remove-unicode-isolation-marks-from-localized-output`    | [Remove Unicode isolation marks from localized output](ortho-config-users-guide.md#remove-unicode-isolation-marks-from-localized-output)       |
| `#report-requirements-inside-nested-types`                 | [Report requirements inside nested types](ortho-config-users-guide.md#report-requirements-inside-nested-types)                                 |
| `#resolve-discovery-and-merging-without-process-state`     | [Resolve discovery and merging without process state](ortho-config-users-guide.md#resolve-discovery-and-merging-without-process-state)         |
| `#run-test-subprocesses-under-a-deadline`                  | [Run test subprocesses under a deadline](ortho-config-users-guide.md#run-test-subprocesses-under-a-deadline)                                   |
| `#test-discovery-without-changing-the-process-environment` | [Test discovery without changing the process environment](ortho-config-users-guide.md#test-discovery-without-changing-the-process-environment) |
| `#use-one-environment-and-inject-the-working-directory`    | [Use one environment and inject the working directory](ortho-config-users-guide.md#use-one-environment-and-inject-the-working-directory)       |
| `#validate-skill-manifests-against-commands`               | [Validate skill manifests against commands](ortho-config-users-guide.md#validate-skill-manifests-against-commands)                             |

To keep local navigation working without altering the imported bytes, the
repository provides landing pages at the upstream-relative migration-guide
paths: `v0-9-0-migration-guide.md`, `v0-10-0-migration-guide.md`,
`v0-11-0-migration-guide.md`, and `v0-12-0-migration-guide.md`. Each links to
the corresponding `ortho-config-*` copy. Links to `users-guide.md` land on
mxd's own user guide, which carries an OrthoConfig reference section with a
bridge for the discovery example.

The v0.11.0 guide's cross-reference to
`v0-12-0-migration-guide.md#4-review-windows-path-shapes-on-an-injected-working-directory`
maps to
[the local v0.12.0 migration guide](ortho-config-v0-12-0-migration-guide.md#4-review-windows-path-shapes-on-an-injected-working-directory).

All other relative targets in the imported copies resolve against the same
immutable upstream commit. Use this URL base for files:

```text
https://github.com/leynos/ortho-config/blob/00d273c3bf3fa0b8009195c67be354df907c4a41/
```

The `examples/hello_world/` directory uses the matching `tree` URL. The
upstream targets that are not imported include:

- `CHANGELOG.md`
- `README.md`
- `examples/hello_world/`
- `ortho_l10n/README.md`
- `docs/adrs/adr-0004-cargo-external-subcommand-entry-point.md`
- `docs/adrs/adr-0016-dual-renderer-metadata-surface.md`
- `docs/adrs/adr-0029-windows-path-shapes-in-injected-working-directories.md`
- `docs/cargo-orthohelp-api-guide.md`
- `docs/cargo-orthohelp-design.md`
- `docs/developers-guide.md`
- `docs/v0-10-0-migration-guide.md` (imported as a historical local guide)
- `docs/v0-9-0-migration-guide.md` (imported as a historical local guide)

## Version boundary and history

The imported user's guide and migration guides describe published v0.12.0. The
v0.11.0 guide covers the changes from v0.10.0, including renderer metadata,
`ortho_config_test_helpers` changes, and injected environment sources. The
v0.12.0 guide covers nested environment keys, CLI precedence, missing required
values, subcommand bounds, explicit configuration selectors, Windows path
shapes, bounded `extends` chains, nested `cli(...)` keys, metadata
construction, roff helpers, and generated documentation.

mxd adopts neither the documentation-IR nor agent-context metadata surfaces, so
the renderer, roff, profile-redaction, structured-output, and skill-manifest
sections describe capabilities that are not used by this repository. The v0.12
fail-closed explicit-selector policy matches mxd's existing
`explicit_mode = "required_exclusive"` contract and is exercised by the CLI
tests.

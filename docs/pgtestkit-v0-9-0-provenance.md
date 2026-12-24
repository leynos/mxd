# pgtestkit v0.9.0 documentation provenance

The imported documentation is a generated copy of two guides from the
`leynos/pg-embed-setup-unpriv` repository at annotated tag `v0.9.0`. The
repository name is unchanged for this release; `pgtestkit` is the new package
name. No other ref was used.

| Source                                            | Tag object                                 | Peeled commit                              |
| ------------------------------------------------- | ------------------------------------------ | ------------------------------------------ |
| `https://github.com/leynos/pg-embed-setup-unpriv` | `4092e89d3529cdf75c8140f19a6d421fbd01eab0` | `30f421f5ffa9647fd730bff33cf708223d4b7815` |

The tag object `4092e89d3529cdf75c8140f19a6d421fbd01eab0` peels to commit
[`30f421f5ffa9647fd730bff33cf708223d4b7815`](https://github.com/leynos/pg-embed-setup-unpriv/tree/30f421f5ffa9647fd730bff33cf708223d4b7815).
The published `pgtestkit` 0.9.0 crate has SHA-256
`be1bf85a822b7a7798c052977ab1936f4a7c945784401cb2a168e02ef46bd5b0`, matching
crates.io metadata; its `src/` and `docs/` trees are byte-identical to the
tagged checkout, and its `.cargo_vcs_info.json` names the same commit.

## Release binary checksums (v0.9.0, historical)

At the v0.9.0 adoption, the harness and Makefile verified `pgtestkit` and
`pg_worker` by SHA-256 against the binaries extracted from the five official
`v0.9.0` release archives. Each archive digest below matched the `.sha256`
asset published with the release before the binaries were hashed. These v0.9.0
digests are historical: the branch now pins v0.9.1, and the current binary
digests in `test-util/src/postgres/pgtestkit-release-checksums.txt` are tied by
the workflow contract tests to the locked `Cargo.lock` version. See
[Update to v0.9.1](#update-to-v091) for the current release archives and
checksums.

| Target triple               | Release archive SHA-256                                            |
| --------------------------- | ------------------------------------------------------------------ |
| `aarch64-apple-darwin`      | `f403c4326915f6adb43acc4dc46902c473dc5865f810812f63e072ec82b29bf1` |
| `aarch64-unknown-linux-gnu` | `aaa79e7f56bf0257de06ac8f73ada29d5a55c1d8f250df641870897f9fef777f` |
| `x86_64-apple-darwin`       | `4372bd6bfc81d4ce7e9fb66cb4517f07e1fc57efc2c2273f5bcfe2d2effcb0e4` |
| `x86_64-pc-windows-msvc`    | `8444539c7cd3b5242da76d97870d71c9feda30107db5ae1eb861743d0a01fee8` |
| `x86_64-unknown-linux-gnu`  | `75e9ceb43cde77e3eacffc6c10a7bee465716851a39e031b84e253ff35b7fe10` |

Releases built from source rather than the official archives will not match
these digests. `pg_worker` has no version query yet (upstream
[#522](https://github.com/leynos/pg-embed-setup-unpriv/issues/522)), so the
digest identifies the binary as the locked release.

## Vendoring tool

The guides were generated with
[`agent-helper-scripts`](https://github.com/leynos/agent-helper-scripts) at
commit `170c087825e98aae753c671ecee79a262264aa64` using
`scripts/vendor_tagged_guides_cli.py`:

```sh
uv run --script /home/leynos/git/agent-helper-scripts/scripts/vendor_tagged_guides_cli.py \
    --tag v0.9.0 \
    --repository leynos/pg-embed-setup-unpriv \
    --source /home/leynos/.cache/pgtestkit-828-upstream/docs \
    --output docs \
    --map users-guide.md=pgtestkit-users-guide.md \
    --map v0-9-0-migration-guide.md=pgtestkit-v0-9-0-migration-guide.md
```

The upstream checkout was verified independently before the tool ran:
`git rev-parse HEAD` equalled the peeled commit, the annotated tag resolved to
the tag object above, and the working tree was clean. Following the tool's
convention, the tool converts relative links outside protected regions to
absolute URLs pinned to the `v0.9.0` tag, maps links between the vendored
guides to local paths, and inserts the provenance note under the first
level-one heading. The annotated tag resolved to the peeled commit above when
the import was made; the tag-pinned URLs resolve to that verified commit.

## Imported files

| Upstream path                    | Destination path                           | Upstream SHA-256                                                   | Imported SHA-256                                                   |
| -------------------------------- | ------------------------------------------ | ------------------------------------------------------------------ | ------------------------------------------------------------------ |
| `docs/users-guide.md`            | `docs/pgtestkit-users-guide.md`            | `a5543f8b025f232db9b6697a385e7d92483878784feca23d8bc06b0b195fc997` | `57580a5475a6c61dac4a912dfbbb4591cf788e4e6576eed87861be794aac213b` |
| `docs/v0-9-0-migration-guide.md` | `docs/pgtestkit-v0-9-0-migration-guide.md` | `67f51f03ce150ef3b22db82ea00823b227e023b56bc51baf3c51a6c777764398` | `081f2226e979b9f6de50b7b8630687bba237b9da8291a4edaadeab66a1986384` |

The upstream changelog at the same commit was read for provenance but is not
imported. Its SHA-256 is
`35285d38adc31e8da8da541cb85b0572a2a0948c9cc06a8f79349738f1bc8bee`.

The imported guides retain their upstream prose, including the second-person
wording in the migration checklist, so the imported hashes stay reproducible.
This is a documented exception to the repository documentation style guide.

The superseded local guides `docs/pg-embed-setup-unpriv-users-guide.md`,
`docs/pg-embed-setup-unpriv-v0-5-0-migration-guide.md` and
`docs/pg-embed-setup-unpriv-v0-6-0-migration-guide.md` are retired and removed.
Completed execplans keep their historical references to those paths; they are
not updated retroactively. The active repository-owned links live in
`docs/design.md`, `docs/developers-guide.md` and `docs/users-guide.md` and
point at the imported pgtestkit guides.

## Relative-link mapping

Links between the two imported guides were rewritten to local filenames:

| Upstream target                  | Local guide                                                   |
| -------------------------------- | ------------------------------------------------------------- |
| `docs/users-guide.md`            | [pgtestkit users' guide](pgtestkit-users-guide.md)            |
| `docs/v0-9-0-migration-guide.md` | [v0.9.0 migration guide](pgtestkit-v0-9-0-migration-guide.md) |

All other relative targets are tag-pinned by the vendoring tool and use this
URL base:

```text
https://github.com/leynos/pg-embed-setup-unpriv/blob/v0.9.0/
```

The `v0.9.0` annotated tag resolved to commit
`30f421f5ffa9647fd730bff33cf708223d4b7815` at import time. Links written by
hand in this repository (for example to the upstream v0.8.0 migration guide)
use the full commit SHA so they stay pinned to the verified source.

The upstream targets that are not imported include:

- `docs/cache.md`
- `docs/extensions.md`
- `docs/ortho-config-docs.md`
- `docs/ortho-config-v0-12-0-migration-guide.md`
- `docs/v0-8-0-migration-guide.md`

## Version boundary and history

The imported guide and migration guide describe the published `pgtestkit` 0.9.0
release. The v0.9.0 guide covers the changes from v0.8.0 only; the move from
mxd's 0.7.0 baseline also crosses the upstream
[v0.8.0 migration guide](https://github.com/leynos/pg-embed-setup-unpriv/blob/30f421f5ffa9647fd730bff33cf708223d4b7815/docs/v0-8-0-migration-guide.md),
whose new `runtime_preflight` field needs no source change in mxd because it
does not construct `TestBootstrapSettings` literals. The Linux
runtime-compatibility preflight that arrived in 0.8.0 still runs on the normal
bootstrap path, so an incompatible host fails the PostgreSQL test bootstrap;
the imported guide lists the supported host images and runtime packages.

## Update to v0.9.1

The branch now ships `pgtestkit` 0.9.1. The v0.9.0 guides above remain the
vendored upstream documentation for the release that introduced the package
rename and are retained unchanged. The published `pgtestkit` 0.9.1 crate has
SHA-256 `a0e2146f1d2713adade4e4b5a48afdfd24f661a797d946d46b3300432870d009`. The
`v0.9.1` annotated tag object `a4a06d237bcaa88bbb5fe05234d4f28295b69d8d` peels
to commit `7330041aec7583cea3d0ff510743ccc8b048ff43`, which the published
crate's `.cargo_vcs_info.json` names. The 0.9.1 release archives were checked
against the published `.sha256` assets before extracting the binary digests now
recorded in `test-util/src/postgres/pgtestkit-release-checksums.txt`:

| Target triple               | Release archive SHA-256                                            |
| --------------------------- | ------------------------------------------------------------------ |
| `aarch64-apple-darwin`      | `0f90e9ed7d246c9a219ff8549c6a94f7444238dc46519e4f5d810d0c0695d225` |
| `aarch64-unknown-linux-gnu` | `7bc5f9ba578e272c56dfa18b937a060c77844eb5d68adb5a1b64821627a97cca` |
| `x86_64-apple-darwin`       | `3b5f13c3f861f26eee5c3defb95fe830673541b1f33beb298a912ec1a41911d6` |
| `x86_64-pc-windows-msvc`    | `656b6632de21773d849c9feb1e253e104ff157af8ff0bd2187b339fff125fcae` |
| `x86_64-unknown-linux-gnu`  | `1cb5e16b11dafa16239896a99b7cf3bd697fbf14a3811eb817d9f4aea29888f7` |

The v0.9.1 release removes YAML configuration support, makes `json5` and `toml`
explicit pgtestkit features, and repairs stale binary cache entries
automatically. See the upstream
[v0.9.1 upgrade note](https://github.com/leynos/pg-embed-setup-unpriv/blob/v0.9.1/docs/v0-9-1-migration-guide.md).

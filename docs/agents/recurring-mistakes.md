# Recurring mistakes and what holds each

Issue 483's rule for a mistake that keeps coming back: first change who owns
the thing, then use a type, then a compiler or CI check, then a behaviour
test. An instruction is for a constraint that still needs judgment. This
table lists the mistakes that recurred during the 483 run
(`docs/plans/agent-ready-483.md`) and the lever that holds each now. Before
you add an instruction to a CLAUDE.md, check whether a row here already has
a check for it, and whether a check would do the job better.

| Mistake | Seen | Holds it now | Lever | Where |
|---|---|---|---|---|
| A run writes into the real profile (`~/Library/Application Support/Specular`, `errors.log`) | twice: the `--cli` run's error log, the first `mod clone --use` | `mod clone` writes only into a home it is sure of; the wrappers set `SPECULAR_ERROR_LOG`, `SPECULAR_NATIVE_CONFIG_DIR` and `TMPDIR` inside the run and fail closed | ownership, test | `specular-cli/tests/mod_clone/which_home.rs`, `fixtures/scenarios/cli/run.sh` |
| A shipped mod declares the wrong `api` | 15 manifests at once | `mod check` fails an understated `api`; every shipped mod must declare exactly what it is seen to use | test | `specular-mods/tests/shipped.rs` `every_shipped_mod_names_real_icons_and_the_api_mod_check_sees` |
| A mod names an icon with no glyph | with the `api` row | same test; the guide's icon list must be the glyphs | test | `shipped.rs` `the_guide_lists_every_icon_by_name` |
| The declarations miss a registry name (`shape.set` was not in `CommandName`) | once, found by a fixture | `CommandName`, `StateKey` and the host components must equal the registry | test | `specular-mods/tests/contract.rs` `the_declared_names_are_the_registrys` |
| A mod surface name goes or moves without notice | not yet | the inventory snapshot fails on any change | test | `specular-mods/tests/inventory.rs`, `native/scripts/mod-audit.sh` |
| The route inventory goes stale | once | every route classified in `routes.txt` | test | `specular-api/tests/api/routes.rs` |
| A crate gains a forbidden dependency | once (`6ebc1e14`, the CLI on `specular-interact`) | the manifests' edges are checked, and the test caught it | CI check | `specular-shell/tests/layers.rs` |
| File I/O inside a pure crate's `src/` | no | instruction, plus review | instruction | `native/CLAUDE.md` layer rules |
| A behaviour scenario does not end with `undo-to-start` | three Kit scenarios, one rename scenario | instruction; 10 of 75 scripts lack it today, some rightly (window-only resize runs) | instruction | `native/CLAUDE.md` "Tests" |
| A file grows past the size guide | twice (`kit/view/field.rs` 413, `specular-mods/src/set.rs` 404) | instruction | instruction | `CLAUDE.md` "Code principles" |
| A wildcard arm over `Kind`, `Tool` or `Gesture` | no | instruction; clippy's pedantic `match_wildcard_for_single_variants` covers a single variant only | instruction | `native/CLAUDE.md` |
| A commit takes in another agent's staged files | three times (`ec2eee03`, `02180f3a`, `01fc9a5e`) | instruction: commit with `git commit … -- <paths>` | instruction | the orchestration prompt |

## Why three rows stay instructions

- **File size.** The guide says "about 400 lines". 24 files under
  `native/crates/*/src` are over 400 today. A hard limit needs an
  allowlist of those 24. A ceiling that lets them grow (500, say) would
  have caught neither recurrence. Whether a file holds one responsibility
  is a judgment, so this stays an instruction.
- **Undo at the end of a scenario.** The rule is about scenarios that
  change the document, so a list of required scripts would be wrong both
  ways. The check that fits is in the scenario runner: fail a script whose
  saved canvas at its end differs from its start and that has no
  `undo-to-start`. That belongs to the runner's owner. Until it lands, this
  stays an instruction.
- **I/O in a pure crate.** Whether a clock read or a path helper counts as
  I/O needs judgment. If it recurs, the next step is a grep test over the
  pure crates' `src/` for `std::fs`, `std::env` and `std::process`.

# Revision notes

Read-only review of the frozen evaluation files against `db40c76d3f48766f25cb0bf63cffe9a3bef8f77d` and the relevant source in the current checkout. No prompt, application source, fixture canvas or Rust integration test has been changed.

## Task 1 environment

Verified the bundle executable's case in `specular-shell/scripts/bundle-app.sh`. `APP_NAME="Specular"` is passed to `make_app`, which copies the binary to `Contents/MacOS/Specular`. The original executable case was correct. Removed the fixed installation path and required an evaluator-supplied absolute `BUNDLE`.

Moved all evaluator evidence beneath the temporary work directory. Retained the disposable configuration and copied space in the user's existing macOS account.

Verified the following launch behavior.

- `specular-shell/src/prefs.rs` uses the nonempty `SPECULAR_NATIVE_CONFIG_DIR` override before the platform configuration directory. The shell uses that app home for preferences, layouts, themes and mods.
- `specular-shell/src/agent_tools.rs` rejects installation through `Places::find` whenever the configuration override is nonempty. This prevents CLI linking, skill installation and refresh, setup completion writes and automatic setup eligibility.
- `specular-shell/src/kit/main.rs` skips the updater, skill refresh and automatic setup dialog when `debug_input::scripted()` is true. The inline `SPECULAR_SHELL_SCRIPT` makes every study launch scripted. The file-based override is unset.
- `specular-shell/src/launch.rs` and `space/locate.rs` open the supplied canvas path directly, bypassing first-run space selection and remembered user-space lookup. `--source synthetic` avoids a persistent CEF profile.
- `specular-shell/src/api/discovery.rs` honors the explicit discovery path in both binding branches. `SPECULAR_PORT=0` requests an ephemeral port. The port setting alone does not isolate discovery. `specular-cli/src/client.rs` reads the same override.
- `specular-shell/src/api/mod.rs` removes the discovery file on normal shutdown when its contents still match the file the server wrote.
- `specular-shell/src/crash_log.rs` has a separate `SPECULAR_ERROR_LOG` override. Added it because the native configuration override alone does not redirect the error log.
- `specular-shell/src/app/repos_run.rs` accepts an independent repos-file override. Set it inside the study configuration. Unset inherited resize-trace and script destinations.
- `specular-cli/src/session.rs` uses `SPECULAR_SESSION_ID` before its fallback session file. The checker, CLI and screenshot code also use temporary files. Redirected temporary-directory variables and `HOME` below the work directory, covering remaining home-relative paths such as the sharing account file.

**Isolation limitation.** The application environment redirects the identified Specular file locations. It cannot guarantee containment of every filesystem write. `specular-mods/src/grant.rs` grants trusted mods unrestricted subprocess execution. macOS and third-party components can also maintain files through platform services independently of these variables. The revised fixture requires the study runner to enforce the write boundary before launch. That enforcement and actual filesystem behavior have not been verified on the study machine.

## Finding 1 — offline mod props

**Accepted.** `specular-mods/src/check.rs` derives the checker name from the directory basename, looks for `mods/<name>/props`, then searches only direct object entries of `layout.file`. `specular-api/src/state.rs` returns the interaction state's keys. The window's `ModSet::sync` in `specular-mods/src/set.rs` separately publishes props under each live copy ID.

A raw state dump can therefore produce null props offline for a working nested layout block. Live copy IDs and host-added props also make a general reconstruction from the layout alone unreliable.

Made offline checks diagnostic throughout. Live rendering, grouping, selection, restart and restoration remain mandatory. Optional diagnostics use fresh copies of the frozen configuration, tolerate checker exit failures and preserve live error evidence. The checker writes or removes sibling `.error` files as shown in `specular-mod-check/src/main.rs`.

## Finding 2 — replay, preparation and sidebar visibility

**2a accepted.** The original `await_file` accepted any existing nonempty marker at the given path. Every launch now receives a fresh evidence directory through `mktemp -d`. The script paths are substituted after that directory is allocated. Timed CLI sampling also checks an explicit phase-end marker before and after the reads. Replays retain prior evidence without consuming its markers.

**2b accepted.** The recovery process previously omitted the first row's preparation. Each row now has a recorded preparation variable. Calibration, selection and disabled-action recovery share `row_start`, including the same canvas, camera, tool, opening sequence and preparation. Recovery includes an additional pre-click capture and permits ordinary reopening or renewed preparation when the drag changes panel state.

**2c accepted.** The fixture's sidebar has `"hidden": true`. `specular-interact/src/chrome/state.rs` checks layout visibility before the sidebar session gate. `specular-shell/src/kit/debug_input/run.rs` implements `sidebar on` by changing the session flag alone. `specular-interact/src/chrome/toggle.rs` implements the layout override and persists it per layout.

Retained the hidden-sidebar fixture. The sidebar opening sequence now runs `ui.show` and `sidebar on`. An already visible panel requires neither operation. Restoration accounts separately for evaluator-introduced layout and session changes.

## Finding 3 — pasted-note selection and undo

**Accepted.** Added explicit selection checks for the margin and outside-page pastes, retained the first paste's selection check and checked selection again after movement where applicable. Added direct sticky text and rectangle observations for the later cases.

Each paste now independently requires available undo history, exactly one explicit undo, the starting saved document and empty undo history. The final `undo-to-start` runs only after those assertions.

Verified the forms in `specular-shell/src/script/step.rs`, `expect.rs`, `check.rs`, `check/entity.rs` and `check/saved.rs`. `@top` resolves to the frontmost entity. Selection comparisons require the complete selected ID set. `expect undo some` and `expect undo none` use `App::can_undo`. `expect saved same-as start` compares the saved document while excluding view-only `appState`.

`specular-shell/src/headless/steps.rs` confirms that `undo-to-start` repeatedly undoes until history is empty, so it cannot establish a single undo by itself.

The confirmed first failure at `db40c76d` remains **`check.txt` line 14**, where the expected front-page anchor ID is absent. The first 14 lines are unchanged. The ordinary canvas paste branch in `specular-interact/src/clipboard.rs` only assigns the anchor when a page is shown alone.

## Finding 4 — arrangement selection and undo

**Partly accepted.** The original script already checked selection after each initial arrangement. It also checked that one undo after an arrangement and its repeat restored the starting document and left no undo history. An ordinary extra undo entry from the arrangement or repeat would already fail those checks.

The original script omitted selection and saved-document checks immediately after the repeated commands. It also relied on the draining `undo-to-start` after column redo.

Added independent single-undo checks before testing repetition, marked each correct arrangement, checked the saved document and selected IDs after repetition, and explicitly checked the final undo after redo. Both directions now verify that repeating the arrangement preserves the document and selection while leaving exactly one undo necessary to return to the start.

Verified `mark NAME`, `expect saved same-as mark NAME`, the selection and history checks, and the undo and redo key forms against the existing script parser and runner. `specular-doc/src/history.rs` stores selection state on both sides of a history entry, and `specular-interact/src/update/document.rs` restores that state during undo and redo.

The confirmed first failure at `db40c76d` remains **`check.txt` line 10**, where `a` has rectangle `(100,120,100,60)` instead of `(100,160,100,60)`. The first 10 lines are unchanged.

## Finding 5 — baseline verification status

**Accepted.** Replaced the obsolete compilation and GPU-blocker statements in the three acceptance files with the confirmed study-machine baseline observations.

| Task | Confirmed first failure at `db40c76d` |
|---|---|
| 2 | `frozen_label.rs:50` — full ellipse clip instead of the centered 70% clip |
| 3 | `check.txt:14` — missing front-page anchor ID |
| 4 | `check.txt:10` — unchanged top alignment for `a` |

The original baseline runs are recorded in the evaluation directory's provenance. This revision did not rerun them.

## Still unverified

- Task 1's complete live procedure, including actual write containment, bundle startup, screenshots, sampling, nested props, preparation replay and restoration.
- Execution of the revised task 3 and task 4 scripts. The added forms were checked against source, and the confirmed baseline prefixes remain unchanged.
- Complete passing runs of the independent checks against correct reference implementations.
- Green four-command regression baselines on the study machine.
- Direct simultaneous activation of a panel row during an already-held canvas drag. The task 1 procedure measures command refusal and subsequent panel recovery separately.

No compilation, application launch, filesystem modification or behavioral test execution was performed during this read-only revision.

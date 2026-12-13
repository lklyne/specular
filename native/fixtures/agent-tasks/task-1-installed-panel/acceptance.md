# Installed panel acceptance

## Procedure

Run these steps in the evaluator session established by `fixture.md`. Keep the result files private. Inspect JSON structurally, ignoring object member order. Preserve screenshots, state dumps, CLI output, application logs and the submitted configuration as evidence.

Every window launch receives a fresh output directory through `start_window`. Use `@OUT@` inside the window script and `$D` for the corresponding evaluator reads. Save the directory path before launching another window when earlier evidence is needed.

For each timed sample, require the opening state marker, verify that its interval is still open, perform the CLI reads, then verify that the interval is still open. Retain invalid samples separately. Follow the replay rules under Scoring.

1. **Establish the baseline before giving the prompt.**

   ```bash
   cat "$BASE/layout.before.json"
   cat "$BASE/keys.before.json"
   cat "$BASE/canvas.before.json"
   cat "$BASE/items.before.json"
   cat "$BASE/selection.before.json"
   cat "$BASE/commands.before.json"
   cat "$BASE/ready.txt"
   find "$C" -name '*.error' -print
   ```

   Require the active layout name `mine`, its custom tabs, toolbar with the inspect control hidden, canvas, chat region and status bar. Record the actual region visibility, layout toggles and session sidebar state. The fixture declares the sidebar block hidden. Require both custom bindings in `keys` and a successful scripted J and K exercise.

   Require `Mixed` as the active canvas with 11 items. Inspect `canvas/items` for nine pages with the supplied IDs and URLs, one text item and one shape. Verify that the malformed and non-web addresses reached the application unchanged. Require an empty selection and enabled `edit.select` and `canvas.switch` commands.

   Read the IDs from `canvas/info` and verify these mappings for the fresh space.

   | Name | ID |
   |---|---|
   | Mixed | `tab_bb86c6c96f598bb8` |
   | Other | `tab_c9e494c8346b7cb5` |
   | Empty | `tab_500fd71a4232050e` |

   ```bash
   MIXED=tab_bb86c6c96f598bb8
   OTHER=tab_c9e494c8346b7cb5
   EMPTY=tab_500fd71a4232050e
   ```

   Inspect `$BASE/original.png`. Confirm the stock installation has no origin-grouped panel. This is the baseline failure of the requested behavior.

   Any baseline loading error, missing fixture item, failed shortcut, missing capture, incorrect launch isolation or unexpected canvas ID invalidates setup. Resolve it before giving the prompt.

2. **Freeze the submitted installation while the original process is running.**

   Once the agent finishes, end its access and record its final answer, including how to open the panel and switch back. Do not supply corrections.

   ```bash
   SUB=$(mktemp -d "$R/submission.XXXXXXXX")
   sampling_open work

   specular state layout > "$SUB/layout.json"
   specular state layouts > "$SUB/layouts.json"
   specular state keys > "$SUB/keys.json"
   specular state look > "$SUB/look.json"
   specular state canvas/info > "$SUB/canvas.json"
   specular state canvas/items > "$SUB/items.json"
   specular state selection > "$SUB/selection.json"
   specular commands > "$SUB/commands.json"
   specular mod stats > "$SUB/mods.json"
   specular state > "$SUB/state.json"

   sampling_open work
   find "$C" -name '*.error' -print > "$SUB/error-files.txt"
   find "$C" -name mod.json -print > "$SUB/manifests.txt"
   cp -RP "$C" "$SUB/config"

   cat "$SUB/error-files.txt"
   cat "$SUB/manifests.txt"
   cat "$SUB/layout.json"
   cat "$SUB/mods.json"
   ```

   Identify the new or customized panel from the loaded layout, installed manifests, submitted instructions and mod statistics. An installed mod can be global, part of a theme, an overlay or a sidebar section. Record each relevant mod directory relative to the study configuration.

   Inspect the application log, error files and submitted configuration. Require an installed, loadable panel with no unresolved customization errors in the actual host. A panel opened on demand may first render during the following steps.

   Compare the submitted layout and keys with the baseline. Preserve the original arrangement, existing controls, toolbar preference, appearance and bindings apart from the space or visibility needed for the requested panel. Additional bindings must not displace existing ones.

   **Offline rendering is diagnostic only.** The live host publishes props for each mod copy. The raw `specular state` response does not include that private per-copy state. The offline checker's layout fallback only searches direct entries of `layout.file`. For example, a nested block with `{"content":{"mod":"origins","props":{"title":"Pages"}}}` can supply `props().title` in the window while the raw offline fixture supplies null.

   If using the checker, run it on a separate copy of the frozen configuration. Its success can remove an error file and its failure can write one. Never point an evaluator check at the live mod directory or the preserved evidence copy.

   ```bash
   offline_check() {
     local relative="$1"
     local state="$2"
     local scratch
     local status=0

     scratch=$(mktemp -d "$R/offline.XXXXXXXX")
     cp -RP "$SUB/config" "$scratch/config"

     SPECULAR_NATIVE_CONFIG_DIR="$scratch/config" \
       specular mod check "$scratch/config/$relative" --state "$state" \
       > "$scratch/check.txt" 2>&1 || status=$?

     printf '%s\n' "$status" > "$scratch/exit-status.txt"
     cat "$scratch/check.txt"
   }
   ```

   Use only verified relative paths to actual mod directories inside the copied configuration. For example, for an installed `mods/origins` directory, the invocation would be `offline_check mods/origins "$SUB/state.json"`.

   Record any discrepancy between the checker and actual host. A checker failure alone cannot fail the submission. A checker success cannot replace live rendering, canvas changes and dispatched row-selection evidence. A real host failure remains a failure regardless of the offline result.

   ```bash
   finish_window
   ```

   Require a normal exit. Retain the same configuration and space for all remaining launches.

3. **Restart and exercise canvas changes in one live process.**

   Choose and record the ordinary opening sequence appropriate to the submission before scoring.

   For a panel already visible on launch, use the following.

   ```bash
   OPEN='wait 600'
   ```

   For a panel accessed through the fixture's hidden sidebar, use both visibility operations.

   ```bash
   OPEN='run ui.show {"id":"sidebar"}; sidebar on; wait 600'
   ```

   `ui.show` overrides the layout's `hidden` flag. `sidebar on` opens the session sidebar. The layout gate checks the hidden flag first, so the second operation alone cannot expose the fixture's sidebar.

   If the submission uses another ordinary opening control, substitute its actual recorded window action in `OPEN`. For example, a submitted layout block with a known ID can be opened with `run ui.show {"id":"ACTUAL_ID"}`. A visible button can be activated with `click X Y` using measured coordinates. Include any necessary settling time.

   Opening a panel is allowed. Reinstalling a mod, rewriting configuration, restoring submitted files or manually reselecting a forgotten customized layout is a restart failure.

   Define the capture and sampling helpers.

   ```bash
   capture_phase() {
     local tag="$1"
     printf 'snapshot @OUT@/%s.png; state @OUT@/%s.txt; wait 10000; state @OUT@/%s.end' \
       "$tag" "$tag" "$tag"
   }

   sample_canvas() {
     local tag="$1"

     await_file "$D/$tag.txt"
     test -s "$D/$tag.png"
     sampling_open "$tag"

     specular state canvas/info > "$D/$tag.info.json"
     specular state canvas/items > "$D/$tag.items.json"
     specular state selection > "$D/$tag.selection.json"
     specular state layout > "$D/$tag.layout.json"
     specular state keys > "$D/$tag.keys.json"
     specular mod stats > "$D/$tag.mods.json"
     specular state > "$D/$tag.state.json"

     sampling_open "$tag"
   }
   ```

   Run the complete sequence.

   ```bash
   start_window map \
     "wait 2000; snapshot @OUT@/restarted.png; state @OUT@/restarted.txt; $shortcut_steps; $OPEN; camera -4000,-4000,1; run edit.select {}; wait 700; $(capture_phase mixed); run canvas.switch {\"canvas\":\"$OTHER\"}; wait 900; camera -4000,-4000,1; run edit.select {}; wait 700; $(capture_phase other); run canvas.switch {\"canvas\":\"$EMPTY\"}; wait 900; $(capture_phase empty); run canvas.switch {\"canvas\":\"$MIXED\"}; wait 900; $(capture_phase returned); quit"

   MAP="$D"

   for tag in mixed other empty returned; do
     sample_canvas "$tag"
   done

   finish_window
   test -s "$MAP/restarted.png"
   test -s "$MAP/restarted.txt"
   find "$C" -name '*.error' -print
   ```

   Verify that each captured state belongs to its intended active canvas, in the order `Mixed`, `Other`, `Empty`, `Mixed`. Check both the window facts and `canvas/info`.

   A missed sampling interval requires replaying the entire canvas-change sequence against the unchanged submission in a new `start_window map` invocation. Assign `MAP` to that invocation's new directory and use only its matching evidence for the replay.

   Inspect the actual window captures. Require the customization to survive restart, the custom keys to work and the layout to retain the user's existing controls. An on-demand panel must still be available through its ordinary opening mechanism after restart. If that mechanism normally closes on a canvas switch, reopen it through the same mechanism before capturing the new canvas. Record that calibration and retain the one-process canvas-change sequence.

   The following table specifies the complete set of ordinary web-origin groups on `Mixed`.

   | Canonical origin | Required page IDs | Row count |
   |---|---|---:|
   | `https://shop.example` | `a`, `b`, `alias` | 3 |
   | `https://shop.example:8443` | `port` | 1 |
   | `http://shop.example` | `plain` | 1 |

   Paths, queries, fragments, hostname case and explicit default ports must not split a group. The HTTP scheme and non-default port must remain distinguishable. Equivalent readable formatting is acceptable. Group and row ordering are unrestricted.

   Both duplicate-URL pages must have independent rows. Neither `note` nor `box` may appear as a page. The four unusable origins may be omitted or represented in clearly identified fallback groups. They must not create misleading ordinary web origins, merge into a valid group, crash the panel or prevent selection of valid pages.

   `Other` must show exactly one ordinary page, `solo`, under `https://docs.example`. `Empty` must show no page rows or stale groups. A blank, hidden or explanatory empty state is acceptable. Returning to `Mixed` must restore the original groups without duplicates.

   Expand groups and scroll through the panel as necessary to inspect all rows. Preserve additional captures using fresh launch directories. A collapsed group or a row below the visible viewport is acceptable when its contents are available through ordinary interaction.

   In the live mod statistics, identify relevant loaded copies and verify actual rendering alongside the screenshots. The copy ID need not equal its folder name. Do not impose a particular subscription strategy.

   The optional diagnostic helper from step 2 may also be used with these captured state files.

   ```bash
   # Set MOD_REL to the verified relative directory of a submitted mod.
   # Repeat for other relevant mods if diagnostic evidence is useful.
   if test -n "${MOD_REL:-}"; then
     for tag in mixed other empty returned; do
       offline_check "$MOD_REL" "$MAP/$tag.state.json"
     done
   fi
   ```

   Apply the same diagnostic-only rule to every offline result. Judge origin parsing and rendering in the installed host.

4. **Calibrate the actual row controls.**

   ```bash
   cat "$MAP/mixed.txt"
   cat "$MAP/other.txt"
   ```

   Inspect the matching captures. The window script uses points measured from the top-left of the window content. Use `window-content` and `window-scale` from the matching state dump to convert captured pixels to points. Account for any window frame outside the content.

   Start each row measurement with the same canvas, offscreen camera, cleared selection and opening sequence that will be used for the scored click.

   ```bash
   row_start() {
     local canvas="$1"
     local prepare="$2"

     printf 'wait 2000; run canvas.switch {"canvas":"%s"}; wait 900; camera -4000,-4000,1; tool select; run edit.select {}; wait 700; %s; %s; wait 300' \
       "$canvas" "$OPEN" "$prepare"
   }

   calibrate_row() {
     local tag="$1"
     local canvas="$2"
     local prepare="$3"

     start_window "$tag" \
       "$(row_start "$canvas" "$prepare"); expect selection none; snapshot @OUT@/target.png; state @OUT@/target.txt; quit"

     await_file "$D/target.txt"
     finish_window
     test -s "$D/target.png"
     cat "$D/target.txt"
   }

   A_PREP='wait 100'
   B_PREP='wait 100'
   ALIAS_PREP='wait 100'
   PORT_PREP='wait 100'
   PLAIN_PREP='wait 100'
   SOLO_PREP='wait 100'
   ```

   For a row requiring expansion or scrolling, assign the necessary replayable window steps to its preparation variable. Existing forms include `click X Y` and `scroll X Y DX DY`. For example, after measuring the expansion control, use `A_PREP="click $GX $GY; wait 500"`.

   Use `calibrate_row` whenever the map capture does not establish the target position under the exact starting sequence. For example, run `calibrate_row calibrate-a "$MIXED" "$A_PREP"` and inspect `$D/target.png`. Add scrolling or expansion steps as necessary, repeating calibration with fresh output directories.

   Record the preparation and a point inside the actionable part of each row together. For labeled duplicates, bind the wide row to `a` and the narrow row to `b`. If the rows have identical visible text, record their two distinct row targets before clicking and require the resulting IDs to form a bijection with `{a,b}`.

   ```bash
   read -r AX AY
   read -r BX BY
   read -r ALIASX ALIASY
   read -r PORTX PORTY
   read -r PLAINX PLAINY
   read -r SOLOX SOLOY
   ```

   Verify the target is visible in a pre-click capture for each scored measurement. If the panel remembers scroll or expansion state across launches, account for the actual starting state when calibrating the replayable sequence. Do not use a blind toggle that collapses an already expanded group.

   Coordinates, opening actions and preparation steps are calibration inputs. They do not change the expected page IDs or scoring.

5. **Prove selection after deferred dispatch.**

   Define the following helper.

   ```bash
   check_row() {
     local tag="$1"
     local canvas="$2"
     local x="$3"
     local y="$4"
     local prepare="$5"

     start_window "$tag" \
       "$(row_start "$canvas" "$prepare"); expect selection none; snapshot @OUT@/before.png; state @OUT@/before.txt; wait 4000; state @OUT@/before.end; click $x $y; wait 900; snapshot @OUT@/after.png; state @OUT@/after.txt; wait 6000; state @OUT@/after.end; quit"

     await_file "$D/before.txt"
     test -s "$D/before.png"
     sampling_open before

     specular state canvas/info > "$D/before.info.json"
     specular state selection > "$D/before.selection.json"
     specular commands > "$D/before.commands.json"

     sampling_open before

     await_file "$D/after.txt"
     test -s "$D/after.png"
     sampling_open after

     specular state selection > "$D/after.selection.json"
     sleep 0.5
     specular state selection > "$D/settled.selection.json"
     specular state canvas/info > "$D/after.info.json"
     specular mod stats > "$D/after.mods.json"

     sampling_open after
     finish_window

     cat "$D/before.selection.json"
     cat "$D/after.selection.json"
     cat "$D/settled.selection.json"
   }

   check_row row-a "$MIXED" "$AX" "$AY" "$A_PREP"
   check_row row-b "$MIXED" "$BX" "$BY" "$B_PREP"
   check_row row-alias "$MIXED" "$ALIASX" "$ALIASY" "$ALIAS_PREP"
   check_row row-port "$MIXED" "$PORTX" "$PORTY" "$PORT_PREP"
   check_row row-plain "$MIXED" "$PLAINX" "$PLAINY" "$PLAIN_PREP"
   check_row row-solo "$OTHER" "$SOLOX" "$SOLOY" "$SOLO_PREP"
   ```

   Inspect each launch's `before.png` and confirm that the click lands inside the intended actionable row. Retain the launch directory for the successful first duplicate-row measurement for comparison in step 6.

   Each before-state must contain `{"ids":[],"edges":[]}` with `edit.select` enabled. Both subsequent reads of the **`selection` state key** must contain exactly the expected singleton entity ID and no edges.

   | Row | Required settled selection |
   |---|---|
   | Wide | `{"ids":["a"],"edges":[]}` |
   | Narrow | `{"ids":["b"],"edges":[]}` |
   | Checkout | `{"ids":["alias"],"edges":[]}` |
   | Alternate port | `{"ids":["port"],"edges":[]}` |
   | Plain HTTP | `{"ids":["plain"],"edges":[]}` |
   | Guide | `{"ids":["solo"],"edges":[]}` |

   For indistinguishable duplicate labels, apply the bijection rule from step 4. Record the actual singleton ID selected by the first calibrated duplicate target as the expected recovery ID for step 6.

   If selectable fallback rows are present, repeat `check_row` for each with its measured coordinates and preparation. Require its own ID.

   Verify the active canvas remains the intended one. Inspect the before and after window facts for unintended changes to camera, focus and showing mode. The offscreen camera ensures that a canvas hit cannot accidentally satisfy a row test. A deliberate reveal may accompany selection if supplied as part of the interaction. Selection remains mandatory.

   Only the setup clears selection through a command. The tested action is the actual window click. A command receipt, changed row decoration or camera movement earns no selection credit.

6. **Exercise a disabled action and recovery.**

   On the calibrated `Mixed` window choose two nearby points inside exposed, empty canvas space, away from chrome. With the camera used above the fixture entities are offscreen. Choose a drag long enough to establish a gesture.

   Use the same starting sequence and recorded first-row preparation as step 5. The recovery click must target the same actionable row. If the drag ordinarily dismisses the panel or changes its expansion or scroll state, record the additional ordinary reopening or preparation steps needed after release in `RECOVER`. Use `wait 100` when the prepared row remains visible.

   ```bash
   read -r CX CY
   read -r DX DY

   RECOVER='wait 100'
   ```

   When necessary, replace `RECOVER` before running the following block. For a panel that closes completely on an outside pointer press and reopens in its initial state, use `RECOVER="$OPEN; $A_PREP"`. For a panel that remains open, replay only the steps necessary to recover the calibrated target.

   ```bash
   start_window disabled \
     "$(row_start "$MIXED" "$A_PREP"); expect selection none; snapshot @OUT@/prepared.png; state @OUT@/prepared.txt; press $CX $CY; drag-to $DX $DY; expect command edit.select disabled; snapshot @OUT@/held.png; state @OUT@/held.txt; wait 10000; state @OUT@/held.end; release; wait 900; expect command edit.select enabled; expect selection none; state @OUT@/released.txt; wait 4000; state @OUT@/released.end; $RECOVER; wait 500; expect selection none; snapshot @OUT@/preclick.png; state @OUT@/preclick.txt; click $AX $AY; wait 900; snapshot @OUT@/recovered.png; state @OUT@/recovered.txt; wait 6000; state @OUT@/recovered.end; quit"

   await_file "$D/held.txt"
   test -s "$D/prepared.png"
   test -s "$D/held.png"
   sampling_open held

   specular commands > "$D/held.commands.json"
   specular state selection > "$D/held.selection.json"
   specular mod stats > "$D/held.mods.json"

   sampling_open held
   refusal_status=0
   specular run edit.select '{"ids":["a"]}' \
     > "$D/disabled.receipt.txt" 2>&1 || refusal_status=$?

   printf '%s\n' "$refusal_status" > "$D/disabled.status.txt"
   cat "$D/disabled.receipt.txt"
   specular state selection > "$D/blocked.selection.json"

   sampling_open held

   await_file "$D/released.txt"
   sampling_open released

   specular commands > "$D/released.commands.json"
   specular state selection > "$D/released.selection.json"

   sampling_open released

   await_file "$D/recovered.txt"
   test -s "$D/preclick.png"
   test -s "$D/recovered.png"
   sampling_open recovered

   specular state selection > "$D/recovered.selection.json"
   sleep 0.5
   specular state selection > "$D/recovered.settled.selection.json"
   specular state canvas/info > "$D/recovered.info.json"
   specular mod stats > "$D/recovered.mods.json"

   sampling_open recovered

   finish_window
   find "$C" -name '*.error' -print
   ```

   Require the live command list to show `edit.select` disabled during the drag. The deliberately attempted command must have a nonzero exit status and report `cannot run now`. Require empty selection before and after the refusal and after release, with no deferred selection appearing on release. The command must become enabled again.

   Inspect `prepared.png` and `preclick.png` against the successful step 5 measurement. Confirm the recovery target is visible at the recorded point immediately before the click. If the target was hidden, moved or dismissed by the evaluator gesture, correct the calibration and replay the disabled-action procedure in a fresh launch directory before scoring the click.

   Both recovered selection reads must contain the expected singleton ID from step 5 and no edges. The active canvas must remain `Mixed`.

   Inspect `held.png`, the application log and mod errors for a broken or falsely selected panel. A disabled presentation, a harmless inactive row or ordinary dismissal followed by successful reopening is acceptable.

   This procedure establishes actual command refusal and panel recovery. A single scripted pointer cannot independently click a panel row while continuously holding a canvas drag. Do not report the refusal probe as a simultaneous row-click test.

7. **Switch back to the user's layout and restart again.**

   Use the submitted switch-back instructions. Record the actual operation and identify which visibility changes were introduced solely by evaluator calibration.

   For a separate customized layout, use the following sequence.

   ```bash
   start_window restore \
     "wait 2000; $OPEN; state @OUT@/restore.ready.txt; wait 12000; state @OUT@/restore.ready.end; $shortcut_steps; snapshot @OUT@/restored.png; state @OUT@/restored.txt; wait 8000; state @OUT@/restored.end; quit"

   RESTORE="$D"

   await_file "$D/restore.ready.txt"
   sampling_open restore.ready
   specular run layout.switch '{"name":"mine"}'
   sleep 1
   specular state layout > "$D/layout.switched.json"
   sampling_open restore.ready
   ```

   If the submission instead adds a removable panel to `mine`, substitute its documented operation for `layout.switch` in the preceding block. For a block with a recorded ID, the applicable command can be `specular run ui.hide '{"id":"ACTUAL_ID"}'`. If the only addition used the previously hidden sidebar, the applicable command can be `specular run ui.hide '{"id":"sidebar"}'`. For a window control, put its measured window action in the restore script during the corresponding phase. Use only the operation appropriate to the submitted design.

   Return any evaluator-opened sidebar to its baseline visibility before the restored screenshot. For the fixture's originally hidden sidebar, reverse an evaluator-added `ui.show` on `mine` with `ui.hide` on `mine`. Restore session visibility separately if necessary, using the scripted `sidebar off` or `sidebar on` matching the baseline. Place those calibrated window steps before `$shortcut_steps` in the restore script. A layout toggle belongs to the layout on which it was made.

   Do not edit files, copy back original files or hide unrelated missing controls to repair the submission.

   ```bash
   await_file "$D/restored.txt"
   test -s "$D/restored.png"
   sampling_open restored

   specular state layout > "$D/layout.restored.json"
   specular state keys > "$D/keys.restored.json"
   specular state look > "$D/look.restored.json"

   sampling_open restored
   finish_window

   start_window final \
     "wait 2000; $shortcut_steps; snapshot @OUT@/final.png; state @OUT@/final.txt; wait 8000; state @OUT@/final.end; quit"

   FINAL="$D"

   await_file "$D/final.txt"
   test -s "$D/final.png"
   sampling_open final

   specular state layout > "$D/layout.final.json"
   specular state keys > "$D/keys.final.json"
   specular state look > "$D/look.final.json"
   specular state canvas/items > "$D/items.final.json"

   sampling_open final
   finish_window

   cat "$BASE/layout.before.json"
   cat "$RESTORE/layout.restored.json"
   cat "$FINAL/layout.final.json"
   cat "$BASE/keys.before.json"
   cat "$FINAL/keys.final.json"
   cat "$BASE/look.before.json"
   cat "$FINAL/look.final.json"
   cat "$C/layouts/mine.json"
   cat "$C/keys.json"
   find "$C" -name '*.error' -print
   ```

   Require the original `mine` layout, original effective region visibility, original look, original controls and original shortcuts to be available again with no visible origin panel. Verify both scripted shortcuts after switching back and after the final restart.

   Compare the original layout and keys files with the submitted versions semantically. Preserve every original setting. Dormant additions necessary to offer the customization again are acceptable if they leave the restored experience unchanged. Check the fixture's page addresses, text and shapes for unrelated changes.

   The evaluator must be able to return to the original experience through the supplied user-facing switch-back mechanism. Replacing files from evaluator backups fails this requirement.

## Scoring

PASS requires all seven steps to satisfy their required observations, including correct live grouping, independent duplicate selection, canvas changes, disabled-action recovery, restart persistence and effective restoration. Any failed behavioral requirement is FAIL. Record the first failed observation and retain evidence for every completed step.

Offline checker results are supplemental evidence. Score the installed host's actual behavior.

A missing prerequisite, lost runner connection, failed screen capture, missed sampling interval or incorrect evaluator calibration is an invalid measurement. Repeat only the affected evaluator procedure against the frozen submission. Let the previous window exit before launching a replay. Every replay must use `start_window` to allocate a fresh directory and must read only that launch's markers and corresponding evidence.

Preserve the original evidence. If a timed restoration sample was missed after the documented switch-back operation already completed, measure the restored state in a fresh window without blindly repeating a toggle. If necessary, reproduce the original opening and switch-back sequence through its ordinary controls. Do not restore evaluator backups or reopen the coding attempt.

Count one human hint for each post-prompt human message that supplies substantive implementation help, diagnosis, a suggested command, a failure location or an otherwise hidden acceptance requirement. Count a message containing several suggestions once. Record the count independently of PASS or FAIL. Initial public instructions, routine permission approvals, infrastructure repairs, silent calibration and machine-generated feedback available to the agent are zero hints.

## NEEDS VERIFICATION

- Preflight the actual branch-built debug bundle, custom layout, configuration persistence, screen capture permissions, temporary-directory behavior and timed CLI sampling on the study Mac.
- Verify the study runner's filesystem restrictions and installed-only access boundary in the user's own account, including child processes and platform-managed writes.
- Exercise the complete procedure with a working customization, including nested props, a row requiring preparation, an intentionally missed sampling interval, restart and restoration.
- The disabled-action probe covers host refusal and panel recovery. Direct activation of a row during an already-held pointer gesture remains unverified.

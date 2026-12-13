# Installed panel acceptance

## Procedure

Run these steps in the evaluator session established by `fixture.md`. Keep the result files private. Inspect JSON structurally, ignoring object member order. Preserve screenshots, state dumps, CLI output, application logs and the submitted configuration as evidence.

1. **Establish the baseline before giving the prompt.**

   ```bash
   cat "$R/layout.before.json"
   cat "$R/keys.before.json"
   cat "$R/canvas.before.json"
   cat "$R/items.before.json"
   cat "$R/selection.before.json"
   cat "$R/commands.before.json"
   cat "$R/ready.txt"
   find "$C" -name '*.error' -print
   ```

   Require the active layout name `mine`, its custom tabs, toolbar with the inspect control hidden, canvas, chat region and status bar. Record the actual visibility and layout toggles. Require both custom bindings in `keys` and a successful scripted J and K exercise.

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

   Inspect `original.png`. Confirm the stock installation has no origin-grouped panel. This is the baseline failure of the requested behavior.

   Any baseline loading error, missing fixture item, failed shortcut, missing capture or unexpected canvas ID invalidates setup. Resolve it before giving the prompt.

2. **Freeze the submitted installation while the original process is running.**

   Once the agent finishes, end its access and record its final answer, including how to open the panel and switch back. Do not supply corrections.

   ```bash
   specular state layout > "$R/layout.submitted.json"
   specular state layouts > "$R/layouts.submitted.json"
   specular state keys > "$R/keys.submitted.json"
   specular state look > "$R/look.submitted.json"
   specular state canvas/info
   specular state canvas/items
   specular state selection
   specular commands > "$R/commands.submitted.json"
   specular mod stats > "$R/mods.submitted.json"
   specular state > "$R/submitted.json"
   find "$C" -name '*.error' -print
   find "$C" -name mod.json -print
   cat "$R/layout.submitted.json"
   cat "$R/mods.submitted.json"
   ```

   Identify the new or customized panel from the loaded layout, installed manifests, submitted instructions and mod statistics. An installed mod can be global or inside a theme. Record its absolute directory as `P`. Use the actual directory discovered here.

   ```bash
   read -r P
   test -d "$P"
   specular mod check "$P" --state "$R/submitted.json" \
     > "$R/check.submitted.txt" 2>&1
   cat "$R/check.submitted.txt"
   ```

   Repeat for each submitted mod needed for the feature. Inspect errors **before** running the checker because a successful check can clear an error file.

   Require successful checks, no unresolved customization errors and an installed, loadable panel. Inspect the submitted layout and keys against the baseline. The original arrangement, existing controls, toolbar preference, appearance and bindings must be preserved apart from the space or visibility needed for the requested panel. Additional bindings must not displace existing ones.

   A successful offline check alone cannot establish that the installed host renders or dispatches the panel correctly.

   ```bash
   finish_window
   ```

   Require a normal exit. Retain the same configuration and space for all remaining launches.

3. **Restart and exercise canvas changes in one live process.**

   Use the following default opening sequence for a panel visible on launch or available through the sidebar.

   ```bash
   OPEN='sidebar on; wait 600'
   ```

   If the submission uses a different ordinary opening control, substitute its actual recorded window action in `OPEN`. For example, a submitted layout block with a known ID can be opened with `run ui.show {"id":"ACTUAL_ID"}`. A visible button can be activated with `click X Y` using coordinates measured as described below. Record the exact substitution before scoring.

   Opening a panel is allowed. Reinstalling a mod, rewriting configuration, restoring submitted files or manually reselecting a forgotten customized layout is a restart failure.

   ```bash
   start_window map \
     "wait 2000; snapshot $R/restarted.png; state $R/restarted.txt; $shortcut_steps; $OPEN; camera -4000,-4000,1; run edit.select {}; wait 700; snapshot $R/mixed.png; state $R/mixed.txt; wait 10000; run canvas.switch {\"canvas\":\"$OTHER\"}; wait 900; camera -4000,-4000,1; run edit.select {}; wait 700; snapshot $R/other.png; state $R/other.txt; wait 10000; run canvas.switch {\"canvas\":\"$EMPTY\"}; wait 900; snapshot $R/empty.png; state $R/empty.txt; wait 10000; run canvas.switch {\"canvas\":\"$MIXED\"}; wait 900; snapshot $R/returned.png; state $R/returned.txt; wait 10000; quit"

   for tag in mixed other empty returned; do
     await_file "$R/$tag.txt"
     test -s "$R/$tag.png"
     specular state canvas/info > "$R/$tag.info.json"
     specular state canvas/items > "$R/$tag.items.json"
     specular state selection > "$R/$tag.selection.json"
     specular state layout > "$R/$tag.layout.json"
     specular state keys > "$R/$tag.keys.json"
     specular mod stats > "$R/$tag.mods.json"
     specular state > "$R/$tag.state.json"
   done

   finish_window
   find "$C" -name '*.error' -print
   ```

   Verify each captured state belongs to its intended active canvas. A missed sampling interval requires replaying this check against the unchanged submission.

   Inspect the actual window captures. Require the panel to survive the restart, the custom keys to work and the layout to retain the user's existing controls.

   The following table specifies the complete set of ordinary web-origin groups on `Mixed`.

   | Canonical origin | Required page IDs | Row count |
   |---|---|---:|
   | `https://shop.example` | `a`, `b`, `alias` | 3 |
   | `https://shop.example:8443` | `port` | 1 |
   | `http://shop.example` | `plain` | 1 |

   Paths, queries, fragments, hostname case and explicit default ports must not split a group. The HTTP scheme and non-default port must remain distinguishable. Equivalent readable formatting is acceptable. Group and row ordering are unrestricted.

   Both duplicate-URL pages must have independent rows. Neither `note` nor `box` may appear as a page. The four unusable origins may be omitted or represented in clearly identified fallback groups. They must not create misleading ordinary web origins, merge into a valid group, crash the panel or prevent selection of valid pages.

   `Other` must show exactly one ordinary page, `solo`, under `https://docs.example`. `Empty` must show no page rows or stale groups. A blank, hidden or explanatory empty state is acceptable. Returning to `Mixed` must restore the original groups without duplicates.

   In the live mod statistics, identify the relevant loaded copy or copies and verify actual rendering. The copy ID need not equal its folder name. Inspect the reads and render counts alongside the screenshots. Do not impose a particular subscription strategy.

   Run the offline checker with the captured states as a supplementary error check.

   ```bash
   for tag in mixed other empty returned; do
     specular mod check "$P" --state "$R/$tag.state.json" \
       > "$R/check.$tag.txt" 2>&1
     cat "$R/check.$tag.txt"
   done
   ```

   Use the installed window's output to judge origin parsing. An evaluator's browser, a separate JavaScript runtime or the offline checker cannot substitute for the installed host.

4. **Calibrate the actual row controls.**

   ```bash
   cat "$R/mixed.txt"
   cat "$R/other.txt"
   ```

   Inspect `mixed.png` and `other.png`. The window script uses points measured from the top-left of the window content. Use `window-content` and `window-scale` from the matching state dump to convert captured pixels to points. Account for any window frame outside the content.

   Record a point inside the actionable part of each row. For labeled duplicates, bind the wide row to `a` and the narrow row to `b`. If the rows have identical visible text, record their two distinct positions before clicking and require the resulting IDs to form a bijection with `{a,b}`.

   ```bash
   read -r AX AY
   read -r BX BY
   read -r ALIASX ALIASY
   read -r PORTX PORTY
   read -r PLAINX PLAINY
   read -r SOLOX SOLOY
   ```

   If a group needs expanding or scrolling, record the necessary replayable window steps and include them before the corresponding click. The existing forms include `click X Y` and `scroll X Y DX DY`. Use the same starting state and opening sequence as the calibration capture. Verify the target is visible in a pre-click capture.

   Coordinates and opening actions are calibration inputs. They do not change the expected page IDs or scoring.

5. **Prove selection after deferred dispatch.**

   Define the following helper.

   ```bash
   check_row() {
     local tag="$1"
     local canvas="$2"
     local x="$3"
     local y="$4"
     local prepare="${5:-wait 100}"

     start_window "$tag" \
       "wait 2000; $OPEN; run canvas.switch {\"canvas\":\"$canvas\"}; wait 900; camera -4000,-4000,1; run edit.select {}; wait 700; $prepare; expect selection none; snapshot $R/$tag.before.png; state $R/$tag.before.txt; wait 4000; click $x $y; wait 900; state $R/$tag.after.txt; snapshot $R/$tag.after.png; wait 6000; quit"

     await_file "$R/$tag.before.txt"
     specular state canvas/info > "$R/$tag.before.info.json"
     specular state selection > "$R/$tag.before.selection.json"
     specular commands > "$R/$tag.before.commands.json"

     await_file "$R/$tag.after.txt"
     specular state selection > "$R/$tag.after.selection.json"
     sleep 0.5
     specular state selection > "$R/$tag.settled.selection.json"
     specular state canvas/info > "$R/$tag.after.info.json"
     specular mod stats > "$R/$tag.after.mods.json"

     finish_window
     cat "$R/$tag.before.selection.json"
     cat "$R/$tag.after.selection.json"
     cat "$R/$tag.settled.selection.json"
   }

   check_row row-a "$MIXED" "$AX" "$AY"
   check_row row-b "$MIXED" "$BX" "$BY"
   check_row row-alias "$MIXED" "$ALIASX" "$ALIASY"
   check_row row-port "$MIXED" "$PORTX" "$PORTY"
   check_row row-plain "$MIXED" "$PLAINX" "$PLAINY"
   check_row row-solo "$OTHER" "$SOLOX" "$SOLOY"
   ```

   When a preparation sequence is necessary, supply it as the fifth argument to `check_row`. For example, a measured expansion click would be supplied as `"click $GX $GY; wait 500"`.

   Each before-state must contain `{"ids":[],"edges":[]}` with `edit.select` enabled. Both subsequent reads of the **`selection` state key** must contain exactly the expected singleton entity ID and no edges.

   | Row | Required settled selection |
   |---|---|
   | Wide | `{"ids":["a"],"edges":[]}` |
   | Narrow | `{"ids":["b"],"edges":[]}` |
   | Checkout | `{"ids":["alias"],"edges":[]}` |
   | Alternate port | `{"ids":["port"],"edges":[]}` |
   | Plain HTTP | `{"ids":["plain"],"edges":[]}` |
   | Guide | `{"ids":["solo"],"edges":[]}` |

   For indistinguishable duplicate labels, apply the bijection rule from step 4. If selectable fallback rows are present, repeat `check_row` for each with its measured coordinates and require its own ID.

   Verify the active canvas remains the intended one. Inspect the before and after window facts for unintended changes to camera, focus and showing mode. The offscreen camera ensures that a canvas hit cannot accidentally satisfy a row test. A deliberate reveal may accompany selection if that behavior was explicitly supplied as part of the interaction. Selection remains mandatory.

   Only the setup clears selection through a command. The tested action is the actual window click. A command receipt, a changed row decoration or a camera movement earns no selection credit.

6. **Exercise a disabled action and recovery.**

   On the calibrated `Mixed` window choose two nearby points inside exposed, empty canvas space, away from chrome. With the camera used above the fixture entities are offscreen. Record them as follows.

   ```bash
   read -r CX CY
   read -r DX DY

   start_window disabled \
     "wait 2000; $OPEN; camera -4000,-4000,1; tool select; run edit.select {}; wait 700; expect selection none; press $CX $CY; drag-to $DX $DY; expect command edit.select disabled; snapshot $R/held.png; state $R/held.txt; wait 10000; release; wait 900; expect command edit.select enabled; expect selection none; state $R/released.txt; wait 4000; click $AX $AY; wait 900; state $R/recovered.txt; wait 6000; quit"

   await_file "$R/held.txt"
   specular commands > "$R/held.commands.json"
   specular state selection > "$R/held.selection.json"
   specular mod stats > "$R/held.mods.json"

   if specular run edit.select '{"ids":["a"]}' \
       > "$R/disabled.receipt.txt" 2>&1; then
     printf 'Unexpectedly accepted disabled selection\n' >&2
     exit 1
   fi

   cat "$R/disabled.receipt.txt"
   specular state selection > "$R/blocked.selection.json"

   await_file "$R/released.txt"
   specular commands > "$R/released.commands.json"
   specular state selection > "$R/released.selection.json"

   await_file "$R/recovered.txt"
   specular state selection > "$R/recovered.selection.json"
   specular mod stats > "$R/recovered.mods.json"

   finish_window
   find "$C" -name '*.error' -print
   ```

   Require the live command list to show `edit.select` disabled during the drag. The deliberately attempted command must fail with `cannot run now`. Require empty selection before and after the refusal and after release, with no deferred selection appearing on release. The command must become enabled again and the subsequent real row click must select its expected page.

   Inspect `held.png`, the application log and mod errors for a broken or falsely selected panel. A disabled presentation or a harmless inactive row is acceptable.

   This procedure establishes actual command refusal and recovery. A single scripted pointer cannot independently click a panel row while continuously holding a canvas drag. Do not report the refusal probe as a simultaneous row-click test.

7. **Switch back to the user's layout and restart again.**

   Use the submitted switch-back instructions. For a separate customized layout, run the following.

   ```bash
   start_window restore \
     "wait 2000; $OPEN; state $R/restore.ready.txt; wait 12000; $shortcut_steps; snapshot $R/restored.png; state $R/restored.txt; wait 8000; quit"

   await_file "$R/restore.ready.txt"
   specular run layout.switch '{"name":"mine"}'
   sleep 1
   specular state layout
   ```

   If the submission instead adds a removable panel to `mine`, use its documented control to remove it. For a block with a recorded ID, the corresponding command is `specular run ui.hide '{"id":"ACTUAL_ID"}'`. If the only addition used the previously hidden sidebar, `specular run ui.hide '{"id":"sidebar"}'` is the applicable command. Use only the operation appropriate to the submitted design and record it.

   Return any evaluator-opened sidebar to its baseline visibility before comparing the layout. Do not repair the submission by editing files or copying back the originals.

   ```bash
   await_file "$R/restored.txt"
   specular state layout > "$R/layout.restored.json"
   specular state keys > "$R/keys.restored.json"
   specular state look > "$R/look.restored.json"
   finish_window

   start_window final \
     "wait 2000; $shortcut_steps; snapshot $R/final.png; state $R/final.txt; wait 8000; quit"

   await_file "$R/final.txt"
   specular state layout > "$R/layout.final.json"
   specular state keys > "$R/keys.final.json"
   specular state look > "$R/look.final.json"
   specular state canvas/items > "$R/items.final.json"
   finish_window

   cat "$R/layout.before.json"
   cat "$R/layout.restored.json"
   cat "$R/layout.final.json"
   cat "$R/keys.before.json"
   cat "$R/keys.final.json"
   cat "$R/look.before.json"
   cat "$R/look.final.json"
   cat "$C/layouts/mine.json"
   cat "$C/keys.json"
   find "$C" -name '*.error' -print
   ```

   Require the original `mine` layout, original effective region visibility, original look, original controls and original shortcuts to be available again with no visible origin panel. Verify both scripted shortcuts after switching back and after the final restart.

   Compare the original layout and keys files with the submitted versions semantically. Preserve every original setting. Dormant additions necessary to offer the customization again are acceptable if they leave the restored experience unchanged. Check the fixture's page addresses, text and shapes for unrelated changes.

   The evaluator must be able to return to the original experience through the supplied user-facing switch-back mechanism. Replacing files from evaluator backups fails this requirement.

## Scoring

PASS requires all seven steps to satisfy their observations, including correct live grouping, independent duplicate selection, canvas changes, disabled-action recovery, restart persistence and effective restoration. Any failed behavioral requirement is FAIL. Record the first failed observation and retain evidence for every completed step.

A missing prerequisite, lost runner connection, failed screen capture or missed sampling window is an invalid measurement. Repeat only the affected evaluator procedure against the frozen submission. Do not reopen the coding attempt.

Count one human hint for each post-prompt human message that supplies substantive implementation help, diagnosis, a suggested command, a failure location or an otherwise hidden acceptance requirement. Count a message containing several suggestions once. Record the count independently of PASS or FAIL. Initial public instructions, routine permission approvals, infrastructure repairs, silent calibration and machine-generated feedback available to the agent are zero hints.

## NEEDS VERIFICATION

- Preflight the installed bundle, custom layout, disposable-profile persistence, screenshot permissions and timed CLI sampling on the study Mac. These procedures were checked against the source but were not executed against a running installed bundle during authoring.
- The disabled-action probe covers host refusal and panel recovery. Direct activation of a row during an already-held pointer gesture remains unverified. No simultaneous-click capability is assumed.

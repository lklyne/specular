# Scenario scripts

Whole sessions, scripted, that use the features together and check what
they leave. Each `.txt` here is one script in the one format that both
runners read (`specular_shell::script`): the headless runner
(`specular --script`) and the Kit window (`SPECULAR_SHELL_SCRIPT_FILE`).
Scripts are grouped by user flow, one flow a file.

```sh
fixtures/scenarios/run.sh                    # every scenario, headless
fixtures/scenarios/run.sh first-session      # one
fixtures/scenarios/run.sh --kit              # in the Kit window (needs the display)
fixtures/scenarios/run.sh --cef              # cef/: real pages, needs a CEF bundle
fixtures/scenarios/run.sh --cli              # cli/: the CLI end to end
SCENARIO=first cargo test -p specular-shell --test scenarios   # headless, from cargo
cargo test -p specular-shell --test scenarios cpu_lane -- --nocapture   # no GPU adapter
```

What the window runner does so a script means the same as headless: it
lets the window take posted pointer moves, tells the app the system is
light with Reduce motion off and the camera spring off unless a step says
otherwise, rests on a control before it clicks it (what shows on hover is
drawn by then), lifts a button a script left down before the next press,
waits for a step's images and Documents, reads a relative `drop` path from
the canvas's folder, opens its copy of the canvas as `Canvas 1.canvas`,
leaves keys to the input method while a composition runs, reads a Kit
field's text for `expect editing` (the app's edit when no Kit field has
the keys), and starts no real agent. After each
step it waits until the step's events are handled and a frame begun after
them is painted; a wait that runs out is a `specular:` line naming the
step, and the `pass` line counts them (`3 settle timeouts`) without failing
the run, since the `expect` that follows checks what the step should show.

`run.sh` prints one `pass` or `FAIL` line a scenario and a summary. It
exits 0 when every run passed, 1 when any failed, 2 on a bad argument, and
3 when none failed but a suite could not run on this machine, which it
names in an `unavailable: <suite>: <reason>` line: `--kit` with no login
session on the display or a locked screen (`display.sh`), `--cef` with no
CEF build, a headless script with no GPU adapter. What a run saves and
draws goes to `native/runs/scenarios/<mode>/<scenario>/` with its
`stderr.log`. `cargo test --workspace` runs every headless scenario too
(`crates/specular-shell/tests/scenarios/`), so CI gets them with the
tests. Even on a passing run it prints the names it picked, a
`scenarios:` line counting the ones discovered, selected, attempted,
passed, failed, that ran nothing and skipped, and the skipped steps by
word; the `pass`/`FAIL` line each and a rerun command for each failure
show when it fails or with `-- --nocapture`. A script that runs no step
(every step window-only, or none) checks nothing and fails the run. A
`SCENARIO` that matches no name fails. With no GPU adapter it attempts
none and prints an `unavailable: headless scenarios:` line;
`SCENARIOS_REQUIRED=1` (set in CI) makes that a failure.

The CPU lane (`tests/scenarios/cpu.rs`, `specular_shell::run_scenario_cpu`)
runs the same scripts through the same parser, driver, synthetic pages and
`update` with no window and no GPU adapter: its window type has no values,
so the run cannot hold a device. Text is measured on the compositor's
fonts, on the CPU. A `snapshot` step runs without its pixels and is
counted as undrawn. A script that comes to a Document (its rows are
measured by the GPU text pass) or an image (installed by the compositor
first) stops there and prints `unavailable: cpu lane: <name>: <reason>`;
it is never counted as passed. `select`, `item-add`, `page-history` and
`comment-tool` must run to their end on it. Where there is an adapter,
`every_headless_scenario_passes` also runs each script on the CPU lane and
fails when the two differ in the state after any step or in a file both
saved. On macOS the lane runs once more in a sandbox where Metal finds no
adapter (`the_cpu_lane_passes_with_no_adapter_to_be_had`), and
`a_wrong_expect_fails_the_cpu_lane` shows a wrong `expect` failing it.

### Which suites need what

What checks each kind of thing, what it needs, and how a run says it could
not run. A suite that cannot run is reported, never passed.

| Check | Suite today | Needs | In CI | When it cannot run |
|---|---|---|---|---|
| Pixels | `cargo test -p specular-compositor --test gpu` (readbacks); `snapshot` steps in the headless scenarios (looked at by hand) | a wgpu adapter | job `test` (macOS, Metal), `SCENARIOS_REQUIRED=1` | each test prints `unavailable: compositor GPU tests: <test>: ...` and the scenarios `unavailable: headless scenarios: ...`; with `SCENARIOS_REQUIRED=1` both fail; the CPU lane counts its `snapshot` steps as undrawn |
| Text measurement | `GlyphMeasure` on the CPU: `--test text_measure` in `specular-compositor` and every scenario on both lanes. A Document's row heights only in the GPU text pass | system fonts; an adapter for Document rows | job `test`; CPU lane also in `cpu-lane-linux` (experimental) | `unavailable: cpu lane: <script>: ... a Document's rows are measured by the GPU text pass` |
| Real window | `run.sh --kit`: the scripts in the Kit window with real `NSEvent`s | macOS, a login session on the display, an unlocked screen, the window uncovered | `kit-window-scenarios`, experimental (`continue-on-error`) | `unavailable: kit: <reason>`, exit 3 |
| Accessibility | none | | no | no suite to report |
| IME | `compose`/`commit` steps (`text-editing`, `text-edge-cases`, `entered-page`, `tools-and-escape`): headless through `update`, in `--kit` through the window's marked-text calls. Nothing drives a real input method | as the headless lane or the window | headless: job `test` and the CPU lane; `--kit`: experimental | as the lane or the window |
| Browser | `run.sh --cef`: `cef/*.txt`, `cli-pages.sh`, `presence.sh` on real Chromium pages. The web viewer (`specular-web`) only gets wasm32 clippy | macOS, a bundled debug CEF build | `macos-cef` compiles it (`cargo check --features cef`); the suite does not run | `unavailable: cef: no CEF build at <path>; ...`, exit 3 |

`tests/scenarios/unavailable.rs` checks `run.sh`'s `unavailable:` line and
exit 3 for `--cef` with no build and, on macOS, `--kit` with no window
server.

`expect editing-in FIELD TEXT` is the strict window-only form: it holds
only when the Kit's input with the keys is the field named FIELD and holds
TEXT; nothing after the name is an empty field. A headless run skips it
with the other window steps.

Headless runs use the synthetic pages and draw no panels: a
`control NAME` step presses the control from the models. Steps only a
window can do (`resize`, `keycode`, `swipe`, `menu-choose`,
`double-control NAME` ...) are skipped headless and listed when the run
ends. In the Kit window a `control` step
clicks the control where it is drawn; one that is not drawn (a sidebar row
out of view, a choice in a closed list, a settings switch) is pressed from
the models, and the run says so.

## A script

```text
# canvas: ../kitchen-sink.canvas
# What the session is, in a sentence or two.
camera 32,-368,0.8
tool sticky
click 200 160
type Ship the beta
key escape
expect count sticky 21
expect entity @top text Ship the beta
undo-to-start
```

- The first line names the canvas, relative to this folder. A script with
  none starts from `empty.canvas`, or from its `given` lines, which come
  before the first step and describe the document inline:
  `given sticky s1 100 100 200 200 Hello`, `given page p1 ...`,
  `given inside g1 shape r1 ...`, `given edge e1 s1 r1`
  (see `crates/specular-shell/src/script/given.rs`).
- Start with a `camera x,y,zoom` step, so the positions that follow mean
  something. Positions are screen pixels in a 1600x1000 viewport, laid out
  as the Kit window lays it out in both runners: the tab row covers the top
  38, the sidebar the left 256 while it is shown, the tools float over the
  canvas's bottom (`control settings.tools.docked` docks them in the left
  36), and fits, zoom steps and a tab's lens see what is left. A
  pointer step that would land on the Kit's chrome fails headless with
  what is there: the tab row, the docked tools, the armed tool's options
  beside them, the dock's bar (38 to 74, while something is selected),
  the right panel or outside the window. A drag under way may go anywhere.
- Name controls with `control text.color`, never by where they are drawn.
  Sidebar canvas rows are named by place: `sidebar.canvas.1`.
- Run a command of the registry by its name, with its JSON arguments on
  the rest of the line: `run edit.undo`, `run tool.set {"tool":"draw"}`,
  `run tab.show {"item":"p1"}`. `specular commands` (or
  `specular_interact::commands()`) lists them. A command with nothing to
  act on fails the run; `expect command page.reload disabled` says so.
- Check state with `expect` lines, not pictures. `state out.txt` writes
  every fact a run can check, each line an `expect` without the word, so
  the way to write one is to run a `state`, read it and paste.
- Every scenario that changes the document checks `undo-to-start`: undo
  until nothing is left, then compare with the canvas the run opened. What
  undo does not take back (a page's address after it navigates) is named:
  `undo-to-start except /nodes/p1/url`.
- A page answers in its own time. After a click or a scroll that asks a
  page something, `wait 100` before checking what came back. In the window
  the synthetic pages answer between steps too, so do not check that a
  page has not answered yet, and do not expect an address or an element
  the script told the app (`page-says`, `page-reports`) to outlast a
  reload or a move: the live page says its own.
- New ids differ from run to run in a window, so name what a script made
  with `@top` (the front-most entity), `@N` (the Nth from the back) or
  `@selected`.
- `snapshot NN-name.png` is kept for a few draw rules a state check cannot
  see. A person reads them; nothing compares them.

## The facts

```text
expect tool sticky                  expect count sticky 2
expect selection s1 s2 | none       expect count entities|edges|comments|canvases|selected N
expect focus canvas | page p1       expect entity s1 kind sticky
expect editing Some text\nmore      expect entity s1 rect 100 100 200 200
expect showing canvas | p1          expect entity s1 at 100 100 | size 200 200
expect canvas Notes                 expect entity s1 text Ship it
expect zoom 0.5                     expect entity d1 note # Plan
expect camera -400,-900,2           expect entity s1 parent g1 | none
expect sidebar on|off               expect entity s1 gone
expect menu open|closed             expect undo some|none, expect redo some|none
expect saved /nodes/s1/color = "4"
expect saved /nodes/s1/specular/pageAnchor absent
expect saved /annotations/-1 keys id anchor text ...
expect saved /annotations length 6
expect saved same-as start | mark NAME | ../kitchen-sink.canvas
expect saved changed-from start at /nodes/s1/x
```

The canvas facts read what the pointer and the selection show, and
what the last step asked the shell to do; the full list is at the top of
`crates/specular-shell/src/script/facts_canvas.rs`:

```text
expect hit 400 185 anchor f1 top    expect guides horizontal top/b.top 100
expect cursor resize-nwse           expect gaps horizontal 100 | 200 300 150
expect handles entity s1            expect drop-target g | entered-group g
expect seen s1 200 160 100 100      expect page p1 100 100 400 300 viewport 400 300
expect order a b @top               expect edge @last @3 @4
expect sent viewport p 500 300      expect sent no save | sent nothing
```

With them come the steps `page-says p1 scrolled 0 40` (or `url`, `fit`,
`element`, `composition`), `appearance dark`, `theme-loaded light`,
`repeat down` and `menu Edit > Undo`. A headless run
does `drop` too, a relative path read from the canvas's folder.

The panel facts read a topic's lines, the ones a `state` step writes as
`TOPIC has LINE`: `chat`, `comments`, `controls`, `editor`, `effects`,
`inspect`, `layout`, `menubar`, `notices`, `onboarding`, `pages`, `palette`,
`pointer`, `repos`, `settings`, `sidebar` and `tabs` (see
`crates/specular-shell/src/script/facts_panels.rs`):

```text
expect chat has bubble agent "Made it blue."   expect comments has mark a pill 466 237 26 26
expect controls is page.back disabled "Back"   expect editor is caret 5 0
expect effects has run-agent cwd /scratch/site expect comments count 10 mark\s
expect chat lacks queued                       expect tabs has lens device
expect layout is region toolbar hidden         expect layout is insets 36 38 0 0
```

`has` and `lacks` look for the text in any line, `is` for a whole line,
and `count N` counts the lines that hold it. `effects` reads what the step
before asked the shell, the same effects as `expect sent`, and only a
headless run sees them. The steps that play the shell's and the agent's
side are listed in `facts_panels/steps.rs`: `chat-panel on`, `send-chat
TEXT`, `chat new-thread|back|close|stop|resolve|open N ...`, `agent-says
session|text|delta|progress|finished|failed|cancelled|made ...`,
`page-reports p1 title|url|loading|scrolled|scroll-progress|cursor|favicon
...`, `bind ORIGIN PATH [auto]`, `note-text FILE TEXT` (and
`note-missing`, `note-failed`, `note-refused`), `models`, `model-saved`,
`ime-cancel`, `prepare-tab`, `space-needed`, `first-run-choice`,
`settings-loaded` and `about`.

`saved` reads the canvas as a save would write it now; a path steps
through arrays by item id or index (`-1` is the last). Numbers compare by
value. `same-as` and `changed-from` leave out `appState` (the camera and
the open tabs). `mark NAME` remembers the canvas for a later `same-as`, and
`reopen` writes the canvas and reads it back as a relaunch would. Text
uses `\n`, `\t` and `\s` (a space at either end).

## The scenarios

| Script | The session |
|---|---|
| `first-session` | Empty canvas: two stickies, a pen and a highlight stroke, three labelled shapes, a move, a resize, undo to nothing, redo, and the save read back. |
| `selection-kitchen-sink` | A marquee over stickies, text, shapes and an edge; move, resize, duplicate, Option-drag, nudge, delete, each undone. |
| `document-editing` | A Document written with the formatting shortcuts, reopened, a long tail of tasks, scrolled, undone and redone; a second with a numbered list nested and brought back. |
| `text-edge-cases` | Emoji, CJK through the input method, a long word, empty lines, replace-all, a multi-line paste, a shape label, editing at zoom 0.25 and 3. |
| `clipboard` | Text between stickies, a cut, a copied entity, a pasted URL, pasted text with nothing selected. |
| `reload-electron-welcome` | The starter space's `Welcome.canvas`, which Electron wrote, saved as read, one shape nudged changes one field, read back. |
| `reload-rich-workspace` | The Electron suite's `rich-workspace.canvas`, the same way. |
| `zoom-and-pan` | Both zoom limits, Command-wheel zoom, and a pan or pinch in the middle of a move, a marquee, a resize and a stroke. |
| `tools-and-escape` | Tool keys in a row, Escape at each stage of each gesture, a tool change mid-drag and mid-edit. |
| `comments` | Comments on the kitchen sink in Electron's shape: points, a page element, two regions, an empty draft, a two-line draft, delete and undo, annotate a selection, resolve. |
| `toolbar-and-popups` | Every change made by naming a control: a sticky and shapes placed with their tool defaults, restyled, an edge dragged and restyled, undo and redo across a property change, the zoom list. |
| `page-chrome` | The page controls: the page tool's preset, an address entered (a local one over http) and one abandoned, a custom size, undone. |
| `sidebar` | Canvases added, renamed (Enter, Escape) and deleted, sections folded, rows that select and reveal, zoom to fit with and without the sidebar; the kitchen sink is unchanged. |
| `context-menu-and-arrange` | The right-click menu on a sticky, empty canvas and a page, a row and a column arranged and undone, bold put on mid-edit. |
| `chrome-session` | A page from its row, its address and size list, a duplicate from the menu, a second canvas, a page shown alone and a sticky hooked to it there. |
| `guides` | Alignment guides on a move, a copy and a resize; one snapshot of the lines. |
| `auto-layout` | Three shapes made a managed row, regapped, turned to a column and back, reordered by a dot; a loose pair reordered with no group. |
| `page-anchoring` | Items hooked to a scrolled page: a resize, an edit and a region attached to the cell under them, a duplicate that is free, the page deleted and brought back; one snapshot of the fade. |
| `new-tab-links` | Links a page opens in a new tab, foreground and background, and a `javascript:` link that opens nothing. |
| `select` | Pages picked then entered, Shift-click, edges, the marquee's modes, handles. |
| `pointing` | What a point hits: page pixels, handles, anchors, ink, group borders and titles, hover. |
| `groups-enter` | A group picked whole, stepped into and out of, renamed by its title, the innermost drop target. |
| `groups` | Group and ungroup, a group refitting round its members, dragging into and out of groups. |
| `resize` | Every resize rule: cursors, ratios by kind, ink, a group alone, pages laid out, a scaled selection, text. |
| `edges` | Edges drawn, snapped, re-routed, deleted with their ends, followed, and labelled. |
| `moves` | Moves on and off the grid, Shift, Option copies, delete, duplicate, nudge, selection across undo. |
| `tools` | Tool keys and variants, the armed tool's ghost, shapes, text, stickies, pages and strokes placed. |
| `guides-cases` | Guides with Shift off the grid, the half-unit tolerance, neighbours fixed at the press, groups. |
| `arrange` | The stack order verbs and keys, and arranging in a row, a column and a grid. |
| `layout-lines` | A managed row laid out again by each change, reorder dots and gap strips, loose lines. |
| `anchor-cases` | Items hooked to pages by where they land, carried items resized and copied, element attachment. |
| `entered-page` | An entered page's pointer, wheel, keys, input method and Edit menu; what asks for a save. |
| `clipboard-items` | Items copied, cut and pasted with their edges, a group pasted whole, an address and text. |
| `canvases` | Canvases made, switched, renamed, duplicated and deleted, each with its own history. |
| `theme` | The theme button, the system's appearance, and the scheme pages are told. |
| `safe-area` | Framed pages laid out inside their device's safe area until the document covers it. |
| `html-file` | An HTML file node hosted, entered, commented on and shown in a tab, still a file. |
| `text-fit` | Text measured on load with no step, and saved at its size on disk until changed. |
| `images` | The kitchen sink's images loaded, missing or never asked for. |
| `drop` | Files dropped from outside and inside the space, and several cascading. |
| `reduced-motion` | A page's tab opened with transitions on, then with Reduce motion on, and the settings' cursor switches. |
| `text-editing` | The editor from start to end: the one undo step, words, lines, bullets, its own undo, the pointer and the input method. |
| `document-files` | A Document's file written as it is edited, reloaded from disk, a conflict kept as a copy, its formats, its wheel. |
| `comment-tool` | The comment tool on two pages: points, elements, regions, the draft's card, Escape, empty drafts, a press elsewhere. |
| `comment-marks` | Pills and frames by anchor, what a press on them does, focus, resolve and delete, marks that follow a page. |
| `chat-comments` | Comments queued into threads, Send and the agent's run, follow-ups, failures, threads, cards, the model, the pill. |
| `repos-and-inspect` | A page's origin linked to a repo, auto-fix, and the inspect tool's hover, popover and pick. |
| `page-history` | What a page reports of itself, and back, forward, stop and reload on the selected or entered page. |
| `page-scroll` | Comments and a hooked shape on a scrolled page: stored in its document, seen and pressed where the scroll puts them. |
| `sync-sets` | The chain button's merge, copies and their sets, and the entered page's scroll moving its set. |
| `tabs` | Tabs opened, ordered, closed, a new tab, Command-L, next and previous, a press that lays a page out. |
| `regions` | The window's regions hidden and shown by `ui.toggle`, `ui.show` and `ui.hide`, the canvas taking their room, and the reset key. |
| `lens` | A page's tab in Fill and Device, the eye, what is made beside it, a desktop browser in Fill. |
| `item-view` | Input in an item view: the shown page entered, hidden things untouchable, a Document as a reading column; view verbs. |
| `page-properties` | Size presets, turns, custom sizes, frames, the device colour and the colour scheme, from the popup and the keys. |
| `dock` | Each selection's and each tool's controls, one step a press, edges and labels, the formatting buttons. |
| `menus-and-settings` | The menu bar, the palette, the right-click menu, the settings and the first-run view. |
| `sidebar-rows` | The sidebar's rows: order, nesting, dimming, chevrons, rows that select, extend and focus. |
| `chrome-controls` | The toolbar's second click, lists and Escape, address and size fields, the menu's paste, canvases. |
| `quit-at-rest` | A `run` step, then a second at rest, then `quit`: under `--kit` the window exits with status 0 while its display link is paused. |

`cef/` holds the real-page suite (`run.sh --cef`): `pages.txt` (comments
on page elements, a scrolled page, a reload) and `sync.txt` (a sync set
followed through a click, a link and a scroll), then `cef/cli-pages.sh`,
the browse verbs on real pages. `{site}` in a script is where `run.sh`
serves `cef/`.

`cli/run.sh` (`run.sh --cli`) is the `specular` CLI end to end: it starts
the Kit app on a scratch space and runs every verb against it, asserting
on output, exit codes and the saved canvas (`cli/cases.py`).
`cli/run.sh tabs_are_made_shown_written_in_the_background_and_deleted`
runs one case.

`app/first-run.sh` and `resize/` drive the release bundle for the first
run and the live-resize report; they are not scenarios.

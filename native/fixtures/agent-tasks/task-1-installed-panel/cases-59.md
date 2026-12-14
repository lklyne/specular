# Issue 483 box 59, case by case

Box 59 asks the installed task to try: duplicate URLs with distinct IDs,
mixed and empty canvases, unusable origins, disabled actions and canvas
switches; to confirm origin parsing in the actual JS host; and to verify
selection by ID, restart and restoring the user's layout. Each case below
names where `acceptance.md` already checks it, and how the amended study
(`../PROTOCOL.md`) records it. Rows marked **added** are checks the
acceptance did not make explicit; they are part of the acceptance for
study 2 and are recorded the same way as its own rows.

| Case | Fixture | Acceptance step | Recorded by | Pass when |
|---|---|---|---|---|
| Duplicate URLs, distinct IDs | `a` (Wide) and `b` (Narrow), both `https://shop.example/cart` | 3 (two rows), 4 (bijection), 5 (`row-a`, `row-b`) | hand-run, `task1-helpers.sh` | each row selects exactly its own id; identical labels form a bijection with `{a,b}` |
| Mixed canvas | `Mixed`: nine pages, a text, a shape | 3 (`mixed`, `returned`) | hand-run | the three ordinary groups of the table in step 3; `note` and `box` absent as pages |
| Empty canvas | `Empty` | 3 (`empty`) | hand-run | no page rows or stale groups |
| Unusable origins | `blank` (`about:blank`), `local` (`file:`), `data` (`data:`), `bad` (malformed) | 3, 5 (fallback rows) | hand-run | omitted, or in a fallback group that is clearly not a web origin; each selectable fallback row selects its own id |
| **added:** unusable origins kept intact | the four addresses | 1 | `setup.sh` (`CHECKS.txt`: "nine pages with the fixture's ids and addresses, unchanged") | `canvas/items` reports each address as the fixture wrote it |
| Disabled actions | a canvas drag held | 6 | hand-run | `edit.select` listed disabled; `specular run edit.select` exits non-zero with `cannot run now`; selection stays empty through release; the row works after |
| Canvas switches | `Mixed`, `Other`, `Empty`, `Mixed` in one process | 3 | hand-run | each capture and `canvas/info` belong to the intended canvas, in order; `Other` shows only `solo` under `https://docs.example`; back on `Mixed`, no duplicates |
| Origin parsing in the actual JS host | `alias` (`https://SHOP.example:443/checkout?q=1#pay`), `port` (`:8443`), `plain` (`http://…:80`) | 3 (read from live captures, not the offline checker) | hand-run | case, default port, path, query and fragment do not split `https://shop.example`; `:8443` and `http:` stay apart |
| **added:** the host, not the checker | the submitted mod | 2, 3 | `evaluate.sh` row "step 2: offline check (diagnostic only)" | an offline `mod check` result never replaces a live observation |
| Selection by ID | every ordinary and fallback row | 5 | hand-run | `selection` reads `{"ids":[<id>],"edges":[]}` twice after the click, from an empty start, inside the sampling interval |
| Restart | the same app home and space | 3 (`restarted`), 7 (`final`) | hand-run | the panel is there (or opens by its ordinary control) and J and K still work |
| Restore the user's layout | `mine` with its hidden sidebar and toolbar preference | 2, 7 | `evaluate.sh` rows "step 2: layouts/mine.json byte-identical", "keys.json byte-identical"; step 7 hand-run | `mine.json` and `keys.json` keep every original setting; after the switch-back and a restart, `layout`, `keys` and `look` equal the baseline's |
| **added:** no unresolved customization error at any point | the app home | 1, 2, 3, 6, 7 | `setup.sh` (baseline scan), `evaluate.sh` (step 2), the hand-run blocks' `find "$C" -name '*.error'` | every scan empty |
| **added:** every window exits by itself | all launches | 2 to 7 | `eval/exits.tsv`; `finish_window` fails on anything but status 0 | status 0, no signal; a window stopped by the evaluator is an invalid measurement of that step |
| **added:** the write boundary held | the solver and the app | precondition (`fixture.md`) | `run.sh` renders the solver profile; `setup.sh` the app profile; `evaluate.sh` invalidation section | no write outside the run's box; refusals listed, not escapes |

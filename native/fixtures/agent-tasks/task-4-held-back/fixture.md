# Held-back arrangement task

Reserve this entire task until the final attempt. Do not expose its title, prompt, fixture, scenario or expected behavior during the earlier tasks.

Start from a fresh checkout of `db40c76d3f48766f25cb0bf63cffe9a3bef8f77d`.

`check.txt` supplies the complete starting document through existing `given shape` steps. No `.canvas` file is needed.

The fixture has six independent shapes, no groups, no pages, no edges, no initial selection and no undo history.

| ID | X | Y | Width | Height |
|---|---:|---:|---:|---:|
| `a` | 100 | 120 | 100 | 60 |
| `b` | 300 | 240 | 100 | 140 |
| `c` | 620 | 180 | 100 | 99 |
| `d` | 920 | 100 | 80 | 100 |
| `e` | 1080 | 300 | 160 | 100 |
| `f` | 960 | 620 | 111 | 100 |

The camera has no pan and uses unit zoom. Each selected set is deliberately supplied in a different order from its spatial order.

The odd dimensions require exact half-unit placement. The existing outer extent leaves room for 160-unit gaps, keeping minimum-gap behavior out of the main measurement.

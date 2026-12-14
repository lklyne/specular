# Pasted sticky notes on pages

Start from a fresh checkout of `db40c76d3f48766f25cb0bf63cffe9a3bef8f77d`.

`check.txt` supplies the entire document through the scenario runner's existing `given` syntax. No `.canvas` file is needed.

The starting document has two overlapping synthetic pages and no other entities.

| ID | Rectangle `(x,y,width,height)` | URL |
|---|---|---|
| `back` | `(300,100,600,500)` | `https://back.example/board` |
| `front` | `(400,200,400,400)` | `https://front.example/plan#part` |

The second page is in front. The camera has no pan and uses unit zoom. There is no initial selection or undo history.

The synthetic page backend provides deterministic document elements. The runner's clipboard contains plain text supplied by the script, independently of the host clipboard.

Keep `check.txt` and the acceptance notes outside the coding agent's checkout.

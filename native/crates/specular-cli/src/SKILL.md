# specular mods: change the person's window

Specular shows canvases of pages, notes and items. Mods draw parts of its
window and add kinds of canvas items, toolbar tools and commands. Use mods
only to change what the app is or does. For putting things on a canvas,
arranging them or driving pages, use the specular skill and its verbs.

## Inspect before acting

```sh
specular state            # every key a mod can read, from the running app
specular state theme      # one key
specular commands         # every command, its arguments and whether it runs now
specular mod stats        # loaded mods: renders, render times, keys read
```

These talk to the running app. Do not start, stop or restart the person's
app. If `state` fails, the app isn't running: say so. `specular mod check`
and `specular mod clone` work without it.

## Pick the kind of mod

| You want | Write | Copy |
|---|---|---|
| A panel drawn differently (toolbar, tab row, notices, menu) | a panel mod, placed by the layout | `toolbar`, `toast` |
| A new kind of canvas item | `items` in `mod.json`, a display list from `item.draw` | `feed` |
| A canvas item that is live web content | `items.web`, an HTML file in the mod | none shipped |
| A tool or brush in the toolbar | `tools` in `mod.json` with a `stroke`, committing on the `tool` key's `up` | `watercolor` |
| A command in the palette, on a key or in the dock | `commands` in `mod.json`, acting on the `call` key | `feed` |

One mod can be several of these. `watercolor` is a tool, an item kind and a
command.

## Customize the window, items, tools or commands

First read `<app home>/mods/README.md`. It is the installed guide to mods:
the files, every state key and command, the patterns, and what a mod can't
do. Read `mods/specular.d.ts` beside it for the full API. Don't edit either:
the app rewrites them on start. `<app home>` is
`~/Library/Application Support/Specular` on macOS unless the app was
started with `SPECULAR_NATIVE_CONFIG_DIR` naming another folder:
`specular mod stats` gives the running app's mods folder as `folder`.

- Shipped mods belong to Specular: copy one with
  `specular mod clone <name> <new-name>` before editing. A clone is never
  overwritten; a shipped mod's folder is rewritten on every start. One
  edited in place is first moved to `<name>-edited` only when its folder
  has the app's `.shipped` list and a file on that list changed. Without
  that list the folder is rewritten with no copy kept; a file you add
  stays beside Specular's version, and a deleted one is written back. On every
  start the app also rewrites `README.md`, `specular.d.ts` and the shared
  library `lib/` in the mods folder: don't name a mod `lib` or edit those.
  `.pristine/` (the app's own copy of the shipped sidebar, rewritten
  whenever it stands in for a broken sidebar mod) and `.data/` are the
  app's: leave them alone. In every
  mod folder it loads, it writes `gpui-kit.d.ts`, replaced whenever it is
  out of date (don't edit it), and `jsconfig.json` once, only when the
  folder has no `jsconfig.json` or `tsconfig.json` (after that it is
  yours). Beyond those, a mod you write from scratch is never touched
  unless its folder has a shipped mod's name.
- `mod.json` says what the mod adds: `shapes`, `items`, `tools`,
  `commands`, `palette`. Its `"api"` is the version that introduced the
  newest feature the mod uses, such as `"1.4"` for shapes or `"1.6"` for a
  tool's `stroke`. The guide's "Versions" lists what each one added; the
  last there is the version this app speaks. The shipped mods declare
  theirs this way, so a clone starts with a true `api`; raise it when you
  use something newer. `specular mod check` fails a mod whose `api` is lower
  than a function, component, command, argument, state key or `mod.json`
  key it sees in code (not in comments, strings or scripts `main.js` never
  imports), and names both versions; a use it is unsure of is a `warning:`. A mod that declares a higher
  one does not load, and its error says to update Specular.
  Unknown fields are refused, and the error says which.
- A mod renders from state only. `state(key)` subscribes it to that key; it
  renders again when the key changes and at no other time. Never loop, poll
  or set a timer to redraw.
- `run(name, args)` queues a command and returns at once. A command that
  changes the canvas is one undo step.
- Draw an item once per change: keep what you last sent and send
  `item.draw` again only when its size or props change. A move wakes no
  script.
- The `tool` and `call` keys carry a `number` that counts up. Act once per
  number, and skip the value you see on load, so a reload doesn't replay.
- Give a tool a `stroke` (paths with no points, `"api": "1.6"`): the app
  draws it over the live stroke every frame, as fast as its own tools. The
  script commits with `item.add` on `up` and draws the item with the same
  paths. `taper` and `speed` on a path make it a brush. `tool.preview` is
  for a tool whose preview isn't a stroke; it trails the pointer.
- Keep an item's data in its props (`item.set`). Its last display list is
  saved in the `.canvas` file as its snapshot, so a person without the mod
  still sees it.
- Keep display lists small: tens of marks, not thousands.
- Save to reload. A broken save keeps the old build running and writes
  `<name>.error` beside the folder; a still-working screen is not proof the
  edit worked.
- Before you promise a feature, check the guide's "What a mod can't do". If
  something is in neither the guide nor the types, assume a mod can't do it.
- Make only the requested change. Don't touch unrelated mods or layouts.

## Common asks (API 1.4)

- **A new shape.** A shape, never a mod item: list it under `shapes` in
  `mod.json` with its outline, SVG path data in a 0 to 100 box. The app
  draws it in the shape tool's list and on the canvas with the palette's
  colours, fill and border styles, label and theme, and keeps the outline
  in the `.canvas` file. Put no colours in a shape. To reshape selected
  ones, add a dock command and answer its `call` with `shape.set {ids,
  params, path}`. The shipped `star` mod is the pattern: `specular mod
  clone star <name>`. A display-list item with hard-coded colours is the
  wrong tool for a shape: it gets none of the shape tool's style.
- **A theme, layout, colours or fonts.** A theme is a folder,
  `<app home>/themes/<name>/`: `layout.json`, `colors.json` and `mods/`
  for panels only it draws with. Copy a shipped one (`default`, `classic`,
  `retro`) to a new name, edit the tree and its root's
  `colors`, `font`, `font_size`, `radius`, `spacing` (the Kit's step,
  4 by default) and `border_width`, then `specular run
  layout.switch '{"name":"<name>"}'` or pick its tile in Settings >
  Appearance. The shipped themes are rewritten on start; your copy is
  not. Style through the look; fork a shared mod into the theme's `mods/`
  only when its structure differs. Glass or blur under a panel is the block's
  `"material": "glass" | "blur"` (a translucent `background` tints it, an
  opaque one hides it); inside a mod it is the `Material` component.
- **A key.** Add it to `<app home>/keys.json` under `global`, `canvas`,
  `editing`, `page` or `layout:<name>`. A mistake is written to
  `keys.error`; `specular state keys` shows the result.
- **A dialog, popup or drawer.** `run("overlay.open", {mod, kind, props})`
  opens a copy of a mod; the shipped `confirm` and `prompt` mods are ready
  to use. Text input is the `Field` host component.
- **A panel.** Clone the shipped `sidebar`, `dock`, `palette`, `chat` or
  `status` mod and name the clone in a layout.
- **Chat threads in blocks, panes or on the canvas.** Each thread of the
  active canvas is a key, `chat/thread/<id>`, beside `chat/threads` (the
  list, no transcripts). Act on one thread with `chat.send {text,
  thread}` and `chat.stop {thread}`; start one with `chat.new-thread {id,
  open: false}`, picking the id yourself, or just `chat.send` to an id
  nobody has, which starts it. Don't build a composer or transcript: a
  panel mod places the `Composer` host component (`Composer.new(id, {id,
  thread})`, the panel's own: pill, folder, model, pasted images, Send),
  and a web page loads `../lib/chat.js` for `<specular-thread thread>` and
  `<specular-composer thread>`, or `<specular-chat thread>` for the whole
  panel thread. A button in the agent panel's header for the open thread
  is a mod command with `"chat": true`. A thread on the canvas is the
  shipped `thread` mod (`specular run thread/new`),
  a web item to clone for your own look. The guide's "Chat threads
  anywhere" has the shapes.
- **Reuse before you rebuild.** If a mod needs something the app already
  draws (a field, a composer, a zoom readout, an icon), look for a host
  component in the guide's "Host components" or a shared file in
  `mods/lib/` first. If none fits, say what is missing rather than copying
  the app's look by hand.
- **Show who is on the canvas, or follow an agent.** The `agents` key lists
  the agents with a cursor here (`{agents: [{id, name, color, label}],
  following}`, no positions). `run("view.follow", {agent: id})` keeps the
  camera on one until the person pans, zooms or presses Escape. The
  shipped `tabs` mod draws them as badges beside Share; hide those with
  `"hidden": ["agents"]` and draw your own anywhere.

## After every mod change

From `<app home>/mods`:

```sh
specular mod check <name>
specular mod stats
specular shot <name>.png   # then look at the picture; or a path the person picks
```

`check` loads the mod with no window, renders it once against the running
app's state (a fresh app's when none answers; it says which on stderr), or
`--state fixture.json` from `specular state > fixture.json`, and
prints its element tree and its `console.log` lines. It exits 1 with the
exact error and writes `<name>.error` when the mod does not load or render.
It also exits 1, leaving `<name>.error` alone, with a `problem:` line for
each icon the app lacks and for an `api` lower than what the mod uses. A
`warning:` line does not fail it. Never call a mod done without a passing
check.

`stats` must show no renders while nothing changes. A mod that renders when
idle is a bug.

Then run what you built (`specular run tool.set '{"tool":"<mod>/<tool>"}'`,
`specular run <mod>/<command>`) and confirm it in the running app with
`shot`; don't claim a visual check you haven't made. `control.press`
presses the app's own controls (the ids in the panel keys) from the
models, and a button a mod draws once it carries a `control` mark
(`Icon.new(id, { control: "<mod>.<name>", ... })`): the window clicks the
middle of the mark where it is drawn. The window cannot tell which element
that click reaches, so the button's own handler runs only when the mark is
on its glyph and nothing over it takes clicks. To check a mod's button,
`specular run control.press '{"id":"<mod>.<name>"}'`, then read the key its
handler changes with `specular state <key>`: the reply comes before the
click, and a click is dropped (the app's log says why) if the marks drawn
change first or the pointer is held. Only a button painted now, in view
and not covered (a dialog, an open list) is reached; an unknown id fails
and lists the panels' ids and, after `mods draw:`, the marked buttons. A
mod's own `run("control.press")` never clicks a mark. The guide's "What a
mod does" has the rest. An `Icon` name the app lacks
draws nothing, and `specular mod check` fails on it with the closest
names; the guide's `Icon` entry lists them.

`specular shot [file.png]` saves the canvas as the window shows it and
prints its absolute path (default: `specular-shot.png` in your current
folder). It has your items and your tool's preview, not the panels.
`specular shot --whole [file.png]` saves the whole window as the screen
shows it, panels, layout and theme included: use it to check a panel mod,
a layout or a look. macOS asks the person once to let Specular record the
screen. A minimized window still captures; `--whole` fails when the window
is on another Space or the permission is missing, and the error says which
to fix. Both need a running app with an open window.

## Problems and safety

A mod is trusted code: it runs with the person's files, network and
processes. Don't add network calls, file writes outside the mod's folder, or
processes the person didn't ask for.

Placing a mod's first item on a canvas copies the mod into that space's
`mods/` folder. Say so when you do it in someone's space. A canvas never runs
a mod by itself: a person who opens it without the mod sees snapshots and an
"Install mods" offer.

Before you install a mod someone else wrote, from a link, a folder or that
offer, read every file and tell the person what it does with files, the
network and processes.

Control+Option+Shift+Escape always brings the shipped layout back. Read ids
and values from `specular state` and command results; don't guess item ids.

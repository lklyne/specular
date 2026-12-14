# Specular mods

<!-- Written by Specular on every start. Edits here are overwritten. -->

This folder is **where Specular's window and canvas can be changed, as
files**. A mod is a folder with a `mod.json` and a `main.js`: it draws a part
of the window, or adds a kind of canvas item, a toolbar tool or commands, from
the app's state, and changes the app by running commands by name, the same
commands the palette, the keys and the `specular` CLI run. `main.js` can
import other files of its folder (`import { sections } from "./list.js"`,
as the `dock` mod does). Save a file and the app reloads the mod within a
second. A save that does not load keeps the
old build running and writes why to `mods/<name>.error`, which the next
good save takes away. Shipped mods are Specular's: clone
before editing (see "Your own mods"). Every panel of the window has a
shipped mod built from the same parts you have, and a layout file says
which mod (or the app's own panel) goes where.

## What you can and can't do

You can: lay out the whole window as a tree of rows, columns and blocks
in a layout file, several of them, switched at run time; give a layout its
own theme, colours, font and background; redraw every panel (tab row,
toolbar, sidebar, dock, agent panel, palette, menu, notices, Share, first
run) or add your own blocks (a status line); open dialogs, popups, drawers
and windows over the window; type into fields; rebind any key in
`keys.json`; add kinds of canvas items drawn from a display list or shown
as a web page; add toolbar tools and shapes to the shape tool; add commands
to the palette, the keys and the dock; run any app command; read files, run
programs and fetch URLs; keep state shared between mods.

You can't: draw the canvas itself or change the built-in items; read the
camera or a live page's content; get pointer or key input inside a
display-list item (a web item gets both). The full list is "What a mod
can't do" at the end.

## What mods are written in

Mods use **gpui-kit** (its gpui-shell): JavaScript that describes **GPUI**
elements, a native GPU UI (`div()`, flex, children, `.on_click`). There's no
DOM: the script describes, Rust draws. Canvas items are display lists the
app draws, or an HTML file (`items.web`). **The type files here are the
truth**: `gpui-kit.d.ts` (written into a mod's folder when it loads) for
elements and `specular.d.ts` for the app's state and commands. They're
rewritten on every start to match this version. The usual script globals
are there too, such as `URL` (`new URL(text).hostname`).

## Changing things safely

- Edits apply at once. A save that does not load (a syntax error, say)
  leaves the build that last loaded running and writes why to
  `mods/<name>.error`. A save
  that loads takes over at once, even if its `render` then throws: the
  block shows that error, and no `.error` is written for it. Check after
  every edit.
- A mod that never loaded shows why in its block, except in the block
  with id `sidebar`, and is tried again when its files or the props the
  layout gives it change. There, if your mod fails to load or its first
  `render` throws, the shipped sidebar is drawn instead, with the shipped
  layout's props (not yours) and a notice naming your mod and its
  `.error` file. A save that loads is first rendered out of sight: only
  when that render returns without throwing does your mod replace the
  shipped sidebar and the notice and `.error` go. If it throws, the
  shipped sidebar stays and `.error` says why. Once your mod has drawn
  there, it has no stand-in: a save that fails to load keeps the build
  that last loaded, as above, and one that loads but throws in `render`
  shows that error in the block.
- `specular mod check <mod folder>` loads a mod once with no window and
  renders it. Never call a mod done without a passing check; also try it in
  the app.
- **Escape hatch:** Control+Option+Shift+Escape always works: it forgets
  what was hidden at run time and shows the shipped `default` layout. Your
  layout files are left as they are. Nothing can rebind it.
- **Settings > Mods** lists every installed mod with a switch. A mod turned
  off doesn't run: its tools, commands and items go, and a layout that
  places it shows the app's own panel there. The choice is kept between
  launches (`modsOff` in the preferences file).

## Seeing the window

`specular shot [file.png]` saves the canvas as the window shows it as a PNG
and prints its absolute path (default: `specular-shot.png` in your current
folder). Use it when debugging items and tools: inspect spacing, colours and
previews. It captures the canvas, not the panels around it, even when the
window is covered. `specular shot --whole` captures the whole window as the
screen shows it, panels, layout and look included (macOS asks once to let
Specular record the screen). Specular must be running with an open window
on the current Space; a minimized window still captures, and one on another
Space makes `--whole` fail and say so.

## A mod in one screen

`mods/hello/mod.json`:

```json
{ "api": "1.14", "title": "Hello", "place": "toolbar",
  "palette": [{ "title": "Fit the canvas", "run": "view.zoom-to-fit" }] }
```

`mods/hello/main.js`:

```js
import { View, div } from "gpui-kit";
import { h_flex, Button } from "gpui-base";
import { state, run, colors, corner } from "specular";

export default class Hello extends View {
  render() {
    const bar = state("panels/toolbar");          // renders again when it changes
    const tool = bar.sections.flatMap((s) => s.tools || []).find((t) => t.active);
    const k = colors();
    return h_flex().size_full().gap(8).p(8).items_center().bg(k.toolbar)
      .child(div().text_color(k.text).child(`Tool: ${tool ? tool.label : "none"}`))
      .child(Button.new("hello.select").px(8).py(4).rounded(corner(6)).bg(k.hover)
        .on_click(() => run("control.press", { id: "tool.select" }))
        .child("Select"));
  }
}
```

Put it in a block of your own layout, `../layouts/custom.json` (copy
`../themes/default/layout.json` to start it, and change the toolbar
block's content):

```json
{ "id": "toolbar", "type": "block", "size": { "px": 36 },
  "content": { "mod": "hello", "props": {} } }
```

`layout.switch {name: "custom"}` (or the palette's "Layout: …") shows it.

Its `api` is `"1.14"` because `corner` (the look's corner radius) came in
1.14: a mod declares the newest version whose features it uses (see
"Versions"). Then check it with no window, from this folder: `specular mod
check hello`. It also says when the `api` is lower than what the mod uses.

## Where things are

This guide is in the app's mods folder, `<app home>/mods`: work from the
folder this file is in. The app home is
`~/Library/Application Support/Specular` on macOS unless the app was
started with `SPECULAR_NATIVE_CONFIG_DIR` naming another folder;
`specular mod stats` gives the running app's mods folder as `folder`.

- `mods/<name>/`: a mod. `mods/<name>.error` says why it did not load, and
  goes away on the next good load.
- `mods/specular.d.ts`: the whole `specular` module, with every state key and
  command. `gpui-kit.d.ts`, written into a mod's folder when it loads, has the
  element and style surface (`div`, `h_flex`, `Button`, `.bg(..)`, ...).
- `../themes/<name>/`: a theme (see "Themes"): `layout.json`, one whole
  window (see "The whole window"), `colors.json` when it has its own
  colours, and `mods/<mod>/` for the panels only it draws with. `default`,
  `classic` (Full bleed) and `retro` (System 7) are shipped and
  written again on every start; copy one to a new folder to change it. A
  save applies at once; a bad one keeps the last good layout and writes
  `layout.error` beside it.
- `../layouts/<name>.json`: a layout with nothing beside it, a theme of
  its own. Any file here is yours and never written; a theme folder of the
  same name wins.
- `../layouts/.state/`: what was hidden and shown at run time
  (`ui.toggle`) for each layout, and `active`, the layout shown last.
- `../themes/<name>.json`: a colour set any layout can name by its `theme`.
- `../keys.json`: your own keys (see "Keys").

## What a mod reads

`state(key)` returns a key's value and subscribes the mod to it: the script
renders again when that key changes and at no other time, never per frame.
The camera is in no key, so panning and zooming never run a script; the zoom
readout is the `Zoom` host component. The keys: `panels/toolbar`,
`panels/tool_options`, `panels/dock`, `panels/strip`, `panels/menu`,
`panels/palette`, `panels/share`, `panels/welcome`, `panels/sidebar`,
`panels/chat`, `theme`, `settings`, `keys`, `layout`, `layouts`, `look`,
`overlays`, `notices`, `selection` (`{ids, edges}`), `canvas/items` (every
item, back to front, with its kind, label, parent and words, but no place or
size), `canvas/info` (the canvas showing, its project, its counts and every
canvas), `projects` (every project open, see "Projects"), and
for canvas items, tools and commands `canvas/mod_items`, `tool` and `call`
(see below), and for agent threads `chat/threads`, `chat/context` and a
`chat/thread/<id>` key for each thread (see "Chat threads anywhere"), and
`agents`, the agents with a cursor on the canvas (see "Agents on the
canvas").
`specular state [key]` prints them from the running app.

**Typed payloads.** `specular.d.ts` types `canvas/items` (`CanvasItem`, told
apart by `kind`: check `item.kind === "page"` before reading `item.url`),
`selection` (`Selection`) and the arguments of `edit.select`; the other keys
read as `any` and the other commands take any object. Your editor reads
the `jsconfig.json` (`checkJs`) and `gpui-kit.d.ts` written into the mod's
folder, and so does `npx -p typescript@5.8.3 tsc -p jsconfig.json` run
there; `mod check` only renders. The types mark a wrong read of these keys
or a wrong argument to this command. The shipped mods are not clean under
that config's `strict` (untyped callback parameters are implicit `any`), so
read the errors on your own lines, not the exit code. A key reads `null`
before the app first publishes it, so keep the `|| []` guards.

`props()` is what the layout hands the mod. By convention `props().hidden`
lists the ids of controls to leave out, and a shipped mod honours it:
`{ "mod": "toolbar", "props": { "hidden": ["tool.inspect", "zoom"] } }`.

`colors()` is the chrome's palette for the theme drawn now (`toolbar`,
`toolbarText`, `popup`, `hover`, `raisedFill`, `accent`, ...), as
`#rrggbbaa` strings, with the layout's theme and `colors` over it. `look()`
is the layout's look: `{appearance, theme, colors, font, fontSize,
radius, background}`.
`corner(points)` (1.14) is `points` scaled by the look's `radius`: write
`.rounded(corner(6))` and the corner is 6 under the app's own look and
square under `radius: 0`, as every shipped panel mod does.
`cx.theme().colors` has GPUI Kit's generic tokens too.

`shared(key)` / `setShared(key, value)` pass small values between mods.

## What a mod does

`run(name, args)` runs a command, as the palette, a key or the CLI would. It
throws when the name is unknown, the arguments are wrong or the command
can't run now (`enabled` in `commands()`), and returns `{ok: true}` once the
command is accepted: it takes effect just after the call returns, so read
the state on the next render to see it (after `edit.select`, `selection`).
A command whose work goes on outside the app is done only when a key says
so: `share.generate` sets `busy` in `panels/share` until the link is made
or the publish fails, and a `chat.send` thread's `running` stays true until
the agent's run ends. Nothing tells a mod that an accepted command did
nothing, so read the key that shows its result. A
command that changes the canvas is one undo step. A control in a panel model
is pressed with `run("control.press", { id })`, by the `id` beside it in the
state, from the models: nothing is clicked, even where a mod marks the same
id. A mod's own `control.press` reaches only those: an id that only a mod's
mark has is refused with `reaches the panels' controls only`, so a click
handler that presses its own id cannot set off another click.

From outside the mods (`specular run`, `POST /run`, a script's `run`),
`control.press` also reaches a button a mod draws once it carries a
`control` mark (see `Icon`). An id a model has is still pressed from the
models; for an id no model has, the window clicks the mark. The press is
a request: the click may be dropped, and when it is made it runs the
`on_click` of whatever takes a click there: the button's own when the
mark is on its glyph and nothing over it takes clicks (below):

- A mark counts while it is drawn now: painted (not inside an `.invisible()`
  box), its middle inside every clip, and under nothing that blocks the
  mouse (a dialog's scrim, an open list, a drag held). With no window there
  are none.
- An id marked twice is its frontmost mark that counts, in what
  `control.press` accepts and where the click lands.
- The reply (`{ok: true}`) comes when the press is taken, before the
  click. The window clicks after its next frame, one click a frame, in the
  order taken, and only while it still draws exactly the marks the press
  was taken against (by id, place, occurrence and the mod copy that drew
  each) and nobody holds the pointer (a button down, a drag, a panel's edge
  dragged). Otherwise the click is dropped and the app's log says why; the
  caller is not told. Read the key the handler changes to know it ran.
- At most 8 clicks wait; another press is refused until one is done.
- The click is a move onto the mark's middle, a press, a release and a
  move back, with nothing held: what shows only under a resting pointer is
  not drawn before it, and nothing is held down.
- The window cannot tell which element a click reaches, only that nothing
  blocking the mouse covers the mark. Put the mark on the glyph inside the
  button whose `on_click` you mean: a later sibling over it that takes
  clicks, or a glyph whose button has no `on_click`, is still listed and
  its click goes elsewhere or nowhere.
- While the click and the hover it sets off are handled, the handler may
  not run the window's own commands (`app.quit`, `window.close`, …), as
  `specular run` may not. Work it defers (a timer, a promise) runs after,
  outside that check.

Any other id fails with `no control … is shown`, the ids there are and,
after `mods draw:`, the marked buttons. To check a button, give it
`control: "<mod>.<name>"`, run
`specular run control.press '{"id":"<mod>.<name>"}'` and read the key its
handler changes with `specular state <key>`. `commands()` lists
every command; `notify(text, level)` writes a line to the app's log. The
commands:

- **app**: `app.quit`, `app.open-space`, `app.open`, `app.save`, `app.settings`, `app.hide`, `app.hide-others`, `app.minimize`, `app.command-palette`
- **window**: `window.close`, `window.zoom`
- **project** (1.7): `project.open`, `project.close` `{project: id}`, `project.reveal` `{project: id}`, `project.git` `{project: id, canvases: commit|ignore}`, `project.fold` `{project: id}`, `project.details` `{project: id}`, `project.bind` `{project: id, origin: url}`, `project.unbind` `{origin: url}`, `project.auto-fix` `{origin: url, on: bool}`
- **canvas**: `canvas.new` `{project?: id}`, `canvas.duplicate` `{canvas?: id}`, `canvas.delete` `{canvas?: id}`, `canvas.switch` `{canvas: id}`, `canvas.rename` `{name: text, canvas?: id}`, `canvas.begin-rename` `{canvas?: id}`
- **edit**: `edit.cancel`, `edit.undo`, `edit.redo`, `edit.cut`, `edit.copy`, `edit.paste`, `edit.duplicate`, `edit.delete`, `edit.select-all`, `edit.select` `{ids?: [entity id], edges?: [edge id]}`, `edit.nudge` `{dx: number, dy: number}`
- **item**: `item.add` `{kind: sticky|text|shape|mod, x: number, y: number, text?: string, mod?: name, props?: object, width?: number, height?: number}`, `item.set` `{id: mod item id, props: object}`, `item.draw` `{id: mod item id, draws: [{type: rect|ellipse|path|text|image, ..}]}`
- **text**: `text.bold`, `text.italic`, `text.code`, `text.strikethrough`, `text.bullet-list`, `text.numbered-list`, `text.task-list`, `text.body`, `text.heading-1`, `text.heading-2`, `text.heading-3`, `text.heading-4`, `text.heading-5`, `text.heading-6`
- **arrange**: `arrange.bring-forward`, `arrange.send-backward`, `arrange.bring-to-front`, `arrange.send-to-back`, `arrange.group`, `arrange.ungroup`, `arrange.auto-layout`, `arrange.lay-out` `{mode: row|column|grid}`, `arrange.group-layout` `{axis: row|column|none}`, `arrange.group-gap` `{gap: number}`
- **comment**: `comment.annotate-selection`, `comment.resolve` `{id?: comment id}`, `comment.delete` `{id?: comment id}`, `comment.focus` `{id?: comment id}`, `comment.reveal` `{id: comment id}`
- **page**: `page.new-tab`, `page.edit-address`, `page.back`, `page.forward`, `page.reload`, `page.stop`, `page.navigate` `{url: address, page?: entity id}`, `page.frame`, `page.frame-color`, `page.rotate`, `page.scheme`, `page.orientation` `{orientation: portrait|landscape}`, `page.toggle-sync`
- **tab**: `tab.show` `{item?: entity id}`, `tab.open` `{item: entity id}`, `tab.close` `{item?: entity id}`, `tab.next`, `tab.previous`, `tab.lens` `{lens: fill|device}`, `tab.others` `{shown: bool}`
- **tool**: `tool.set` `{tool: select|page|text|sticky|document|shape|draw|comment|inspect|<mod>/<tool>}`, `tool.ellipse`, `tool.diamond`, `tool.highlighter`, `tool.preview` `{draws: [{type: rect|ellipse|path|text|image, ..}]}`, `tool.stroke` `{tool?: <mod>/<tool>, draws: [{type: path, stroke, line, taper?, speed?}]}`
- **view**: `view.zoom-in`, `view.zoom-out`, `view.zoom-reset`, `view.zoom-to-fit`, `view.zoom` `{percent: number}`, `view.camera` `{x: number, y: number, zoom: number}`, `view.follow` `{agent?: agent id}`, `view.reveal` `{id: entity id}`, `view.theme` `{theme: light|dark|system}`, `view.toggle-sidebar`
- **ui**: `ui.toggle` `{id: tabs|toolbar|dock|sidebar|chat|menu|share|toast|palette|welcome|<control id>}`, `ui.show` `{id: tabs|toolbar|dock|sidebar|chat|menu|share|toast|palette|welcome|<control id>}`, `ui.hide` `{id: tabs|toolbar|dock|sidebar|chat|menu|share|toast|palette|welcome|<control id>}`, `ui.reset`
- **layout**: `layout.switch` `{name?: layout name}` (the next one without a name)
- **overlay**: `overlay.open` `{mod: name, id?, props?, kind?: dialog|popup|drawer|window, width?, height?, at?: [x, y], edge?: left|right|top|bottom, frame?: none, dismiss?: outside}`, `overlay.close` `{id?: overlay id}`; (1.10) `overlay.hover` `{mod: name, id?, props?, width?, height?, at?: [x, y], frame?: none}` and `overlay.unhover`: the pointer came onto a hover card's anchor and left it
- **menu** (1.9): `menu.open` `{target: canvas, id: canvas id, at: [x, y]}` (window points): open a sidebar canvas's context menu, which `panels/menu` then holds
- **chat**: `chat.toggle`, `chat.new-thread` `{id?: thread id, open?: bool}`, `chat.select` `{id: thread id}`, `chat.back`, `chat.close` `{id?: thread id}`, `chat.send` `{text: message, images?: [{type, data}], thread?: thread id}`, `chat.drop-draft`, `chat.stop` `{thread?: thread id}`, `chat.model` `{name: model name}`
- **notice**: `notice.dismiss` `{id: notice id}`
- **mods**: `mods.install`
- **share**: `share.generate`, `share.copy-link`, `share.access` `{scope: edit|comment|view|none}`, `share.join` `{link: url, fresh?: bool}`, `share.stop`
- **control**: `control.press` `{id: control name}`

## The whole window (API 1.2)

**A layout is a tree.** `layouts/<name>.json` is a root node with the
look on it. A node is a `row`, a `column`, a `stack` (shows one child, its
`active` id) or a `block` with `content`: `"canvas"` (exactly one),
`{ "mod": name, "props": {} }` or `{ "panel": "tabs"|"toolbar"|"sidebar"|"chat" }`
(the app's own). Each node may have an `id`, a `size` (`{ "px": 256 }` or
`{ "weight": 2 }`, the rest shared by weight), `min`, `max`, `hidden`,
`background` (a paint: a colour, a colour name such as `"toolbar"`, a
gradient `{ "from": ..., "to": ..., "angle": 90 }`, or a pattern, below), `border` `{width, color}`,
`shadow` `{y, blur, color}` (drawn outside the node's edge only; `"cardShadow"`
is faint in light mode and clear in dark),
`radius` (points, or `"concentric"`), `padding`, `gap` and `material`. The ids `tabs`, `toolbar`, `sidebar` and
`chat` follow the app: the sidebar block shows while the sidebar is open,
the chat block takes the panel's width, and `ui.toggle {id}` hides any
block by its id. Blocks above or left of the canvas lie over its edge and
the canvas is seen between them; blocks below or right sit beside it.

**Glass and blur.** `"material": "glass"` puts macOS's Liquid Glass under a
block (macOS 26; a blur on an earlier macOS) and `"material": "blur"` a
frosted blur; the canvas behind the block shows through, bent or frosted,
and the block's `radius` rounds it. The material is the system's own view
under everything the window paints, so it shows only where the paint over
it is clear: the app's own panels leave their fill off on a material, a
`background` such as `"#ffffff14"` tints it, and an opaque one hides it.
A mod on a material leaves its own `bg()` off, or translucent: a mod in a
block with a `material` finds it in its props (1.12, `props().material`,
`"glass"`, `"blur"` or `"sidebar"`) unless the layout's props name one.
A mod in a block with a `background` finds that as `props().background`
(1.13) and leaves its own fill off too, since the block paints it, rounded
where the layout rounds it (below). The
layout root's `background` paints round the canvas, under the blocks, so
leave it off where a material should show the canvas. Inside a mod, the
`Material` host component is the same surface in any box.

`"material": "sidebar"` (1.12) is the system's sidebar vibrancy, as a
Finder sidebar has it: a frosted blur of what lies behind the window, the
desktop and other windows, light or dark with the window. The canvas under
the block does not show through it.

**A material on the root** (1.13) lies under the whole window, behind the
canvas too, so it shows wherever no block paints and the canvas is not:
round a rounded box, say. `"sidebar"` is the one meant for it, the desktop
frosted behind the window; a block's material lies over the canvas
instead.

**Rounded boxes** (1.13). A row, column or stack with a `radius` rounds
what it holds: each block whose corner is one of its corners paints its
`background` rounded there, and the canvas, when it lies inside, is cut to
the same curve (from the box's top-left corner to the canvas block's
bottom-right one, so blocks above and left of the canvas still lie over
it). The window clips to rectangles only, so a mod's own fill is not
rounded: give the block the `background` and the mod leaves its fill off.
`"radius": "concentric"` is the radius macOS gives the window's corners
less the box's distance from the window's nearest edge, so a box inset on
the window keeps an even margin of glass round its corners, full screen
too. The shipped `default` layout is this look: the root's sidebar
material under everything, the sidebar on it with no fill (its props name
the material), and the rest in a `card` column 4 points in from the window
(`"padding": 4` on the root), with `"radius": "concentric"`:

```json
{ "id": "root", "type": "row", "material": "sidebar", "padding": 4, "gap": 2, "children": [
  { "id": "sidebar", "type": "block", "size": { "px": 256 },
    "content": { "mod": "sidebar", "props": { "material": "sidebar" } } },
  { "id": "main", "type": "column", "children": [
    { "id": "card", "type": "column", "radius": "concentric", "children": [
      { "id": "tabs", "type": "block", "size": { "px": 38 }, "background": "toolbar",
        "content": { "mod": "tabs" } },
      { "id": "body", "type": "row", "children": [ ".." ] } ] } ] } ] }
```

Leave out the root's material and padding and the card's radius
for a look that runs to the window's edges.

```json
{ "title": "Mine", "id": "root", "type": "column",
  "font": "Geist", "font_size": 12,
  "palette": { "mod": "palette" }, "dock": { "mod": "dock" },
  "toast": { "mod": "toast" }, "share": { "mod": "share" },
  "children": [
    { "id": "tabs", "type": "block", "size": { "px": 38 }, "background": "toolbar",
      "content": { "mod": "tabs" } },
    { "id": "body", "type": "row", "children": [
      { "id": "toolbar", "type": "block", "size": { "px": 36 }, "content": { "mod": "toolbar" } },
      { "id": "canvas", "type": "block", "content": "canvas" },
      { "id": "sidebar", "type": "block", "size": { "px": 260 }, "content": { "mod": "sidebar" } },
      { "id": "chat", "type": "block", "size": { "px": 400 }, "content": { "mod": "chat" } } ] },
    { "id": "status", "type": "block", "size": { "px": 24 }, "content": { "mod": "status" } } ] }
```

**The look.** On the root: `theme` (a theme file's name, or
`{ "light": ..., "dark": ... }`), `colors` (names over the theme's),
`font`, `font_size`, `radius` (the corners of the app's own controls and
popups and dialogs, 6 by default), `spacing` (the unit the app's padding
and gaps are multiples of, 4 by default), `border_width` (its panel edges,
rules and popup borders, 1 by default) and `background` (shown round the
canvas).
`traffic_lights` moves the window's close, minimize and zoom buttons
(`{ "x": 14, "y": 13 }`, the first button's corner from the window's
top-left) or hides them (`"hidden"`) for a layout that draws its own with
`window.close`, `app.minimize` and `window.zoom`. Left out, they sit where
macOS puts them. `window_border` (`{ "width": 1, "color": "#000" }`)
draws a line round the whole window, over every block, rounded to the
radius macOS gives the window's corners, so a square-cornered look keeps
its edge where the corners cut it; with `"padding": [0, 6]` on the root
the chrome sits clear of the curve. The overlays
`menu`, `share`, `toast`, `palette`, `welcome` and `dock` are keys of the
root too: `{ "mod": name, "props": {} }`, or left out for the app's own.

**Themes** (ADR 0063). A theme is a folder, `themes/<name>/`: its
`layout.json`, its `colors.json`, and in `mods/` the panels only it draws
with. Settings > Appearance shows every theme as a tile, named by its
layout's `title`, and `layout.switch {name}` picks one by its folder's
name. A block naming `{"mod": "tabs"}` draws the theme's own
`mods/tabs` when there is one and the shared `tabs` otherwise; inside the
app the theme's copy is named `<theme>/tabs` (in `mods/<id>/props`, `specular
mod stats`, and `specular mod clone retro/title`). A theme's own mods only
draw what the layout places them in: one with tools, items, commands,
shapes or a section is refused, since those run in every theme from the
mods folder and are turned on in Settings > Mods. Fork a shared mod into a
theme only when its structure differs (System 7's title bar); a colour, a
corner, a gap or a line belongs in the look, which every shipped mod
follows.

`colors.json` (or a colour file `themes/<name>.json` any layout can name)
holds every token the app's own panels, menus, popups and dialogs and
every mod draw with:

```json
{ "appearance": "light", "radius": 0, "font": "Geneva", "font_size": 12,
  "spacing": 4, "border_width": 1,
  "colors": { "popup": "#fff", "popupBorder": "#000", "hover": "#000",
              "hoverText": "#fff", "on": "#ddd", "text": "#000" } }
```

`radius` scales every corner the app draws (6 is its own; 0 squares them
all, pills included), `spacing` scales the app's padding and gaps (3 is
denser, 5 roomier), `border_width` its lines (2 for a heavy outline, 0 for
none), `font` and `font_size` set the chrome's text, and
`colors` renames any colour `colors()` lists (`#rgb`, `#rgba`, `#rrggbb`,
`#rrggbbaa`). `hover` is a hovered row's fill and `hoverText` its text;
`on` and `onText` a selected one's. A layout's own `radius`, `spacing`,
`border_width`, `font`, `font_size` and `colors` go over its theme's. A mod
reads them all through `colors()` and `look()`: build a panel mod's padding
from `look().spacing` and its lines from `look().borderWidth`, and it
follows the theme as the app's own panels do.

**A square-cornered look** (a retro one, say) takes four things: `radius: 0`
in its theme, so every corner the app draws is square; `hover`/`hoverText`
and `on`/`onText` pairs that read on each other (a System 7 menu is
`"on": "#000", "onText": "#fff", "hover": "#bbb", "hoverText": "#000"`);
a root `window_border` in the outline colour, which follows the curve
macOS cuts the window's corners on; and room inside the title and status
bars' blocks (`padding`), so nothing sits under that curve. Check it with
`specular shot --whole`, at each corner.

**Patterns.** A paint can repeat over a base colour: `{ "color": "#ddd",
"pattern": "stripes", "ink": "#bbb", "width": 1, "gap": 1 }` for
pinstripes (`"direction": "vertical"` turns them), `{ "pattern": "hatch",
"ink": "#0002", "width": 1, "gap": 4 }` for diagonal hatching, and `{
"pattern": "checker", "ink": "#0001", "size": 2 }` for a checked desktop.
A layout's `background` and any block's take one; in a mod, the `Pattern`
host component paints its box with one.

**Overlays.** `openOverlay(name, spec)` (or `overlay.open`) puts a copy of a
mod over the window and answers its id: a `dialog` in the middle over a
scrim (`edge: "top"` keeps it near the top), a `popup` at `at` that a press
outside closes, a `drawer` along an `edge`, or a `window` that stays.
`dismiss: "outside"` (1.15) closes a dialog or a drawer on a press outside
it too, as the palette closes. The
copy reads its id as `props().overlay` and closes itself with
`closeOverlay(props().overlay)`. Escape closes the top dialog, popup or
drawer. A hover card (1.10) opens when the pointer rests on its anchor:
the anchor runs `overlay.hover` with the card's spec when the pointer comes
onto it (from `on_mouse_move`, which has the anchor's `bounds` for `at`) and
`overlay.unhover` when it leaves (`on_hover(false)`). The app opens the
card, kind `hover`, after a moment, swaps it at once when the pointer moves
to another anchor, and closes it once the pointer has been off both the
anchor and the card a moment. Nothing around it takes a press; a press on
the canvas, Escape, or another overlay or menu opening closes it or keeps
it shut, and it stays while a menu or something over it is open. The
sidebar's project heads open the `project` card this way. Each open is a new instance of the mod, its `init()` run again, so
an overlay starts empty every time; keep what should outlast it with
`shared(...)` or its store. The shipped `confirm` and `prompt` mods are dialogs any mod or agent
can open (see their `main.js`).

**Text.** `Field.new(id, { id, placeholder, value, autofocus })` is a line of
text the window holds: the keys stay in it while a person types, what is
typed is `shared("field/<id>")`, and each Return moves
`shared("field/<id>/submit")` on. A field is made once for its id and
`autofocus` takes the keys the first time it is drawn in sight (never in
a copy on trial behind a stand-in), so a field that should start empty
and focused each time (a palette's) takes a new id in `init()`. With `{ control }` it is a model field of
the dock (an address, a size) or a sidebar canvas's name (its `rename`). `radius`, `background`, `border` and
`focusRing` restyle its box to match the layout; a styled field shows its
focus by turning its own edge `focusRing`, with no rounded ring outside it.
A layout's `colors` can rename `focusRing` for every field and control.
Commands a mod runs while one of its fields has the keys leave them there.

**Keys.** `keys.json` beside the layouts gives keys to commands, over the
app's: sections `global`, `canvas`, `editing`, `page` and
`layout:<name>`; each key names a command (`"layout.switch"`), a command
with arguments (`"tool.set:{\"tool\":\"shape\"}"` or
`{ "command": ..., "args": {} }`), or `null` to take the app's key away.
Keys are written as `cmd+shift+k`, `alt+1`, `shift+tab`, `escape`. The
`keys` key lists yours first, and the menus show them.

```json
{ "global": { "cmd+shift+l": "layout.switch" },
  "canvas": { "s": "tool.set:{\"tool\":\"shape\"}", "r": null } }
```

**Shape tools.** A tool with `"group": "shape"` is listed among the shape
tool's shapes instead of having a button: picking it arms the mod's tool,
and the shape button stays on. Use it for a tool that needs its own drag;
for a new silhouette, add a shape instead (below).

## Canvas items, tools and commands (API 1.1)

A mod can put its own items on the canvas, add a tool to the toolbar, and
add commands to the command palette, the keys and the dock. A mod that does
any of these runs whatever the layout says, out of sight, so its script
renders when its keys change. Write `"api": "1.6"` in its `mod.json` for a `stroke` (`"1.1"` without):

```json
{ "api": "1.6", "title": "Feed",
  "items": { "size": [320, 400], "web": "item.html" },
  "tools": [{ "name": "pen", "title": "Pen", "icon": "pen-line",
              "stroke": [{ "type": "path", "stroke": "#1f2328", "line": 4, "taper": true, "speed": 0.6 }] }],
  "commands": [{ "name": "shuffle", "title": "Shuffle the feed", "icon": "reload",
                 "key": "cmd+shift+u", "dock": true }] }
```

**Items.** `run("item.add", { kind: "mod", mod: "feed", x, y, props })` places
one (one undo step). The `canvas/mod_items` key lists the active canvas's
items, `[{id, mod, width, height, props}]`, without their positions: a move
wakes no script. A mod draws each item by sending its display list,
`run("item.draw", { id, draws })`: rects, ellipses, paths, text and images in
item space (`ModDraw` in `specular.d.ts`). `run("item.set", { id, props })`
changes an item's props as one undo step. With `items.web` the item is that
HTML file of the mod's folder shown as live web content, given its id as
`#item=<id>`; its display list is then what shows where the mod is not
installed.

The last display list an item drew is saved in the .canvas file as its
snapshot, and the canvas lists the mods it needs (copied into the space's
`mods/` folder when an item is placed). A canvas opened where a mod is not
installed shows each item's snapshot, or a placeholder card, and offers
"Install mods" in the `notices` key (`mods.install`). Opening a canvas never
runs a mod by itself.

**Tools.** A mod tool is armed with `tool.set {tool: "<mod>/<tool>"}` or its
toolbar button. While it is in hand a drag on the canvas is published as the
`tool` key, `{tool, number, phase: "down"|"up", points}` in canvas units.
Give the tool a `stroke` (API 1.6): paths with no points, which the app
draws over the live stroke every frame, as fast as its own tools. Then the
script has nothing to do until `phase: "up"`, when it commits, usually with
`item.add`; the app draws the stroke until then. `run("tool.stroke", {
tool, draws })` changes the brush for this run (a colour button). A tool
with no `stroke` draws its own preview with `run("tool.preview", { draws })`
(canvas units; `[]` clears it): that follows the `tool` key, so it trails
the pointer by the frames the script takes.

**Brush paths.** An open path with `taper: true` narrows to a point at both
ends; `speed` (0 to 1) thins it where its points are far apart, where the
pointer moved fast. It is filled in its `stroke` colour, `line` wide at its
widest. Layer several, faint and wide under dark and narrow, for a wash.

**Commands.** Each of `commands` is `<mod>/<name>`: listed in the command
palette with its key, run by its key on the canvas, by
`run("<mod>/<name>", args)` or `specular run <mod>/<name>`, and, with
`"chat": true`, a button in the agent panel's header for the open thread
(see "Chat threads anywhere"); `"dock": true`, a button in the dock while the mod's tool is in hand or its
items are selected (run with `{ids}`, the selected items). Running one
publishes the `call` key, `{command, number, args}`: act once per `number`.
`key` is modifiers and one character joined by `+` (`cmd`, `shift`, `alt`).
`icon` is one of the app's glyphs by its kebab-case name (the list is
under `Icon` in "Host components").

**Versions.** `api` is `1` (1.0), `"1.1"` (mod items, tools and
commands), `"1.2"` (the whole window, above; also `window.close`,
`window.zoom`, `look()`, `Pattern`, `Swatch`, and `item.add` with no `x`
or `y`), `"1.3"` (chat threads anywhere, below; also `Popover`), `"1.4"`
(shapes, below), `"1.5"` (agents; also `Material`), `"1.6"` (a tool's
`stroke`, `tool.stroke`, brush paths), `"1.7"` (projects, below), `"1.8"`
(sidebar sections, below), `"1.9"` (sidebar menus: `menu.open`, a canvas
row's `renaming`, `Field {control}`), `"1.10"` (hover cards:
`overlay.hover`, `overlay.unhover`), `"1.11"` (the `Tip` component,
`hoverColor` and `group` on `Icon`), `"1.12"` (the `sidebar` material, a
block's `material` in its props), `"1.13"` (rounded boxes: a row, column
or stack's `radius`, `"radius": "concentric"`, a block's `background` in
its props), `"1.14"` (themes: `corner(points)`, a theme folder's own mods)
or `"1.15"` (comment drafts: `draft` in `chat/context`, `chat.drop-draft`,
`dismiss: outside` on `overlay.open`; `share.generate`, `Spinner`).
Declare the highest version whose features the mod uses. The shipped mods
do, so a clone starts with a true `api`.

`specular mod check` fails a mod whose `api` is lower than what it is sure
it sees the mod use. It reads `mod.json` for the keys present, however
empty or false (`"starts_off": false` is a 1.8 key: an older app refuses
the file for having it), and the commands its `palette` runs; those are
always sure. It reads `main.js` and every script `main.js` reaches by a
relative `import` (`.js` or `.mjs`) as tokens, so a comment, a string or a
script nothing imports counts for nothing; the code inside a template's
`${}` counts. In them it sees the names imported from `specular` (`import
{ run as go }` and `import * as s` included; importing a name is itself a
use of it), and each `run` or `state` call, plain or `?.(`, whose whole
first argument is a literal (`state("projects")`, `state("projects", x)`;
not `state("projects" + x)` or `state("projects" in o ? a : b)`), with the
keys of an object literal passed as the whole second (`chat.new-thread
{id}` is 1.3 though `chat.new-thread` is 1.2).

It follows no scopes. A use through an imported name (`state`, `go`, `s`)
fails the check only when every other place that script writes the name,
outside its `import` and `export … from` clauses and not as a member after
`.` (`this.state`), is a use too: called (`state(`, `state?.(`, with the
`(` on the name's line) or read through (`Icon.new`, `s.state`,
`s?.state`; for a namespace only these). Anywhere else, as a parameter, a
declaration (`function state`, `let state`, `class state`), a pattern or an
object's key (`{ state }`, `{ state: x }`), an argument (`f(state)`), an
export (`export { state }`), a label or alone in a `${}`, the name may
stand for something of the mod's own there, so every use through it in
that script is a `warning:` line instead, even one that surely is the
import's. So is a call whose `(` starts a later line (`let state` then
`(…)` on the next line is a declaration and a statement). The other
warnings: every use in a script that writes a name with a `\` escape
(`st\u0061te`), a use in the stretch after a `/` that may start a
regular expression (after `)`, `}`, `of` or a `${}`), everything in a
script with a comment or literal it cannot find the end of, and an import
it cannot follow (a computed path, a file outside the mod's folder). A
warning never fails the check. It cannot see a name built at run time
(`run(name)`, `state(key)`, `state("chat/" + id)`), what a version added
to a value or a key's fields (`hoverColor`, `draft`), or a call through
another name (`const get = state`); none of these is a problem or a
warning. A clean check says the `api` covers what it saw, not all the mod
uses.
A mod loads on an app of the same generation whose
revision is at least its own.

**Breaking changes and retirement.** Within a generation the surface only
grows (ADR 0055): the command names and their arguments, the state keys
and the fields of their values, the `specular` module's functions and host
components, and the keys of `mod.json`. Growth is a new revision: a new
name, a new optional argument, a new field in a value, a new kind in
`canvas/items` (so give a `switch` over `kind` a default branch). A break
is anything that makes a mod written for an older revision fail or do
something else: a name removed or renamed, an argument or a field removed,
an optional argument made required, a value's type or meaning changed,
something accepted now refused. A break is a new generation, decided on
purpose, and an app refuses a mod of another generation with a
`<name>.error` saying so. So within a generation no name is retired: every
name stays for as long as the generation does. There is one generation so
far. How long a generation lasts once a second exists, and whether an app
would run mods of two generations at once, are not decided.

## Shapes (API 1.4)

A new silhouette is a shape, not a mod item. List it under `shapes` and
the app does the rest as it does for a hexagon: the shape tool's list
shows it, a drag draws it, and it takes the palette's colours, the fill
and border styles, the border width, a label and the theme. Its outline is
kept in the `.canvas` file, so a person without the mod still sees it
drawn and styled.

```json
{ "api": "1.4", "title": "Star",
  "shapes": [{ "name": "star", "title": "Star", "icon": "star",
               "path": "M50,0 L63.2,31.8 L97.6,34.5 L71.4,57 L79.4,90.5 L50,72.5 L20.6,90.5 L28.6,57 L2.4,34.5 L36.8,31.8 Z",
               "params": { "points": 5 } }],
  "commands": [{ "name": "points", "title": "More star points", "icon": "plus", "dock": true }] }
```

`path` is SVG path data in a 0 to 100 box, stretched to the shape's rect:
`M`, `L`, `H`, `V`, `Q`, `C` and `Z`, absolute or relative (no arcs; write
a curve with its control points). Colours, widths and dashes are the
app's: don't put them in the path. `params` are the values a new shape
starts with; only your mod reads them.

To change shapes after they are drawn, add a dock command (it shows
beside their style while they are selected) and answer its `call` with
`run("shape.set", { ids, params, path })`: new values and a new outline,
one undo step. `canvas/items` gives each shape's `custom`, `{shape,
params}`, to read the values back. `item.add {kind: "shape", shape:
"star/star"}` places one by name. The shipped `star` mod is the whole
example, in about thirty lines.

## Chat threads anywhere (API 1.3)

The agent panel shows one thread at a time. A mod can show any number,
each on its own: in a canvas item, in a pane beside the panel, in an
overlay window, several side by side.

**Reading.** `chat/threads` is the active canvas's threads with no
transcripts: `{open, threads: [{id, key, title, draft, open, running,
updatedAt}], model: {label, options}}`. `open` is the thread the panel has
open, if any. It moves when a thread starts, is renamed, opens, or starts
or stops working, not on every word. Each thread of the active canvas
also has its own key, `chat/thread/<id>`:

```
{ id, title, draft, open, running, updatedAt,
  messages: [{id, role: "user"|"agent", text, images, artifacts}],
  streaming, making, run: {label, log} | null, error,
  queued: [text], canSendEmpty, placeholder, emptyHint }
```

A thread's key moves only with that thread, so a pane showing one thread
does not render while another streams. It reads `null` for a thread that
is closed, on another canvas, or not made yet.

`chat/context` is what the next message goes with, as the panel's composer
shows it: `{draft: {label, kind: "element"|"region"|"selection"|"point"} | null,
pill: {label, kind: "dom"|"comment"|"selection"|"canvas"}, folder, folderPath,
auto: {origin, on} | null, model: {label, options: [{name, value, description,
chosen}]}}`. Every view's message goes with the same context. `draft` is the
comment the comment tool has open: the next message is its text. Show it
over the field, and run `chat.drop-draft` to let it go. `chat.model {name}`
takes an option's `value`.

**Acting on one thread.** `chat.send {text, thread}` sends to that thread
whichever the panel has open, and starts it under that id, not opened, if it is not made yet, so a view
can name its thread before the first message. With a comment draft open,
the text is that comment, queued into the thread; an empty `chat.send
{thread}` then sends what the thread has queued. `chat.stop {thread}` stops
its run. `images` sends pasted images with
the words, each `{type, data}`: a MIME type (`image/png`, `image/jpeg`,
`image/gif` or `image/webp`) and the bytes in base64, bare or as the `data:`
URL a `FileReader` gives. `chat.new-thread {id, open: false}`
starts a thread without opening it in the panel. The mod picks the id
(letters, digits, `_` and `-`, at most 64), so it knows it at once, since
`run` answers before the command runs:

```js
const id = `thread_${Date.now().toString(36)}`;
run("chat.new-thread", { id, open: false });
run("chat.send", { text: "Sketch three layouts", thread: id });
```

`chat.select {id}` opens a thread in the panel, and `chat.close {id}`
archives it.

**Don't draw a composer yourself.** A panel mod places the `Composer` host
component (see "Host components"): the panel's own composer, sending to
the thread you name. A web page (a web item or an overlay) loads the
shared library beside the mods, `mods/lib/chat.js`, with a classic script
(a `file://` page cannot import a module):

```html
<script src="../lib/chat.js"></script>
<specular-chat thread="thread_abc"></specular-chat>
```

`<specular-chat thread closable>` is the agent panel's thread view whole,
in the panel's look: the header (the title, which switches thread, then
New, Archive, and Close with `closable`), the transcript and the composer.
It changes its own `thread` as a person switches or starts one and fires
`thread-change` with `{thread}`, so the page can keep it; Close fires
`close`. Its parts stand alone too: `<specular-thread thread empty>` draws
a thread live from its key (markdown, images, what the agent made, the
run, the error) and fires `thread` with the thread's value each time it
changes, and `<specular-composer thread placeholder>` is the panel's
composer: the comment draft, queued words, pasted images, the field, the
pill and folder from `chat/context`, the model and Send. It fires a cancelable `send` with
`{text, images, thread}` before it runs `chat.send`; a listener may change
`thread`. `SpecularChat.ready(fn)`, `.followTheme()` (the appearance and
the layout's colours and font), `.markdown(text)`, `.escape(text)` and
`.freshThreadId()` are there too. The colours are the panel's, as CSS
variables named as `colors()` names them (`--sc-sidebar`, `--sc-text`,
`--sc-textMuted`, `--sc-toolbar`, `--sc-input`, `--sc-inputBorder`, ...,
in `mods/lib/chat.css`), which a page may set. The app rewrites
`mods/lib/` on every start.

**Buttons in the agent panel.** A mod command with `"chat": true` in
`mod.json` is a button in the agent panel's header while a thread is open,
the app's panel and the `chat` mod alike, run with `{thread}`: the open
thread's id. `panels/chat` lists them as `actions: [{command, title,
args}]`.

**Threads on the canvas.** The shipped `thread` mod makes each thread a
canvas item: `thread/new` (the palette's "Add a chat thread block") starts
a thread and places a block showing it, `thread/place {thread?}` places
one for a thread (the panel's open one by default), and `thread/panel`
(the dock button) opens a block's thread in the panel. A block is an
`items.web` page (`thread/item.html`): it follows `canvas/mod_items` for
its `props.thread`, `chat/thread/<id>` through the page bridge, and
draws it with `<specular-chat>` from `mods/lib/chat.js` (enter the item to type; Return sends, Shift+Return is
a new line). Until its first message it names a thread nobody has, which
that message starts, and keeps it in its props. Its display list is the title and the last few messages, the
snapshot a saved canvas keeps. Copy it (`specular mod clone thread`) to
draw threads your own way.

The panel itself draws markdown, images and comment chips natively. A mod
that shows a transcript draws it itself in a panel mod (the shipped
`chat` mod shows plain text), or with `<specular-thread>` in a web page.

## Projects (API 1.7)

The sidebar's top level is projects (ADR 0062): folders the person opened,
each a plain folder of canvases or a code repo, with its canvases under it.
A repo keeps its canvases in `.specular/canvases/`, and the person says
whether they go into git (`project.git`). The sites bound to a project send
their comments to the agent working in its folder.

- `projects` lists them: `[{id, label, folder, canvasFolder, repo, branch,
  git, active, canvases: [{id, name, active}]}]`.
- In `panels/sidebar`, each project is a section with `kind: "project"`:
  its head folds it, and `add`, `details`, `reveal`, `close`, `git.commit`,
  `git.ignore` and each origin's `auto` and `remove` are control ids to
  press. `open` asks for a folder to open as another project.
- A right press on a canvas row opens its menu with `menu.open` (1.9),
  at the pointer's `position`: Rename and Delete, named
  `sidebar.canvas.<n>.menu.rename` and `.delete`. A right press on a
  project's head opens the `project` mod as a popup beside it, a card of
  the project's details.
- A canvas row's `renaming` (1.9) is true while its name is being typed:
  draw `Field.new(id, { control: row.rename })` in place of its label. It
  is the app's own name field, as wide as the row leaves it, its name
  selected and the keys in it. Return and a press elsewhere keep what was
  typed, Escape puts the old name back, and an empty name or one another
  canvas of the project has is refused. `canvas.begin-rename {canvas}`
  starts it, as the app's sidebar does on a double click.
- `project.*` acts on them by id, and `canvas.new {project}` makes a canvas
  in one.

## Sidebar sections (API 1.8)

A mod adds a section to the sidebar, under the projects and their canvases,
with `"section": "sidebar"` in its `mod.json`. It runs whatever the layout
says, and is drawn there in name order: in the app's own sidebar, or where
a sidebar mod places `SidebarSections`. The shipped `notes` and `pages`
mods are the canvas's Notes and Pages, drawn from the `kind: "notes"` and
`kind: "pages"` sections of `panels/sidebar`.

`"starts_off": true` keeps a mod off until a person turns it on in
Settings > Mods (`modsOn` in the preferences file). `notes` and `pages`
start off, so the sidebar is just the projects until one is turned on;
so does `watercolor`, so its brush is not in the toolbar until it is.
With no section on, the app's own sidebar drops its Canvases head and shows
each project's head.

```json
{ "api": "1.8", "title": "Recent", "section": "sidebar", "starts_off": true }
```

## Host components

Elements a mod places but cannot draw itself, imported from `specular`:

- `Icon`, `Icon.new(id, { name, size, color, hoverColor, group, tint,
  active, control })`: a panel glyph by its name in the state
  (`tools[].icon`) or one of: `close`, `plus`, `check`, `chevron-down`,
  `chevron-right`, `chevron-left`, `trash`, `canvas`, `file`, `file-text`,
  `folder`, `folder-open`, `image`, `video`, `code`, `eye`, `eye-off`,
  `expand`, `minimize`, `reload`, `stop`, `command`, `circle-plus`,
  `panel-left`, `panel-right`, `message-square`, `sticky-note`,
  `pen-line`, `star`, `sync`, `device`, `tablet`, `laptop`, `rotate`,
  `proportions`, `annotate`, `ban`, `bold`, `strikethrough`,
  `bullet-list`, `align-left`, `align-center`, `align-right`,
  `arrange-row`, `arrange-column`, `arrange-grid`, `arrow-start`,
  `arrow-end`, `border`, `line-solid`, `line-dashed`, `stroke-thin`,
  `stroke-thick`, `brush-pen`, `brush-highlighter`, `scheme-system`,
  `scheme-light`, `scheme-dark`, the tools' `select-tool`, `page-tool`,
  `text-tool`, `sticky-tool`, `document-tool`, `shape-tool`,
  `draw-pen-tool`, `draw-highlight-tool`, `comment-tool`,
  `inspect-tool`, or `{ shape: "ellipse" }` for a shape. Any other name
  draws an empty box: `specular mod check` reports it with the closest
  names, and the app's log warns once. `control` names the control it sits
  on. `control.press` from outside the mods clicks it where it is drawn
  when no panel model has the name ("What a mod does" says when). The app's
  own test scripts (`control NAME` in a window run) click the frontmost
  mark of the name wherever it was laid out, covered or not; a name
  starting `settings.`, and one with no mark, are pressed from the models,
  and one the models lack either fails. With
  `hoverColor` (1.11) the glyph is drawn in that colour while the pointer
  is on the element given `.group(group)`, its button (on the glyph itself
  with no `group`). A host glyph does not take a `.hover()` colour from its
  button; this swap is done by the window and renders no script.
- `Zoom`, `Zoom.new(id, { compact })`: the zoom readout and its levels.
- `ToolOptions`, `ToolOptions.new(id, { place })`: the options of the tool
  in hand, inside its button's `relative()` box.
- `Favicon`, `Favicon.new(id, { tab, icon, size, color, control })`: a tab's
  glyph, which becomes the page's own icon once the window has it.
- `WindowDrag`, `WindowDrag.new(id, {})`: bare title bar to drag the window
  by; a double click zooms it as the system says. It fills its box. Put it
  beside buttons, not under them: a press on a button also reaches the bar
  beneath, so two quick presses would zoom the window.
- `Share`, `Share.new(id, {})`: the Share slot: the `share` mod when the
  layout names one, else the app's own Share button.
- `SidebarSections`, `SidebarSections.new(id, {})`: the section mods (see
  "Sidebar sections"), one under the other. A sidebar mod places it.
- `Prism`, `Prism.new(id, {})`: the first-run view's turning Prism, 160
  points square.
- `Swatch`, `Swatch.new(id, { color, palette, role, size })`: a dot of a
  canvas colour. The panel keys name colours as the `.canvas` file stores
  them (`"neutral"`, `"3"`), which `bg()` refuses: draw them with this, with
  the swatches control's `palette` and `role`.
- `Pattern`, `Pattern.new(id, { paint, width, height })`: a box filling
  its parent, painted with a paint (see "Patterns"): pinstripes, hatching,
  checks. Put it first in a `relative()` box and the content after it.
- `Spinner`, `Spinner.new(id, { size, color })`: the app's spinning loading glyph, for work in progress (the share mod shows it while a link is made and its uploads go). Headless it is an empty box.
- `Tip`, `Tip.new(id, { text, keys })` (1.11): the tooltip the app's own
  panels show, `text` under the pointer after a moment, with `keys` (`"⌘B"`,
  optional) in a chip at its right. The `keys` key has each command's. It covers its parent, so
  put it in the button's `relative()` box; presses pass through it to the
  button. gpui-shell's `.tooltip(text)` shows nothing in the app's window
  (its layer belongs to a window root the app does not use): write `Tip`.
- `Popover`, `Popover.new(id, { top, left, right, bottom }).child(...)`: a
  box over the rest of the window, out of the flow at those offsets from its
  `relative()` box. A press on it is its children's alone, so a dropdown
  that hangs over the canvas does not also press the canvas (and drop the
  selection). Put a mod's dropdowns and menus in one.
- `Composer`, `Composer.new(id, { id, thread, placeholder, autofocus })`:
  the agent panel's composer for any thread: the field, pasted images, the
  context pill, the folder, the send mode, the model and Send. Return or
  Send sends to `thread` (started under that id if it is not made yet), or
  to the thread the panel has open when there is none. The window keeps it
  by `id`, so it redraws as a person types without the mod rendering;
  `autofocus` takes the keys the first time it is drawn in sight, as a
  `Field`'s does.
- `Material`, `Material.new(id, { kind, radius, id })`: glass (`kind:
  "glass"`, the default), a blur (`"blur"`) or the sidebar vibrancy that
  shows what is behind the window (`"sidebar"`, 1.12) filling its parent, as a
  block's `material` is (see "Glass and blur"). Put it first in a
  `relative()` box and leave the boxes over it clear or translucent; give
  each one in a mod its own `id`. Headless it is a placeholder.
- `Field`, `Field.new(id, { id, placeholder, value, autofocus })` or
  `Field.new(id, { control })`: a line of text (see "Text"), restyled by
  `radius`, `background`, `border` and `focusRing`.

## The CLI

- `specular mod check <dir> [--state fixture.json]` loads a mod with no
  window, renders it once against the running app's state (or a fresh
  app's when none answers, or `--state fixture.json` from `specular state >
  fixture.json`), and prints its element tree with
  ids and its `console.log` lines. It fails, exiting 1, in one of two
  ways. A mod that does not load or render prints the error and gets it in
  `<name>.error`, as the app writes when the mod fails there. A mod that
  renders but names an icon with no glyph or declares too low an `api`
  prints a `problem:` line for each and leaves `<name>.error` as it was:
  the app loads such a mod. Only a clean pass, exit 0, takes `<name>.error`
  away. `warning:` lines never fail it.
- `specular mod clone <name> [new-name] [--use]` copies a mod to a folder
  you own (`my-<name>` by default) and prints where it is. `--use` names
  the copy wherever your own layout, `layouts/custom.json` (started from the
  shipped one), named the original: a block's `content` or an overlay. A
  mod the layout does not name goes in the block its `mod.json` `place`
  names. It then asks a running app to show `custom`, which the app never
  writes over.
- `specular mod stats` prints, per loaded mod, its script renders, the mean
  and slowest render and the keys it read. A mod that renders while nothing
  changes is a bug.
- `specular shot [file.png] [--whole]` saves the canvas, or the whole
  window, as a PNG (see "Seeing the window").
- `console.log` goes to the app's log (`gpui_shell::script`).

## The shipped mods

| Mod | Draws | Reads | In the shipped layout |
|---|---|---|---|
| `toolbar` | the tools, the zoom readout, the theme button | `panels/toolbar`, `panels/tool_options` | yes |
| `tabs` | the tab row: tabs, add, title bar, zoom, the agents on the canvas, Share, right panel toggle | `panels/strip`, `agents` | yes |
| `share` | the Share button and its popover | `panels/share` | yes |
| `toast` | the notices, in the canvas's lower right corner | `notices` | yes |
| `menu` | the canvas's context menu | `panels/menu` | yes |
| `welcome` | the first-run view | `panels/welcome` | no: `"welcome": { "mod": "welcome" }` |
| `sidebar` | the projects and their canvases, a title row with the palette and Open project, and the section mods | `panels/sidebar` | yes |
| `notes`, `pages` | the canvas's Notes and Pages, as sidebar sections | `panels/sidebar` | off until turned on (`starts_off`) |
| `dock` | the selection's or the tool's controls, and the lens | `panels/dock`, `panels/tool_options`, `panels/toolbar` | yes |
| `palette` | the command palette, in an overlay | `panels/palette` | yes |
| `chat` | the agent threads, transcript and composer | `panels/chat` | no: the shipped layouts place the app's own panel, `{ "panel": "chat" }` |
| `status` | a status line: canvas, counts, selection, layout | `canvas/info`, `selection`, `layouts` | `retro` |
| `confirm`, `prompt` | dialogs a mod or agent opens with `openOverlay` | `props()` | opened when asked |
| `project` | a project's details as a card: folder, git choice, bound sites | `panels/sidebar`, `props()` | opened by the sidebar's right press |
| `star` | a star among the shape tool's shapes | `tool`, `canvas/mod_items`, `call` | always (a canvas mod) |
| `thread` | a chat thread as a canvas item, live, with a composer | `canvas/mod_items`, `chat/thread/<id>`, `call` | always (a canvas mod) |
| `feed` | image-feed canvas items, a palette entry and a Shuffle command | `canvas/mod_items`, `call` | always (a canvas mod) |
| `watercolor` | a brush the app draws, its strokes as items, a colour command | `tool`, `canvas/mod_items`, `call` | off until turned on (`starts_off`) |

The menu mod leaves the keys with the canvas: Escape closes it, but the
arrows and Return do not move through it as the app's own menu's do.

## Your own mods

A mod folder whose `mod.json` has `"cloned_from"` is yours and is never
replaced. `specular mod clone tabs my-tabs --use` copies a mod to a new
folder, marks it, and points the layout at it; edit `mods/my-tabs/main.js`
and each save reloads it. Without `--use`, set a block's
`"content": {"mod": "my-tabs"}` yourself.
If you edit a shipped mod in place anyway, the next start moves its
folder to `<name>-edited` (a number is added if taken), marks it a clone,
writes Specular's version back, and says so in a notice. That move needs
the `.shipped` file the app keeps in each shipped mod's folder, a list of
the files it wrote. Only a change to a file on that list counts as an
edit: a file you added stays in the folder beside Specular's version,
and a deleted one is written back. A folder without `.shipped` (from a
release before it, or with the file deleted) is rewritten with no copy
kept. Clone first. Point a layout
at the copy to use it. A copy that adds canvas items, tools, commands,
shapes or a section starts turned off, so it does not run beside the
shipped one: turn it on in Settings > Mods.
When a release stops shipping a mod, its folder goes on the next start,
unless you changed or added a file there; then it stays, as yours.
The app also writes into the mods folder on every start: this guide,
`specular.d.ts` and the shared library in `lib/`, so don't name a mod
`lib` or edit those files. It keeps its own copy of the shipped sidebar in
`.pristine/`, removed and written again each time the sidebar stands in
for a mod that did not load, and each mod's data in `.data/<name>`: leave
both alone. Into each mod folder it loads it writes
`gpui-kit.d.ts`, replaced whenever it is out of date (don't edit it), and
`jsconfig.json` once, only when the folder has no `jsconfig.json` or
`tsconfig.json`; after that it is yours. Beyond those, a mod you write
from scratch is never touched, as long as its folder's name is not one a
shipped mod has: the app writes its own mod into that folder on every
start.
Mods are trusted code: a mod has your files, network and processes, like a
shell script you run.

## Check before you finish

From this folder (see "Where things are"):

```sh
specular mod check <name>
specular mod stats
specular shot <name>.png   # --whole for a panel; or a path the person picks
```

`check` loads and renders the mod. It exits 1 with the exact error when
the mod does not load or render (and writes `<name>.error`), or with a
`problem:` line for each icon the app has no glyph for and for an `api`
lower than a feature the mod uses (``declares api 1.2, uses `corner` from
1.14``). The app still loads a mod with problems; fix them anyway. A
`warning:` line is a use the checker is not sure of, and does not fail it.
Run it after every change. `stats` must show no renders while nothing
changes. Then look at the picture.

## A canvas mod

A mod with items, tools or commands runs out of sight whatever the layout says.
Its `render()` returns an empty `div()` and does its work from state.

**Draw an item once per change.** Keep what you last sent, and send again only
when the item's size or props change. Moving an item changes no key, so it
never wakes the script.

```js
import { View, div } from "gpui-kit";
import { state, run } from "specular";

const drawn = new Map();

export default class MyItems extends View {
  render() {
    const items = (state("canvas/mod_items") || []).filter((item) => item.mod === "my-pen");
    for (const item of items) {
      const key = JSON.stringify([item.width, item.height, item.props]);
      if (drawn.get(item.id) === key) continue;
      drawn.set(item.id, key);
      run("item.draw", { id: item.id, draws: [
        { type: "rect", x: 0, y: 0, width: item.width, height: item.height, fill: "#ffffff", radius: 8 },
        { type: "text", x: 12, y: 12, text: item.props.title || "Untitled", size: 14 },
      ] });
    }
    return div();
  }
}
```

**Act once per number.** The `tool` and `call` keys carry a `number` that
counts up. Remember the last one you acted on, and skip the value the script
first sees when it loads, so a reload does not replay an old stroke or call.

```js
let lastCall = null;
// in render():
const call = state("call");
const number = call ? call.number : 0;
if (lastCall !== null && number > lastCall && call.command === "my-pen/clear") {
  for (const id of (call.args && call.args.ids) || []) run("item.set", { id, props: { points: [] } });
}
lastCall = number;
```

**The app draws the stroke, the mod commits it.** Give the tool a `stroke`
in `mod.json`, and draw the item with the same paths, so the stroke looks
the same before and after release. While the tool is in hand the drag is the
`tool` key, `{tool: "<mod>/<tool>", number, phase: "down"|"up", points}` in
canvas units. Ignore `down`. On `up`, place what the stroke made with
`item.add` (one undo step, which also ends the app's drawing of it), with
its points made relative to the item's top-left; send `tool.preview` with
`[]` instead when there is nothing to place. See `watercolor/main.js`.

**Props are the item's data.** `item.set {id, props}` merges keys into an
item's props as one undo step (`null` removes a key). Keep everything the item
needs to draw itself in its props. The last display list is saved in the
`.canvas` file as the item's snapshot, so a person without the mod still sees
it.

**Web items read their props through the bridge.** An `items.web` page is
opened as `file://<mod>/item.html#item=<id>`. Wait for `window.specular` (it
may arrive after your script, with a `specular-ready` event), then
`specular.subscribe("canvas/mod_items", ...)` and find your id. Still send a display list from `main.js`: it is the
snapshot and what shows where the mod is not installed.

## What a mod can't do

Check this list before you promise a feature. If something is in neither this
guide nor the types, assume a mod can't do it.

**The window.** Every panel can be a mod, but the canvas itself is the
app's: a mod can't draw into it, change selection outlines, handles,
snapping or hit-testing. The settings window, the macOS menu bar, the page
inspector and the page tools' own popups stay the app's. The shipped panel
mods cover the common paths. The app's own chat panel still does more
(markdown, tool rows and artifact cards in the transcript), so `default`
places it, not the chat mod, until the mod catches up; every other panel
in `default` is a mod.
Threads are read for the active canvas only: a thread of another canvas
reads `null` until that canvas shows, and a thread is sent the panel's
context (the canvas and the selection) whichever view sent to it.

**The canvas.** A mod can't restyle the built-in items or tools, or read the
camera, item positions, or the content of live web pages. `canvas/items`
says what is there, not where.

**Items.** A display-list item can't be entered and gets no pointer, wheel
or key input; an `items.web` item is a live page and gets all of them once
entered. A display list has rects, ellipses, paths, text and images only: no
gradients, shadows, blurs, clipping, transforms, fonts or rich text.
Resizing doesn't scale it. `item.draw` isn't an undo step, and several
`run()` calls are several undo steps. The web viewer and sync peers show
snapshots only.

**Tools and shapes.** A tool gets one press-to-release drag in canvas units:
no hover, double click, modifiers, pressure, wheel or keys. A brush is paths
only, and its width follows the gaps between points, not pen pressure. A
preview the script sends (`tool.preview`) trails the pointer by the frames
the script takes; only a `stroke` keeps up. A shape's outline is one closed silhouette: no arcs,
no inner lines drawn apart from it, and no style of its own. Its glyph in
the shape tool's list is one of the app's.

**Keys and focus.** `keys.json` can rebind every key but the reset key. The
window's own keys (Quit, Open, Save, Settings, Hide, Minimize, the palette)
stay menu keys: a `keys.json` key for one of their chords works over the
canvas but the menu still takes it elsewhere. A mod can't take the keys
except through a `Field`, or read a key pressed elsewhere.

**Running.** A mod runs only when installed in the app's mods folder; a canvas
never runs one. Install mods installs only from the canvas's space folder.

## Keep in mind

- One mod per idea. Don't edit this guide or the `.d.ts` files (the app
  rewrites them). Don't touch other mods unless the request needs it.
- Use `colors()` so the mod follows the person's theme.
- Read ids from `specular state` and command results; don't guess them.

## Agents on the canvas

Every agent that drives the app (the CLI in a Claude Code session, or a
thread in the chat panel) has one cursor, on pages and on the canvas alike.
The `agents` key lists the agents with a cursor on the canvas showing:

```json
{ "agents": [{ "id": "…", "name": "Agent 1", "color": "#3b82f6", "label": "moving" }],
  "following": null }
```

`name` is the thread's title for a chat thread, the name the caller gave
(`SPECULAR_CLIENT_NAME`) or "Agent N". `color` is the cursor's. The key holds
no positions, so it moves when an agent comes, goes or starts doing something
else, never per frame.

`run("view.follow", { agent: id })` keeps the camera on that agent's cursor,
with a frame in its colour round the canvas, until the person pans, zooms or
presses Escape, or the agent goes; `run("view.follow", {})` stops. The shipped
`tabs` mod draws the agents as badges beside Share (`"hidden": ["agents"]`
leaves them out); a mod draws them anywhere else from the same key.


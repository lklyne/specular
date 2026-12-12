# ADR 0063: Themes are bundles: a layout, its colours and its own mods

**Status:** Accepted, built.
**Date:** 2026-11-28
**Related:** [ADR 0055](./0055-chrome-as-files-then-scripted-panels.md), mods and the layout file. [ADR 0059](./0059-the-whole-window-from-mods.md), the whole window from mods.

## Context

ADR 0059 made the window a layout file, its colours a theme file, and every panel a mod. A person who built a look of their own (a System 7 one: a layout, a colour file and eight forked mods) had to keep three kinds of file in three folders in step, switch with a command, and had no way to see their looks side by side. Their eight mods were forks of the shipped ones, and each fork missed every later feature of the mod it came from.

## Decision

**A theme is one folder.** `<app home>/themes/<name>/` holds `layout.json` (the layout file, unchanged), `colors.json` when the theme has colours of its own (the theme file's format), and `mods/<mod>/` for the skin mods only it draws with. The layout's `title` is the theme's name in Settings. Settings has an Appearance page listing every theme as a tile, drawn as a schematic of its layout's regions in its own colours, with the light, dark or system choice under them. A click is `layout.switch`.

**The layout stays the set.** There is no separate group of mods to turn on with a theme. What a theme draws with is what its layout places, so the layout already is the list. The commands and state keys keep the word layout (`layout.switch`, `layouts`, `layout`, `look`); theme is the word for the folder and the Settings page.

**Skin mods and feature mods.** A skin mod draws a region and runs only while a layout places it (`tabs`, `sidebar`, `dock`). A feature mod adds tools, canvas items, commands, shapes or a sidebar section (`ModManifest::runs_unplaced`). It runs in every theme and is turned on and off in Settings > Mods. A theme's own mods are skin mods only: one that declares tools, items, commands, shapes or a section is refused with a `.error` saying to move that part to a mod in the mods folder. Letting it run while its theme is in force was the alternative, and was not taken: a tool that comes and goes with the window's look would surprise.

**A theme's own mod is found first.** A layout inside `themes/retro/` that says `{"mod": "tabs"}` draws `themes/retro/mods/tabs` when it is there, and the shared `mods/tabs` when not. Inside the app the theme's mod goes by the qualified name `retro/tabs` (`Layout::in_theme`), which no folder name in `mods/` can take, so its props key, reads, stats and `.error` (beside its folder) never meet a shared mod's. `ModSet` finds `<theme>/<mod>` in the theme's folder (`mod_dir`), the source watcher looks there too, and the catalog scans only `mods/`, so a theme's own mods are never in Settings > Mods and never run unplaced. `specular mod clone retro/tabs` copies one out into `mods/`.

**The old places are still read.** `layouts/<name>.json` is a theme with nothing beside it, and `themes/<name>.json` a colour set any layout can name. A folder wins over a file of its name, and a folder's colours over a colour file of its name. A layout in a folder with colours that names no `theme` takes the folder's. Toggles stay in `layouts/.state/<name>.json`, one per name in either form.

**Shipped themes.** `default`, `classic` (titled Full bleed, the shared mods arranged edge to edge), `studio` and `retro` (System 7) live in `specular-interact/themes/<name>/` and are written on every start, as the shipped layouts were: their `layout.json` and `colors.json` are simply rewritten, and their own mods are written as the shipped mods are, with the `.shipped` marker, so one edited in place moves aside to `<name>-edited`. The layouts and colour file the app wrote to `layouts/` and `themes/` before are removed on start while they hold a text the app wrote (by SHA-256); an edited copy stays as the person's own, and changes nothing while a shipped folder has its name. To change a shipped theme, copy its folder to a new name.

**Style through the look; fork only for structure.** A forked skin is a copy that stops getting fixes. A theme changes what the look can carry (colours, `radius`, `spacing`, `border_width`, fonts, the layout's `background`, padding and borders on blocks, a mod's `props`), and the shipped mods honour it: every panel mod rounds with `corner(n)` (API 1.14), which scales by the look's radius, so `radius: 0` squares them all. A theme keeps a mod of its own only where the structure differs: System 7's pinstriped title bar is a region no shared mod draws. A small general knob that removes a whole fork is worth adding to the look or a shared mod; a switch that only one theme sets is not.

## Consequences

- One folder is the unit a person copies, shares or deletes, and Settings shows them all.
- Feature mods work the same in every theme.
- Shrinking System 7 to one fork lost touches the look cannot carry (bevelled toolbar buttons, folder-shaped tabs, the palette's inverted pick). Each one is a candidate for a general knob if it is missed.
- A theme's own mods load from a second folder, so the source watcher looks under `themes/` as well as `mods/`.
- Departure Mono, System 7's font, is not bundled: without it installed the theme falls back to the system font.

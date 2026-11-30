---
name: release
description: Cut a new Specular release. Bumps the version, updates CHANGELOG.md, tags, and pushes — CI builds and publishes. Use when the user says "cut a release", "ship a release", "release v0.2.6", "bump the version", or wants to update the changelog and tag.
allowed-tools: Bash(git *), Bash(cargo *), Bash(gh *), Edit, Write, Read, AskUserQuestion
---

# Release Skill

Cuts a new release of Specular. Updates the changelog and bumps the version in `native/Cargo.toml` on `nightly`, promotes `nightly` into `main` with a `Release vX.Y.Z` PR, then tags `main` and pushes the tag. See ADR 0057 for the branch flow. The `release.yml` GitHub Action builds, signs, notarizes and publishes the DMG, the updater zip and the Sparkle feed.

## Guiding principles

- **The changelog is user-facing.** Commits are developer-facing. Translate, group, and trim — don't dump commit messages.
- **Ask before writing.** Version bump and changelog wording are the two decisions that matter. Never guess silently.
- **Two commits per release, on `nightly`.** The changelog, then the version bump. The tag goes on the promotion's merge commit on `main`, never on `nightly`.
- **No prereleases.** The app's updater follows the newest GitHub release, so a prerelease suffix (`-alpha.N`, `-beta.N`) would reach everyone. Patch/minor/major only.

## Workflow

### Step 1: Preflight

Stop and report to the user if any of these fail:

- Working tree is clean (`git status --porcelain` empty)
- On `nightly`, up to date with `origin/nightly` (`git fetch` then compare)
- `origin/main` is an ancestor of `origin/nightly` (`git merge-base --is-ancestor origin/main origin/nightly`). If not, a hotfix on `main` was never merged back: merge `origin/main` into `nightly` first.
- A hotfix release is the exception: it runs from a branch off `main` and its PR targets `main`. Only do that when the user says it is a hotfix.

If any check fails, explain what's off and stop — don't try to fix it silently.

### Step 2: Gather context

Collect in parallel:

- Current version: `sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' native/Cargo.toml`
- Last tag: `git describe --tags --abbrev=0 origin/main` (tags sit on `main`'s merge commits, which `nightly` does not contain)
- Commits since last tag: `git log <last-tag>..HEAD --oneline`
- Full commit bodies for those commits: `git log <last-tag>..HEAD --format="%h%n%s%n%b%n---"`
- Existing `## [Unreleased]` section from `CHANGELOG.md`

If there are zero commits since the last tag, stop — nothing to release.

### Step 2b: Bring the docs and skills up to date

Docs follow releases, not every change. Before the changelog, check what
the commits since the last tag changed for people and agents who build on
the app, and bring the docs in step:

- **The mod manual and types**: `native/crates/specular-mods/mods/README.md`
  (what `specular --skill` prints) and `specular.d.ts`. `cargo test -p
  specular-mods --test shipped` fails when a command, key or component is
  missing from either.
- **The skills**: `resources/skills/*/SKILL.md` and their copies in
  `.claude/skills/` match (see CLAUDE.md, "Skill files").
- **The website**: the docs in `lklyne/specular-web` (`src/pages/docs/`,
  the mod pages under `mods/`). A new layout or theme key, command, CLI
  verb, host component, settings page or behaviour a mod author or agent
  meets belongs there, with what was learned using it.

List what is out of date and ask the user before writing. Update the
manual and skills in this repo in their own commit before the changelog;
put website changes up as a PR on `lklyne/specular-web` and give its link
in the report. If nothing user-facing changed, say so and go on.

### Step 2c: Check the pinned browsers

The app ships two browsers at pinned versions, and it loads live sites, so
each release should carry current ones:

- **CEF**, the Chromium that draws pages: `cef` under
  `[workspace.dependencies]` in `native/Cargo.toml`. Compare it with
  `cargo search cef --limit 1`.
- **agent-browser**, which the CLI's browse verbs run: `VERSION` in
  `native/scripts/fetch-agent-browser.sh`. Compare it with
  `gh release view --repo vercel-labs/agent-browser --json tagName`.

If both are current, say so and go on. If either is behind, tell the user
how far and ask whether to bump before this release. A bump is its own PR,
merged before the release starts, never part of the release commits:

- CEF: set the version, `cargo update -p cef --precise <version>`, fix what
  the new bindings changed in `specular-cef`, then bundle and run
  `fixtures/scenarios/run.sh --cef` and the bench in a release build. The
  user looks at real pages before it merges.
- agent-browser: set the version and the three checksums in the fetch
  script, add any new value-taking flags to `VALUE_FLAGS`
  (`specular-cli/src/args.rs`), and run `fixtures/scenarios/cef/cli-pages.sh`.

### Step 3: Infer version bump, ask user to confirm

Infer the bump from commits — don't present it as an open question. Read the actual changes, not just prefixes:

- Breaking change to data model, file format, CLI, or HTTP API → **major**
- New feature, new entity type, new surface, or meaningful capability → **minor**
- Fixes, polish, internal changes, docs → **patch**

Prefixes (`feat:`, `fix:`, `BREAKING CHANGE:`, `!`) are hints, not rules — weight them against what the diffs actually do.

Use **AskUserQuestion** framed as confirmation of your inference, not as a menu. State the bump you inferred, the one-line reason, and offer options: `confirm <inferred>`, `<other bump>`, `<other bump>`. The inferred option is the default.

### Step 4: Draft the changelog entry

Every release gets a **title** — a short headline that captures what's in this release. Follow Conductor's pattern: descriptive, title-cased, comma-separated when multiple themes.

- Feature release: name the features. `Big Terminal Mode`, `File Previews, Codex Personalities`
- Fix-heavy release: say so. `Bug Fixes`, `Stability Fixes and Polish`
- Milestone/holiday: let personality in. `Conductor Wrapped`, `Happy Valentine's Day`
- Mixed: list the top 1–3 themes. `Bug Fixes, Instant Archiving, @terminal`

Then build the body — combine:

1. Everything already under `## [Unreleased]` in `CHANGELOG.md`
2. User-facing summaries of commits since the last tag (deduped against the Unreleased items — many will already be covered)

The target voice is **Conductor's changelog** (`conductor.build/changelog`): punchy, conversational, user-facing, light on ceremony. Not strict Keep a Changelog — warmer than that.

Style rules:

- **Voice**: write to the user like you're telling a friend what changed. Active, concrete, a little personality. Follow the user's UI copy voice memory — lowercase gerunds, no corporate stiffness.
- **Grouping**: use informal headings that fit the release. Common ones: `Improvements`, `Fixes`, `Misc`. Use `New` for headline features. Don't force strict `Added/Changed/Fixed` if the release doesn't fit that shape. Omit empty sections.
- **Length**: most bullets are one short sentence. Headline features can get a 1–2 sentence lede before a bullet list.
- **Merge related commits**: multiple commits around one thing become one bullet.
- **Describe the outcome**, not the diff. "Agent cursors fade out gracefully when retired" beats "refactor retirement animation timing."
- **Drop internal-only noise**: `chore`, dep bumps without user impact, pure refactors, test-only changes, internal docs. If the user wouldn't notice it, it doesn't belong.
- **Personality is welcome** when a release genuinely calls for it (holidays, milestones). Don't force it — a terse release should stay terse.

### Step 5: Confirm the draft

Show the user the full drafted section — title + body, formatted as it will appear in `CHANGELOG.md`. Use **AskUserQuestion** with options:

- `approve` — write it as shown
- `edit title` — user wants to change the title; iterate
- `edit body` — user wants to change entries; iterate
- `cancel` — stop, make no changes

Iterate until the user approves. Respect their wording exactly — don't "improve" it.

### Step 6: Write changelog

Compute the new version: apply the chosen bump to the current version (e.g., `0.2.5` + patch → `0.2.6`).

Edit `CHANGELOG.md`:

- Replace the `## [Unreleased]` heading (and its contents) with:
  ```
  ## [Unreleased]

  ## [X.Y.Z] - YYYY-MM-DD — <Title>

  <approved content>
  ```
- Use today's date from the environment (`currentDate`).
- Leave the rest of the file untouched.

### Step 7: Commit changelog and bump on `nightly`

1. Commit the changelog on its own:
   ```
   git add CHANGELOG.md
   git commit -m "docs: changelog for X.Y.Z"
   ```
2. Set `version = "X.Y.Z"` under `[workspace.package]` in `native/Cargo.toml`.
   Then `cd native && cargo check --workspace` so `Cargo.lock` picks up the new
   version of every workspace crate.
3. Commit and push to `nightly`:
   ```
   git add native/Cargo.toml native/Cargo.lock
   git commit -m "chore: release X.Y.Z"
   git push origin nightly
   ```

### Step 8: Promote `nightly` into `main`

1. Open the promotion PR:
   ```
   gh pr create --base main --head nightly --title "Release vX.Y.Z" --body "<the approved changelog section>"
   ```
2. Wait for Native CI to pass on it. Merging it is the user's call: ask, and
   only merge yourself if they say so, with a **merge commit**
   (`gh pr merge <n> --merge`). Never squash or rebase, or `main` stops being an
   ancestor of `nightly`.
3. Tag the merge commit and push only the tag:
   ```
   git fetch origin main
   git tag -a vX.Y.Z -m "vX.Y.Z" origin/main
   git push origin vX.Y.Z
   ```

`release.yml` refuses a tag that does not match the version in
`native/Cargo.toml`, and a tag that is not on `main`.

### Step 9: Report

Tell the user:

- New version and tag (e.g., `v0.2.6`)
- Tag has been pushed; the `release.yml` workflow will build and publish
- Link to the Actions tab: `https://github.com/lklyne/specular/actions`
- The workflow publishes the release itself (not a draft); installed apps see the update through the Sparkle feed once it is up

## Notes

- A tag push publishes for real. To rehearse a release, run the Release workflow by hand from the Actions tab (`workflow_dispatch`): it builds, signs and notarizes the branch and keeps the files as a run artifact.
- The release notes are copied from this version's section of `CHANGELOG.md`, so the heading must be `## [X.Y.Z] - YYYY-MM-DD — <Title>`.
- If the user invokes this skill mid-session with uncommitted work, offer to stash it before preflight fails, but don't auto-stash.

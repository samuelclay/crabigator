# AGENTS.md

Repo instructions for coding agents (Antigravity, Claude Code, Codex CLI). `CLAUDE.md` symlinks here.

Crabigator is a Rust PTY wrapper around assistant CLIs (`src/`), paired with a Cloudflare Worker (`workers/crabigator-api/`) and mobile apps (`clients/ios/`, `clients/android/`).

## Always Commit, Push, and Deploy

After every verified change in this repository, commit, push, and deploy without waiting to be asked unless the user asks to leave changes uncommitted:

- Stage only your own edits; leave unrelated in-progress work from other sessions untouched.
- Split logically: one coherent, independently buildable and revertible commit per feature, fix, or layer (Rust CLI, Worker, iOS, Android).
- Push to `origin/main` right after committing. If remote moved ahead, pull with rebase and retry.
- Deploy the Worker whenever `workers/` (or Worker-bundled assets) changes, using the `/deploy` command's `WRANGLER_CONFIG` and `WRANGLER_PROFILE` settings, and verify with `GET https://drinkcrabigator.com/` (`HTTP 200`; `HEAD` returns `404`).
- If a build or check fails in files you did not touch, report it instead of editing another session's work.

## Plain Language: ISO 24495-1

Follow ISO 24495-1 in all human-facing prose — summaries, PR descriptions, commit messages, and release notes:

- **Relevant**: include what the reader needs and skip the debugging play-by-play.
- **Findable**: lead with the outcome or change, then supporting detail.
- **Understandable**: familiar words, active voice, short sentences, one idea per sentence, no unexplained jargon.
- **Usable**: give concrete commands or links so the reader can verify or act.
- **Commit messages**: imperative, plain-word subject describing the visible or behavioral change; optional body explaining why in complete sentences.

## Ask Questions Liberally

Ask the user frequently using the question tool when requirements, UI/UX details, edge cases, or trade-offs are unclear. Prefer small rounds of questions over guessing or one giant batch.

## Checkout and Worktrees

Prefer working in `~/projects/crabigator` so the user can test changes immediately; reconcile or preserve concurrent edits. When isolation is needed, put git worktrees under `.worktrees/` (gitignored), never sibling directories.

## Build and Verification

- **Leave a fresh build behind.** Whenever you change code anywhere in this repository, run `make compile` after your last edit and before summarizing the turn. It builds the debug binary used by `make run` and the provider targets without launching Crabigator. After changing the PR board, also run `make release` because `make prs` uses the release binary.
- **Browser auto-login**: authenticate headless browsers via `crabigator pair` → `https://drinkcrabigator.com/dashboard?setup=CODE` (single-session view: `?session=SESSION_ID`).
- **tmux E2E default**: when asked to "run end-to-end test with tmux", default to Codex (`make e2e-codex-tmux` or `crabigator codex` in tmux) and validate via local files in `/tmp/crabigator-*/` without opening a browser.
- **Cloudflare config**: the official `drinkcrabigator.com` deployment is `workers/crabigator-api/wrangler.production.jsonc` under a non-default wrangler profile (see `.claude/commands/deploy.md`; do not write that profile name in tracked repo files, enforced by `make portability-check`). Keep self-hosted config in the ignored `workers/crabigator-api/wrangler.jsonc`.

## Non-Obvious Invariants and Conventions

- **Terminal model**: run on the primary screen buffer (strip child alternate screens) with mouse capture disabled so native scrollback and text selection keep working.
- **Startup path**: nothing on the startup path may block on the network; cloud registration, pairing, and update checks run in background tasks.
- **Bare session IDs**: when the user gives an unlabeled 8-character ID (e.g. `ab9b47bb`), it is almost always the streaming ID prefix (`Streaming ab9b47bb`). Resolve `/tmp/crabigator-<id>*/inspect.json` to get `session_id`, `cloud_session_id`, and `transcript_path` (all three IDs symlink to the canonical `/tmp/crabigator-<id>/` folder alongside `screen.txt` and `scrollback.log`). Fall back to `grep -l "$ID" /tmp/crabigator-*/inspect.json`.
- **ANSI escapes**: add new Rust escape sequences in `src/terminal/escape.rs` rather than inline.
- **Flow scenes**: `src/flow/` is a cell-exact port of `robdmac/flow` (`frames_match_flow`). Log upstream ports in `src/flow/FORK.md` (see `.agents/skills/flow-upstream/SKILL.md`), and rebuild shared iOS/Android/WASM artifacts with `crates/flow-render/build.sh` using rustup's cargo.
- **Tailnet OTA iOS `.ipa` install**: when asked to install the iOS app over Tailscale/tailnet (e.g. when a physical device is unreachable via USB/CoreDevice), discover the Mac's `.ts.net` hostname with `/Applications/Tailscale.app/Contents/MacOS/Tailscale serve status` (or `status --json`), archive `clients/ios/Crabigator.xcodeproj` for `generic/platform=iOS` (`ENABLE_DEBUG_DYLIB=NO` if using a `Debug` config), verify `embedded.mobileprovision` in both the app and `PlugIns/*.appex` includes the device UDID, and export a `development` `.ipa` + `manifest.plist` (with `appURL`, 57×57 `displayImageURL`, and 512×512 `fullSizeImageURL`) into a gitignored `clients/ios/build/ota/` directory. Because macOS App Store Tailscale cannot serve directories directly, run a local threaded Python HTTP server on an unused `127.0.0.1:<port>` with explicit MIME types (`.plist` → `application/xml`, `.ipa` → `application/octet-stream`, `.png` → `image/png`, `Cache-Control: no-store`), serve an `index.html` linking to `itms-services://?action=download-manifest&url=https://<host>.<tailnet>.ts.net/crabigator/manifest.plist` with absolute `/crabigator/...` asset URLs, mount with `Tailscale serve --bg --set-path /crabigator http://127.0.0.1:<port>` (preserving existing routes), verify `HTTP/2 200` on every URL via `curl -sSI`, and open the HTTPS URL in Safari on iOS to install.

## Releasing

Use `/release` (`.claude/commands/release.md`). **If the release fails**: delete the tag locally and remotely (`git tag -d vX.Y.Z && git push origin --delete vX.Y.Z`), fix the issue, commit, push, and re-tag — never overwrite a published tag, and publish or delete any failed draft release.

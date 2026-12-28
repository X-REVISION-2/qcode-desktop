# qcode Desktop (native)

qcode Desktop is a native coding-agent interface built on [OpenCode Rune](https://github.com/anomalyco/opencode-rune) and the [Rune](https://github.com/anomalyco/rune) UI framework. It connects to an OpenCode-compatible server and keeps the upstream MIT license and third-party notices.

This branch is an early native port. It retains Rune's interactive wordmark, native terminal, browser and session interface. Its automatic updater is disabled until a qcode release feed is available. Some provider, server and translated text still uses upstream names.

## Screenshots

The new-session screen, home screen, and coding sessions, shown with sample data:

![qcode Desktop new session with the qcode logo and message composer](docs/assets/qcode-new-session.png)

![qcode Desktop home screen with projects and recent sessions](docs/assets/qcode-home.png)

![qcode Desktop coding session showing a response, code, and the message composer](docs/assets/qcode-session.png)

![qcode Desktop coding session with sidebar navigation](docs/assets/qcode-sidebar.png)

## Claude long-lived tokens

Use a matching qcode server with Claude Code installed. Run `claude setup-token` in a terminal. In Desktop, open **Connect → Anthropic → Claude Agent → Claude long-lived token**, paste the token, and choose **Continue**. If you already have a Claude Agent account, choose **Add account** first. Select a Claude Agent model to use the connection.

The connected server stores the token. You can also set `CLAUDE_CODE_OAUTH_TOKEN` in the server environment before launch. Saved connections take priority.

## Run from source

Install the Rust toolchain specified by `rust-toolchain.toml` and the platform dependencies described in [the upstream README](docs/UPSTREAM-README.md), then run:

```sh
cargo run -p opencode-desktop -- --live
```

The app requires an OpenCode-compatible server. See the [upstream architecture](ARCHITECTURE.md) and [development guide](docs/fast-builds.md) for build details. Download the Apple Silicon disk image from [qcode Desktop releases](https://github.com/X-REVISION-2/qcode-desktop/releases). It includes the matching qcode CLI.

## Editor on Apple Silicon

Choose **Editor** on the right of the title bar or press **⌥⌘A**. qcode Editor opens the current session or draft’s local project inside the same macOS window. Without a local folder it resumes the last editor workspace or opens an empty editor. Remote project paths stay on the server.

Use **File → Open…** (**⌘O**) for files or folders, **File → Open Folder…** for a directory, or **File → Open Recent** to revisit a workspace. Select **qcode** or press **⌥⌘A** to return. Switching back to Editor from the same project keeps the folder you chose, including unsaved edits. Switching from a different local project opens that project. The views crossfade as you switch, keeping terminals, drafts and running sessions open. Reduce Motion makes the switch immediate.

Desktop supplies the editor palette on each switch, including syntax colors. Select a theme other than Light Modern or Dark Modern in the editor to keep a separate palette. qcode Editor keeps its own settings, extensions and workspace trust decisions.

Run `apps/editor/build.sh` before starting Desktop from source, then restart Desktop after each editor rebuild. See [the editor build guide](apps/editor/README.md) for dependencies, branding and packaging. The standalone qcode-ide checkout is deprecated. Other platforms and builds without the editor omit the switcher.

## Agent behavior

Open **Settings → Models → Agent behavior** to choose how qcode works. Claude emphasizes tradeoffs, Codex focuses on implementation and verification, and Gemini traces dependencies. Select **qcode (default)** to return to the usual behavior.

The setting applies to subsequent requests across projects on the selected qcode server. It leaves your model, provider, permissions and composer mode unchanged. The server must support agent behavior.

## Composer modes

Open **Standard** beside Send to choose a mode for the current draft or session. In a narrow window, use the sparkle icon. The selection follows a draft into its session and lasts while the window is open.

- **Standard** uses the usual composer.
- **Ultra** keeps your model, selects its strongest recognized reasoning level and asks it to check its work before replying. You can still choose an effort manually. Models without effort controls get the same self-check request. Higher effort can take longer and cost more. The composer glows purple with a faint field of drifting stars.
- **Infinity** keeps the glow, brightens the stars, extends them across the conversation and breaks the qcode logo into particles that orbit in a figure eight. Switching to Standard or Ultra gathers the particles back into the logo. Reduce Motion keeps the effects still.

Ultra adds the self-check instruction to each ordinary prompt sent to the server. The conversation shows your original wording. Switching out of Ultra restores your previous reasoning setting unless you picked another one.

Infinity uses the server’s `/goal` command. When the session is idle, send a goal of up to 4,000 characters. The server reviews progress after each turn and can keep working for up to 50 rounds before pausing. These turns use your selected model and can incur additional usage charges. Messages you send while the goal is active are follow-ups.

Click the goal status above the composer to pause, resume or clear the goal. Switching from Infinity to Ultra or Standard pauses an active goal. To replace a paused goal, send a new one in Infinity when the session is idle.

## Import conversations

On Home, open the project’s three-dot menu and choose **Import session**. qcode lists local Claude Code and Codex sessions for that project. Pick one, or choose a file to import a qcode JSON export, a Claude Code or Codex JSONL conversation, a Claude conversation JSON file, or a Markdown file. Use headings such as `## User` and `## Assistant` for Markdown transcripts; a Markdown file without role headings becomes one user message.

The import preserves conversation text and order. External tool calls, attachments, and provider-specific metadata are not migrated. The selected server stores the imported text in the project, where it becomes context if you continue the session.

On macOS, `apps/desktop/scripts/dev.sh --release` builds, installs, and launches `~/Applications/qcode Desktop.app`.

### QCode workspace tools in 1.4

Open these commands from the QCode command palette in either client. Use the palette while a draft is open to inspect the draft without changing it.

| Command | Purpose |
| --- | --- |
| `/draft-check` | Check the draft and supported text attachments for likely credentials. Both clients warn before sending recognized credentials. |
| `/context` | Inspect discovered instructions, selected skills, file references and an approximate token count. |
| `/worktrees` | Review worktree branches, dirty paths and tracked upstream divergence. |
| `/activity` | Browse active and recently completed sessions across projects on the connected server. |
| `/scrub-export` | Preview, copy or save a Markdown transcript with recognized credentials masked and optional path masking or tool output. |
| `/pins` | Pin favorite QCode workspace commands and launch them from the pinned list. |
| `/permission-history` | Review recorded interactive tool approval requests and decisions. |
| `/compare` | Compare the open session with another session in the project. |
| `/dev-tasks` | Save user-initiated project development commands, start or stop them, and inspect live output. |

Choose **Glacier** in the theme picker for a navy dark appearance with ice-blue accents and violet syntax. The draft and transcript checks are pattern-based. Review any skipped attachments, and inspect a scrubbed transcript before sharing. Dev task output and running processes belong to the connected server, while saved task definitions persist across restarts.

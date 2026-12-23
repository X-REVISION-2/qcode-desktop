# qcode Desktop (native)

qcode Desktop is a native coding-agent interface built on [OpenCode Rune](https://github.com/anomalyco/opencode-rune) and the [Rune](https://github.com/anomalyco/rune) UI framework. It connects to an OpenCode-compatible server and keeps the upstream MIT license and third-party notices.

This branch is an early native port. It retains Rune's interactive wordmark, native terminal, browser and session interface. Its automatic updater is disabled until a qcode release feed is available. Some provider, server and translated text still uses upstream names.

## Screenshots

The new-session screen, home screen, and coding sessions, shown with sample data:

![qcode Desktop new session with the qcode logo and message composer](docs/assets/qcode-new-session.png)

![qcode Desktop home screen with projects and recent sessions](docs/assets/qcode-home.png)

![qcode Desktop coding session showing a response, code, and the message composer](docs/assets/qcode-session.png)

![qcode Desktop coding session with sidebar navigation](docs/assets/qcode-sidebar.png)

## Run from source

Install the Rust toolchain specified by `rust-toolchain.toml` and the platform dependencies described in [the upstream README](docs/UPSTREAM-README.md), then run:

```sh
cargo run -p opencode-desktop -- --live
```

The app requires an OpenCode-compatible server. See the [upstream architecture](ARCHITECTURE.md) and [development guide](docs/fast-builds.md) for build details. This branch does not publish installers yet; upstream download links are for upstream builds.

## Chat and Agents

Use **Chat** or **Agents** in the title bar (or the sidebar in side-tab layouts). Desktop remembers your last mode. Switching keeps both drafts in the window. Any agent work already running continues in the background.

**Chat** sends text directly to the selected model through the qcode server’s stateless generation API. Pick a configured model or leave **Server default** selected. Press Enter to send or Shift+Enter for a new line. Chat has no agent, project instructions, tools, or file attachments. Slash commands and @mentions are plain text. Replies appear when generation finishes.

**New chat** starts a separate conversation. Use **Search chats** to find messages, or reopen and delete conversations from **Chats**. History is stored on this device separately for each server. Each follow-up sends the prior turns in that chat to the selected model, including when you change models. Cloud history sync is off and no sync service is connected.

**Agents** returns to the existing projects, tabs, and coding sessions. The composer modes and agent behavior settings below apply there.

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

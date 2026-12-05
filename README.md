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

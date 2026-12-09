# mcp-install

[![crates.io](https://img.shields.io/crates/v/mcp-install.svg)](https://crates.io/crates/mcp-install)
[![docs.rs](https://img.shields.io/docsrs/mcp-install.svg)](https://docs.rs/mcp-install)

A small Rust library that installs one MCP server into the agent harnesses
on a machine by calling their command-line tools. Published on
[crates.io](https://crates.io/crates/mcp-install) (team
[github:clevercloud:oss](https://crates.io/teams/github:clevercloud:oss)).

It does not edit `settings.json`, `config.toml`, or `mcp.json` itself. Those
files belong to the harness, and their layout moves. The library builds the
`mcp add` / `mcp remove` arguments each CLI already documents, then runs that
program.

```rust
use mcp_install::{Harness, Installer, Scope, Server};

fn install_etiage() -> mcp_install::Result<()> {
    let installer = Installer::new().scope(Scope::User);
    let server = Server::http("etiage", "http://127.0.0.1:47113/mcp")?;
    for harness in [
        Harness::ClaudeCode,
        Harness::Codex,
        Harness::Pi,
        Harness::Grok,
        Harness::OpenCode,
        Harness::Vibe,
        Harness::Gemini,
        Harness::Cline,
        Harness::Amp,
        Harness::AmazonQ,
    ] {
        match installer.install(harness, &server) {
            Ok(outcome) => println!("{harness}: {outcome}"),
            Err(error) => eprintln!("{harness}: {error}"),
        }
    }
    Ok(())
}
```

`Scope::User` is the default. It is not Claude Code's own default (`local`):
a library called from a build or a daemon should not write into whichever
project directory happens to be current.

## Harnesses

Checked on 2026-12-08 against Claude Code 2.1.339, codex-cli 0.174.0,
pi 1.8.0, grok 1.0.104, opencode 2.4.5, mistral-vibe 3.2.1, gemini-cli
(main), cline (main), amp 0.0.1796731248-ga3960d, and
amazon-q-developer-cli v1.19.7.

| Harness | Add | Remove | Scopes |
| --- | --- | --- | --- |
| Claude Code | `claude mcp add` | `claude mcp remove --scope …` | user, project, local |
| Codex | `codex mcp add` | `codex mcp remove` | user only |
| pi | `pi mcp add` | `pi mcp remove` | user, project (`-l`) |
| Grok | `grok mcp add` | `grok mcp remove --scope …` | user, project |
| OpenCode | `opencode mcp add` | none | user (`--global`), project |
| Mistral Vibe | `vibe mcp add` | `vibe mcp remove` | user only |
| Gemini CLI | `gemini mcp add` | `gemini mcp remove --scope …` | user, project (`--scope`) |
| Cline | `cline mcp add … --yes` | `cline mcp remove` | user only |
| Amp | `amp mcp add` | `amp mcp remove` | user, project (`--workspace`) |
| Amazon Q | `q mcp add` (stdio only) | `q mcp remove --name …` | user (`global`), project (`workspace`) |

Header syntax differs per CLI: `Name: value` for Claude Code, Grok, Gemini
(`-H`) and Cline; `NAME=VALUE` for pi, Vibe and Amp. Amazon Q's `q mcp add`
has no URL or header flags, so an HTTP server is refused for it. Cline's
`cline mcp add` has no env flag, so a stdio server with environment variables
is refused for it; its add also needs `--yes` to stay non-interactive.

Vibe has no `--` sentinel: a stdio server's arguments go through repeated
`--arg`, so a flag meant for the server is not read by vibe. An HTTP server
without headers would start an OAuth browser login, so the add passes
`--no-login` and the server is saved unauthenticated; run `/mcp login <name>`
in a vibe session to sign in.

A scope the harness does not implement is an error. The call does not pick
another scope in its place.

Codex has no header flag. An HTTP server that carries headers is refused for
Codex rather than installed without them. Stdio environment variables are
passed through on every harness that has an env flag — all of them except
Cline, where they are refused.

## A second install

| Harness | What happens |
| --- | --- |
| Claude Code | The CLI answers that the server already exists. The entry is left as it is. |
| Codex | `codex mcp get` runs first. When the name is present the library does not call `add`, and it discards `get`'s stdout, which can contain stored environment values. |
| pi | The CLI replaces the server and says so. |
| Grok and OpenCode | The CLI updates the same entry and still reports an add. |
| Vibe | Exit 0 with "already configured" on stdout; reported as `already installed`. |
| Gemini | The CLI overwrites the entry and exits 0 with "updated"; reported as `replaced`. |
| Amp | Exit 1 with "already exists" on stderr; reported as `already installed`. |

`remove` of a name that is not there returns success with `not installed`.
OpenCode's remove returns an error that names the missing command. Vibe's
remove prints "not configured" and exits 0, Amazon Q's prints "No MCP server
named …" and exits 0, and Amp's exits 1 with "does not exist".

## How this differs from `agent-config`

[`agent-config`](https://crates.io/crates/agent-config) (MIT, actively
developed) is the closest existing crate: it also installs MCP servers into
many agent harnesses, but it **writes the config files itself** (atomic
writes, first-touch `.bak` backups, tagged reversible ledgers) instead of
calling the harness CLI.

| | mcp-install (this crate) | agent-config |
| --- | --- | --- |
| Mechanism | Runs the harness's own `mcp add` / `mcp remove` | Edits `settings.json` / `config.toml` / `mcp.json` directly |
| Config format changes | The harness CLI absorbs them | The crate must track each harness's layout |
| Harness validation | The CLI validates the entry on add | None until the harness reads the file |
| Works without a harness CLI | No | Yes |
| Write guarantees | Whatever the harness CLI does | Atomic writes, backups, idempotent, reversible |
| Scope of install | One MCP server | MCP servers, hooks, skills, instruction files |

**Conclusion:** use this crate when the harness owns a documented CLI and
you want its validation and future format handling for free; use
`agent-config` when you need file-level guarantees (atomic, reversible
writes) or the harness has no CLI. They are complementary, not duplicates.

## Command-line binary

`cargo install --path .` (or from crates.io once published) also builds a
`mcp-install` binary that installs one HTTP server into **every harness
found on `PATH`**, using the detection above:

```sh
mcp-install list                                          # harnesses detected
mcp-install add etiage https://example.com/mcp --header Authorization=Bearer...
mcp-install remove etiage
```

Each harness reports its own outcome; the exit code is 1 if any harness
refused (e.g. Codex with headers) or failed.

## Embedding

`Installer::with_runner` takes anything that implements `Runner`. That is
how a host previews, logs, or stubs the process. `Installer::program`
replaces the executable for one harness when it is not on `PATH`.

[`Installer::install_command`] returns the `mcp add` invocation without
running it.

[`Installer::available`] tells whether a harness executable is on `PATH`
(or at the path set with [`Installer::program`]) without starting a process,
and [`Installer::available_harnesses`] lists the harnesses present on the
machine. `install` on a missing harness fails with `Error::ProgramNotFound`.

The child inherits the environment and has its standard input closed. A
relative project path is resolved from [`Installer::current_dir`], or from
the process working directory when that is unset.

Header values and environment values are redacted in `Debug` output. They
are still visible in the process list, because that is how the CLIs take
them.

## Development

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
```

Continuous integration on GitHub Actions runs those three commands. The
tests never call a real harness. They check the argument lists against the
flags observed above, and they spawn a stand-in program to prove the process
runner.

Publishing is automated: `.github/workflows/publish.yml` runs
`cargo publish --locked` whenever a GitHub release is published, using the
`CRATES_IO_TOKEN` Actions secret. Tag and release as usual
(`git tag -a vX.Y.Z … && git push origin vX.Y.Z`, then create the release on
GitHub) and crates.io follows.

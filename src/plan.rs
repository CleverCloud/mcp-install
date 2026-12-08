//! The arguments each harness CLI accepts.
//!
//! The shapes were read from `--help`, then the ones that can target a
//! project directory were run against a throwaway directory on 2026-12-08.
//! Codex is the exception: `codex mcp add` writes `~/.codex/config.toml` and
//! has no project scope, so its `add` line comes from `codex mcp add --help`
//! of codex-cli 0.174.0 and was not executed. `codex mcp get` of a missing
//! name was executed.

use crate::model::{Harness, Scope, Server, Transport};
use crate::run::Invocation;
use crate::{Error, Result};

pub(crate) fn install_command(
    harness: Harness,
    scope: Scope,
    program: &str,
    current_dir: Option<&std::path::Path>,
    server: &Server,
) -> Result<Invocation> {
    require_scope(harness, scope)?;
    if matches!(harness, Harness::Codex) && has_headers(server) {
        return Err(Error::unsupported(
            harness,
            "HTTP headers (codex mcp add has no header flag)",
        ));
    }
    if matches!(harness, Harness::AmazonQ) && matches!(server.transport(), Transport::Http { .. }) {
        return Err(Error::unsupported(
            harness,
            "HTTP servers (q mcp add is stdio-only; remote servers need the config file)",
        ));
    }
    if matches!(harness, Harness::Cline) && has_stdio_env(server) {
        return Err(Error::unsupported(
            harness,
            "stdio environment variables (cline mcp add has no env flag)",
        ));
    }
    let mut args = vec!["mcp".to_owned(), "add".to_owned()];
    match harness {
        Harness::ClaudeCode => claude_add(&mut args, scope, server),
        Harness::Codex => codex_add(&mut args, server),
        Harness::Pi => pi_add(&mut args, scope, server),
        Harness::Grok => grok_add(&mut args, scope, server),
        Harness::OpenCode => opencode_add(&mut args, scope, server),
        Harness::Vibe => vibe_add(&mut args, server),
        Harness::Gemini => gemini_add(&mut args, scope, server),
        Harness::Cline => cline_add(&mut args, server),
        Harness::Amp => amp_add(&mut args, scope, server),
        Harness::AmazonQ => amazonq_add(&mut args, scope, server),
    }
    Ok(invocation(program, args, current_dir))
}

pub(crate) fn remove_command(
    harness: Harness,
    scope: Scope,
    program: &str,
    current_dir: Option<&std::path::Path>,
    name: &str,
) -> Result<Invocation> {
    crate::model::validate_name(name)?;
    require_scope(harness, scope)?;
    if matches!(harness, Harness::OpenCode) {
        return Err(Error::unsupported(
            harness,
            "remove (opencode mcp has no remove command)",
        ));
    }
    let mut args = vec!["mcp".to_owned(), "remove".to_owned()];
    match harness {
        Harness::ClaudeCode => {
            args.push("--scope".to_owned());
            args.push(claude_scope(scope).to_owned());
            args.push(name.to_owned());
        }
        Harness::Codex => args.push(name.to_owned()),
        Harness::Pi => {
            args.push(name.to_owned());
            if scope == Scope::Project {
                args.push("-l".to_owned());
            }
        }
        Harness::Grok => {
            args.push("--scope".to_owned());
            args.push(grok_scope(scope).to_owned());
            args.push(name.to_owned());
        }
        Harness::OpenCode => unreachable!("refused above"),
        // `vibe mcp remove` only touches the user config and takes no scope flag.
        Harness::Vibe => args.push(name.to_owned()),
        Harness::Gemini => {
            args.push(name.to_owned());
            args.push("--scope".to_owned());
            args.push(gemini_scope(scope).to_owned());
        }
        // `cline mcp remove` only touches the user config.
        Harness::Cline => args.push(name.to_owned()),
        // `amp mcp remove` checks workspace settings first, then global.
        Harness::Amp => args.push(name.to_owned()),
        Harness::AmazonQ => {
            args.push("--name".to_owned());
            args.push(name.to_owned());
            args.push("--scope".to_owned());
            args.push(amazonq_scope(scope).to_owned());
        }
    }
    Ok(invocation(program, args, current_dir))
}

pub(crate) fn codex_get(
    program: &str,
    current_dir: Option<&std::path::Path>,
    name: &str,
) -> Invocation {
    invocation(
        program,
        vec!["mcp".to_owned(), "get".to_owned(), name.to_owned()],
        current_dir,
    )
}

fn invocation(
    program: &str,
    args: Vec<String>,
    current_dir: Option<&std::path::Path>,
) -> Invocation {
    Invocation {
        program: program.to_owned(),
        args,
        current_dir: current_dir.map(std::path::Path::to_path_buf),
    }
}

fn require_scope(harness: Harness, scope: Scope) -> Result<()> {
    let supported = match harness {
        // Claude Code's three scopes are real flags.
        Harness::ClaudeCode => true,
        // One file, ~/.codex/config.toml. There is no --scope.
        Harness::Codex => scope == Scope::User,
        // -l selects .pi/mcp.json. There is no third scope.
        Harness::Pi => matches!(scope, Scope::User | Scope::Project),
        // user and project. No local.
        Harness::Grok => matches!(scope, Scope::User | Scope::Project),
        // --global or the project file. No local.
        Harness::OpenCode => matches!(scope, Scope::User | Scope::Project),
        // One file, the user config.toml. There is no --scope.
        Harness::Vibe => scope == Scope::User,
        // --scope user|project. The CLI default is project, so the library
        // always passes the scope explicitly.
        Harness::Gemini => matches!(scope, Scope::User | Scope::Project),
        // The CLI writes the global settings file; there is no scope flag.
        Harness::Cline => scope == Scope::User,
        // Global by default, --workspace for the project file. No local.
        Harness::Amp => matches!(scope, Scope::User | Scope::Project),
        // --scope global|workspace (plus --agent, not used here). No local.
        Harness::AmazonQ => matches!(scope, Scope::User | Scope::Project),
    };
    if supported {
        Ok(())
    } else {
        Err(Error::unsupported(
            harness,
            match scope {
                Scope::User => "user scope",
                Scope::Project => "project scope",
                Scope::Local => "local scope",
            },
        ))
    }
}

fn has_headers(server: &Server) -> bool {
    matches!(server.transport(), Transport::Http { headers, .. } if !headers.is_empty())
}

fn has_stdio_env(server: &Server) -> bool {
    matches!(server.transport(), Transport::Stdio { env, .. } if !env.is_empty())
}

fn gemini_scope(scope: Scope) -> &'static str {
    match scope {
        Scope::User => "user",
        Scope::Project => "project",
        Scope::Local => unreachable!("local scope is refused before arguments are built"),
    }
}

fn amazonq_scope(scope: Scope) -> &'static str {
    match scope {
        Scope::User => "global",
        Scope::Project => "workspace",
        Scope::Local => unreachable!("local scope is refused before arguments are built"),
    }
}

fn claude_scope(scope: Scope) -> &'static str {
    match scope {
        Scope::User => "user",
        Scope::Project => "project",
        Scope::Local => "local",
    }
}

fn grok_scope(scope: Scope) -> &'static str {
    match scope {
        Scope::User => "user",
        Scope::Project => "project",
        // require_scope already refused this. Mapping it to user would write
        // the wrong file if that guard were ever removed.
        Scope::Local => unreachable!("local scope is refused before arguments are built"),
    }
}

fn claude_add(args: &mut Vec<String>, scope: Scope, server: &Server) {
    args.push("--scope".to_owned());
    args.push(claude_scope(scope).to_owned());
    match server.transport() {
        Transport::Http { url, headers } => {
            args.push("--transport".to_owned());
            args.push("http".to_owned());
            args.push(server.name().to_owned());
            args.push(url.clone());
            for header in headers {
                args.push("--header".to_owned());
                args.push(format!("{}: {}", header.name(), header.value()));
            }
        }
        Transport::Stdio {
            command,
            args: cmd,
            env,
        } => {
            args.push(server.name().to_owned());
            for pair in env {
                args.push("-e".to_owned());
                args.push(pair.assignment());
            }
            push_stdio(args, command, cmd);
        }
    }
}

fn codex_add(args: &mut Vec<String>, server: &Server) {
    match server.transport() {
        Transport::Http { url, .. } => {
            args.push(server.name().to_owned());
            args.push("--url".to_owned());
            args.push(url.clone());
        }
        Transport::Stdio {
            command,
            args: cmd,
            env,
        } => {
            for pair in env {
                args.push("--env".to_owned());
                args.push(pair.assignment());
            }
            args.push(server.name().to_owned());
            push_stdio(args, command, cmd);
        }
    }
}

fn pi_add(args: &mut Vec<String>, scope: Scope, server: &Server) {
    args.push(server.name().to_owned());
    match server.transport() {
        Transport::Http { url, headers } => {
            args.push("--url".to_owned());
            args.push(url.clone());
            for header in headers {
                args.push("--header".to_owned());
                args.push(format!("{}={}", header.name(), header.value()));
            }
        }
        Transport::Stdio {
            command,
            args: cmd,
            env,
        } => {
            for pair in env {
                args.push("--env".to_owned());
                args.push(pair.assignment());
            }
            push_stdio(args, command, cmd);
        }
    }
    // -l after the options, which is the order `pi mcp add --help` describes
    // and the one tried against a project directory.
    if scope == Scope::Project {
        // For stdio the `-l` must stay before `--`, or pi treats it as a
        // server argument. Insert it in front of `--` when that sentinel exists.
        if let Some(split) = args.iter().position(|a| a == "--") {
            args.insert(split, "-l".to_owned());
        } else {
            args.push("-l".to_owned());
        }
    }
}

fn grok_add(args: &mut Vec<String>, scope: Scope, server: &Server) {
    args.push("--scope".to_owned());
    args.push(grok_scope(scope).to_owned());
    match server.transport() {
        Transport::Http { url, headers } => {
            args.push("--transport".to_owned());
            args.push("http".to_owned());
            args.push(server.name().to_owned());
            args.push(url.clone());
            for header in headers {
                args.push("--header".to_owned());
                args.push(format!("{}: {}", header.name(), header.value()));
            }
        }
        Transport::Stdio {
            command,
            args: cmd,
            env,
        } => {
            args.push(server.name().to_owned());
            for pair in env {
                args.push("-e".to_owned());
                args.push(pair.assignment());
            }
            push_stdio(args, command, cmd);
        }
    }
}

fn opencode_add(args: &mut Vec<String>, scope: Scope, server: &Server) {
    // The default file is the project. User scope is the opt-in.
    if scope == Scope::User {
        args.push("--global".to_owned());
    }
    match server.transport() {
        Transport::Http { url, headers } => {
            args.push("--url".to_owned());
            args.push(url.clone());
            for header in headers {
                args.push("--header".to_owned());
                args.push(format!("{}={}", header.name(), header.value()));
            }
            args.push(server.name().to_owned());
        }
        Transport::Stdio {
            command,
            args: cmd,
            env,
        } => {
            for pair in env {
                args.push("--env".to_owned());
                args.push(pair.assignment());
            }
            args.push(server.name().to_owned());
            push_stdio(args, command, cmd);
        }
    }
}

fn vibe_add(args: &mut Vec<String>, server: &Server) {
    // `vibe mcp add` writes the user config.toml and has no scope flag.
    args.push(server.name().to_owned());
    match server.transport() {
        Transport::Http { url, headers } => {
            // The transport defaults to streamable-http, which is what
            // Server::http describes.
            args.push("--url".to_owned());
            args.push(url.clone());
            for header in headers {
                args.push("--header".to_owned());
                args.push(format!("{}={}", header.name(), header.value()));
            }
            if headers.is_empty() {
                // Without headers vibe treats the server as OAuth and opens a
                // browser login. This crate runs non-interactively (stdin is
                // closed), so the server is saved without signing in; the user
                // can run `/mcp login <name>` themselves.
                args.push("--no-login".to_owned());
            }
        }
        Transport::Stdio {
            command,
            args: cmd,
            env,
        } => {
            args.push("--transport".to_owned());
            args.push("stdio".to_owned());
            args.push("--command".to_owned());
            args.push(command.to_owned());
            // vibe has no `--` sentinel: server arguments go through repeated
            // --arg, so a flag meant for the server cannot be read by vibe.
            for arg in cmd {
                args.push("--arg".to_owned());
                args.push(arg.clone());
            }
            for pair in env {
                args.push("--env".to_owned());
                args.push(pair.assignment());
            }
        }
    }
}

fn gemini_add(args: &mut Vec<String>, scope: Scope, server: &Server) {
    // gemini's own default scope is project; the library passes it explicitly.
    args.push("--scope".to_owned());
    args.push(gemini_scope(scope).to_owned());
    match server.transport() {
        Transport::Http { url, headers } => {
            args.push(server.name().to_owned());
            args.push(url.clone());
            args.push("--transport".to_owned());
            args.push("http".to_owned());
            for header in headers {
                // gemini uses curl-style headers, like claude and grok.
                args.push("-H".to_owned());
                args.push(format!("{}: {}", header.name(), header.value()));
            }
        }
        Transport::Stdio {
            command,
            args: cmd,
            env,
        } => {
            for pair in env {
                args.push("--env".to_owned());
                args.push(pair.assignment());
            }
            args.push(server.name().to_owned());
            args.push(command.to_owned());
            // gemini parses unknown options as server args and supports `--`;
            // the sentinel keeps a flag meant for the server out of the CLI.
            args.push("--".to_owned());
            args.extend(cmd.iter().cloned());
        }
    }
}

fn cline_add(args: &mut Vec<String>, server: &Server) {
    args.push(server.name().to_owned());
    match server.transport() {
        Transport::Http { url, headers } => {
            args.push(url.clone());
            args.push("--transport".to_owned());
            args.push("http".to_owned());
            for header in headers {
                args.push("--header".to_owned());
                args.push(format!("{}: {}", header.name(), header.value()));
            }
        }
        Transport::Stdio {
            command, args: cmd, ..
        } => {
            // Without --yes the command opens an interactive wizard; this crate
            // runs non-interactively (stdin is closed).
            args.push("--yes".to_owned());
            args.push("--".to_owned());
            args.push(command.to_owned());
            args.extend(cmd.iter().cloned());
            return;
        }
    }
    args.push("--yes".to_owned());
}

fn amp_add(args: &mut Vec<String>, scope: Scope, server: &Server) {
    if scope == Scope::Project {
        args.push("--workspace".to_owned());
    }
    match server.transport() {
        Transport::Http { url, headers } => {
            for header in headers {
                // amp requires KEY=VALUE; the "Name: value" form is rejected.
                args.push("--header".to_owned());
                args.push(format!("{}={}", header.name(), header.value()));
            }
            args.push(server.name().to_owned());
            args.push(url.clone());
        }
        Transport::Stdio {
            command,
            args: cmd,
            env,
        } => {
            for pair in env {
                args.push("--env".to_owned());
                args.push(pair.assignment());
            }
            args.push(server.name().to_owned());
            args.push("--".to_owned());
            args.push(command.to_owned());
            args.extend(cmd.iter().cloned());
        }
    }
}

fn amazonq_add(args: &mut Vec<String>, scope: Scope, server: &Server) {
    // HTTP was refused above: `q mcp add` is stdio-only.
    let Transport::Stdio {
        command,
        args: cmd,
        env,
    } = server.transport()
    else {
        unreachable!("HTTP servers are refused before arguments are built")
    };
    args.push("--name".to_owned());
    args.push(server.name().to_owned());
    args.push("--command".to_owned());
    args.push(command.to_owned());
    for arg in cmd {
        args.push("--args".to_owned());
        args.push(arg.clone());
    }
    for pair in env {
        args.push("--env".to_owned());
        args.push(pair.assignment());
    }
    args.push("--scope".to_owned());
    args.push(amazonq_scope(scope).to_owned());
}

fn push_stdio(args: &mut Vec<String>, command: &str, cmd: &[String]) {
    args.push("--".to_owned());
    args.push(command.to_owned());
    args.extend(cmd.iter().cloned());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http() -> Server {
        Server::http("etiage", "http://127.0.0.1:47113/mcp")
            .unwrap()
            .header("X-Test", "one")
            .unwrap()
    }

    fn stdio() -> Server {
        Server::stdio("pg", "npx", ["-y", "server"])
            .unwrap()
            .env("DATABASE_URL", "postgres://local/db")
            .unwrap()
    }

    fn args(harness: Harness, scope: Scope, server: &Server) -> Vec<String> {
        install_command(harness, scope, harness.program(), None, server)
            .unwrap()
            .args
    }

    #[test]
    fn claude_http_user_matches_the_flags_that_were_run() {
        assert_eq!(
            args(Harness::ClaudeCode, Scope::User, &http()),
            [
                "mcp",
                "add",
                "--scope",
                "user",
                "--transport",
                "http",
                "etiage",
                "http://127.0.0.1:47113/mcp",
                "--header",
                "X-Test: one"
            ]
        );
    }

    #[test]
    fn claude_stdio_puts_the_server_command_after_the_double_dash() {
        assert_eq!(
            args(Harness::ClaudeCode, Scope::Local, &stdio()),
            [
                "mcp",
                "add",
                "--scope",
                "local",
                "pg",
                "-e",
                "DATABASE_URL=postgres://local/db",
                "--",
                "npx",
                "-y",
                "server"
            ]
        );
    }

    #[test]
    fn codex_http_uses_url_and_refuses_headers() {
        let plain = Server::http("etiage", "http://127.0.0.1:47113/mcp").unwrap();
        assert_eq!(
            args(Harness::Codex, Scope::User, &plain),
            [
                "mcp",
                "add",
                "etiage",
                "--url",
                "http://127.0.0.1:47113/mcp"
            ]
        );
        let error =
            install_command(Harness::Codex, Scope::User, "codex", None, &http()).unwrap_err();
        assert!(matches!(error, Error::Unsupported { .. }), "{error}");
    }

    #[test]
    fn codex_stdio_matches_the_help_shape() {
        assert_eq!(
            args(Harness::Codex, Scope::User, &stdio()),
            [
                "mcp",
                "add",
                "--env",
                "DATABASE_URL=postgres://local/db",
                "pg",
                "--",
                "npx",
                "-y",
                "server"
            ]
        );
    }

    #[test]
    fn pi_project_http_uses_local_flag_and_equals_headers() {
        assert_eq!(
            args(Harness::Pi, Scope::Project, &http()),
            [
                "mcp",
                "add",
                "etiage",
                "--url",
                "http://127.0.0.1:47113/mcp",
                "--header",
                "X-Test=one",
                "-l"
            ]
        );
    }

    #[test]
    fn pi_project_stdio_keeps_local_flag_before_the_double_dash() {
        assert_eq!(
            args(Harness::Pi, Scope::Project, &stdio()),
            [
                "mcp",
                "add",
                "pg",
                "--env",
                "DATABASE_URL=postgres://local/db",
                "-l",
                "--",
                "npx",
                "-y",
                "server"
            ]
        );
    }

    #[test]
    fn grok_and_opencode_match_the_flags_that_were_run() {
        assert_eq!(
            args(Harness::Grok, Scope::Project, &http()),
            [
                "mcp",
                "add",
                "--scope",
                "project",
                "--transport",
                "http",
                "etiage",
                "http://127.0.0.1:47113/mcp",
                "--header",
                "X-Test: one"
            ]
        );
        assert_eq!(
            args(Harness::OpenCode, Scope::User, &stdio()),
            [
                "mcp",
                "add",
                "--global",
                "--env",
                "DATABASE_URL=postgres://local/db",
                "pg",
                "--",
                "npx",
                "-y",
                "server"
            ]
        );
    }

    #[test]
    fn vibe_matches_the_flags_of_vibe_mcp_add() {
        assert_eq!(
            args(Harness::Vibe, Scope::User, &http()),
            [
                "mcp",
                "add",
                "etiage",
                "--url",
                "http://127.0.0.1:47113/mcp",
                "--header",
                "X-Test=one"
            ]
        );
        // A plain HTTP server would start an OAuth browser login; --no-login
        // keeps the call non-interactive.
        let plain = Server::http("etiage", "http://127.0.0.1:47113/mcp").unwrap();
        assert_eq!(
            args(Harness::Vibe, Scope::User, &plain),
            [
                "mcp",
                "add",
                "etiage",
                "--url",
                "http://127.0.0.1:47113/mcp",
                "--no-login"
            ]
        );
        assert_eq!(
            args(Harness::Vibe, Scope::User, &stdio()),
            [
                "mcp",
                "add",
                "pg",
                "--transport",
                "stdio",
                "--command",
                "npx",
                "--arg",
                "-y",
                "--arg",
                "server",
                "--env",
                "DATABASE_URL=postgres://local/db"
            ]
        );
    }

    #[test]
    fn gemini_cline_amp_amazonq_match_their_cli_shapes() {
        // gemini: curl-style headers, scope always explicit (its default is project)
        assert_eq!(
            args(Harness::Gemini, Scope::User, &http()),
            [
                "mcp",
                "add",
                "--scope",
                "user",
                "etiage",
                "http://127.0.0.1:47113/mcp",
                "--transport",
                "http",
                "-H",
                "X-Test: one"
            ]
        );
        assert_eq!(
            args(Harness::Gemini, Scope::Project, &stdio()),
            [
                "mcp",
                "add",
                "--scope",
                "project",
                "--env",
                "DATABASE_URL=postgres://local/db",
                "pg",
                "npx",
                "--",
                "-y",
                "server"
            ]
        );
        // cline: --yes for non-interactive, header "Name: value"
        assert_eq!(
            args(Harness::Cline, Scope::User, &http()),
            [
                "mcp",
                "add",
                "etiage",
                "http://127.0.0.1:47113/mcp",
                "--transport",
                "http",
                "--header",
                "X-Test: one",
                "--yes"
            ]
        );
        assert_eq!(
            args(
                Harness::Cline,
                Scope::User,
                &Server::stdio("pg", "npx", ["-y", "server"]).unwrap()
            ),
            ["mcp", "add", "pg", "--yes", "--", "npx", "-y", "server"]
        );
        // cline has no env flag for stdio
        let error =
            install_command(Harness::Cline, Scope::User, "cline", None, &stdio()).unwrap_err();
        assert!(matches!(error, Error::Unsupported { .. }), "{error}");
        // amp: KEY=VALUE headers, --workspace for project, `--` for stdio
        assert_eq!(
            args(Harness::Amp, Scope::Project, &http()),
            [
                "mcp",
                "add",
                "--workspace",
                "--header",
                "X-Test=one",
                "etiage",
                "http://127.0.0.1:47113/mcp"
            ]
        );
        assert_eq!(
            args(Harness::Amp, Scope::User, &stdio()),
            [
                "mcp",
                "add",
                "--env",
                "DATABASE_URL=postgres://local/db",
                "pg",
                "--",
                "npx",
                "-y",
                "server"
            ]
        );
        // amazon q: stdio only, --name/--command/--args, global|workspace
        assert_eq!(
            args(Harness::AmazonQ, Scope::Project, &stdio()),
            [
                "mcp",
                "add",
                "--name",
                "pg",
                "--command",
                "npx",
                "--args",
                "-y",
                "--args",
                "server",
                "--env",
                "DATABASE_URL=postgres://local/db",
                "--scope",
                "workspace"
            ]
        );
        let error = install_command(Harness::AmazonQ, Scope::User, "q", None, &http()).unwrap_err();
        assert!(matches!(error, Error::Unsupported { .. }), "{error}");
    }

    #[test]
    fn a_scope_the_harness_does_not_have_is_refused() {
        let server = Server::http("etiage", "http://127.0.0.1:47113/mcp").unwrap();
        for harness in [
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
            let error = install_command(harness, Scope::Local, harness.program(), None, &server)
                .unwrap_err();
            assert!(
                matches!(error, Error::Unsupported { .. }),
                "{harness}: {error}"
            );
        }
        for harness in [Harness::Codex, Harness::Vibe, Harness::Cline] {
            let error = install_command(harness, Scope::Project, harness.program(), None, &server)
                .unwrap_err();
            assert!(
                matches!(error, Error::Unsupported { .. }),
                "{harness}: {error}"
            );
        }
    }

    #[test]
    fn opencode_remove_is_refused_and_the_others_name_the_scope() {
        let error =
            remove_command(Harness::OpenCode, Scope::User, "opencode", None, "etiage").unwrap_err();
        assert!(matches!(error, Error::Unsupported { .. }), "{error}");
        assert_eq!(
            remove_command(Harness::ClaudeCode, Scope::User, "claude", None, "etiage")
                .unwrap()
                .args,
            ["mcp", "remove", "--scope", "user", "etiage"]
        );
        assert_eq!(
            remove_command(Harness::Pi, Scope::Project, "pi", None, "etiage")
                .unwrap()
                .args,
            ["mcp", "remove", "etiage", "-l"]
        );
        assert_eq!(
            remove_command(Harness::Vibe, Scope::User, "vibe", None, "etiage")
                .unwrap()
                .args,
            ["mcp", "remove", "etiage"]
        );
        assert_eq!(
            remove_command(Harness::Gemini, Scope::User, "gemini", None, "etiage")
                .unwrap()
                .args,
            ["mcp", "remove", "etiage", "--scope", "user"]
        );
        assert_eq!(
            remove_command(Harness::Cline, Scope::User, "cline", None, "etiage")
                .unwrap()
                .args,
            ["mcp", "remove", "etiage"]
        );
        assert_eq!(
            remove_command(Harness::Amp, Scope::User, "amp", None, "etiage")
                .unwrap()
                .args,
            ["mcp", "remove", "etiage"]
        );
        assert_eq!(
            remove_command(Harness::AmazonQ, Scope::Project, "q", None, "etiage")
                .unwrap()
                .args,
            ["mcp", "remove", "--name", "etiage", "--scope", "workspace"]
        );
    }
}

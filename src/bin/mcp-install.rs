//! Install one MCP server into every harness found on this machine.
//!
//! ```text
//! mcp-install add <name> <url> [--scope user|project|local] [--header NAME=VALUE]...
//! mcp-install remove <name> [--scope user|project|local]
//! mcp-install list
//! ```
//!
//! `add` and `remove` run against every harness whose executable is on `PATH`
//! (see [`mcp_install::Installer::available_harnesses`]). `list` prints them.
//! The process exits 1 if any harness refused or failed.

use mcp_install::{Harness, Installer, Scope, Server};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = run(&args);
    std::process::exit(code);
}

fn usage() -> ! {
    eprintln!("{}", usage_text());
    std::process::exit(2);
}

fn usage_text() -> &'static str {
    "usage:\n  mcp-install add <name> <url> [--scope user|project|local] [--header NAME=VALUE]...\n  mcp-install remove <name> [--scope user|project|local]\n  mcp-install list"
}

fn parse_scope(args: &[String]) -> Result<Scope, String> {
    let Some(pos) = args.iter().position(|a| a == "--scope") else {
        return Ok(Scope::User);
    };
    match args.get(pos + 1).map(String::as_str) {
        Some("user") => Ok(Scope::User),
        Some("project") => Ok(Scope::Project),
        Some("local") => Ok(Scope::Local),
        other => Err(format!(
            "--scope must be user, project or local, got {other:?}"
        )),
    }
}

fn parse_headers(args: &[String]) -> Result<Vec<(String, String)>, String> {
    let mut headers = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--header" {
            let Some(value) = iter.next() else {
                return Err("--header needs a NAME=VALUE value".to_owned());
            };
            let Some((name, value)) = value.split_once('=') else {
                return Err(format!(
                    "--header values must use NAME=VALUE, got {value:?}"
                ));
            };
            headers.push((name.to_owned(), value.to_owned()));
        }
    }
    Ok(headers)
}

fn run(args: &[String]) -> i32 {
    let Some(command) = args.first() else {
        usage();
    };
    if matches!(command.as_str(), "-h" | "--help") {
        println!("{}", usage_text());
        return 0;
    }
    match command.as_str() {
        "list" => {
            let installer = Installer::new();
            let found = installer.available_harnesses();
            if found.is_empty() {
                println!("no harness found on PATH");
            }
            for harness in found {
                println!("{harness}");
            }
            0
        }
        "add" => {
            let [_, name, url, rest @ ..] = args else {
                usage();
            };
            let scope = match parse_scope(rest) {
                Ok(scope) => scope,
                Err(error) => return fail(&error),
            };
            let headers = match parse_headers(rest) {
                Ok(headers) => headers,
                Err(error) => return fail(&error),
            };
            let mut server = match Server::http(name, url) {
                Ok(server) => server,
                Err(error) => return fail(&error.to_string()),
            };
            for (name, value) in headers {
                server = match server.header(name, value) {
                    Ok(server) => server,
                    Err(error) => return fail(&error.to_string()),
                };
            }
            fan_out(
                rest,
                |installer, harness| installer.install(harness, &server),
                scope,
            )
        }
        "remove" => {
            let [_, name, rest @ ..] = args else {
                usage();
            };
            let scope = match parse_scope(rest) {
                Ok(scope) => scope,
                Err(error) => return fail(&error),
            };
            let name = name.clone();
            fan_out(
                rest,
                |installer, harness| installer.remove(harness, &name),
                scope,
            )
        }
        _ => usage(),
    }
}

fn fan_out(
    _rest: &[String],
    action: impl Fn(&Installer, Harness) -> mcp_install::Result<mcp_install::Outcome>,
    scope: Scope,
) -> i32 {
    let installer = Installer::new().scope(scope);
    let harnesses = installer.available_harnesses();
    if harnesses.is_empty() {
        eprintln!("no harness found on PATH");
        return 1;
    }
    let mut failures = 0;
    for harness in harnesses {
        match action(&installer, harness) {
            Ok(outcome) => println!("{harness}: {outcome}"),
            Err(error) => {
                eprintln!("{harness}: {error}");
                failures += 1;
            }
        }
    }
    if failures > 0 { 1 } else { 0 }
}

fn fail(message: &str) -> i32 {
    eprintln!("{message}");
    2
}

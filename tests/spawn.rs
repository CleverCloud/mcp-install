#![cfg(unix)]
//! The real process runner, against a stand-in harness rather than Claude or Codex.
//!
//! Unit tests never leave the process. This one checks that `Command` is
//! started with the planned arguments, in the requested directory, and that
//! the exit status is read back.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

use mcp_install::{Harness, Installer, Outcome, Scope, Server};

#[test]
fn the_process_runner_installs_through_a_stand_in_and_reads_its_status() {
    let dir = TempDir::new("ok");
    let program = stand_in(&dir, "ok");
    let project = dir.join("project");
    fs::create_dir(&project).unwrap();

    let server = Server::http("etiage", "http://127.0.0.1:47113/mcp").unwrap();
    let outcome = Installer::new()
        .program(Harness::ClaudeCode, &program)
        .current_dir(&project)
        .scope(Scope::User)
        .install(Harness::ClaudeCode, &server)
        .unwrap();

    assert_eq!(outcome, Outcome::Installed);
    let log = fs::read_to_string(dir.join("args")).unwrap();
    assert_eq!(
        log.trim(),
        "mcp\nadd\n--scope\nuser\n--transport\nhttp\netiage\nhttp://127.0.0.1:47113/mcp"
    );
    // macOS reports `/var` through `/private/var`. Both names are the directory
    // the process was started in.
    let recorded = fs::read_to_string(dir.join("pwd")).unwrap();
    assert_eq!(
        fs::canonicalize(recorded.trim()).unwrap(),
        fs::canonicalize(&project).unwrap()
    );
}

#[test]
fn an_already_existing_server_and_a_missing_one_come_back_as_outcomes() {
    let dir = TempDir::new("exists");
    let program = stand_in(&dir, "exists");
    let server = Server::http("etiage", "http://127.0.0.1:47113/mcp").unwrap();
    let installer = Installer::new().program(Harness::Grok, &program);
    assert_eq!(
        installer.install(Harness::Grok, &server).unwrap(),
        Outcome::AlreadyInstalled
    );

    let missing_dir = TempDir::new("missing");
    let missing = stand_in(&missing_dir, "missing");
    let installer = Installer::new().program(Harness::Grok, &missing);
    assert_eq!(
        installer.remove(Harness::Grok, "etiage").unwrap(),
        Outcome::NotInstalled
    );
}

#[test]
fn a_missing_program_is_reported_without_a_command_failure() {
    let error = Installer::new()
        .program(Harness::Pi, "mcp-install-there-is-no-such-program")
        .install(
            Harness::Pi,
            &Server::http("etiage", "http://127.0.0.1:47113/mcp").unwrap(),
        )
        .unwrap_err();
    let text = error.to_string();
    assert!(text.contains("was not found"), "{text}");
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "mcp-install-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl std::ops::Deref for TempDir {
    type Target = std::path::Path;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// A program with the three answers the library interprets: a clean add,
/// Claude's "already exists", and a remove that finds nothing.
fn stand_in(dir: &std::path::Path, mode: &str) -> PathBuf {
    let program = dir.join("harness");
    let args_log = dir.join("args");
    let pwd_log = dir.join("pwd");
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > {}\npwd > {}\ncase {mode} in\n  ok) echo Added; exit 0 ;;\n  exists) echo 'MCP server etiage already exists in user config' >&2; exit 1 ;;\n  missing) echo 'No MCP server named \"etiage\" in user scope' >&2; exit 1 ;;\nesac\n",
        shell(&args_log),
        shell(&pwd_log),
        mode = mode,
    );
    fs::write(&program, script).unwrap();
    let mut permissions = fs::metadata(&program).unwrap().permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&program, permissions).unwrap();
    let check = Command::new("sh").arg("-n").arg(&program).output().unwrap();
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
    program
}

fn shell(path: &std::path::Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "'\\''"))
}

//! Install an MCP server into agent harnesses by calling their own CLIs.
//!
//! The crate does not edit configuration files. Each harness owns its format,
//! and that format moves. [`Installer`] builds the arguments the CLI documents
//! and runs that program.
//!
//! ```
//! use mcp_install::{Harness, Installer, Scope, Server};
//!
//! let installer = Installer::new().scope(Scope::User);
//! let server = Server::http("etiage", "http://127.0.0.1:47113/mcp").unwrap();
//! let command = installer.install_command(Harness::ClaudeCode, &server).unwrap();
//! assert_eq!(command.program, "claude");
//! assert_eq!(command.args[..4].join(" "), "mcp add --scope user");
//! ```
//!
//! # Scope
//!
//! [`Scope::User`] is the default. It writes the configuration that applies
//! to every project. [`Scope::Project`] writes the project file of
//! [`Installer::current_dir`], or of the process working directory when that
//! is unset. Claude Code also has [`Scope::Local`]. A scope a harness does
//! not implement is an error, not a silent fallback.
//!
//! # What a second install does
//!
//! | Harness | Second install |
//! | --- | --- |
//! | Claude Code | [`Outcome::AlreadyInstalled`], the existing entry is kept |
//! | Codex | [`Outcome::AlreadyInstalled`], after `mcp get` (its stdout is discarded) |
//! | pi | [`Outcome::Replaced`] |
//! | Grok, OpenCode | [`Outcome::Installed`] — the CLI updates the same entry and still says it added it |
//! | Vibe | [`Outcome::AlreadyInstalled`] — exit 0 with "already configured" on stdout |
//! | Gemini | [`Outcome::Replaced`] — the CLI overwrites the entry and exits 0 with "updated" |
//! | Amp | [`Outcome::AlreadyInstalled`] — exit 1 with "already exists" on stderr |
//!
//! OpenCode has no remove command. [`Installer::remove`] returns
//! [`Error::Unsupported`] for it. Amazon Q's `q mcp add` is stdio-only: an
//! HTTP server is refused for it, and Cline's `cline mcp add` has no env
//! flag: a stdio server with environment variables is refused for Cline.
//!
//! Versions these arguments were checked against, on 2026-12-08: Claude Code
//! 2.1.339, codex-cli 0.174.0, pi 1.8.0, grok 1.0.104, opencode 2.4.5,
//! mistral-vibe 3.2.1, gemini-cli (main, `packages/cli/src/commands/mcp`),
//! cline (main, `apps/cli/src/commands/mcp.ts`), amp 0.0.1796731248-ga3960d,
//! and amazon-q-developer-cli v1.19.7 (`crates/chat-cli/src/cli/mcp.rs`).

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod model;
mod plan;
mod run;

pub use model::{Harness, Outcome, Scope, Server};
pub use run::{Invocation, Output, ProcessRunner, Runner};

use std::path::PathBuf;

/// A failure while preparing or running a harness command.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The server description itself is not usable.
    Invalid {
        /// What is wrong, in English, with no secret values.
        message: String,
    },
    /// The harness CLI has no way to express this request.
    Unsupported {
        /// The harness that was asked.
        harness: Harness,
        /// The missing ability, in English.
        feature: &'static str,
    },
    /// The executable could not be found.
    ProgramNotFound {
        /// The program name or path that was tried.
        program: String,
    },
    /// The CLI ran and exited with a failure this crate does not interpret.
    CommandFailed {
        /// The program that failed.
        program: String,
        /// The exit status, or `-1` when a signal stopped the process.
        status: i32,
        /// Standard error from the CLI. Untrusted: some CLIs echo the offending
        /// argument in usage errors, which can include a header or env value.
        stderr: String,
    },
    /// Starting the process failed for a reason other than a missing program.
    Io(std::io::Error),
}

impl Error {
    pub(crate) fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid {
            message: message.into(),
        }
    }

    pub(crate) fn unsupported(harness: Harness, feature: &'static str) -> Self {
        Self::Unsupported { harness, feature }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid { message } => write!(f, "{message}"),
            Self::Unsupported { harness, feature } => {
                write!(f, "{harness} does not support {feature}")
            }
            Self::ProgramNotFound { program } => {
                write!(f, "program `{program}` was not found")
            }
            Self::CommandFailed {
                program,
                status,
                stderr,
            } => {
                let detail = stderr.trim();
                if detail.is_empty() {
                    write!(f, "`{program}` exited with status {status}")
                } else {
                    write!(f, "`{program}` exited with status {status}: {detail}")
                }
            }
            Self::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

/// The result of preparing or running one harness command.
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone)]
struct Programs {
    claude: String,
    codex: String,
    pi: String,
    grok: String,
    opencode: String,
    vibe: String,
    gemini: String,
    cline: String,
    amp: String,
    amazonq: String,
}

impl Default for Programs {
    fn default() -> Self {
        Self {
            claude: Harness::ClaudeCode.program().to_owned(),
            codex: Harness::Codex.program().to_owned(),
            pi: Harness::Pi.program().to_owned(),
            grok: Harness::Grok.program().to_owned(),
            opencode: Harness::OpenCode.program().to_owned(),
            vibe: Harness::Vibe.program().to_owned(),
            gemini: Harness::Gemini.program().to_owned(),
            cline: Harness::Cline.program().to_owned(),
            amp: Harness::Amp.program().to_owned(),
            amazonq: Harness::AmazonQ.program().to_owned(),
        }
    }
}

impl Programs {
    fn get(&self, harness: Harness) -> &str {
        match harness {
            Harness::ClaudeCode => &self.claude,
            Harness::Codex => &self.codex,
            Harness::Pi => &self.pi,
            Harness::Grok => &self.grok,
            Harness::OpenCode => &self.opencode,
            Harness::Vibe => &self.vibe,
            Harness::Gemini => &self.gemini,
            Harness::Cline => &self.cline,
            Harness::Amp => &self.amp,
            Harness::AmazonQ => &self.amazonq,
        }
    }

    fn set(&mut self, harness: Harness, program: String) {
        match harness {
            Harness::ClaudeCode => self.claude = program,
            Harness::Codex => self.codex = program,
            Harness::Pi => self.pi = program,
            Harness::Grok => self.grok = program,
            Harness::OpenCode => self.opencode = program,
            Harness::Vibe => self.vibe = program,
            Harness::Gemini => self.gemini = program,
            Harness::Cline => self.cline = program,
            Harness::Amp => self.amp = program,
            Harness::AmazonQ => self.amazonq = program,
        }
    }
}

/// Calls harness CLIs to install or remove one MCP server.
///
/// The type parameter is the thing that starts processes. Embedders use
/// [`Installer::new`], which starts real processes. Tests pass a runner that
/// records the command.
#[derive(Debug, Clone)]
pub struct Installer<R = ProcessRunner> {
    runner: R,
    scope: Scope,
    current_dir: Option<PathBuf>,
    programs: Programs,
}

impl Installer<ProcessRunner> {
    /// An installer that runs the real harness CLIs, in [`Scope::User`].
    pub fn new() -> Self {
        Self {
            runner: ProcessRunner,
            scope: Scope::User,
            current_dir: None,
            programs: Programs::default(),
        }
    }
}

impl Default for Installer<ProcessRunner> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R> Installer<R> {
    /// An installer that uses `runner` to start every command.
    pub fn with_runner(runner: R) -> Self {
        Self {
            runner,
            scope: Scope::User,
            current_dir: None,
            programs: Programs::default(),
        }
    }

    /// Where the next calls write. The default is [`Scope::User`].
    pub fn scope(mut self, scope: Scope) -> Self {
        self.scope = scope;
        self
    }

    /// Working directory for project-scoped files, and for any relative path
    /// the harness resolves itself.
    pub fn current_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.current_dir = Some(dir.into());
        self
    }

    /// Replace the executable used for one harness.
    ///
    /// The default is the bare name ([`Harness::program`] lists all ten).
    /// Pass an absolute path when the harness is not on `PATH`,
    /// or when a test wants a fake one. A path that is not valid Unicode is
    /// passed lossily, which the operating system may then fail to execute.
    pub fn program(mut self, harness: Harness, program: impl AsRef<std::path::Path>) -> Self {
        self.programs
            .set(harness, program.as_ref().to_string_lossy().into_owned());
        self
    }

    /// The `mcp add` command that [`Self::install`] would run, without running it.
    ///
    /// Codex install also runs `mcp get` first. This method returns only the
    /// add. It still refuses a Codex server that carries HTTP headers, and a
    /// scope the harness does not implement.
    pub fn install_command(&self, harness: Harness, server: &Server) -> Result<Invocation> {
        plan::install_command(
            harness,
            self.scope,
            self.programs.get(harness),
            self.current_dir.as_deref(),
            server,
        )
    }

    /// The `mcp remove` command that [`Self::remove`] would run, without running it.
    pub fn remove_command(&self, harness: Harness, name: &str) -> Result<Invocation> {
        plan::remove_command(
            harness,
            self.scope,
            self.programs.get(harness),
            self.current_dir.as_deref(),
            name,
        )
    }

    /// True when the harness executable can be found on this machine.
    ///
    /// A program set with [`Self::program`] that contains a path separator is
    /// checked at that path — relative paths resolve against
    /// [`Self::current_dir`] when it is set, like the spawned child would;
    /// a bare name is looked up on `PATH`. No process is started. This is the
    /// check to run before [`Self::install`], which would otherwise fail with
    /// [`Error::ProgramNotFound`].
    pub fn available(&self, harness: Harness) -> bool {
        program_on_path(self.programs.get(harness), self.current_dir.as_deref())
    }

    /// The harnesses whose executable is available on this machine.
    pub fn available_harnesses(&self) -> Vec<Harness> {
        Harness::ALL
            .iter()
            .copied()
            .filter(|harness| self.available(*harness))
            .collect()
    }
}

/// True for an executable file at `path`.
#[cfg(unix)]
fn is_executable(path: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .map(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// True for an executable file at `path`. On Windows, where there is no
/// executable bit, the `PATHEXT` extensions are tried, like `Command::new`
/// would.
#[cfg(not(unix))]
fn is_executable(path: &std::path::Path) -> bool {
    if path.is_file() {
        return true;
    }
    std::env::var_os("PATHEXT")
        .map(|pathext| {
            std::env::split_paths(&pathext).any(|ext| {
                let mut candidate = path.to_path_buf().into_os_string();
                candidate.push(&ext);
                std::path::PathBuf::from(candidate).is_file()
            })
        })
        .unwrap_or(false)
}

fn program_on_path(program: &str, base: Option<&std::path::Path>) -> bool {
    let path = std::path::Path::new(program);
    if path.components().count() > 1 {
        // A relative path is resolved like the child process would resolve
        // it: against current_dir when set, the process CWD otherwise.
        let resolved = match base {
            Some(dir) if path.is_relative() => dir.join(path),
            _ => path.to_path_buf(),
        };
        return is_executable(&resolved);
    }
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| is_executable(&dir.join(program))))
        .unwrap_or(false)
}

impl<R: Runner> Installer<R> {
    /// Install `server` into `harness`.
    ///
    /// See the crate documentation for what a second call does on each harness.
    pub fn install(&self, harness: Harness, server: &Server) -> Result<Outcome> {
        let add = self.install_command(harness, server)?;
        if harness == Harness::Codex {
            return self.install_codex(server.name(), &add);
        }
        let output = self.run(&add)?;
        interpret_add(&add.program, &output)
    }

    /// Remove the server named `name` from `harness` in the selected scope.
    ///
    /// A missing server is [`Outcome::NotInstalled`], not an error. OpenCode
    /// has no remove command and returns [`Error::Unsupported`].
    pub fn remove(&self, harness: Harness, name: &str) -> Result<Outcome> {
        let command = self.remove_command(harness, name)?;
        let output = self.run(&command)?;
        if output.status == 0 {
            // vibe and amazon q report a missing server on stdout with exit 0.
            let stdout = output.stdout.to_ascii_lowercase();
            if stdout.contains("not configured") || stdout.contains("no mcp server named") {
                Ok(Outcome::NotInstalled)
            } else {
                Ok(Outcome::Removed)
            }
        } else if is_absent(&output.stderr) {
            Ok(Outcome::NotInstalled)
        } else {
            Err(failed(&command.program, &output))
        }
    }

    fn install_codex(&self, name: &str, add: &Invocation) -> Result<Outcome> {
        // `get` prints the stored server, environment included, when the name
        // exists. The status is the only thing we keep.
        let get = plan::codex_get(
            self.programs.get(Harness::Codex),
            self.current_dir.as_deref(),
            name,
        );
        let output = self.run(&get)?;
        if output.status == 0 {
            return Ok(Outcome::AlreadyInstalled);
        }
        if is_absent(&output.stderr) {
            let added = self.run(add)?;
            return interpret_add(&add.program, &added);
        }
        Err(failed(&get.program, &output))
    }

    fn run(&self, invocation: &Invocation) -> Result<Output> {
        self.runner.run(invocation)
    }
}

fn interpret_add(program: &str, output: &Output) -> Result<Outcome> {
    if output.status == 0 {
        let stdout = output.stdout.to_ascii_lowercase();
        // pi is the harness that says "Replaced" on a second add. The others
        // that update in place still say "Added", and that stays Installed.
        if stdout.contains("replaced") {
            Ok(Outcome::Replaced)
        } else if stdout.contains("updated") {
            // gemini overwrites a second add with exit 0 and this sentence.
            Ok(Outcome::Replaced)
        } else if stdout.contains("already configured") {
            // vibe answers a second add with exit 0 and this sentence.
            Ok(Outcome::AlreadyInstalled)
        } else {
            Ok(Outcome::Installed)
        }
    } else if output
        .stderr
        .to_ascii_lowercase()
        .contains("already exists")
    {
        Ok(Outcome::AlreadyInstalled)
    } else {
        Err(failed(program, output))
    }
}

/// True for the not-found sentences observed from claude, codex, pi, grok, and amp.
///
/// The shared words are "mcp server named" (claude, codex, pi, grok) and
/// "does not exist" (amp: `MCP server "<name>" does not exist`). Matching those,
/// rather than each sentence, is what keeps a project-scoped pi message
/// (`No project MCP server named`) and a Claude message (`No MCP server named`)
/// on the same path.
fn is_absent(stderr: &str) -> bool {
    let stderr = stderr.to_ascii_lowercase();
    stderr.contains("mcp server named") || stderr.contains("does not exist")
}

fn failed(program: &str, output: &Output) -> Error {
    Error::CommandFailed {
        program: program.to_owned(),
        status: output.status,
        stderr: output.stderr.clone(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    #[derive(Clone, Default)]
    struct Scripted {
        inner: Arc<Mutex<ScriptState>>,
    }

    #[derive(Default)]
    struct ScriptState {
        calls: Vec<Vec<String>>,
        replies: Vec<Output>,
    }

    impl Scripted {
        fn replies(replies: Vec<Output>) -> Self {
            Self {
                inner: Arc::new(Mutex::new(ScriptState {
                    calls: Vec::new(),
                    replies,
                })),
            }
        }

        fn calls(&self) -> Vec<Vec<String>> {
            self.inner.lock().expect("script").calls.clone()
        }
    }

    impl Runner for Scripted {
        fn run(&self, invocation: &Invocation) -> Result<Output> {
            let mut state = self.inner.lock().expect("script");
            let mut line = vec![invocation.program.clone()];
            line.extend(invocation.args.iter().cloned());
            state.calls.push(line);
            if state.replies.is_empty() {
                panic!("no scripted reply left for {invocation:?}");
            }
            Ok(state.replies.remove(0))
        }
    }

    fn ok(stdout: &str) -> Output {
        Output {
            status: 0,
            stdout: stdout.to_owned(),
            stderr: String::new(),
        }
    }

    fn fail(stderr: &str) -> Output {
        Output {
            status: 1,
            stdout: String::new(),
            stderr: stderr.to_owned(),
        }
    }

    fn server() -> Server {
        Server::http("etiage", "http://127.0.0.1:47113/mcp").unwrap()
    }

    #[test]
    fn a_second_claude_add_is_already_installed_and_does_not_look_like_a_failure() {
        let script = Scripted::replies(vec![fail(
            "MCP server etiage already exists in user config",
        )]);
        let outcome = Installer::with_runner(script.clone())
            .install(Harness::ClaudeCode, &server())
            .unwrap();
        assert_eq!(outcome, Outcome::AlreadyInstalled);
        assert_eq!(script.calls().len(), 1);
    }

    #[test]
    fn codex_get_that_finds_the_server_does_not_add_it_again() {
        let script = Scripted::replies(vec![ok("secret configuration the caller must not log")]);
        let outcome = Installer::with_runner(script.clone())
            .install(Harness::Codex, &server())
            .unwrap();
        assert_eq!(outcome, Outcome::AlreadyInstalled);
        let calls = script.calls();
        assert_eq!(calls.len(), 1, "get is enough: {calls:?}");
        assert_eq!(calls[0][1], "mcp");
        assert_eq!(calls[0][2], "get");
    }

    #[test]
    fn codex_get_of_a_missing_server_is_followed_by_add() {
        let script = Scripted::replies(vec![
            fail("Error: No MCP server named 'etiage' found."),
            ok("Added"),
        ]);
        let outcome = Installer::with_runner(script.clone())
            .install(Harness::Codex, &server())
            .unwrap();
        assert_eq!(outcome, Outcome::Installed);
        let calls = script.calls();
        assert_eq!(calls[0][2], "get");
        assert_eq!(calls[1][2], "add");
    }

    #[test]
    fn a_codex_get_that_failed_for_another_reason_does_not_add() {
        let script = Scripted::replies(vec![fail("permission denied")]);
        let error = Installer::with_runner(script.clone())
            .install(Harness::Codex, &server())
            .unwrap_err();
        assert!(matches!(error, Error::CommandFailed { .. }), "{error}");
        assert_eq!(script.calls().len(), 1);
    }

    #[test]
    fn pi_saying_replaced_is_a_replacement() {
        let script = Scripted::replies(vec![ok(
            "Replaced project MCP server \"etiage\" in .pi/mcp.json.",
        )]);
        let outcome = Installer::with_runner(script)
            .scope(Scope::Project)
            .install(Harness::Pi, &server())
            .unwrap();
        assert_eq!(outcome, Outcome::Replaced);
    }

    #[test]
    fn a_vibe_second_add_that_says_already_configured_is_not_a_failure() {
        let script = Scripted::replies(vec![ok("MCP server `etiage` is already configured.")]);
        let outcome = Installer::with_runner(script)
            .install(Harness::Vibe, &server())
            .unwrap();
        assert_eq!(outcome, Outcome::AlreadyInstalled);
    }

    #[test]
    fn a_vibe_remove_that_finds_nothing_is_not_installed_not_removed() {
        let script = Scripted::replies(vec![ok(
            "MCP server `etiage` is not configured in the user config.",
        )]);
        let outcome = Installer::with_runner(script)
            .remove(Harness::Vibe, "etiage")
            .unwrap();
        assert_eq!(outcome, Outcome::NotInstalled);
    }

    #[test]
    fn a_gemini_second_add_that_says_updated_is_a_replacement() {
        let script = Scripted::replies(vec![ok("MCP server \"etiage\" updated in user settings.")]);
        let outcome = Installer::with_runner(script)
            .install(Harness::Gemini, &server())
            .unwrap();
        assert_eq!(outcome, Outcome::Replaced);
    }

    #[test]
    fn an_amp_remove_of_a_missing_server_is_not_installed() {
        let script = Scripted::replies(vec![fail("MCP server \"etiage\" does not exist")]);
        let outcome = Installer::with_runner(script)
            .remove(Harness::Amp, "etiage")
            .unwrap();
        assert_eq!(outcome, Outcome::NotInstalled);
    }

    #[test]
    fn removing_a_server_the_harness_cannot_find_is_not_an_error() {
        let script =
            Scripted::replies(vec![fail("No MCP server named 'etiage' in project config")]);
        let outcome = Installer::with_runner(script)
            .scope(Scope::Project)
            .remove(Harness::Grok, "etiage")
            .unwrap();
        assert_eq!(outcome, Outcome::NotInstalled);
    }

    #[test]
    fn debug_output_redacts_header_and_env_values() {
        let server = Server::http("etiage", "http://127.0.0.1:47113/mcp")
            .unwrap()
            .header("Authorization", "Bearer secret")
            .unwrap();
        let text = format!("{server:?}");
        assert!(!text.contains("secret"), "{text}");
        assert!(text.contains("Authorization=***"), "{text}");
    }

    #[test]
    fn invocation_debug_redacts_the_values_after_secret_flags() {
        let server = Server::http("etiage", "http://127.0.0.1:47113/mcp")
            .unwrap()
            .header("Authorization", "Bearer secret")
            .unwrap();
        let invocation = Installer::new()
            .install_command(Harness::ClaudeCode, &server)
            .unwrap();
        let text = format!("{invocation:?}");
        assert!(!text.contains("secret"), "{text}");
        assert!(text.contains("--header"), "{text}");
        assert!(text.contains("***"), "{text}");
    }

    #[test]
    fn a_name_that_looks_like_a_flag_is_rejected() {
        let error = Server::http("-rf", "http://127.0.0.1/mcp").unwrap_err();
        assert!(matches!(error, Error::Invalid { .. }), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn available_finds_a_program_on_path_or_at_a_path_and_misses_the_rest() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("mcp-install-avail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("fake-harness");
        std::fs::write(&fake, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();

        let installer = Installer::with_runner(Scripted::default())
            .program(Harness::Vibe, &fake)
            .program(Harness::Gemini, "mcp-install-no-such-program");
        assert!(installer.available(Harness::Vibe));
        assert!(!installer.available(Harness::Gemini));
        // A bare name that is on PATH, like `sh`; every other harness points
        // at a program that does not exist.
        let mut installer = Installer::with_runner(Scripted::default()).program(Harness::Pi, "sh");
        for harness in Harness::ALL {
            if *harness != Harness::Pi {
                installer = installer.program(*harness, "mcp-install-no-such-program");
            }
        }
        assert!(installer.available(Harness::Pi));

        let found = installer.available_harnesses();
        assert_eq!(found, vec![Harness::Pi]);

        std::fs::remove_dir_all(&dir).unwrap();
    }
}

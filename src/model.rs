//! The server to install, and the harness that should receive it.
//!
//! Values are checked at construction. A [`Server`] that exists can be passed
//! to a harness without a second round of string cleaning.

use crate::{Error, Result};

/// Which harness CLI to call.
///
/// The program name is the one on `PATH`; [`Harness::program`] lists the
/// mapping. [`crate::Installer::program`] replaces it, which is how tests
/// point at a fake binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Harness {
    /// Claude Code. `claude mcp`.
    ClaudeCode,
    /// Codex. `codex mcp`.
    Codex,
    /// pi. `pi mcp`.
    Pi,
    /// Grok. `grok mcp`.
    Grok,
    /// OpenCode. `opencode mcp`. It can add a server and has no remove command.
    OpenCode,
    /// Mistral Vibe. `vibe mcp`. User configuration only.
    Vibe,
    /// Gemini CLI. `gemini mcp`.
    Gemini,
    /// Cline CLI. `cline mcp`. User configuration only.
    Cline,
    /// Amp (Sourcegraph). `amp mcp`.
    Amp,
    /// Amazon Q Developer CLI. `q mcp`. Stdio servers only: `q mcp add` has
    /// no URL or header flags, remote servers need the config file.
    AmazonQ,
}

impl Harness {
    /// Every harness variant, for detection sweeps with
    /// [`crate::Installer::available_harnesses`].
    pub const ALL: &'static [Harness] = &[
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
    ];

    /// The executable name on `PATH`.
    pub const fn program(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude",
            Self::Codex => "codex",
            Self::Pi => "pi",
            Self::Grok => "grok",
            Self::OpenCode => "opencode",
            Self::Vibe => "vibe",
            Self::Gemini => "gemini",
            Self::Cline => "cline",
            Self::Amp => "amp",
            Self::AmazonQ => "q",
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        self.program()
    }
}

impl std::fmt::Display for Harness {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// Where the harness should write the server.
///
/// Not every harness has every scope. Asking for one it does not implement
/// returns [`Error::Unsupported`] instead of writing somewhere else.
///
/// [`Scope::User`] is the default on purpose. The process working directory
/// is a poor place to drop a project server just because a library was called
/// from a build script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum Scope {
    /// The person's configuration, shared by every project.
    #[default]
    User,
    /// The project in [`crate::Installer::current_dir`], or the process
    /// working directory when that is unset.
    Project,
    /// Claude Code only. This project, for this person, not the committed
    /// `.mcp.json`.
    Local,
}

/// What the call changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Outcome {
    /// The server was not there and now it is.
    Installed,
    /// The harness replaced the previous definition of the same name.
    ///
    /// pi says so. Grok and OpenCode update in place and still report a plain
    /// add, which stays [`Outcome::Installed`].
    Replaced,
    /// The server was already defined and the call left it untouched.
    ///
    /// Claude Code errors on a second add. Codex is checked with `mcp get`
    /// first, so an existing server is not rewritten.
    AlreadyInstalled,
    /// A remove call deleted the server.
    Removed,
    /// A remove call found nothing under that name in the requested scope.
    NotInstalled,
}

impl std::fmt::Display for Outcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Installed => "installed",
            Self::Replaced => "replaced",
            Self::AlreadyInstalled => "already installed",
            Self::Removed => "removed",
            Self::NotInstalled => "not installed",
        })
    }
}

/// One MCP server, either a streamable HTTP endpoint or a stdio process.
///
/// Header values and environment values are redacted in [`Debug`] output.
/// They still appear on the command line of the harness, because that is how
/// those CLIs accept them.
#[derive(Clone, PartialEq, Eq)]
pub struct Server {
    name: String,
    transport: Transport,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Transport {
    Http {
        url: String,
        headers: Vec<Header>,
    },
    Stdio {
        command: String,
        args: Vec<String>,
        env: Vec<Pair>,
    },
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Header {
    name: String,
    value: String,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Pair {
    key: String,
    value: String,
}

impl Server {
    /// A streamable HTTP server. `url` must start with `http://` or `https://`.
    pub fn http(name: impl Into<String>, url: impl Into<String>) -> Result<Self> {
        let name = name.into();
        let url = url.into();
        validate_name(&name)?;
        validate_url(&url)?;
        Ok(Self {
            name,
            transport: Transport::Http {
                url,
                headers: Vec::new(),
            },
        })
    }

    /// A server the harness launches as a process.
    ///
    /// `command` and `args` are separate arguments. They are passed after
    /// `--`, so a flag meant for the server is not read by the harness.
    pub fn stdio(
        name: impl Into<String>,
        command: impl Into<String>,
        args: impl IntoIterator<Item = impl Into<String>>,
    ) -> Result<Self> {
        let name = name.into();
        let command = command.into();
        validate_name(&name)?;
        validate_token(&command, "command")?;
        let args = args
            .into_iter()
            .map(|a| {
                let arg = a.into();
                validate_token(&arg, "argument")?;
                Ok(arg)
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            name,
            transport: Transport::Stdio {
                command,
                args,
                env: Vec::new(),
            },
        })
    }

    /// An HTTP header. Only meaningful for an HTTP server.
    ///
    /// Codex has no header flag. Installing an HTTP server that carries
    /// headers into Codex returns [`Error::Unsupported`].
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Result<Self> {
        let header = Header::new(name, value)?;
        match &mut self.transport {
            Transport::Http { headers, .. } => headers.push(header),
            Transport::Stdio { .. } => {
                return Err(Error::invalid(
                    "HTTP headers do not apply to a stdio server",
                ));
            }
        }
        Ok(self)
    }

    /// An environment variable for a stdio server.
    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Result<Self> {
        let pair = Pair::env(key, value)?;
        match &mut self.transport {
            Transport::Stdio { env, .. } => env.push(pair),
            Transport::Http { .. } => {
                return Err(Error::invalid(
                    "environment variables do not apply to an HTTP server",
                ));
            }
        }
        Ok(self)
    }

    /// The name the harness will use as the server key.
    pub fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn transport(&self) -> &Transport {
        &self.transport
    }
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.transport {
            Transport::Http { url, headers } => f
                .debug_struct("Server")
                .field("name", &self.name)
                .field("url", url)
                .field(
                    "headers",
                    &headers
                        .iter()
                        .map(|h| format!("{}=***", h.name))
                        .collect::<Vec<_>>(),
                )
                .finish(),
            Transport::Stdio { command, args, env } => f
                .debug_struct("Server")
                .field("name", &self.name)
                .field("command", command)
                .field("args", args)
                .field(
                    "env",
                    &env.iter()
                        .map(|e| format!("{}=***", e.key))
                        .collect::<Vec<_>>(),
                )
                .finish(),
        }
    }
}

impl Header {
    fn new(name: impl Into<String>, value: impl Into<String>) -> Result<Self> {
        let name = name.into();
        let value = value.into();
        if name.is_empty()
            || name.contains([':', '='])
            || name.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            // '=' is rejected too: pi, vibe and amp serialize headers as
            // NAME=VALUE, where a name containing '=' would be ambiguous.
            return Err(Error::invalid(
                "a header name must be a single token without a colon or '='",
            ));
        }
        if value.chars().any(|c| c.is_control()) {
            return Err(Error::invalid(
                "a header value must not contain control characters",
            ));
        }
        Ok(Self { name, value })
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn value(&self) -> &str {
        &self.value
    }
}

impl Pair {
    fn env(key: impl Into<String>, value: impl Into<String>) -> Result<Self> {
        let key = key.into();
        let value = value.into();
        let mut chars = key.chars();
        let Some(first) = chars.next() else {
            return Err(Error::invalid("an environment variable name is empty"));
        };
        if !(first.is_ascii_alphabetic() || first == '_')
            || chars.any(|c| !(c.is_ascii_alphanumeric() || c == '_'))
        {
            return Err(Error::invalid(
                "an environment variable name must be an ASCII identifier",
            ));
        }
        if value.chars().any(|c| c.is_control()) {
            return Err(Error::invalid(
                "an environment variable value must not contain control characters",
            ));
        }
        Ok(Self { key, value })
    }

    pub(crate) fn assignment(&self) -> String {
        format!("{}={}", self.key, self.value)
    }
}

pub(crate) fn validate_name(name: &str) -> Result<()> {
    if name.is_empty() {
        return Err(Error::invalid("the server name is empty"));
    }
    if name.starts_with('-') {
        return Err(Error::invalid("the server name must not start with '-'"));
    }
    if name.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(Error::invalid(
            "the server name must not contain whitespace or control characters",
        ));
    }
    Ok(())
}

fn validate_url(url: &str) -> Result<()> {
    let Some(rest) = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
    else {
        return Err(Error::invalid(
            "the MCP URL must start with http:// or https://",
        ));
    };
    // The authority (host) must be non-empty: "http://" alone is not a server.
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return Err(Error::invalid("the MCP URL must have a host"));
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(Error::invalid(
            "the MCP URL must not contain whitespace or control characters",
        ));
    }
    Ok(())
}

fn validate_token(value: &str, what: &str) -> Result<()> {
    if value.is_empty() {
        return Err(Error::invalid(format!("the {what} is empty")));
    }
    if value.chars().any(|c| c.is_control()) {
        return Err(Error::invalid(format!(
            "the {what} must not contain control characters"
        )));
    }
    Ok(())
}

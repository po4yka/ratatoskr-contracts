//! Where a repository is on GitHub, as a name and never as a URL.

use ratatoskr_identifiers::wire_string_newtype;

wire_string_newtype! {
    /// Login of the GitHub user or organization that owns a repository. Letters, digits, `_` and
    /// `-`, and the first character is a letter or a digit.
    pub struct GitHubOwnerLogin {
        pattern  = r"^[A-Za-z0-9][A-Za-z0-9_-]{0,38}$",
        max_len  = 39,
        examples = ["example-owner"],
    }
}

wire_string_newtype! {
    /// Name of a GitHub repository without its owner. Letters, digits, `.`, `_` and `-`, and never
    /// `.` or `..`.
    pub struct GitHubRepositoryName {
        pattern  = r"^(?:[A-Za-z0-9_-][A-Za-z0-9._-]{0,99}|\.[A-Za-z0-9_-][A-Za-z0-9._-]{0,98}|\.\.[A-Za-z0-9._-]{1,98})$",
        max_len  = 100,
        examples = ["repository", ".github"],
    }
}

/// The current name of a repository on github.com.
///
/// It is not an identity: a repository can be renamed, and another one can take its old name. It is
/// no URL on purpose. The consumer builds `https://github.com/<owner>/<name>.git` itself, so a
/// message cannot point Git at another host.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct GitHubRepositorySource {
    /// Login of the user or organization that owns the repository. Required.
    pub owner: GitHubOwnerLogin,

    /// Name of the repository without its owner. Required.
    pub name: GitHubRepositoryName,
}

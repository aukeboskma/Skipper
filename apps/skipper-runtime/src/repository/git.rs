//! The git repository: fetch one branch and read files from it, with the program `git`.
//!
//! There is never a working copy. Files are read out of the commit itself, so a link in the
//! repository cannot point at a file of this server, and nothing in it is ever run.

use serde::Serialize;
use std::ffi::OsString;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::time::Duration;
use tokio::process::Command;

/// Certificates that this server trusts, and the one of the servers of Skipper itself, which
/// also signs for the git server of the plant.
const SYSTEM_CA: &str = "/etc/ssl/certs/ca-certificates.crt";
const FLEET_CA: &str = "/etc/skipper-tls/ca.crt";
const FETCH: Duration = Duration::from_secs(15 * 60);
const READ: Duration = Duration::from_secs(60);
/// Largest file that is read.
const MAX_FILE: u64 = 64 * 1024 * 1024;
const FETCHED: &str = "refs/skipper/fetched";

/// Lines of git and ssh that say nothing about what is wrong.
const NOISE: &[&str] = &[
    "Permanently added",
    "Please make sure you have the correct access rights",
    "and the repository exists.",
];

/// What went wrong. The screen has a text in plain words for every `code`.
#[derive(Debug, Clone, Serialize)]
pub struct Failure {
    pub code: &'static str,
    pub errors: Vec<String>,
}

impl Failure {
    pub fn new(code: &'static str, error: impl ToString) -> Failure {
        Failure {
            code,
            errors: vec![error.to_string()],
        }
    }
}

/// Where the repository is and how to get in.
#[derive(Default, Clone)]
pub struct Access {
    pub url: String,
    /// Empty: the main branch of the repository.
    pub branch: String,
    pub user: String,
    pub password: String,
    /// For an address with SSH, in the format of OpenSSH.
    pub private_key: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Commit {
    pub id: String,
    pub at: chrono::DateTime<chrono::Utc>,
    pub author: String,
    pub title: String,
}

pub struct File {
    pub path: String,
    id: String,
    size: u64,
}

/// `https` or `ssh`; the reason when the address cannot be used.
pub fn check_url(url: &str) -> Result<&'static str, &'static str> {
    if url.is_empty() || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("url");
    }
    let host_ok = |h: &str| !h.is_empty() && !h.starts_with('-');
    if let Some(rest) = url.strip_prefix("https://") {
        let (host, path) = rest.split_once('/').ok_or("url")?;
        if host.contains('@') {
            // It would be readable for everybody who opens the page.
            return Err("url_password");
        }
        return if host_ok(host) && !path.is_empty() {
            Ok("https")
        } else {
            Err("url")
        };
    }
    let (login, path) = match url.strip_prefix("ssh://") {
        Some(rest) => rest.split_once('/').ok_or("url")?,
        None if url.contains("://") => return Err("url"),
        None => url.split_once(':').ok_or("url")?,
    };
    let (user, host) = login.split_once('@').unwrap_or(("git", login));
    if user.contains(':') {
        return Err("url_password");
    }
    let ok = host_ok(user) && host_ok(host) && !host.contains('/') && !path.is_empty();
    if ok && !path.starts_with('-') && !path.starts_with(':') {
        Ok("ssh")
    } else {
        Err("url")
    }
}

pub fn check_branch(branch: &str) -> bool {
    let known = |c: char| c.is_alphanumeric() || "._/-+#".contains(c);
    !branch.starts_with(['-', '/']) && !branch.contains("..") && branch.chars().all(known)
}

/// A folder in the repository, without slashes around it.
pub fn check_folder(folder: &str) -> bool {
    folder.is_empty()
        || folder.split('/').all(|p| !matches!(p, "" | "." | ".."))
            && !folder.chars().any(char::is_control)
}

fn quoted(p: &Path) -> String {
    format!("'{}'", p.to_string_lossy().replace('\'', r"'\''"))
}

fn private_file(path: &Path, text: &str) -> std::io::Result<()> {
    let _ = std::fs::remove_file(path);
    let mut o = std::fs::OpenOptions::new();
    let mut f = o.write(true).create_new(true).mode(0o600).open(path)?;
    f.write_all(text.as_bytes())
}

/// Removes the key as soon as git is done with it.
struct KeyFile(PathBuf);

impl Drop for KeyFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub struct Git {
    dir: PathBuf,
}

impl Git {
    pub fn new(dir: &Path) -> Git {
        Git {
            dir: dir.to_path_buf(),
        }
    }

    fn command(&self) -> Command {
        let mut c = Command::new("git");
        c.arg("--git-dir").arg(self.dir.join("git"));
        c.current_dir(&self.dir)
            .env("HOME", &self.dir)
            .env("LC_ALL", "C")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env(
                "GIT_ALLOW_PROTOCOL",
                if cfg!(test) { "file" } else { "https:ssh" },
            )
            .stdin(Stdio::null())
            .kill_on_drop(true);
        c
    }

    async fn run(&self, mut c: Command, limit: Duration) -> Result<Output, Failure> {
        let out = match tokio::time::timeout(limit, c.output()).await {
            Err(_) => return Err(Failure::new("timeout", "git takes too long")),
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(Failure::new(
                    "no_git",
                    "git is not installed on this server",
                ))
            }
            Ok(Err(e)) => return Err(Failure::new("git", e)),
            Ok(Ok(o)) => o,
        };
        if out.status.success() {
            return Ok(out);
        }
        let text = String::from_utf8_lossy(&out.stderr);
        Err(Failure {
            code: reason(&text),
            errors: text
                .lines()
                .filter(|l| !l.trim().is_empty() && !NOISE.iter().any(|n| l.contains(n)))
                .take(6)
                .map(|l| l.chars().take(300).collect())
                .collect(),
        })
    }

    async fn ask(&self, args: &[&str]) -> Result<Vec<u8>, Failure> {
        let mut c = self.command();
        c.args(args);
        Ok(self.run(c, READ).await?.stdout)
    }

    /// Forget what was fetched and which server that was.
    pub async fn forget(&self) {
        let _ = tokio::fs::remove_dir_all(&self.dir).await;
    }

    /// The newest commit of the branch.
    pub async fn fetch(&self, a: &Access) -> Result<Commit, Failure> {
        let disk = |e: std::io::Error| Failure::new("disk", e);
        std::fs::create_dir_all(&self.dir).map_err(disk)?;
        if !self.dir.join("git/HEAD").exists() {
            self.ask(&["init", "-q", "--bare"]).await?;
        }
        let mut c = self.command();
        let mut settings: Vec<(OsString, OsString)> = Vec::new();
        if let Some(rest) = a.url.strip_prefix("https://") {
            if !a.password.is_empty() {
                // Only for this server, also when it sends git on to another one. The password
                // goes in the environment: everybody can see the arguments of a program.
                let host = rest.split('/').next().unwrap_or_default();
                settings.push((
                    format!("credential.https://{host}.helper").into(),
                    r#"!f() { echo "username=$SKIPPER_GIT_USER"; echo "password=$SKIPPER_GIT_PASSWORD"; }; f"#.into(),
                ));
                let user = if a.user.is_empty() { "git" } else { &a.user };
                c.env("SKIPPER_GIT_USER", user)
                    .env("SKIPPER_GIT_PASSWORD", &a.password);
            }
            if let Ok(own) = std::fs::read_to_string(FLEET_CA) {
                let all = std::fs::read_to_string(SYSTEM_CA).unwrap_or_default();
                let file = self.dir.join("ca.crt");
                std::fs::write(&file, format!("{all}\n{own}")).map_err(disk)?;
                settings.push(("http.sslCAInfo".into(), file.into()));
            }
        }
        for (i, (k, v)) in settings.iter().enumerate() {
            c.env(format!("GIT_CONFIG_KEY_{i}"), k)
                .env(format!("GIT_CONFIG_VALUE_{i}"), v);
        }
        c.env("GIT_CONFIG_COUNT", settings.len().to_string());
        let key = KeyFile(self.dir.join("key"));
        if !a.private_key.is_empty() {
            private_file(&key.0, &a.private_key).map_err(disk)?;
        }
        let ssh = format!(
            "ssh -F /dev/null -i {} -o IdentitiesOnly=yes -o BatchMode=yes -o ConnectTimeout=20 \
             -o StrictHostKeyChecking=accept-new -o UserKnownHostsFile={}",
            quoted(&key.0),
            quoted(&self.dir.join("known_hosts"))
        );
        let from = match a.branch.as_str() {
            "" => "HEAD".to_string(),
            b => format!("refs/heads/{b}"),
        };
        c.env("GIT_SSH_COMMAND", ssh)
            .args(["fetch", "-q", "--depth=1", "--no-tags", "--force", "--"])
            .arg(&a.url)
            .arg(format!("+{from}:{FETCHED}"));
        self.run(c, FETCH).await?;
        let line = self
            .ask(&["log", "-1", "--format=%H%x00%ct%x00%an%x00%s", FETCHED])
            .await?;
        let line = String::from_utf8_lossy(&line);
        let mut part = line.trim_end().split('\0').map(String::from);
        let mut next = || part.next().unwrap_or_default();
        let id = next();
        let at = next().parse().ok();
        Ok(Commit {
            id,
            at: at
                .and_then(|s| chrono::DateTime::from_timestamp(s, 0))
                .unwrap_or_default(),
            author: next(),
            title: next(),
        })
    }

    /// The JSON files in `folder` and everything below it.
    pub async fn files(&self, commit: &str, folder: &str) -> Result<Vec<File>, Failure> {
        let tree = format!("{commit}:{folder}");
        let list = self.ask(&["ls-tree", "-r", "-l", "-z", &tree]).await;
        let list = list.map_err(|f| match f.code {
            "git" => Failure {
                code: "folder",
                ..f
            },
            _ => f,
        })?;
        let mut out = Vec::new();
        for entry in String::from_utf8_lossy(&list).split('\0') {
            let Some((head, path)) = entry.split_once('\t') else {
                continue;
            };
            // Mode, type, id, size. A link (120000) is not a file.
            let head: Vec<&str> = head.split_whitespace().collect();
            let [mode, "blob", id, size] = head[..] else {
                continue;
            };
            if mode == "120000" || !path.to_lowercase().ends_with(".json") {
                continue;
            }
            out.push(File {
                path: path.to_string(),
                id: id.to_string(),
                size: size.parse().unwrap_or(u64::MAX),
            });
        }
        Ok(out)
    }

    pub async fn read(&self, f: &File) -> Result<Vec<u8>, Failure> {
        if f.size > MAX_FILE {
            let max = MAX_FILE >> 20;
            return Err(Failure::new(
                "content",
                format!("{}: larger than {max} MB", f.path),
            ));
        }
        self.ask(&["cat-file", "blob", &f.id]).await
    }
}

/// Which text the screen shows with an error of git.
fn reason(text: &str) -> &'static str {
    let has = |l: &[&str]| l.iter().any(|x| text.contains(x));
    if has(&[
        "REMOTE HOST IDENTIFICATION HAS CHANGED",
        "Host key verification failed",
    ]) {
        "host_key"
    } else if has(&[
        "Permission denied",
        "Authentication failed",
        "could not read Username",
        "could not read Password",
    ]) {
        "login"
    } else if has(&["couldn't find remote ref"]) {
        "branch"
    } else if has(&["ertificate"]) {
        "certificate"
    } else if has(&[
        "Could not resolve",
        "Connection refused",
        "Connection timed out",
        "Connection closed",
        "Failed to connect",
        "Network is unreachable",
        "No route to host",
        "CONNECT tunnel",
    ]) {
        "network"
    } else if has(&["not found", "does not appear to be a git repository"]) {
        "not_found"
    } else {
        "git"
    }
}

/// A new key: (private, public).
pub async fn new_key(dir: &Path, comment: &str) -> Result<(String, String), Failure> {
    let disk = |e: std::io::Error| Failure::new("disk", e);
    std::fs::create_dir_all(dir).map_err(disk)?;
    let (file, public) = (KeyFile(dir.join("new")), KeyFile(dir.join("new.pub")));
    for f in [&file, &public] {
        let _ = std::fs::remove_file(&f.0);
    }
    let made = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", comment, "-f"])
        .arg(&file.0)
        .stdin(Stdio::null())
        .output()
        .await;
    match made {
        Ok(o) if o.status.success() => {}
        Ok(o) => return Err(Failure::new("git", String::from_utf8_lossy(&o.stderr))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(Failure::new(
                "no_git",
                "ssh-keygen is not installed on this server",
            ))
        }
        Err(e) => return Err(Failure::new("git", e)),
    }
    let read = |p: &Path| std::fs::read_to_string(p).map_err(disk);
    Ok((read(&file.0)?, read(&public.0)?.trim().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        for (url, kind) in [
            ("https://git.example.com/a/b.git", "https"),
            ("https://192.0.2.7:3000/a/b", "https"),
            ("git@git.example.com:a/b.git", "ssh"),
            ("ssh://git@git.example.com:2222/a/b.git", "ssh"),
        ] {
            assert_eq!(check_url(url), Ok(kind), "{url}");
        }
        for url in [
            "",
            "/etc",
            "file:///etc",
            "http://git.example.com/a",
            "https://git.example.com",
            "ext::sh -c x",
            "ext::sh",
            "-oProxyCommand=x:a",
            "git@-oProxyCommand=x:a",
            "ssh://-oProxyCommand=x/a",
            "a b:c",
        ] {
            assert!(check_url(url).is_err(), "{url}");
        }
        assert_eq!(check_url("https://me:pw@host/a"), Err("url_password"));
    }

    #[test]
    fn branches_and_folders() {
        assert!(check_branch("") && check_branch("feature/tank-1"));
        assert!(!check_branch("--upload-pack=x") && !check_branch("a:b") && !check_branch("a..b"));
        assert!(check_folder("") && check_folder("export/line 1"));
        for f in ["../x", "a/../b", "/a", "a/", "a//b"] {
            assert!(!check_folder(f), "{f}");
        }
    }

    #[test]
    fn reasons() {
        for (text, code) in [
            ("git@x: Permission denied (publickey).", "login"),
            ("fatal: couldn't find remote ref refs/heads/x", "branch"),
            (
                "fatal: unable to access: Could not resolve host: x",
                "network",
            ),
            ("server certificate verification failed", "certificate"),
            ("remote: Repository not found.", "not_found"),
            ("something else", "git"),
        ] {
            assert_eq!(reason(text), code, "{text}");
        }
    }
}

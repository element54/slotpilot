//! The check for a new version, only when an administrator asks for it on
//! the service page: which finished versions newer than this one GitHub
//! lists, what changed in them and the packages for this system.
//!
//! The one request goes to a fixed address and carries nothing about the
//! installation or its users. SlotPilot only offers the links; it neither
//! downloads nor installs anything. The answer is kept in memory for
//! [`KEPT`], so that repeated clicks ask GitHub once.

use std::cmp::Reverse;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Where the releases are published. Links to anywhere else are not shown.
const REPOSITORY: &str = "https://github.com/element54/slotpilot";
/// The newest releases, pre-releases included, without a login.
const RELEASES_URL: &str = "https://api.github.com/repos/element54/slotpilot/releases?per_page=100";
/// Says only which program asks, not which version of it.
const USER_AGENT: &str = "SlotPilot";
/// How long the whole request may take.
const TIMEOUT: Duration = Duration::from_secs(20);
/// The largest answer read.
const MAX_ANSWER_BYTES: u64 = 16 * 1024 * 1024;
/// How long an answer is used before GitHub is asked again.
const KEPT: Duration = Duration::from_secs(10 * 60);
/// The checksums of a release's files.
const CHECKSUMS: &str = "SHA256SUMS";

/// Why the check failed; the log has the details.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckError {
    /// No connection to GitHub, or none in time.
    Unreachable,
    /// GitHub refuses to answer, as after too many requests.
    Refused,
    /// The answer is not what is expected.
    Unreadable,
}

/// How SlotPilot was installed, as far as its files tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = Installation)]
pub enum Installation {
    /// With the Windows installer.
    WindowsSetup,
    /// Unpacked from the archive for Windows or Linux.
    Archive,
    AppImage,
    /// The Debian package of the service alone.
    Deb,
    /// The Debian packages of the service and the desktop's tray.
    DebDesktop,
    /// The Arch Linux package, which is built from the source.
    Arch,
}

/// What kind of package a file of a release is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = UpdatePackageKind)]
pub enum PackageKind {
    WindowsSetup,
    /// To unpack, for Windows or Linux.
    Archive,
    AppImage,
    /// The Debian package of the service.
    Deb,
    /// The Debian package of the desktop's tray, which needs the one of
    /// the service in the same version.
    DebDesktop,
}

/// A package of the newest version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = UpdatePackage)]
pub struct Package {
    pub kind: PackageKind,
    /// The file's name.
    pub name: String,
    /// Where to download it, on github.com.
    pub url: String,
    pub size_bytes: u64,
}

/// A finished version newer than the one running.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = UpdateRelease)]
pub struct NewRelease {
    /// The version (SemVer, without a pre-release).
    #[schema(example = "1.2.3")]
    pub version: String,
    /// When it was published, in UTC (RFC 3339).
    pub published_at: String,
    /// What changed: Markdown, in English.
    pub notes: String,
    /// Its page on github.com.
    pub url: String,
}

/// What the check for a new version found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct UpdateCheck {
    /// The version running.
    pub current: String,
    /// The finished versions newer than it, the newest first; empty if
    /// there is none.
    pub releases: Vec<NewRelease>,
    /// How SlotPilot was installed; `null` if that is not known for sure.
    #[schema(required = true)]
    pub installation: Option<Installation>,
    /// The packages of the newest version that update this installation, or
    /// every one for the service's system if `installation` is `null`.
    /// Empty if the version has none that fits.
    pub packages: Vec<Package>,
    /// The checksums of the newest version's files, if it has them.
    #[schema(required = true)]
    pub checksums_url: Option<String>,
}

/// The system the service runs on, as Rust names it.
#[derive(Debug, Clone, Copy)]
struct System {
    os: &'static str,
    arch: &'static str,
}

/// A release as GitHub describes it.
#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    html_url: String,
    published_at: Option<String>,
    body: Option<String>,
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    size: u64,
    browser_download_url: String,
}

/// `MAJOR.MINOR.PATCH`; a finished version is nothing more.
type Finished = (u64, u64, u64);

/// `text` as a finished version: three numbers, without a pre-release or
/// build suffix.
fn finished(text: &str) -> Option<Finished> {
    let mut numbers = text.split('.').map(|part| {
        let plain = part.bytes().all(|byte| byte.is_ascii_digit())
            && (part == "0" || !part.starts_with('0'));
        plain.then(|| part.parse().ok()).flatten()
    });
    let version = (numbers.next()??, numbers.next()??, numbers.next()??);
    numbers.next().is_none().then_some(version)
}

/// Whether the finished version `candidate` comes after `current`, which
/// may be a pre-release: that sorts before its finished version (SemVer).
fn is_newer(candidate: Finished, current: &str) -> bool {
    let current = current.split('+').next().unwrap_or_default();
    let (number, prerelease) = match current.split_once('-') {
        Some((number, _)) => (number, true),
        None => (current, false),
    };
    finished(number).is_some_and(|number| candidate > number || candidate == number && prerelease)
}

/// Whether `text` is a time as GitHub writes it, `2026-12-20T16:50:07Z`.
fn is_time(text: &str) -> bool {
    text.len() == 20
        && text
            .bytes()
            .zip(b"0000-00-00T00:00:00Z")
            .all(|(byte, form)| match form {
                b'0' => byte.is_ascii_digit(),
                _ => byte == *form,
            })
}

/// The finished versions in GitHub's answer that are newer than `current`,
/// the newest first.
fn newer_releases(
    answer: &[u8],
    current: &str,
) -> Result<Vec<(Finished, GithubRelease)>, CheckError> {
    let unreadable = |detail: String| {
        tracing::warn!("cannot read GitHub's list of versions: {detail}");
        CheckError::Unreadable
    };
    let all: Vec<GithubRelease> =
        serde_json::from_slice(answer).map_err(|error| unreadable(error.to_string()))?;
    let mut newer: Vec<_> = all
        .into_iter()
        .filter(|release| !release.draft && !release.prerelease)
        .filter_map(|release| {
            let version = finished(release.tag_name.strip_prefix('v')?)?;
            is_newer(version, current).then_some((version, release))
        })
        .collect();
    newer.sort_by_key(|(version, _)| Reverse(*version));
    for (_, release) in &newer {
        let tag = &release.tag_name;
        // Leaving such a version out would claim there is none.
        if release.html_url != format!("{REPOSITORY}/releases/tag/{tag}") {
            return Err(unreadable(format!("{tag} has its page elsewhere")));
        }
        if !release.published_at.as_deref().is_some_and(is_time) {
            return Err(unreadable(format!("{tag} has no time")));
        }
    }
    Ok(newer)
}

/// The packages a release has for `system`, by the names the release
/// workflow gives them.
fn package_names(version: &str, system: System) -> Vec<(PackageKind, String)> {
    let arch = system.arch;
    match (system.os, arch) {
        ("windows", "x86_64") => vec![
            (
                PackageKind::WindowsSetup,
                format!("SlotPilot-{version}-windows-x86_64-setup.exe"),
            ),
            (
                PackageKind::Archive,
                format!("slotpilot-v{version}-x86_64-pc-windows-msvc.zip"),
            ),
        ],
        ("linux", "x86_64" | "aarch64") => {
            let debian = if arch == "x86_64" { "amd64" } else { "arm64" };
            vec![
                (
                    PackageKind::DebDesktop,
                    format!("slotpilot-desktop_{version}_{debian}.deb"),
                ),
                (
                    PackageKind::Deb,
                    format!("slotpilot_{version}_{debian}.deb"),
                ),
                (
                    PackageKind::AppImage,
                    format!("SlotPilot-{version}-{arch}.AppImage"),
                ),
                (
                    PackageKind::Archive,
                    format!("slotpilot-v{version}-{arch}-unknown-linux-gnu.tar.gz"),
                ),
            ]
        }
        // On macOS people build the app themselves.
        _ => Vec::new(),
    }
}

/// Whether a package of `kind` updates `installation`; every one may if
/// that is not known.
fn updates(kind: PackageKind, installation: Option<Installation>) -> bool {
    match installation {
        None => true,
        Some(Installation::WindowsSetup) => kind == PackageKind::WindowsSetup,
        Some(Installation::Archive) => kind == PackageKind::Archive,
        Some(Installation::AppImage) => kind == PackageKind::AppImage,
        Some(Installation::Deb) => kind == PackageKind::Deb,
        Some(Installation::DebDesktop) => {
            matches!(kind, PackageKind::Deb | PackageKind::DebDesktop)
        }
        Some(Installation::Arch) => false,
    }
}

/// The file `name` of `release`, if it lies where the release's files do.
fn asset<'a>(release: &'a GithubRelease, name: &str) -> Option<&'a GithubAsset> {
    let url = format!("{REPOSITORY}/releases/download/{}/{name}", release.tag_name);
    release
        .assets
        .iter()
        .find(|asset| asset.name == name && asset.browser_download_url == url)
}

/// What GitHub's `answer` means for the version `current` on `system`.
fn evaluate(
    answer: &[u8],
    current: &str,
    system: System,
    installation: Option<Installation>,
) -> Result<UpdateCheck, CheckError> {
    let newer = newer_releases(answer, current)?;
    let (packages, checksums_url) = match newer.first() {
        None => (Vec::new(), None),
        Some((_, newest)) => {
            let version = newest.tag_name.trim_start_matches('v');
            let packages = package_names(version, system)
                .into_iter()
                .filter(|(kind, _)| updates(*kind, installation))
                .filter_map(|(kind, name)| {
                    asset(newest, &name).map(|asset| Package {
                        kind,
                        name,
                        url: asset.browser_download_url.clone(),
                        size_bytes: asset.size,
                    })
                })
                .collect();
            let checksums = asset(newest, CHECKSUMS);
            (
                packages,
                checksums.map(|asset| asset.browser_download_url.clone()),
            )
        }
    };
    Ok(UpdateCheck {
        current: current.to_owned(),
        releases: newer
            .into_iter()
            .map(|(_, release)| NewRelease {
                version: release.tag_name.trim_start_matches('v').to_owned(),
                published_at: release.published_at.unwrap_or_default(),
                notes: release.body.unwrap_or_default(),
                url: release.html_url,
            })
            .collect(),
        installation,
        packages,
        checksums_url,
    })
}

/// How the service's program `exe` was installed, where its place and the
/// files a package puts there leave no doubt. `appdir` is where an AppImage
/// is mounted (`APPDIR`), which counts only if the program comes from it: a
/// terminal that is an AppImage hands the variable on too.
fn installation(
    os: &str,
    exe: &Path,
    appdir: Option<&Path>,
    exists: impl Fn(&Path) -> bool,
) -> Option<Installation> {
    let folder = exe.parent()?;
    if os == "windows" && exists(&folder.join("unins000.exe")) {
        return Some(Installation::WindowsSetup);
    }
    if os == "linux" {
        // Every path starts with an empty one. (`has_root` and not
        // `is_absolute`, so the tests of this also pass on Windows, where a
        // path without a drive is not absolute.)
        if appdir.is_some_and(|dir| dir.has_root() && exe.starts_with(dir)) {
            return Some(Installation::AppImage);
        }
        if folder == Path::new("/usr/bin") {
            let dpkg = |package: &str| {
                exists(&Path::new("/var/lib/dpkg/info").join(format!("{package}.list")))
            };
            return match (dpkg("slotpilot"), dpkg("slotpilot-desktop")) {
                (true, true) => Some(Installation::DebDesktop),
                (true, false) => Some(Installation::Deb),
                (false, _) => {
                    exists(Path::new("/usr/share/licenses/slotpilot")).then_some(Installation::Arch)
                }
            };
        }
    }
    // As `packaging/build.sh` lays the archives out.
    let tray = if os == "windows" {
        "slotpilot-tray.exe"
    } else {
        "slotpilot-tray"
    };
    ["LICENSE", "README.md", "third-party", tray]
        .iter()
        .all(|name| exists(&folder.join(name)))
        .then_some(Installation::Archive)
}

/// How the program running was installed.
pub(crate) fn this_installation() -> Option<Installation> {
    let exe = std::env::current_exe().ok()?;
    let appdir = std::env::var_os("APPDIR").map(PathBuf::from);
    installation(std::env::consts::OS, &exe, appdir.as_deref(), Path::exists)
}

/// Asks GitHub for new versions; clones share the kept answer.
#[derive(Clone)]
pub struct UpdateChecker(Arc<Checker>);

struct Checker {
    agent: ureq::Agent,
    url: String,
    current: String,
    system: System,
    installation: Option<Installation>,
    /// The last answer. Held while GitHub is asked, so that clicks
    /// meanwhile wait for the same answer.
    kept: tokio::sync::Mutex<Option<(Instant, UpdateCheck)>>,
}

impl UpdateChecker {
    pub fn new() -> Self {
        // A stand-in for GitHub while developing; release builds have none.
        #[cfg(debug_assertions)]
        if let Ok(url) = std::env::var("SLOTPILOT_DEV_RELEASES_URL") {
            return Self::at(url, false, env!("CARGO_PKG_VERSION"));
        }
        Self::at(RELEASES_URL.to_owned(), true, env!("CARGO_PKG_VERSION"))
    }

    fn at(url: String, https_only: bool, current: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .tls_config(crate::https::tls())
            .https_only(https_only)
            // GitHub answers at this address itself; anywhere else is wrong.
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(TIMEOUT))
            .user_agent(USER_AGENT)
            .accept("application/vnd.github+json")
            .build()
            .new_agent();
        UpdateChecker(Arc::new(Checker {
            agent,
            url,
            current: current.to_owned(),
            system: System {
                os: std::env::consts::OS,
                arch: std::env::consts::ARCH,
            },
            // Now, not when asked: an update replaces the files under a
            // service that still runs.
            installation: this_installation(),
            kept: tokio::sync::Mutex::new(None),
        }))
    }

    /// The versions newer than this one.
    pub async fn check(&self) -> Result<UpdateCheck, CheckError> {
        let mut kept = self.0.kept.lock().await;
        if let Some((at, check)) = kept.as_ref()
            && at.elapsed() < KEPT
        {
            return Ok(check.clone());
        }
        let checker = self.0.clone();
        let check = tokio::task::spawn_blocking(move || {
            evaluate(
                &checker.fetch()?,
                &checker.current,
                checker.system,
                checker.installation,
            )
        })
        .await
        .map_err(|error| {
            tracing::error!("{error}");
            CheckError::Unreadable
        })??;
        *kept = Some((Instant::now(), check.clone()));
        Ok(check)
    }
}

impl Checker {
    /// GitHub's answer.
    fn fetch(&self) -> Result<Vec<u8>, CheckError> {
        let unreachable = |error: ureq::Error| {
            tracing::warn!("cannot ask GitHub for new versions: {error}");
            CheckError::Unreachable
        };
        let response = self.agent.get(&self.url).call().map_err(unreachable)?;
        match response.status().as_u16() {
            200 => {}
            status @ (403 | 429) => {
                tracing::warn!("GitHub refuses to list the versions: status {status}");
                return Err(CheckError::Refused);
            }
            status => {
                tracing::warn!("GitHub does not list the versions: status {status}");
                return Err(CheckError::Unreadable);
            }
        }
        response
            .into_body()
            .into_with_config()
            .limit(MAX_ANSWER_BYTES)
            .read_to_vec()
            .map_err(|error| match error {
                ureq::Error::BodyExceedsLimit(_) => {
                    tracing::warn!("GitHub's list of versions is too long");
                    CheckError::Unreadable
                }
                error => unreachable(error),
            })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Mutex;

    use serde_json::{Value, json};

    use super::*;

    /// Stands in for GitHub: gives every request the same answer.
    pub(crate) struct FakeGithub {
        url: String,
        /// Status (0: hang up) and body.
        answer: Arc<Mutex<(u16, String)>>,
        /// The requests that came, as sent.
        requests: Arc<Mutex<Vec<String>>>,
    }

    impl FakeGithub {
        pub(crate) fn start() -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/releases", listener.local_addr().unwrap());
            let answer = Arc::new(Mutex::new((200, "[]".to_owned())));
            let requests = Arc::new(Mutex::new(Vec::new()));
            let (answers, seen) = (answer.clone(), requests.clone());
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { return };
                    let mut request = Vec::new();
                    let mut byte = [0];
                    while !request.ends_with(b"\r\n\r\n")
                        && stream.read(&mut byte).unwrap_or(0) == 1
                    {
                        request.push(byte[0]);
                    }
                    seen.lock()
                        .unwrap()
                        .push(String::from_utf8(request).unwrap());
                    let (status, body) = answers.lock().unwrap().clone();
                    if status == 0 {
                        continue;
                    }
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status} Fake\r\nLocation: {REPOSITORY}\r\n\
                         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                }
            });
            FakeGithub {
                url,
                answer,
                requests,
            }
        }

        pub(crate) fn answers(&self, status: u16, body: &str) {
            *self.answer.lock().unwrap() = (status, body.to_owned());
        }

        /// How many requests came.
        pub(crate) fn asked(&self) -> usize {
            self.requests.lock().unwrap().len()
        }

        /// A checker of a SlotPilot `current` that asks here.
        pub(crate) fn checker(&self, current: &str) -> UpdateChecker {
            UpdateChecker::at(self.url.clone(), false, current)
        }
    }

    const FILES: [&str; 11] = [
        "SHA256SUMS",
        "SlotPilot-{}-aarch64.AppImage",
        "SlotPilot-{}-windows-x86_64-setup.exe",
        "SlotPilot-{}-x86_64.AppImage",
        "slotpilot-desktop_{}_amd64.deb",
        "slotpilot-desktop_{}_arm64.deb",
        "slotpilot-v{}-aarch64-unknown-linux-gnu.tar.gz",
        "slotpilot-v{}-x86_64-pc-windows-msvc.zip",
        "slotpilot-v{}-x86_64-unknown-linux-gnu.tar.gz",
        "slotpilot_{}_amd64.deb",
        "slotpilot_{}_arm64.deb",
    ];

    /// The release of `version` as GitHub lists it, with the files of 0.2.0.
    pub(crate) fn release(version: &str) -> Value {
        let assets: Vec<Value> = FILES
            .iter()
            .map(|file| {
                let name = file.replace("{}", version);
                let url = format!("{REPOSITORY}/releases/download/v{version}/{name}");
                json!({"name": name, "size": 1_000, "browser_download_url": url})
            })
            .collect();
        json!({
            "tag_name": format!("v{version}"),
            "name": format!("SlotPilot {version}"),
            "draft": false,
            "prerelease": false,
            "html_url": format!("{REPOSITORY}/releases/tag/v{version}"),
            "published_at": "2026-12-23T10:00:00Z",
            "body": format!("What {version} brings"),
            "assets": assets,
        })
    }

    const LINUX: System = System {
        os: "linux",
        arch: "x86_64",
    };

    fn checked(answer: &Value, current: &str) -> Result<UpdateCheck, CheckError> {
        evaluate(answer.to_string().as_bytes(), current, LINUX, None)
    }

    fn versions(answer: &Value, current: &str) -> Vec<String> {
        let check = checked(answer, current).unwrap();
        check.releases.into_iter().map(|r| r.version).collect()
    }

    /// The names of the packages offered.
    fn offered(os: &'static str, arch: &'static str, how: Option<Installation>) -> Vec<String> {
        let answer = json!([release("0.3.0")]).to_string();
        let check = evaluate(answer.as_bytes(), "0.2.0", System { os, arch }, how).unwrap();
        check.packages.into_iter().map(|p| p.name).collect()
    }

    #[test]
    fn the_links_are_those_of_the_repository() {
        assert_eq!(REPOSITORY, env!("CARGO_PKG_REPOSITORY"));
        assert!(RELEASES_URL.starts_with("https://api.github.com/repos/element54/slotpilot/"));
    }

    #[test]
    fn lists_every_newer_version_the_newest_first() {
        let all = json!([
            release("0.2.1"),
            release("0.10.0"),
            release("0.2.0"),
            release("0.9.0"),
            release("0.1.0")
        ]);
        assert_eq!(versions(&all, "0.2.0"), ["0.10.0", "0.9.0", "0.2.1"]);
        assert_eq!(versions(&all, "0.10.0"), [""; 0]);
        assert_eq!(versions(&all, "1.0.0"), [""; 0]);
        let newest = &checked(&all, "0.2.0").unwrap().releases[0];
        assert_eq!(newest.notes, "What 0.10.0 brings");
        assert_eq!(newest.published_at, "2026-12-23T10:00:00Z");
        assert_eq!(newest.url, format!("{REPOSITORY}/releases/tag/v0.10.0"));
    }

    #[test]
    fn never_offers_a_version_that_is_not_finished() {
        let mut marked = release("0.4.0");
        marked["prerelease"] = json!(true);
        let mut draft = release("0.5.0");
        draft["draft"] = json!(true);
        let all = json!([
            marked,
            draft,
            // Not marked as a pre-release, by mistake.
            release("0.6.0-rc.1"),
            release("0.6.0+build.7"),
            release("0.7"),
            release("0.7.0.1"),
            release("nightly"),
            release("0.3.0")
        ]);
        assert_eq!(versions(&all, "0.2.0"), ["0.3.0"]);
    }

    #[test]
    fn a_pre_release_is_offered_its_finished_version() {
        let all = json!([release("0.3.0"), release("0.2.0")]);
        assert_eq!(versions(&all, "0.3.0-rc.1"), ["0.3.0"]);
        assert_eq!(versions(&all, "0.3.0-rc.1+0123abc"), ["0.3.0"]);
        assert_eq!(versions(&all, "0.4.0-rc.1"), [""; 0]);
        assert_eq!(versions(&all, "0.3.0+0123abc"), [""; 0]);
    }

    #[test]
    fn offers_the_package_that_updates_the_installation() {
        use Installation::*;
        assert_eq!(
            offered("windows", "x86_64", Some(WindowsSetup)),
            ["SlotPilot-0.3.0-windows-x86_64-setup.exe"]
        );
        assert_eq!(
            offered("windows", "x86_64", Some(Archive)),
            ["slotpilot-v0.3.0-x86_64-pc-windows-msvc.zip"]
        );
        assert_eq!(
            offered("linux", "aarch64", Some(AppImage)),
            ["SlotPilot-0.3.0-aarch64.AppImage"]
        );
        assert_eq!(
            offered("linux", "aarch64", Some(Deb)),
            ["slotpilot_0.3.0_arm64.deb"]
        );
        // The tray's package takes the service's in the same version only.
        assert_eq!(
            offered("linux", "x86_64", Some(DebDesktop)),
            [
                "slotpilot-desktop_0.3.0_amd64.deb",
                "slotpilot_0.3.0_amd64.deb"
            ]
        );
        assert_eq!(
            offered("linux", "x86_64", Some(Archive)),
            ["slotpilot-v0.3.0-x86_64-unknown-linux-gnu.tar.gz"]
        );
        assert_eq!(offered("linux", "x86_64", Some(Arch)), [""; 0]);
    }

    #[test]
    fn offers_all_of_the_system_if_the_installation_is_not_known() {
        assert_eq!(offered("windows", "x86_64", None).len(), 2);
        let linux = offered("linux", "aarch64", None);
        assert_eq!(linux.len(), 4);
        assert!(
            linux
                .iter()
                .all(|name| name.contains("aarch64") || name.contains("arm64"))
        );
        assert_eq!(offered("macos", "aarch64", None), [""; 0]);
        assert_eq!(offered("linux", "riscv64", None), [""; 0]);
    }

    #[test]
    fn a_package_missing_or_elsewhere_is_not_offered() {
        let mut newest = release("0.3.0");
        let assets = newest["assets"].as_array_mut().unwrap();
        assets.retain(|asset| asset["name"] != "SlotPilot-0.3.0-x86_64.AppImage");
        for asset in assets {
            if asset["name"] == "slotpilot_0.3.0_amd64.deb" || asset["name"] == "SHA256SUMS" {
                asset["browser_download_url"] = json!("https://elsewhere.example/file");
            }
        }
        let check = checked(&json!([newest]), "0.2.0").unwrap();
        let kinds: Vec<_> = check.packages.iter().map(|package| package.kind).collect();
        assert_eq!(kinds, [PackageKind::DebDesktop, PackageKind::Archive]);
        assert_eq!(check.checksums_url, None);

        let check = checked(&json!([release("0.3.0")]), "0.2.0").unwrap();
        assert_eq!(
            check.checksums_url.unwrap(),
            format!("{REPOSITORY}/releases/download/v0.3.0/SHA256SUMS")
        );
    }

    #[test]
    fn an_answer_that_makes_no_sense_is_not_taken_for_up_to_date() {
        for answer in ["", "<html>", "{}", r#"[{"tag_name": "v0.3.0"}]"#] {
            assert_eq!(
                evaluate(answer.as_bytes(), "0.2.0", LINUX, None),
                Err(CheckError::Unreadable),
                "{answer}"
            );
        }
        for (key, value) in [
            (
                "html_url",
                "https://github.com/element54/slotpilot.example/releases/tag/v0.3.0",
            ),
            ("published_at", "yesterday"),
        ] {
            let mut odd = release("0.3.0");
            odd[key] = json!(value);
            assert_eq!(
                checked(&json!([odd]), "0.2.0"),
                Err(CheckError::Unreadable),
                "{key}"
            );
        }
    }

    #[test]
    fn knows_how_it_was_installed_by_the_files_around_it() {
        use Installation::*;
        let how = |os: &str, exe: &str, appdir: Option<&str>, files: &[&str]| {
            installation(os, Path::new(exe), appdir.map(Path::new), |path| {
                files.iter().any(|file| Path::new(file) == path)
            })
        };
        let service = "/usr/bin/slotpilot-server";
        let deb = "/var/lib/dpkg/info/slotpilot.list";
        let desktop = "/var/lib/dpkg/info/slotpilot-desktop.list";
        assert_eq!(how("linux", service, None, &[deb]), Some(Deb));
        assert_eq!(
            how("linux", service, None, &[deb, desktop]),
            Some(DebDesktop)
        );
        assert_eq!(
            how("linux", service, None, &["/usr/share/licenses/slotpilot"]),
            Some(Arch)
        );
        assert_eq!(how("linux", service, None, &[]), None);
        // Built by oneself beside an installed package.
        let own = "/home/anna/slotpilot/target/release/slotpilot-server";
        assert_eq!(how("linux", own, None, &[deb, desktop]), None);

        let mounted = "/tmp/.mount_SlotPi1/usr/bin/slotpilot-server";
        assert_eq!(
            how("linux", mounted, Some("/tmp/.mount_SlotPi1"), &[]),
            Some(AppImage)
        );
        // Started from a terminal that is an AppImage itself.
        assert_eq!(how("linux", service, Some("/tmp/.mount_Term"), &[]), None);
        assert_eq!(how("linux", service, Some(""), &[]), None);

        let archive = [
            "/opt/sp/LICENSE",
            "/opt/sp/README.md",
            "/opt/sp/third-party",
            "/opt/sp/slotpilot-tray",
        ];
        let unpacked = "/opt/sp/slotpilot-server";
        assert_eq!(how("linux", unpacked, None, &archive), Some(Archive));
        assert_eq!(how("linux", unpacked, None, &archive[..3]), None);

        let folder = "/sp/";
        let windows = |files: &[&str]| {
            let files: Vec<String> = files.iter().map(|file| format!("{folder}{file}")).collect();
            let files: Vec<&str> = files.iter().map(String::as_str).collect();
            how("windows", "/sp/slotpilot-server.exe", None, &files)
        };
        assert_eq!(
            windows(&["unins000.exe", "LICENSE.txt"]),
            Some(WindowsSetup)
        );
        assert_eq!(
            windows(&["LICENSE", "README.md", "third-party", "slotpilot-tray.exe"]),
            Some(Archive)
        );
        assert_eq!(windows(&["LICENSE.txt"]), None);
    }

    #[tokio::test]
    async fn the_request_says_nothing_about_the_installation() {
        let github = FakeGithub::start();
        github.checker("0.2.0").check().await.unwrap();
        let requests = github.requests.lock().unwrap().clone();
        let mut lines: Vec<&str> = requests[0].trim_end().split("\r\n").collect();
        assert_eq!(lines.remove(0), "GET /releases HTTP/1.1");
        let mut headers: Vec<String> = lines.iter().map(|line| line.to_lowercase()).collect();
        headers.retain(|line| !line.starts_with("host: "));
        headers.sort();
        assert_eq!(
            headers,
            [
                "accept: application/vnd.github+json",
                "user-agent: slotpilot"
            ]
        );
    }

    #[tokio::test]
    async fn repeated_clicks_ask_once() {
        let github = FakeGithub::start();
        github.answers(200, &json!([release("0.3.0")]).to_string());
        let checker = github.checker("0.2.0");
        let (first, second) = tokio::join!(checker.check(), checker.check());
        assert_eq!(first.as_ref().unwrap().releases.len(), 1);
        assert_eq!(first, second);
        assert_eq!(checker.check().await, first);
        assert_eq!(github.asked(), 1);
    }

    #[tokio::test]
    async fn a_failure_is_not_kept() {
        let github = FakeGithub::start();
        let checker = github.checker("0.2.0");
        for (status, error) in [
            (0, CheckError::Unreachable),
            (403, CheckError::Refused),
            (429, CheckError::Refused),
            (500, CheckError::Unreadable),
            // Not followed to another place.
            (302, CheckError::Unreadable),
        ] {
            github.answers(status, "[]");
            assert_eq!(checker.check().await, Err(error), "{status}");
        }
        github.answers(200, "[]");
        assert_eq!(checker.check().await.unwrap().releases, []);
    }

    #[tokio::test]
    async fn only_https_reaches_the_real_address() {
        let github = FakeGithub::start();
        let checker = UpdateChecker::at(github.url.clone(), true, "0.2.0");
        assert_eq!(checker.check().await, Err(CheckError::Unreachable));
        assert_eq!(github.asked(), 0);
    }
}

//! 应用内更新，背后是 GitHub Releases。
//! 流程与 game-accel 相同：查 `releases/latest`（不打 api.github.com，避开未认证限流），
//! 再拉取 `SHA256SUMS.txt`，找到 Windows 安装包并校验 SHA-256，然后静默运行 Inno Setup。

use anyhow::{anyhow, bail, Context as _, Result};
use eframe::egui;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

use crate::storage::write_app_log;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// 安装包文件名后缀，须与 `scripts/package-windows.ps1` 的产物名一致。
const WINDOWS_SETUP_SUFFIX: &str = "-windows-x64-setup.exe";

/// 启动后不久做第一次自动检查，然后周期性进行。
const FIRST_AUTO_CHECK_DELAY: Duration = Duration::from_secs(8);
const AUTO_CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub version: String,
    pub html_url: String,
    pub installer_url: String,
    pub installer_name: String,
    pub expected_sha256: String,
}

impl ReleaseInfo {
    /// 当前平台是否具备可下载校验的安装包（否则退回打开发布页）。
    pub fn can_download(&self) -> bool {
        !self.installer_url.is_empty() && !self.expected_sha256.is_empty()
    }
}

#[derive(Debug, Clone, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate {
        checked_at: String,
    },
    Available(ReleaseInfo),
    Downloading {
        info: ReleaseInfo,
        downloaded: u64,
        total: Option<u64>,
    },
    Ready {
        info: ReleaseInfo,
        installer: PathBuf,
    },
    Installing(ReleaseInfo),
    Failed(String),
}

impl UpdateStatus {
    pub fn is_busy(&self) -> bool {
        matches!(
            self,
            Self::Checking | Self::Downloading { .. } | Self::Installing(_)
        )
    }
}

pub struct Updater {
    status: Arc<Mutex<UpdateStatus>>,
    next_auto_check: Instant,
}

impl Default for Updater {
    fn default() -> Self {
        Self {
            status: Arc::default(),
            next_auto_check: Instant::now() + FIRST_AUTO_CHECK_DELAY,
        }
    }
}

impl Updater {
    pub fn status(&self) -> UpdateStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn set_status(&self, ctx: &egui::Context, new: UpdateStatus) {
        Self::set(&self.status, ctx, new);
    }

    /// 自动检查仍停在启动后的初始 `Idle` 时，返回距离首次检查的剩余时长。
    pub fn time_until_initial_auto_check(&self, enabled: bool) -> Option<Duration> {
        if !enabled || !matches!(self.status(), UpdateStatus::Idle) {
            return None;
        }
        let remaining = self
            .next_auto_check
            .saturating_duration_since(Instant::now());
        (remaining <= Duration::from_secs(60)).then_some(remaining)
    }

    fn set(status: &Arc<Mutex<UpdateStatus>>, ctx: &egui::Context, new: UpdateStatus) {
        if let Ok(mut s) = status.lock() {
            *s = new;
        }
        ctx.request_repaint();
    }

    /// 到点就做周期性后台检查。还没到点时很快返回。
    pub fn tick_auto_check(
        &mut self,
        enabled: bool,
        rt: &tokio::runtime::Runtime,
        ctx: &egui::Context,
        repo: &str,
        log_root: &Path,
    ) {
        if !enabled || Instant::now() < self.next_auto_check {
            return;
        }
        self.next_auto_check = Instant::now() + AUTO_CHECK_INTERVAL;
        // 不要覆盖正在下载、已经就绪的安装包，或还显示着的结果。
        if matches!(
            self.status(),
            UpdateStatus::Idle | UpdateStatus::UpToDate { .. }
        ) {
            self.check(rt, ctx, repo, log_root, true);
        }
    }

    /// 立刻触发一次更新检查，并把下一次周期性检查推后。
    pub fn trigger_check_now(
        &mut self,
        rt: &tokio::runtime::Runtime,
        ctx: &egui::Context,
        repo: &str,
        log_root: &Path,
    ) {
        self.next_auto_check = Instant::now() + AUTO_CHECK_INTERVAL;
        if matches!(
            self.status(),
            UpdateStatus::Idle | UpdateStatus::UpToDate { .. } | UpdateStatus::Failed(_)
        ) {
            self.check(rt, ctx, repo, log_root, false);
        }
    }

    /// 向 GitHub 查询最新发布。`silent` 检查不把网络错误露出来。
    pub fn check(
        &self,
        rt: &tokio::runtime::Runtime,
        ctx: &egui::Context,
        repo: &str,
        log_root: &Path,
        silent: bool,
    ) {
        if self.status().is_busy() {
            return;
        }
        let status = self.status.clone();
        let ctx = ctx.clone();
        let prev = self.status();
        let repo = repo.to_string();
        let log_root = log_root.to_path_buf();
        Self::set(&status, &ctx, UpdateStatus::Checking);
        rt.spawn(async move {
            let new = match fetch_latest(&repo).await {
                Ok(Some(info)) => {
                    write_app_log(
                        &log_root,
                        "INFO",
                        &format!("发现新版本 v{}（当前 v{CURRENT_VERSION}）", info.version),
                    );
                    UpdateStatus::Available(info)
                }
                Ok(None) => UpdateStatus::UpToDate {
                    checked_at: chrono::Local::now().format("%H:%M").to_string(),
                },
                Err(e) => {
                    write_app_log(&log_root, "WARN", &format!("检查更新失败: {e:#}"));
                    if silent {
                        prev
                    } else {
                        UpdateStatus::Failed(format!("检查更新失败：{e:#}"))
                    }
                }
            };
            Self::set(&status, &ctx, new);
        });
    }

    /// 下载并核对 `info` 对应的安装包。
    pub fn download(
        &self,
        rt: &tokio::runtime::Runtime,
        ctx: &egui::Context,
        info: ReleaseInfo,
        log_root: &Path,
    ) {
        if self.status().is_busy() {
            return;
        }
        let status = self.status.clone();
        let ctx = ctx.clone();
        let log_root = log_root.to_path_buf();
        Self::set(
            &status,
            &ctx,
            UpdateStatus::Downloading {
                info: info.clone(),
                downloaded: 0,
                total: None,
            },
        );
        rt.spawn(async move {
            let new = match download_and_verify(&info, &status, &ctx).await {
                Ok(installer) => {
                    write_app_log(
                        &log_root,
                        "INFO",
                        &format!("新版本安装包已下载并校验: {}", installer.display()),
                    );
                    UpdateStatus::Ready { info, installer }
                }
                Err(e) => {
                    write_app_log(&log_root, "WARN", &format!("下载更新失败: {e:#}"));
                    UpdateStatus::Failed(format!("下载更新失败：{e:#}"))
                }
            };
            Self::set(&status, &ctx, new);
        });
    }
}

fn http_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(format!("moka/{CURRENT_VERSION}"))
        .connect_timeout(Duration::from_secs(15))
        .build()
        .context("创建 HTTP 客户端失败")
}

/// 只接受 `owner/repo`，避免把用户输入拼进 URL。
fn validate_repo(repo: &str) -> Result<String> {
    let clean = repo.trim().trim_matches('/');
    let mut parts = clean.split('/');
    let owner = parts.next().unwrap_or("");
    let name = parts.next().unwrap_or("");
    let extra = parts.next();
    let ident = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
    };
    if extra.is_some() || !ident(owner) || !ident(name) {
        bail!("仓库地址格式无效，应为 owner/repo");
    }
    Ok(clean.to_string())
}

/// 不调用 `api.github.com` 就查询最新发布。
async fn fetch_latest(repo: &str) -> Result<Option<ReleaseInfo>> {
    let repo = validate_repo(repo)?;
    let no_redirect = reqwest::Client::builder()
        .user_agent(format!("moka/{CURRENT_VERSION}"))
        .connect_timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("创建 HTTP 客户端失败")?;

    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let latest_url = format!("https://github.com/{repo}/releases/latest?_t={ts}");
    let resp = tokio::time::timeout(
        Duration::from_secs(20),
        no_redirect
            .head(&latest_url)
            .header(reqwest::header::CACHE_CONTROL, "no-cache")
            .send(),
    )
    .await
    .context("连接 GitHub 超时")??;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        bail!("仓库 {repo} 还没有正式版本");
    }
    if !resp.status().is_redirection() {
        bail!("GitHub 返回异常状态码 {}", resp.status());
    }
    let location = resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| anyhow!("GitHub 重定向缺少 Location 头"))?;
    let Some(tag) = parse_tag_from_location(location) else {
        bail!("仓库 {repo} 还没有正式版本");
    };

    let version = tag.trim_start_matches('v').to_string();
    if !is_newer(&version, CURRENT_VERSION) {
        return Ok(None);
    }

    let html_url = format!("https://github.com/{repo}/releases/tag/{tag}");
    let Some(asset_suffix) = platform_asset_suffix(std::env::consts::OS) else {
        return Ok(Some(ReleaseInfo {
            version,
            html_url,
            installer_url: String::new(),
            installer_name: String::new(),
            expected_sha256: String::new(),
        }));
    };

    let client = http_client()?;
    let sums_url = format!("https://github.com/{repo}/releases/download/{tag}/SHA256SUMS.txt");
    let sums_resp = tokio::time::timeout(Duration::from_secs(20), client.get(&sums_url).send())
        .await
        .context("获取 SHA256SUMS.txt 超时")??;
    if sums_resp.status() == reqwest::StatusCode::NOT_FOUND {
        bail!("新版本 v{version} 缺少 SHA256SUMS.txt 校验文件");
    }
    let sums = sums_resp
        .error_for_status()
        .context("下载 SHA256SUMS.txt 失败")?
        .text()
        .await
        .context("读取 SHA256SUMS.txt 失败")?;

    let (installer_name, expected_sha256) = find_asset_in_sha256sums(&sums, asset_suffix)
        .ok_or_else(|| anyhow!("新版本 v{version} 没有提供 Windows 安装包"))?;

    Ok(Some(ReleaseInfo {
        version,
        html_url,
        installer_url: format!(
            "https://github.com/{repo}/releases/download/{tag}/{installer_name}"
        ),
        installer_name,
        expected_sha256,
    }))
}

fn platform_asset_suffix(os: &str) -> Option<&'static str> {
    (os == "windows").then_some(WINDOWS_SETUP_SUFFIX)
}

async fn download_and_verify(
    info: &ReleaseInfo,
    status: &Arc<Mutex<UpdateStatus>>,
    ctx: &egui::Context,
) -> Result<PathBuf> {
    let client = http_client()?;
    let dir = std::env::temp_dir().join("moka-update");
    tokio::fs::create_dir_all(&dir)
        .await
        .context("创建临时目录失败")?;
    let final_path = dir.join(&info.installer_name);
    let part_path = dir.join(format!("{}.part", info.installer_name));

    let mut resp = client
        .get(&info.installer_url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .context("下载安装包失败")?;
    let total = resp.content_length();
    let mut file = tokio::fs::File::create(&part_path)
        .await
        .context("创建临时文件失败")?;
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut last_report = Instant::now();

    loop {
        let chunk = tokio::time::timeout(Duration::from_secs(30), resp.chunk())
            .await
            .context("下载超时（30 秒无数据）")?
            .context("下载中断")?;
        let Some(chunk) = chunk else { break };
        hasher.update(&chunk);
        file.write_all(&chunk).await.context("写入临时文件失败")?;
        downloaded += chunk.len() as u64;
        if last_report.elapsed() >= Duration::from_millis(150) {
            last_report = Instant::now();
            Updater::set(
                status,
                ctx,
                UpdateStatus::Downloading {
                    info: info.clone(),
                    downloaded,
                    total,
                },
            );
        }
    }
    file.flush().await.ok();
    drop(file);

    if let Some(t) = total {
        if t != downloaded {
            let _ = tokio::fs::remove_file(&part_path).await;
            bail!("下载不完整（{downloaded}/{t} 字节）");
        }
    }
    let actual = hex(hasher.finalize().as_slice());
    if !actual.eq_ignore_ascii_case(&info.expected_sha256) {
        let _ = tokio::fs::remove_file(&part_path).await;
        bail!("安装包校验失败（SHA256 不匹配），已丢弃");
    }

    let _ = tokio::fs::remove_file(&final_path).await;
    tokio::fs::rename(&part_path, &final_path)
        .await
        .context("保存安装包失败")?;
    Ok(final_path)
}

/// 静默运行已校验的 Inno Setup 安装包。安装程序会关掉本进程并拉起新版本。
/// 当前用户安装不需要管理员权限。
pub fn launch_installer(installer: &Path) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn ShellExecuteW(
                hwnd: isize,
                op: *const u16,
                file: *const u16,
                params: *const u16,
                dir: *const u16,
                show: i32,
            ) -> isize;
        }
        let wide = |s: &std::ffi::OsStr| s.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
        let op = wide(std::ffi::OsStr::new("open"));
        let file = wide(installer.as_os_str());
        let args = "/SILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS";
        let params = wide(std::ffi::OsStr::new(args));
        const SW_SHOWNORMAL: i32 = 1;
        let rc = unsafe {
            ShellExecuteW(
                0,
                op.as_ptr(),
                file.as_ptr(),
                params.as_ptr(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if rc <= 32 {
            bail!("启动安装程序失败（错误码 {rc}）");
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = installer;
        bail!("当前平台暂不支持自动安装更新")
    }
}

/// 当前可执行文件是否从安装目录运行（用户目录或 Program Files 下的 Moka）。
pub fn is_installed_copy() -> bool {
    #[cfg(target_os = "windows")]
    {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let exe = exe.to_string_lossy().to_lowercase();
        if !exe.contains("\\moka\\") {
            return false;
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            if exe.starts_with(&local.to_lowercase()) {
                return true;
            }
        }
        ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"]
            .iter()
            .filter_map(|k| std::env::var(k).ok())
            .any(|dir| exe.starts_with(&dir.to_lowercase()))
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// 从 `releases/latest` 重定向的 Location 里抽出标签，例如 `.../releases/tag/v0.1.0`。
fn parse_tag_from_location(location: &str) -> Option<String> {
    let rest = location.split_once("/releases/tag/")?.1;
    let tag = rest.split(['?', '#', '/']).next().unwrap_or("").trim();
    (!tag.is_empty()).then(|| tag.to_string())
}

/// 在 `SHA256SUMS.txt` 里找第一条文件名以 `suffix` 结尾的 `(文件名, sha256)`。
fn find_asset_in_sha256sums(text: &str, suffix: &str) -> Option<(String, String)> {
    text.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        let valid_hash = hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
        (valid_hash && name.ends_with(suffix)).then(|| (name.to_string(), hash.to_string()))
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 按点分数字比较版本。预发布后缀（`-beta`）不参与比较，因此正式版必须用不带 `-` 的版本号。
fn is_newer(candidate: &str, current: &str) -> bool {
    fn parts(v: &str) -> Vec<u64> {
        v.split(['-', '+'])
            .next()
            .unwrap_or("")
            .split('.')
            .map(|p| p.parse().unwrap_or(0))
            .collect()
    }
    let (mut a, mut b) = (parts(candidate), parts(current));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare() {
        assert!(is_newer("0.2.3", "0.2.2"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.2.1", "0.2.2"));
        assert!(!is_newer("0.1.0-beta.1", "0.1.0"));
    }

    #[test]
    fn sums_parsing_picks_windows_setup() {
        let h = "a".repeat(64);
        let text = format!(
            "{h}  moka-v0.1.0-windows-x64-portable.zip\n\
             {h}  moka-v0.1.0-windows-x64-setup.exe\n"
        );
        assert_eq!(
            find_asset_in_sha256sums(&text, WINDOWS_SETUP_SUFFIX),
            Some(("moka-v0.1.0-windows-x64-setup.exe".into(), h))
        );
        assert_eq!(find_asset_in_sha256sums(&text, ".msi"), None);
    }

    #[test]
    fn redirect_tag_parsing() {
        assert_eq!(
            parse_tag_from_location("https://github.com/xuanjinya168/moka/releases/tag/v0.1.0"),
            Some("v0.1.0".into())
        );
        assert_eq!(
            parse_tag_from_location("/xuanjinya168/moka/releases/tag/v0.1.1?foo=1"),
            Some("v0.1.1".into())
        );
        assert_eq!(
            parse_tag_from_location("https://github.com/xuanjinya168/moka/releases"),
            None
        );
    }

    #[test]
    fn repo_must_be_owner_slash_name() {
        assert_eq!(
            validate_repo(" xuanjinya168/moka ").unwrap(),
            "xuanjinya168/moka"
        );
        assert!(validate_repo("moka").is_err());
        assert!(validate_repo("a/b/c").is_err());
        assert!(validate_repo("a/b?x=1").is_err());
        assert!(validate_repo("https://github.com/a/b").is_err());
    }

    #[test]
    fn platform_suffix_is_windows_only() {
        assert_eq!(platform_asset_suffix("windows"), Some(WINDOWS_SETUP_SUFFIX));
        assert_eq!(platform_asset_suffix("linux"), None);
    }
}

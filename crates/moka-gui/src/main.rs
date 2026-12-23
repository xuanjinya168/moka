#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod config_form;
mod modals;
mod pages;
mod settings;
mod storage;
#[cfg(test)]
mod tests;
mod theme;
mod tray;
mod updater;
mod widgets;

use moka_config::{
    apply_visual_config, config_format_label, default_service_config_content, ensure_local_root_ca,
    ensure_service_config, format_and_validate_config, generate_aliyun_maven_settings,
    generate_local_ssl_cert, inspect_dev_mirrors, parse_visual_config, set_dev_mirror,
    sync_nginx_vhosts, DevMirrorKind, DevMirrorState, SiteConfig, SiteProxyRule, VisualConfig,
};
use moka_core::downloader::{download_and_extract_cancellable, DownloadProgress};
use moka_core::manifest::{
    builtin_catalog_json, fetch_remote_catalog, load_catalog, SoftwareCategory, SoftwareManifest,
    SoftwareStatusView,
};
use moka_core::RuntimeLayout;
use moka_process::{
    backup_database, change_mysql_root_password, list_db_backups, reload_nginx, restore_database,
    validate_nginx_config_text, DbBackupFile, ProcessManager,
};
use moka_sys::{
    acquire_single_instance, install_user_root_ca, is_auto_start_enabled,
    is_user_root_ca_installed, kill_pid, list_listening_ports, list_running_pids_under_apps,
    parse_hosts_entries, query_process_metrics, read_hosts_file, read_junction_target,
    render_hosts_file, safe_remove_app_dir, set_auto_start, switch_junction,
    uninstall_user_root_ca, write_hosts_file, HostEntry, PortOccupancy, ProcessMetrics,
};
use rune::{App, AppHandle, AppSpec, CloseResponse, TextEdit, Titlebar, Tx, WindowOptions};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use storage::{
    calc_dir_size, format_bytes, format_uptime, load_presets, load_settings, load_sites,
    save_presets, save_settings, save_sites, write_app_log, AppSettings, ServicePreset, TrayStyle,
};
use theme::ThemeMode;
use widgets::NavTab;
type UiHandle = AppHandle<MokaApp>;

#[derive(Clone)]
struct UiWake {
    app: UiHandle,
    pending: Arc<AtomicBool>,
}

impl UiWake {
    // 合并多个后台进度事件，UI 线程在下一次 poll 中一次性取走结果。
    fn notify(&self) {
        if !self.pending.swap(true, Ordering::AcqRel) {
            self.app.wake();
        }
    }
}

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MirrorRegion {
    China,
    Global,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsSubTab {
    General,
    Sources,
    Guide,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LogLevelFilter {
    All,
    Errors,
    Warnings,
}

#[derive(Clone)]
enum UiAction {
    Install(SoftwareManifest),
    CancelDownload(String),
    Uninstall(SoftwareManifest),
    ActivateEnv(SoftwareManifest),
    ToggleService(SoftwareStatusView),
    StartAllServices,
    StopAllServices,
    StartPreset(String, Vec<String>),
    OpenPresetEditor(Option<usize>),
    OpenLogs(SoftwareStatusView),
    OpenDir(PathBuf),
    OpenConfig(SoftwareStatusView),
    KillPort(PortOccupancy),
    SwitchTab(NavTab),
    OpenMokaTerminal,
    OpenUrl(String),
    CopyConnStr(String),
    OpenSiteEditor(Option<usize>),
    ToggleSiteEnabled(usize),
    DeleteSite(usize),
    ReloadNginx,
    InstallLocalCa,
    UninstallLocalCa,
    OpenDbBackup(SoftwareStatusView),
    SetDevMirror(DevMirrorKind, bool),
    SetAllDevMirrors(bool),
}

struct SharedAsyncState {
    downloads: HashMap<String, DownloadProgress>,
    cancel_flags: HashMap<String, Arc<AtomicBool>>,
    busy_ids: HashSet<String>,
    toast: Option<(String, Instant)>,
    views_dirty: bool,
    refresh_seq: u64,
    latest_views: Option<Vec<SoftwareStatusView>>,
    toolbox_loading: bool,
    latest_ports: Option<Vec<PortOccupancy>>,
    latest_hosts: Option<String>,
    hosts_saved: bool,
    catalog_updating: bool,
    pwd_updating: bool,
    latest_db_pwd: Option<(String, String)>,
    ca_busy: bool,
    ca_trusted_update: Option<bool>,
    metrics_polling: bool,
    latest_metrics: Option<HashMap<u32, ProcessMetrics>>,
    backup_busy: bool,
}

struct MokaApp {
    rt: Arc<tokio::runtime::Runtime>,
    layout: Arc<RuntimeLayout>,
    process_mgr: Arc<ProcessManager>,
    catalog: Arc<Mutex<Vec<SoftwareManifest>>>,
    shared: Arc<Mutex<SharedAsyncState>>,

    theme_mode: ThemeMode,
    mirror_region: MirrorRegion,
    active_tab: NavTab,
    store_filter: Option<SoftwareCategory>,
    store_search: String,
    store_selected_versions: HashMap<String, String>,
    software_views: Vec<SoftwareStatusView>,
    port_overrides: HashMap<String, String>,

    // 软件源在线更新地址
    catalog_url_input: String,

    // 自定义快捷场景组
    presets: Vec<ServicePreset>,
    preset_modal_open: bool,
    preset_editing_idx: Option<usize>,
    preset_name_input: String,
    preset_selected_ids: HashSet<String>,

    // Nginx 多站点虚拟主机管理
    sites: Vec<SiteConfig>,
    site_modal_open: bool,
    site_editing_idx: Option<usize>,
    site_domain_input: String,
    site_port_input: String,
    site_root_input: String,
    site_ssl_enabled: bool,
    site_ssl_port_input: String,
    site_ssl_cert_input: String,
    site_ssl_key_input: String,
    site_proxy_rules: Vec<SiteProxyRule>,
    site_sync_hosts: bool,
    ca_trusted: bool,

    // 日志弹窗
    log_target_id: Option<String>,
    log_target_title: String,
    log_lines: Vec<String>,
    log_filter: String,
    log_level_filter: LogLevelFilter,
    log_auto_scroll: bool,
    last_log_poll: Instant,

    // 内置配置编辑器（默认可视化小白模式 + 高级源码模式）
    config_editor_view: Option<SoftwareStatusView>,
    config_editor_path: Option<PathBuf>,
    config_editor_text: String,
    config_editor_visual: Option<VisualConfig>,
    config_editor_advanced: bool,
    config_editor_dirty: bool,
    config_editor_error: Option<String>,
    db_new_pwd_input: String,

    // 工具箱
    ports: Vec<PortOccupancy>,
    filtered_port_indices: Vec<usize>,
    port_filter: String,
    last_port_filter: String,
    hosts_text: String,
    host_entries: Vec<HostEntry>,
    hosts_dirty: bool,
    host_new_ip: String,
    host_new_domain: String,
    host_new_comment: String,
    toolbox_loaded: bool,
    dev_mirrors: Vec<DevMirrorState>,

    // 系统托盘与设置页持久化偏好
    wake: UiWake,
    tray: Option<rune::Tray>,
    panel: Option<rune::WindowHandle>,
    tray_style: TrayStyle,
    tray_popover_search: String,
    edits: HashMap<String, TextEdit>,
    confirm: Option<modals::Confirm>,
    settings_tab: SettingsSubTab,
    stop_on_exit: bool,
    minimize_to_tray: bool,
    auto_start: bool,
    auto_start_preset: String,
    auto_preset_triggered: bool,
    release_repo_input: String,
    db_passwords: HashMap<String, String>,
    proc_metrics: HashMap<u32, ProcessMetrics>,
    last_metrics_poll: Instant,
    backup_modal_svc: Option<SoftwareStatusView>,
    backup_files: Vec<DbBackupFile>,
    cache_size_bytes: u64,
    updater: updater::Updater,
    update_notified: Option<String>,
    auto_check_update: bool,
}

/// 快照和测试使用临时运行目录，跳过单实例、托盘和自动更新。
fn headless() -> bool {
    cfg!(test)
        || cfg!(debug_assertions)
            && std::env::args().any(|arg| {
                matches!(
                    arg.as_str(),
                    "--snap"
                        | "--script"
                        | "--tree"
                        | "--trace"
                        | "--strip"
                        | "--video"
                        | "--html"
                        | "--list-scenes"
                        | "--list-windows"
                        | "--desktop"
                )
            })
}

fn default_runtime_root() -> PathBuf {
    if headless() {
        return std::env::temp_dir().join(format!("moka-snapshot-{}", std::process::id()));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if !dir.to_string_lossy().contains("target") {
                return dir.join("runtime");
            }
        }
    }
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\Moka".into());
    PathBuf::from(home).join("Moka-Runtime")
}

impl MokaApp {
    fn new(handle: UiHandle, root: PathBuf, app_settings: AppSettings) -> Self {
        let rt = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("failed to create tokio runtime"),
        );
        let layout = Arc::new(RuntimeLayout::new(root));
        let _ = layout.ensure_dirs();
        let initial_mode = if app_settings.dark_mode {
            ThemeMode::ClaudeDark
        } else {
            ThemeMode::ClaudeLight
        };
        let initial_region = if app_settings.mirror_china {
            MirrorRegion::China
        } else {
            MirrorRegion::Global
        };
        let catalog_path = layout.catalog_file();
        let catalog_vec = load_catalog(Some(&catalog_path)).unwrap_or_default();
        write_app_log(
            layout.root_path(),
            "INFO",
            &format!(
                "Moka v{APP_VERSION} 启动 | runtime={} | 组件数={}",
                layout.root_path().display(),
                catalog_vec.len()
            ),
        );
        let process_mgr = Arc::new(ProcessManager::new());
        let initial_views =
            actions::compute_software_views(&catalog_vec, &layout, &process_mgr, false);
        let catalog = Arc::new(Mutex::new(catalog_vec));

        let saved_source_url = std::fs::read_to_string(layout.catalog_source_url_file())
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                "https://raw.githubusercontent.com/xuanjinya168/moka/main/manifests/catalog.json"
                    .to_string()
            });

        let initial_presets = load_presets(layout.root_path());
        let initial_sites = load_sites(layout.root_path());

        let mut port_overrides = HashMap::new();
        for v in &initial_views {
            if let Some(pt) = v.port {
                port_overrides.insert(v.manifest.id.clone(), pt.to_string());
            }
        }

        Self {
            rt,
            layout,
            process_mgr,
            catalog,
            shared: Arc::new(Mutex::new(SharedAsyncState {
                downloads: HashMap::new(),
                cancel_flags: HashMap::new(),
                busy_ids: HashSet::new(),
                toast: None,
                views_dirty: !headless(),
                refresh_seq: 0,
                latest_views: None,
                toolbox_loading: false,
                latest_ports: None,
                latest_hosts: None,
                hosts_saved: false,
                catalog_updating: false,
                pwd_updating: false,
                latest_db_pwd: None,
                ca_busy: !headless(),
                ca_trusted_update: None,
                metrics_polling: false,
                latest_metrics: None,
                backup_busy: false,
            })),
            theme_mode: initial_mode,
            mirror_region: initial_region,
            active_tab: NavTab::Dashboard,
            store_filter: None,
            store_search: String::new(),
            store_selected_versions: HashMap::new(),
            software_views: initial_views,
            port_overrides,
            catalog_url_input: saved_source_url,
            presets: initial_presets,
            preset_modal_open: false,
            preset_editing_idx: None,
            preset_name_input: String::new(),
            preset_selected_ids: HashSet::new(),
            sites: initial_sites,
            site_modal_open: false,
            site_editing_idx: None,
            site_domain_input: String::new(),
            site_port_input: "80".to_string(),
            site_root_input: String::new(),
            site_ssl_enabled: false,
            site_ssl_port_input: "443".to_string(),
            site_ssl_cert_input: String::new(),
            site_ssl_key_input: String::new(),
            site_proxy_rules: Vec::new(),
            site_sync_hosts: true,
            ca_trusted: false,
            log_target_id: None,
            log_target_title: String::new(),
            log_lines: Vec::new(),
            log_filter: String::new(),
            log_level_filter: LogLevelFilter::All,
            log_auto_scroll: true,
            last_log_poll: Instant::now(),
            config_editor_view: None,
            config_editor_path: None,
            config_editor_text: String::new(),
            config_editor_visual: None,
            config_editor_advanced: false,
            config_editor_dirty: false,
            config_editor_error: None,
            db_new_pwd_input: String::new(),
            ports: Vec::new(),
            filtered_port_indices: Vec::new(),
            port_filter: String::new(),
            last_port_filter: String::new(),
            hosts_text: String::new(),
            host_entries: Vec::new(),
            hosts_dirty: false,
            host_new_ip: "127.0.0.1".to_string(),
            host_new_domain: String::new(),
            host_new_comment: String::new(),
            toolbox_loaded: false,
            dev_mirrors: Vec::new(),
            wake: UiWake {
                app: handle,
                pending: Arc::new(AtomicBool::new(true)),
            },
            tray: None,
            panel: None,
            tray_style: app_settings.tray_style,
            tray_popover_search: String::new(),
            edits: HashMap::new(),
            confirm: None,
            settings_tab: SettingsSubTab::General,
            stop_on_exit: app_settings.stop_on_exit,
            minimize_to_tray: app_settings.minimize_to_tray,
            auto_start: app_settings.auto_start,
            auto_start_preset: app_settings.auto_start_preset,
            auto_preset_triggered: false,
            release_repo_input: app_settings.release_repo,
            db_passwords: app_settings.db_passwords,
            proc_metrics: HashMap::new(),
            last_metrics_poll: Instant::now() - Duration::from_secs(10),
            backup_modal_svc: None,
            backup_files: Vec::new(),
            cache_size_bytes: 0,
            updater: updater::Updater::default(),
            update_notified: None,
            auto_check_update: !headless() && app_settings.auto_check_update,
        }
    }

    fn poll(&mut self, _: f64, tx: &mut Tx) -> bool {
        let mut changed = self.wake.pending.swap(false, Ordering::AcqRel);
        let ctx = self.wake.clone();
        let is_background = !ctx.app.is_visible() || ctx.app.is_minimized() == Some(true);
        self.tick_updater(&ctx);
        let mut need_spawn_views = false;
        let mut received_views = false;
        let mut need_rebuild_ports = false;
        {
            let mut s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(views) = s.latest_views.take() {
                self.software_views = views;
                received_views = true;
                changed = true;
            }
            if let Some(ports) = s.latest_ports.take() {
                self.ports = ports;
                self.toolbox_loaded = true;
                need_rebuild_ports = true;
            }
            if let Some(hosts) = s
                .latest_hosts
                .take()
                .filter(|_| !self.hosts_dirty || s.hosts_saved)
            {
                s.hosts_saved = false;
                self.host_entries = parse_hosts_entries(&hosts);
                self.hosts_text = hosts;
                self.hosts_dirty = false;
            }
            if let Some((db_id, new_pw)) = s.latest_db_pwd.take() {
                if new_pw.is_empty() {
                    self.db_passwords.remove(&db_id);
                } else {
                    self.db_passwords.insert(db_id, new_pw.clone());
                }
                self.db_new_pwd_input = new_pw;
                self.persist_settings();
            }
            if let Some(trusted) = s.ca_trusted_update.take() {
                self.ca_trusted = trusted;
            }
            if let Some(metrics) = s.latest_metrics.take() {
                self.proc_metrics = metrics;
            }
            if s.views_dirty {
                s.views_dirty = false;
                need_spawn_views = true;
            }
            if let Some((_, ts)) = &s.toast {
                if ts.elapsed() >= Duration::from_secs(4) {
                    s.toast = None;
                    changed = true;
                } else {
                    tx.wake_after(Duration::from_secs(4).saturating_sub(ts.elapsed()));
                }
            }
        }
        if need_spawn_views {
            self.spawn_refresh_views(ctx.clone());
        }
        if !self.auto_preset_triggered && received_views {
            self.auto_preset_triggered = true;
            if let Some(preset) = self
                .presets
                .iter()
                .find(|p| !self.auto_start_preset.is_empty() && p.name == self.auto_start_preset)
                .cloned()
            {
                self.act(UiAction::StartPreset(preset.name, preset.service_ids));
            }
        }
        if need_rebuild_ports || self.port_filter != self.last_port_filter {
            self.rebuild_port_filter_cache();
            changed = true;
        }
        if let Some(ref log_id) = self.log_target_id {
            if !is_background && self.last_log_poll.elapsed() >= Duration::from_secs(1) {
                let log_file = self.layout.log_file(log_id);
                self.log_lines = self.process_mgr.load_persisted_logs(log_id, &log_file);
                self.last_log_poll = Instant::now();
                changed = true;
            }
            if !is_background {
                tx.wake_after(Duration::from_secs(1));
            }
        }
        let running_count = self.software_views.iter().filter(|v| v.running).count();
        if !is_background
            && running_count > 0
            && self.last_metrics_poll.elapsed() >= Duration::from_secs(4)
        {
            let pids: Vec<u32> = self
                .software_views
                .iter()
                .filter(|v| v.running)
                .filter_map(|v| v.pid)
                .collect();
            let can_poll = {
                let mut s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
                if s.metrics_polling || pids.is_empty() {
                    false
                } else {
                    s.metrics_polling = true;
                    true
                }
            };
            if can_poll {
                self.last_metrics_poll = Instant::now();
                let shared = self.shared.clone();
                let c = ctx.clone();
                self.rt.spawn_blocking(move || {
                    let metrics = query_process_metrics(&pids);
                    let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
                    s.metrics_polling = false;
                    s.latest_metrics = Some(metrics);
                    c.notify();
                });
            }
        }
        if !is_background && running_count > 0 {
            tx.wake_after(Duration::from_secs(4));
        }
        if let Some(delay) = self.updater.time_until_auto_check(self.auto_check_update) {
            tx.wake_after(delay);
        }
        changed
    }

    fn close_requested(&mut self, _: &mut Tx) -> CloseResponse {
        if self.minimize_to_tray && self.tray.is_some() {
            // 保留原生窗口，兼容现有进程按标题唤醒单实例。
            self.wake.app.hide();
        } else {
            self.wake.app.request_quit();
        }
        CloseResponse::Defer
    }

    fn ready(&mut self) {
        self.install_tray();
        let handle = self.wake.app.clone();
        let initial = self.auto_start;
        self.rt.spawn_blocking(move || {
            let trusted = is_user_root_ca_installed();
            let starts = is_auto_start_enabled();
            handle.update(move |s, _| {
                let mut state = s.shared.lock().unwrap_or_else(|e| e.into_inner());
                state.ca_busy = false;
                s.ca_trusted = trusted;
                if s.auto_start == initial {
                    s.auto_start |= starts;
                }
            });
        });
    }
    fn shutdown(&mut self, cleanup: rune::QuitCleanup, _: &mut Tx) {
        self.tray.take();
        if self.stop_on_exit && !headless() {
            let catalog = self
                .catalog
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            let mgr = self.process_mgr.clone();
            let layout = self.layout.clone();
            self.rt.spawn(async move {
                mgr.stop_all_graceful(&layout, &catalog).await;
                cleanup.finish();
            });
        }
    }
}

fn main() {
    let _guard = if headless() {
        None
    } else {
        // Rune 将二次启动转交事件循环，确保隐藏窗口的内部可见性也恢复。
        // 旧版只识别 Win32 互斥锁，保留它以免两个版本同时接管服务。
        if !rune::single_instance("dev.moka.desktop") {
            return;
        }
        let Some(guard) = acquire_single_instance("Local\\MokaDevEnvSingleInstance", "Moka v")
        else {
            return;
        };
        Some(guard)
    };
    let root = default_runtime_root();
    std::panic::set_hook(Box::new(move |info| {
        eprintln!("{info}");
        write_app_log(&root, "PANIC", &format!("{info}"));
    }));
    #[cfg(windows)]
    rune::set_app_icon_resource(1);
    let root = default_runtime_root();
    let settings = load_settings(&root);
    let scheme = if settings.dark_mode {
        rune::ColorScheme::Dark
    } else {
        rune::ColorScheme::Light
    };
    let app = App::new(AppSpec {
        min_size: Some((960.0, 620.0)),
        poll: Some(MokaApp::poll),
        fonts: rune_theme_opencode::FONTS,
        families: rune_theme_opencode::FAMILIES,
        ..AppSpec::without_init(
            format!("Moka v{APP_VERSION} — 本地开发环境管理器"),
            (1160.0, 740.0),
            pages::view,
        )
    })
    .color_scheme(scheme)
    .titlebar(Titlebar::new(38.0))
    .keep_running()
    .on_reopen(|s, _, _| {
        s.wake.app.open();
        true
    })
    .on_close_request(MokaApp::close_requested)
    .on_quit_cleanup(Duration::from_secs(12), MokaApp::shutdown);
    let init = app.handle();
    let ready = init.clone();
    app.init(move || MokaApp::new(init, root, settings))
        .on_ready(move |_| {
            if !headless() {
                ready.update(|s, _| s.ready());
            }
        })
        .run();
}

use super::*;

pub(super) fn category_label(cat: &SoftwareCategory) -> &'static str {
    match cat {
        SoftwareCategory::Runtime => "语言运行时",
        SoftwareCategory::BuildTool => "构建工具",
        SoftwareCategory::Database => "数据库",
        SoftwareCategory::Cache => "缓存",
        SoftwareCategory::Web => "Web / 网关",
        SoftwareCategory::Middleware => "微服务中间件",
    }
}

pub(super) fn compute_software_views(
    catalog: &[SoftwareManifest],
    layout: &RuntimeLayout,
    process_mgr: &ProcessManager,
    scan: bool,
) -> Vec<SoftwareStatusView> {
    let mut link_cache: HashMap<String, Option<PathBuf>> = HashMap::new();
    // 单次批量扫描 apps/ 下的真实存活进程，自动接管「保留后台服务退出」后仍在运行的服务状态
    let external_pids = if scan {
        list_running_pids_under_apps(&layout.root_path().join("apps"))
    } else {
        HashMap::new()
    };

    catalog
        .iter()
        .map(|m| {
            let installed = layout.is_installed(&m.id);
            let (mut running, mut pid, running_port) = process_mgr.is_running(&m.id);
            if !running && installed && m.is_service {
                if let Some(&ext_pid) = external_pids.get(&m.id) {
                    running = true;
                    pid = Some(ext_pid);
                }
            }
            let app_dir = layout.app_dir(&m.id);

            let active_env = match m.env_link_name.as_deref() {
                Some(link_name) => {
                    let target = link_cache
                        .entry(link_name.to_string())
                        .or_insert_with(|| read_junction_target(&layout.current_link(link_name)));
                    target.as_ref().map(|t| t == &app_dir).unwrap_or(false)
                }
                None => false,
            };

            SoftwareStatusView {
                manifest: m.clone(),
                installed,
                running,
                active_env,
                port: running_port.or(m.default_port),
                pid,
                install_path: app_dir.to_string_lossy().to_string(),
            }
        })
        .collect()
}

pub(super) fn open_in_explorer(path: &Path) {
    let mut cmd = Command::new("explorer.exe");
    cmd.arg(path);
    let _ = cmd.spawn();
}

/// 打开一个零污染系统 PATH 的 Moka 专属 PowerShell 终端（仅当前窗口生效）
pub(super) fn open_moka_terminal(root: &Path) {
    let cur = root.join("current");
    let candidates = [
        cur.join("node"),
        cur.join("jdk").join("bin"),
        cur.join("go").join("bin"),
        cur.join("python"),
        cur.join("maven").join("bin"),
        cur.join("gradle").join("bin"),
    ];
    let mut prepend: Vec<String> = Vec::new();
    for p in &candidates {
        if p.exists() {
            prepend.push(p.to_string_lossy().to_string());
        }
    }

    let mut env_cmds: Vec<String> = Vec::new();
    if !prepend.is_empty() {
        let joined = prepend.join(";").replace('\'', "''");
        env_cmds.push(format!("$env:PATH = '{joined};' + $env:PATH"));
    }
    let jdk = cur.join("jdk");
    if jdk.exists() {
        let s = jdk.to_string_lossy().replace('\'', "''");
        env_cmds.push(format!("$env:JAVA_HOME = '{s}'"));
    }
    let maven = cur.join("maven");
    if maven.exists() {
        let s = maven.to_string_lossy().replace('\'', "''");
        env_cmds.push(format!("$env:MAVEN_HOME = '{s}'"));
    }
    let gradle = cur.join("gradle");
    if gradle.exists() {
        let s = gradle.to_string_lossy().replace('\'', "''");
        env_cmds.push(format!("$env:GRADLE_HOME = '{s}'"));
    }
    let goroot = cur.join("go");
    if goroot.exists() {
        let s = goroot.to_string_lossy().replace('\'', "''");
        env_cmds.push(format!("$env:GOROOT = '{s}'"));
    }

    env_cmds.push(
        "Write-Host 'Moka 专属开发环境终端已就绪（已自动加载当前激活运行时，仅本窗口生效，零污染系统 PATH）' -ForegroundColor DarkYellow"
            .to_string(),
    );
    let ps_script = env_cmds.join("; ");

    let mut cmd = Command::new("cmd.exe");
    cmd.args([
        "/C",
        "start",
        "Moka 开发终端",
        "powershell.exe",
        "-NoExit",
        "-Command",
        &ps_script,
    ]);
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = cmd.spawn();
}

/// 返回运行中服务的快捷动作：(按钮文案, 是否为网页打开, URL 或连接串)
pub(super) fn service_quick_action(
    svc: &SoftwareStatusView,
    saved_pwd: Option<&str>,
) -> Option<(&'static str, bool, String)> {
    let port = svc.port.or(svc.manifest.default_port)?;
    match svc.manifest.config_kind.as_deref() {
        Some("nginx") => {
            let url = if port == 80 {
                "http://127.0.0.1/".to_string()
            } else {
                format!("http://127.0.0.1:{port}/")
            };
            Some(("访问", true, url))
        }
        Some("nacos") => Some(("访问", true, format!("http://127.0.0.1:{port}/nacos"))),
        Some("mailpit") | Some("tomcat") => {
            Some(("访问", true, format!("http://127.0.0.1:{port}/")))
        }
        Some("mysql") => {
            let auth = match saved_pwd {
                Some(pw) if !pw.is_empty() => format!("root:{pw}"),
                _ => "root".to_string(),
            };
            Some(("连接串", false, format!("mysql://{auth}@127.0.0.1:{port}")))
        }
        Some("postgres") => Some((
            "连接串",
            false,
            format!("postgresql://postgres@127.0.0.1:{port}/postgres"),
        )),
        Some("redis") => Some(("连接串", false, format!("redis://127.0.0.1:{port}"))),
        Some("mongodb") => Some(("连接串", false, format!("mongodb://127.0.0.1:{port}"))),
        _ => None,
    }
}

pub(super) fn open_file_default(path: &Path) {
    let mut cmd = Command::new("cmd.exe");
    cmd.args(["/C", "start", "", &path.to_string_lossy()]);
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = cmd.spawn();
}

impl MokaApp {
    pub(super) fn persist_settings(&self) {
        let cfg = AppSettings {
            dark_mode: matches!(self.theme_mode, ThemeMode::ClaudeDark),
            mirror_china: matches!(self.mirror_region, MirrorRegion::China),
            stop_on_exit: self.stop_on_exit,
            minimize_to_tray: self.minimize_to_tray,
            tray_style: self.tray_style,
            auto_start: self.auto_start,
            auto_start_preset: self.auto_start_preset.clone(),
            release_repo: self.release_repo_input.trim().to_string(),
            auto_check_update: self.auto_check_update,
            db_passwords: self.db_passwords.clone(),
        };
        save_settings(self.layout.root_path(), &cfg);
    }

    pub(super) fn spawn_save_hosts(&mut self, ctx: UiWake) {
        if self.host_entries.iter().any(|e| {
            e.ip.parse::<std::net::IpAddr>().is_err()
                || e.domain.trim().is_empty()
                || e.domain.contains(['#', '\n', '\r'])
                || e.comment.contains(['\n', '\r'])
        }) {
            self.set_toast("请检查 Hosts 中的 IP、域名和备注");
            return;
        }
        let new_content = render_hosts_file(&self.hosts_text, &self.host_entries);
        let shared = self.shared.clone();
        let layout = self.layout.clone();
        self.rt.spawn_blocking(move || {
            let msg = match write_hosts_file(&new_content) {
                Ok(()) => {
                    write_app_log(layout.root_path(), "INFO", "Windows Hosts 已保存生效");
                    if let Ok(mut s) = shared.lock() {
                        s.latest_hosts = Some(new_content);
                        s.hosts_saved = true;
                    }
                    "Windows Hosts 已保存并生效".to_string()
                }
                Err(e) => {
                    let m = format!("保存 Hosts 失败: {e:#}");
                    write_app_log(layout.root_path(), "ERROR", &m);
                    m
                }
            };
            if let Ok(mut s) = shared.lock() {
                s.toast = Some((msg, Instant::now()));
            }
            ctx.notify();
        });
    }

    pub(super) fn spawn_change_mysql_pwd(&self, view: SoftwareStatusView, ctx: UiWake) {
        let id = view.manifest.id.clone();
        let app_dir = self.layout.app_dir(&id);
        let port = self.effective_port(&view).unwrap_or(3306);
        let old_pwd = self.db_passwords.get(&id).cloned().unwrap_or_default();
        let new_pwd = self.db_new_pwd_input.clone();
        let shared = self.shared.clone();
        let layout = self.layout.clone();

        if let Ok(mut s) = shared.lock() {
            if s.pwd_updating {
                return;
            }
            s.pwd_updating = true;
        }

        self.rt.spawn(async move {
            let msg = match change_mysql_root_password(&app_dir, port, &old_pwd, &new_pwd).await {
                Ok(()) => {
                    if let Ok(mut s) = shared.lock() {
                        s.latest_db_pwd = Some((id.clone(), new_pwd.clone()));
                    }
                    let tip = if new_pwd.is_empty() {
                        "已恢复 root 免密登录（连接串已同步更新）".to_string()
                    } else {
                        "root 密码已修改生效（连接串已同步更新）".to_string()
                    };
                    write_app_log(layout.root_path(), "INFO", &format!("{id}: {tip}"));
                    tip
                }
                Err(e) => {
                    let m = format!("{e:#}");
                    write_app_log(
                        layout.root_path(),
                        "ERROR",
                        &format!("{id} 修改密码失败: {m}"),
                    );
                    m
                }
            };
            if let Ok(mut s) = shared.lock() {
                s.pwd_updating = false;
                s.toast = Some((msg, Instant::now()));
            }
            ctx.notify();
        });
    }

    pub(super) fn tick_updater(&mut self, ctx: &UiWake) {
        let repo = self.release_repo_input.trim().to_string();
        let root = self.layout.root_path().to_path_buf();
        self.updater
            .tick_auto_check(self.auto_check_update, &self.rt, ctx, &repo, &root);
        match self.updater.status() {
            updater::UpdateStatus::Available(info) => {
                let key = format!("available:{}", info.version);
                if self.update_notified.as_deref() != Some(key.as_str()) {
                    self.update_notified = Some(key);
                    let action = if info.can_download() {
                        "可在「设置 → 关于与更新」中下载安装"
                    } else {
                        "可在「设置 → 关于与更新」中查看"
                    };
                    self.set_toast(format!("发现新版本 v{}，{action}", info.version));
                }
            }
            updater::UpdateStatus::Ready { info, .. } => {
                let key = format!("ready:{}", info.version);
                if self.update_notified.as_deref() != Some(key.as_str()) {
                    self.update_notified = Some(key);
                    self.set_toast(format!(
                        "v{} 已下载并校验，可在「设置 → 关于与更新」中安装并重启",
                        info.version
                    ));
                }
            }
            _ => {}
        }
    }

    /// 启动已校验的安装包后立刻退出。
    /// 不走 `on_exit`，避免「退出时停止服务」把数据库和中间件一起关掉。
    pub(super) fn install_downloaded_update(
        &mut self,
        ctx: &UiWake,
        info: &updater::ReleaseInfo,
        installer: &Path,
    ) {
        if self.updater.status().is_busy() {
            return;
        }
        self.persist_settings();
        self.updater
            .set_status(ctx, updater::UpdateStatus::Installing(info.clone()));
        match updater::launch_installer(installer) {
            Ok(()) => {
                write_app_log(
                    self.layout.root_path(),
                    "INFO",
                    &format!(
                        "已启动 v{} 安装程序，退出当前版本。托管服务保持运行",
                        info.version
                    ),
                );
                std::process::exit(0);
            }
            Err(e) => {
                self.updater.set_status(
                    ctx,
                    updater::UpdateStatus::Ready {
                        info: info.clone(),
                        installer: installer.to_path_buf(),
                    },
                );
                self.set_toast(format!("{e:#}"));
            }
        }
    }

    pub(super) fn set_toast(&self, msg: impl Into<String>) {
        let text = msg.into();
        let level = if text.contains("失败")
            || text.contains("错误")
            || text.contains("无效")
            || text.contains("无法")
        {
            "ERROR"
        } else {
            "INFO"
        };
        write_app_log(self.layout.root_path(), level, &text);
        if let Ok(mut s) = self.shared.lock() {
            s.toast = Some((text, Instant::now()));
            self.wake.notify();
        }
    }

    pub(super) fn effective_port(&self, view: &SoftwareStatusView) -> Option<u16> {
        self.port_overrides
            .get(&view.manifest.id)
            .and_then(|s| s.trim().parse::<u16>().ok())
            .filter(|&p| p > 0)
            .or(view.port)
            .or(view.manifest.default_port)
    }

    pub(super) fn spawn_refresh_views(&self, ctx: UiWake) {
        self.spawn_refresh_views_inner(ctx, false);
    }

    pub(super) fn spawn_refresh_views_manual(&self, ctx: UiWake) {
        self.spawn_refresh_views_inner(ctx, true);
    }

    pub(super) fn spawn_refresh_views_inner(&self, ctx: UiWake, notify: bool) {
        let catalog = self.catalog.clone();
        let layout = self.layout.clone();
        let mgr = self.process_mgr.clone();
        let shared = self.shared.clone();
        let seq = {
            let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
            guard.refresh_seq += 1;
            guard.refresh_seq
        };
        self.rt.spawn_blocking(move || {
            let list = catalog.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let views = compute_software_views(&list, &layout, &mgr, true);
            let running = views
                .iter()
                .filter(|v| v.manifest.is_service && v.installed && v.running)
                .count();
            let installed = views
                .iter()
                .filter(|v| v.manifest.is_service && v.installed)
                .count();
            if let Ok(mut s) = shared.lock() {
                if s.refresh_seq != seq {
                    return;
                }
                s.latest_views = Some(views);
                if notify {
                    s.toast = Some((
                        format!("状态已刷新：{running} 个服务运行中 / 共 {installed} 个已安装"),
                        Instant::now(),
                    ));
                }
            }
            ctx.notify();
        });
    }

    pub(super) fn reload_local_catalog(&self, ctx: UiWake) {
        let path = self.layout.catalog_file();
        match load_catalog(Some(&path)) {
            Ok(list) => {
                let count = list.len();
                *self.catalog.lock().unwrap_or_else(|e| e.into_inner()) = list;
                self.set_toast(format!("已重新加载本地软件源（共 {count} 个组件）"));
                self.spawn_refresh_views(ctx);
            }
            Err(e) => self.set_toast(format!("加载本地软件源失败: {e}")),
        }
    }

    pub(super) fn spawn_update_remote_catalog(&self, ctx: UiWake) {
        let raw_url = self.catalog_url_input.trim().to_string();
        if raw_url.is_empty() {
            self.set_toast("请输入远程 catalog.json 地址");
            return;
        }
        let _ = std::fs::write(self.layout.catalog_source_url_file(), &raw_url);

        {
            let mut s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            if s.catalog_updating {
                return;
            }
            s.catalog_updating = true;
        }

        let mut urls = Vec::new();
        if self.mirror_region == MirrorRegion::China && raw_url.contains("githubusercontent.com") {
            urls.push(format!("https://gh-proxy.com/{raw_url}"));
            urls.push(raw_url);
        } else {
            urls.push(raw_url);
        }

        let save_to = self.layout.catalog_file();
        let catalog = self.catalog.clone();
        let shared = self.shared.clone();
        self.rt.spawn(async move {
            let res = fetch_remote_catalog(&urls, &save_to).await;
            let msg = match res {
                Ok(list) => {
                    let count = list.len();
                    *catalog.lock().unwrap_or_else(|e| e.into_inner()) = list;
                    let m = format!("在线软件源更新成功（共 {count} 个组件）");
                    write_app_log(
                        save_to
                            .parent()
                            .and_then(|p| p.parent())
                            .unwrap_or(Path::new(".")),
                        "INFO",
                        &m,
                    );
                    m
                }
                Err(e) => {
                    let m = format!("在线更新失败: {e:#}");
                    write_app_log(
                        save_to
                            .parent()
                            .and_then(|p| p.parent())
                            .unwrap_or(Path::new(".")),
                        "ERROR",
                        &m,
                    );
                    m
                }
            };
            if let Ok(mut s) = shared.lock() {
                s.catalog_updating = false;
                s.views_dirty = true;
                s.toast = Some((msg, Instant::now()));
            }
            ctx.notify();
        });
    }

    pub(super) fn spawn_refresh_toolbox(&self, ctx: UiWake) {
        {
            let mut s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            if s.toolbox_loading {
                return;
            }
            s.toolbox_loading = true;
        }
        let shared = self.shared.clone();
        self.rt.spawn_blocking(move || {
            let ports = list_listening_ports().unwrap_or_default();
            let hosts = read_hosts_file().unwrap_or_else(|e| format!("读取 Hosts 文件失败: {e}"));
            if let Ok(mut s) = shared.lock() {
                s.latest_ports = Some(ports);
                s.latest_hosts = Some(hosts);
                s.toolbox_loading = false;
            }
            ctx.notify();
        });
    }

    pub(super) fn rebuild_port_filter_cache(&mut self) {
        let kw = self.port_filter.trim().to_lowercase();
        self.filtered_port_indices.clear();
        for (i, p) in self.ports.iter().enumerate() {
            if kw.is_empty()
                || p.port.to_string().contains(&kw)
                || p.process_name.to_lowercase().contains(&kw)
                || p.pid.to_string().contains(&kw)
            {
                self.filtered_port_indices.push(i);
            }
        }
        self.last_port_filter = self.port_filter.clone();
    }

    pub(super) fn trigger_install(&self, manifest: SoftwareManifest, ctx: UiWake) {
        let id = manifest.id.clone();
        let name = format!("{} {}", manifest.name, manifest.version);
        let cancel_flag = Arc::new(AtomicBool::new(false));
        {
            let mut s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            if !s.busy_ids.insert(id.clone()) {
                return;
            }
            s.cancel_flags.insert(id.clone(), cancel_flag.clone());
        }

        let layout = self.layout.clone();
        let shared = self.shared.clone();
        let region = self.mirror_region;
        self.rt.spawn(async move {
            let zip_dest = layout.download_file(&id);
            let extract_dest = layout.app_dir(&id);
            // 按所选区域优先排序镜像源，并自动保留另一套源作为失败兜底回退
            let mut ordered_urls = Vec::new();
            match region {
                MirrorRegion::China => {
                    ordered_urls.extend(manifest.mirrors_cn.iter().cloned());
                    ordered_urls.extend(manifest.mirrors.iter().cloned());
                }
                MirrorRegion::Global => {
                    ordered_urls.extend(manifest.mirrors.iter().cloned());
                    ordered_urls.extend(manifest.mirrors_cn.iter().cloned());
                }
            }
            ordered_urls.dedup();
            let res = download_and_extract_cancellable(
                &id,
                &ordered_urls,
                &zip_dest,
                &extract_dest,
                cancel_flag.clone(),
                |p| {
                    if let Ok(mut s) = shared.lock() {
                        s.downloads.insert(id.clone(), p);
                    }
                    ctx.notify();
                },
            )
            .await;

            if res.is_ok() {
                if let Some(link_name) = &manifest.env_link_name {
                    let link_path = layout.current_link(link_name);
                    if !link_path.exists() {
                        let _ = switch_junction(&link_path, &extract_dest);
                    }
                    if link_name == "maven" {
                        let _ = generate_aliyun_maven_settings(
                            &extract_dest.join("conf"),
                            &layout.data_dir("maven-repo"),
                        );
                    }
                }
            }

            let toast_text = match res {
                Ok(()) => {
                    let m = format!("{name} 安装完成");
                    write_app_log(layout.root_path(), "INFO", &m);
                    m
                }
                Err(_) if cancel_flag.load(Ordering::Relaxed) => {
                    let m = format!("已取消下载 {name}");
                    write_app_log(layout.root_path(), "INFO", &m);
                    m
                }
                Err(e) => {
                    let m = format!("{name} 安装失败: {e:#}");
                    write_app_log(layout.root_path(), "ERROR", &m);
                    m
                }
            };

            if let Ok(mut s) = shared.lock() {
                s.busy_ids.remove(&id);
                s.downloads.remove(&id);
                s.cancel_flags.remove(&id);
                s.views_dirty = true;
                s.toast = Some((toast_text, Instant::now()));
            }
            ctx.notify();
        });
    }

    pub(super) fn trigger_uninstall(&self, manifest: SoftwareManifest, ctx: UiWake) {
        let (tracked_running, _, _) = self.process_mgr.is_running(&manifest.id);
        let view_running = self
            .software_views
            .iter()
            .any(|v| v.manifest.id == manifest.id && v.running);
        if tracked_running || view_running {
            self.set_toast("请先停止该服务再卸载");
            return;
        }
        let id = manifest.id.clone();
        let name = format!("{} {}", manifest.name, manifest.version);
        {
            let mut s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            if !s.busy_ids.insert(id.clone()) {
                return;
            }
        }
        let dir = self.layout.app_dir(&id);
        let root = self.layout.root_path().to_path_buf();
        let shared = self.shared.clone();
        self.rt.spawn_blocking(move || {
            write_app_log(
                &root,
                "INFO",
                &format!("开始卸载 {name} ({})", dir.display()),
            );
            let res = safe_remove_app_dir(&dir);
            let toast_text = match res {
                Ok(()) => {
                    let m = format!("已卸载 {name}");
                    write_app_log(&root, "INFO", &m);
                    m
                }
                Err(e) => {
                    let m = format!("卸载失败: {e:#}");
                    write_app_log(&root, "ERROR", &m);
                    m
                }
            };
            if let Ok(mut s) = shared.lock() {
                s.busy_ids.remove(&id);
                s.views_dirty = true;
                s.toast = Some((toast_text, Instant::now()));
            }
            ctx.notify();
        });
    }

    pub(super) fn trigger_activate_env(&self, manifest: SoftwareManifest, ctx: UiWake) {
        let Some(link_name) = manifest.env_link_name.clone() else {
            return;
        };
        let target = self.layout.app_dir(&manifest.id);
        let link = self.layout.current_link(&link_name);
        let name = format!("{} {}", manifest.name, manifest.version);
        let shared = self.shared.clone();
        self.rt.spawn_blocking(move || {
            let msg = match switch_junction(&link, &target) {
                Ok(()) => format!("已切换 {name} → {}", link.display()),
                Err(e) => format!("切换版本失败: {e}"),
            };
            if let Ok(mut s) = shared.lock() {
                s.views_dirty = true;
                s.toast = Some((msg, Instant::now()));
            }
            ctx.notify();
        });
    }

    pub(super) fn trigger_toggle_service(&self, view: SoftwareStatusView, ctx: UiWake) {
        let id = view.manifest.id.clone();
        let name = format!("{} {}", view.manifest.name, view.manifest.version);
        let port = self.effective_port(&view);
        {
            let mut s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            if !s.busy_ids.insert(id.clone()) {
                return;
            }
        }

        let mgr = self.process_mgr.clone();
        let layout = self.layout.clone();
        let shared = self.shared.clone();
        self.rt.spawn(async move {
            let msg = if view.running {
                match mgr.stop_service(&view.manifest, &layout).await {
                    Ok(()) => {
                        let m = format!("已停止 {name}");
                        write_app_log(layout.root_path(), "INFO", &m);
                        m
                    }
                    Err(e) => {
                        let m = format!("停止 {name} 失败: {e:#}");
                        write_app_log(layout.root_path(), "ERROR", &m);
                        m
                    }
                }
            } else {
                match mgr.start_service(&view.manifest, &layout, port).await {
                    Ok(pid) => {
                        let m = format!("已启动 {name} (port={:?}, pid={:?})", port, pid);
                        write_app_log(layout.root_path(), "INFO", &m);
                        format!("已启动 {name}")
                    }
                    Err(e) => {
                        let m = format!("启动 {name} 失败: {e:#}");
                        write_app_log(layout.root_path(), "ERROR", &m);
                        m
                    }
                }
            };
            if let Ok(mut s) = shared.lock() {
                s.busy_ids.remove(&id);
                s.views_dirty = true;
                s.toast = Some((msg, Instant::now()));
            }
            ctx.notify();
        });
    }

    pub(super) fn trigger_open_config(&mut self, view: &SoftwareStatusView) {
        let app_dir = self.layout.app_dir(&view.manifest.id);
        let conf_dir = self.layout.conf_dir(&view.manifest.id);
        let data_dir = self.layout.data_dir(&view.manifest.id);
        let port = self.effective_port(view).unwrap_or(0);
        match ensure_service_config(
            view.manifest.config_kind.as_deref(),
            &app_dir,
            &conf_dir,
            &data_dir,
            port,
        ) {
            Ok(Some(path)) => {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                let visual = parse_visual_config(view.manifest.config_kind.as_deref(), &text, port);
                self.config_editor_advanced = visual.is_none();
                self.config_editor_error = None;
                self.config_editor_visual = visual;
                self.config_editor_view = Some(view.clone());
                self.config_editor_path = Some(path);
                self.config_editor_text = text;
                self.config_editor_dirty = false;
                self.db_new_pwd_input = self
                    .db_passwords
                    .get(&view.manifest.id)
                    .cloned()
                    .unwrap_or_default();
            }
            Ok(None) => {
                if view.manifest.config_kind.as_deref() == Some("postgres") {
                    self.set_toast(
                        "PostgreSQL 尚未初始化数据目录，请先点击「启动」完成首次初始化后再编辑配置",
                    );
                } else {
                    open_in_explorer(&app_dir);
                }
            }
            Err(e) => self.set_toast(format!("无法打开配置: {e}")),
        }
    }

    pub(super) fn trigger_restart_service(&self, view: SoftwareStatusView, ctx: UiWake) {
        let id = view.manifest.id.clone();
        let name = format!("{} {}", view.manifest.name, view.manifest.version);
        {
            let mut s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            if s.busy_ids.contains(&id) {
                return;
            }
            s.busy_ids.insert(id.clone());
            s.toast = Some((format!("正在重启 {name}..."), Instant::now()));
        }

        let port = self.effective_port(&view);
        let mgr = self.process_mgr.clone();
        let layout = self.layout.clone();
        let shared = self.shared.clone();

        self.rt.spawn(async move {
            let _ = mgr.stop_service(&view.manifest, &layout).await;
            tokio::time::sleep(Duration::from_millis(350)).await;
            let msg = match mgr.start_service(&view.manifest, &layout, port).await {
                Ok(pid) => {
                    let m = format!("已重启 {name} (port={:?}, pid={:?})", port, pid);
                    write_app_log(layout.root_path(), "INFO", &m);
                    format!("配置已生效，{name} 已重启完成")
                }
                Err(e) => {
                    let m = format!("重启 {name} 失败: {e:#}");
                    write_app_log(layout.root_path(), "ERROR", &m);
                    m
                }
            };
            if let Ok(mut s) = shared.lock() {
                s.busy_ids.remove(&id);
                s.views_dirty = true;
                s.toast = Some((msg, Instant::now()));
            }
            ctx.notify();
        });
    }

    pub(super) fn save_config_editor(&mut self) -> bool {
        let Some(ref path) = self.config_editor_path else {
            return false;
        };

        // 若处于可视化模式，先校验端口再合并回配置文本
        if !self.config_editor_advanced {
            if let Some(ref vcfg) = self.config_editor_visual {
                let port_str = match vcfg {
                    VisualConfig::Mysql { port, .. }
                    | VisualConfig::Redis { port, .. }
                    | VisualConfig::Nginx { port, .. }
                    | VisualConfig::Nacos { port, .. }
                    | VisualConfig::Postgres { port, .. }
                    | VisualConfig::Tomcat { port, .. }
                    | VisualConfig::MongoDb { port, .. }
                    | VisualConfig::Mailpit { port, .. } => port.trim(),
                };
                match port_str.parse::<u16>() {
                    Ok(pt) if pt > 0 => {
                        if let Some(ref view) = self.config_editor_view {
                            self.port_overrides
                                .insert(view.manifest.id.clone(), pt.to_string());
                        }
                    }
                    _ => {
                        self.set_toast("端口号无效，请输入 1 ~ 65535 之间的数字");
                        return false;
                    }
                }
                self.config_editor_text = apply_visual_config(&self.config_editor_text, vcfg);
            }
        }

        // Nginx 保存前自动使用 `nginx -t` 语法预检，拦截手写语法错误
        if let Some(ref view) = self.config_editor_view {
            if view.manifest.config_kind.as_deref() == Some("nginx") {
                let app_dir = self.layout.app_dir(&view.manifest.id);
                if let Err(e) = validate_nginx_config_text(&app_dir, path, &self.config_editor_text)
                {
                    self.set_toast(format!("{e:#}"));
                    return false;
                }
            }
        }

        // 保存前自动备份 .bak，防止误操作改坏配置
        if path.exists() {
            let bak_path = PathBuf::from(format!("{}.bak", path.to_string_lossy()));
            let _ = std::fs::copy(path, bak_path);
        }

        match std::fs::write(path, &self.config_editor_text) {
            Ok(()) => {
                self.config_editor_dirty = false;
                let running = self
                    .config_editor_view
                    .as_ref()
                    .map(|v| v.running)
                    .unwrap_or(false);
                if running {
                    self.set_toast("配置已保存（已自动备份 .bak），请重启服务生效");
                } else {
                    self.set_toast("配置已保存（已自动备份 .bak）");
                }
                true
            }
            Err(e) => {
                self.set_toast(format!("保存配置失败: {e}"));
                false
            }
        }
    }

    pub(super) fn reset_config_editor_default(&mut self) {
        let Some(ref view) = self.config_editor_view else {
            return;
        };
        let app_dir = self.layout.app_dir(&view.manifest.id);
        let data_dir = self.layout.data_dir(&view.manifest.id);
        let port = view.manifest.default_port.unwrap_or(0);
        if let Some(default_txt) = default_service_config_content(
            view.manifest.config_kind.as_deref(),
            &app_dir,
            &data_dir,
            port,
        ) {
            self.config_editor_visual =
                parse_visual_config(view.manifest.config_kind.as_deref(), &default_txt, port);
            self.config_editor_text = default_txt;
            self.config_editor_dirty = true;
            self.set_toast("已恢复官方安全默认模板，点击「保存配置」生效");
        }
    }

    pub(super) fn trigger_kill_port(&self, p: PortOccupancy, ctx: UiWake) {
        let shared = self.shared.clone();
        self.rt.spawn_blocking(move || {
            let msg = match kill_pid(p.pid) {
                Ok(()) => format!("已结束进程 {} (PID {})", p.process_name, p.pid),
                Err(e) => format!("{e}"),
            };
            let ports = list_listening_ports().unwrap_or_default();
            if let Ok(mut s) = shared.lock() {
                s.latest_ports = Some(ports);
                s.toast = Some((msg, Instant::now()));
            }
            ctx.notify();
        });
    }

    pub(super) fn open_logs(&mut self, view: &SoftwareStatusView) {
        self.log_target_id = Some(view.manifest.id.clone());
        self.log_target_title =
            format!("{} {} 实时日志", view.manifest.name, view.manifest.version);
        let log_file = self.layout.log_file(&view.manifest.id);
        self.log_lines = self
            .process_mgr
            .load_persisted_logs(&view.manifest.id, &log_file);
        self.log_filter.clear();
        self.log_level_filter = LogLevelFilter::All;
        self.last_log_poll = Instant::now();
    }

    pub(super) fn sync_sites_and_reload(&self, sync_domain_to_hosts: Option<String>, ctx: UiWake) {
        if let Err(err) = save_sites(self.layout.root_path(), &self.sites) {
            self.set_toast(format!("保存站点失败：{err}"));
            return;
        }
        let nginx_view = self
            .software_views
            .iter()
            .find(|v| v.manifest.config_kind.as_deref() == Some("nginx") && v.installed)
            .cloned();
        let Some(nginx) = nginx_view else {
            self.set_toast("站点配置已保存（安装 Nginx 后自动生效）");
            return;
        };

        let sites = self.sites.clone();
        let layout = self.layout.clone();
        let shared = self.shared.clone();
        let nginx_id = nginx.manifest.id.clone();
        let nginx_port = self.effective_port(&nginx).unwrap_or(80);
        let nginx_running = nginx.running;

        self.rt.spawn_blocking(move || {
            let app_dir = layout.app_dir(&nginx_id);
            let conf_dir = layout.conf_dir(&nginx_id);
            let data_dir = layout.data_dir(&nginx_id);
            let vhosts_dir = conf_dir.join("vhosts");
            let sites_data_root = layout.root_path().join("data").join("sites");

            let sync_res =
                ensure_service_config(Some("nginx"), &app_dir, &conf_dir, &data_dir, nginx_port)
                    .and_then(|opt| {
                        let conf_path = opt.unwrap_or_else(|| conf_dir.join("nginx.conf"));
                        sync_nginx_vhosts(&conf_path, &vhosts_dir, &sites_data_root, &sites)?;
                        if nginx_running {
                            reload_nginx(&app_dir, &conf_path)?;
                        }
                        Ok(())
                    });

            // 按需将站点域名写入 Windows Hosts（127.0.0.1 <domain>）
            let mut hosts_note = String::new();
            if let Some(dom) = sync_domain_to_hosts {
                let clean = dom.trim();
                if !clean.is_empty() && !clean.eq_ignore_ascii_case("localhost") {
                    if let Ok(raw) = read_hosts_file() {
                        let mut entries = parse_hosts_entries(&raw);
                        let exists = entries
                            .iter()
                            .any(|e| e.enabled && e.domain.eq_ignore_ascii_case(clean));
                        if !exists {
                            entries.push(HostEntry {
                                ip: "127.0.0.1".to_string(),
                                domain: clean.to_string(),
                                comment: "Moka Site".to_string(),
                                enabled: true,
                            });
                            let new_hosts = render_hosts_file(&raw, &entries);
                            match write_hosts_file(&new_hosts) {
                                Ok(()) => {
                                    if let Ok(mut s) = shared.lock() {
                                        s.latest_hosts = Some(new_hosts);
                                    }
                                    hosts_note = format!("，已写入 Hosts ({clean})");
                                }
                                Err(_) => {
                                    hosts_note =
                                        "（Hosts 写入未授权，可稍后在工具箱手动添加）".to_string();
                                }
                            }
                        }
                    }
                }
            }

            let msg = match sync_res {
                Ok(()) => {
                    let base = if nginx_running {
                        "站点已同步并热重载 Nginx 生效"
                    } else {
                        "站点配置已同步（启动 Nginx 后生效）"
                    };
                    let full = format!("{base}{hosts_note}");
                    write_app_log(layout.root_path(), "INFO", &full);
                    full
                }
                Err(e) => {
                    let m = format!("{e:#}");
                    write_app_log(layout.root_path(), "ERROR", &m);
                    m
                }
            };
            if let Ok(mut s) = shared.lock() {
                s.toast = Some((msg, Instant::now()));
            }
            ctx.notify();
        });
    }

    pub(super) fn act(&mut self, action: UiAction) {
        let ctx = &self.wake.clone();
        match action {
            UiAction::Install(m) => self.trigger_install(m, ctx.clone()),
            UiAction::CancelDownload(id) => {
                if let Ok(s) = self.shared.lock() {
                    if let Some(flag) = s.cancel_flags.get(&id) {
                        flag.store(true, Ordering::Relaxed);
                    }
                }
            }
            UiAction::Uninstall(m) => self.trigger_uninstall(m, ctx.clone()),
            UiAction::ActivateEnv(m) => self.trigger_activate_env(m, ctx.clone()),
            UiAction::ToggleService(v) => self.trigger_toggle_service(v, ctx.clone()),
            UiAction::StartAllServices => {
                let targets: Vec<SoftwareStatusView> = self
                    .software_views
                    .iter()
                    .filter(|v| v.manifest.is_service && v.installed && !v.running)
                    .cloned()
                    .collect();
                if targets.is_empty() {
                    self.set_toast("所有已安装服务已在运行中");
                } else {
                    for v in targets {
                        self.trigger_toggle_service(v, ctx.clone());
                    }
                }
            }
            UiAction::StopAllServices => {
                let targets: Vec<SoftwareStatusView> = self
                    .software_views
                    .iter()
                    .filter(|v| v.manifest.is_service && v.running)
                    .cloned()
                    .collect();
                if targets.is_empty() {
                    self.set_toast("当前没有运行中的服务");
                } else {
                    for v in targets {
                        self.trigger_toggle_service(v, ctx.clone());
                    }
                }
            }
            UiAction::StartPreset(preset_name, ids) => {
                let mut started = 0usize;
                let mut missing: Vec<String> = Vec::new();
                for id in &ids {
                    if let Some(v) = self
                        .software_views
                        .iter()
                        .find(|v| &v.manifest.id == id)
                        .cloned()
                    {
                        if !v.installed {
                            missing.push(format!("{} {}", v.manifest.name, v.manifest.version));
                        } else if !v.running {
                            self.trigger_toggle_service(v, ctx.clone());
                            started += 1;
                        }
                    }
                }
                if !missing.is_empty() {
                    self.set_toast(format!(
                        "{preset_name}：缺少 {}，请先在软件商店安装",
                        missing.join("、")
                    ));
                } else if started > 0 {
                    self.set_toast(format!("正在一键启动 {preset_name} ({started} 个服务)"));
                } else {
                    self.set_toast(format!("{preset_name} 服务已全部在运行"));
                }
            }
            UiAction::OpenPresetEditor(idx_opt) => {
                self.preset_editing_idx = idx_opt;
                if let Some(idx) = idx_opt {
                    if let Some(existing) = self.presets.get(idx) {
                        self.preset_name_input = existing.name.clone();
                        self.preset_selected_ids = existing.service_ids.iter().cloned().collect();
                    }
                } else {
                    self.preset_name_input.clear();
                    self.preset_selected_ids.clear();
                }
                self.preset_modal_open = true;
            }
            UiAction::OpenLogs(v) => self.open_logs(&v),
            UiAction::OpenDir(path) => open_in_explorer(&path),
            UiAction::OpenConfig(v) => self.trigger_open_config(&v),
            UiAction::KillPort(p) => self.trigger_kill_port(p, ctx.clone()),
            UiAction::SwitchTab(tab) => {
                self.active_tab = tab;
                if tab == NavTab::Toolbox {
                    self.dev_mirrors = inspect_dev_mirrors();
                    if !self.toolbox_loaded {
                        self.spawn_refresh_toolbox(ctx.clone());
                    }
                }
                if tab == NavTab::Settings {
                    self.cache_size_bytes =
                        calc_dir_size(&self.layout.root_path().join("downloads"));
                }
            }
            UiAction::OpenMokaTerminal => {
                open_moka_terminal(self.layout.root_path());
                self.set_toast("已打开 Moka 专属开发终端（零污染系统 PATH）");
            }
            UiAction::OpenUrl(url) => {
                ctx.app.update(move |s, tx| {
                    if let Err(err) = tx.open_url(&url) {
                        s.set_toast(format!("打开链接失败：{err:?}"));
                    }
                });
            }
            UiAction::CopyConnStr(uri) => {
                ctx.app.update(move |_, tx| tx.copy(uri));
                self.set_toast("已复制连接串");
            }
            UiAction::OpenSiteEditor(idx_opt) => {
                self.site_editing_idx = idx_opt;
                if let Some(idx) = idx_opt {
                    if let Some(s) = self.sites.get(idx) {
                        self.site_domain_input = s.domain.clone();
                        self.site_port_input = s.port.to_string();
                        self.site_root_input = s.root_dir.clone();
                        self.site_ssl_enabled = s.ssl_enabled;
                        self.site_ssl_port_input = s.ssl_port.to_string();
                        self.site_ssl_cert_input = s.ssl_cert.clone();
                        self.site_ssl_key_input = s.ssl_key.clone();
                        self.site_proxy_rules = s.proxy_rules.clone();
                        self.site_sync_hosts = false;
                    }
                } else {
                    self.site_domain_input.clear();
                    self.site_port_input = "80".to_string();
                    self.site_root_input.clear();
                    self.site_ssl_enabled = false;
                    self.site_ssl_port_input = "443".to_string();
                    self.site_ssl_cert_input.clear();
                    self.site_ssl_key_input.clear();
                    self.site_proxy_rules.clear();
                    self.site_sync_hosts = true;
                }
                self.site_modal_open = true;
            }
            UiAction::ToggleSiteEnabled(idx) => {
                if let Some(s) = self.sites.get_mut(idx) {
                    s.enabled = !s.enabled;
                }
                self.sync_sites_and_reload(None, ctx.clone());
            }
            UiAction::DeleteSite(idx) => {
                if idx < self.sites.len() {
                    self.sites.remove(idx);
                    self.sync_sites_and_reload(None, ctx.clone());
                }
            }
            UiAction::ReloadNginx => {
                self.sync_sites_and_reload(None, ctx.clone());
            }
            UiAction::InstallLocalCa => {
                let shared = self.shared.clone();
                let layout = self.layout.clone();
                let c = ctx.clone();
                {
                    let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
                    if s.ca_busy {
                        return;
                    }
                    s.ca_busy = true;
                }
                self.set_toast("正在安装 Moka Local Dev CA，请在系统弹窗中点击「是」确认信任...");
                self.rt.spawn_blocking(move || {
                    let ssl_dir = layout.root_path().join("ssl");
                    let res = ensure_local_root_ca(&ssl_dir)
                        .and_then(|(ca_crt, _)| install_user_root_ca(&ca_crt));
                    let trusted = is_user_root_ca_installed();
                    let msg = match res {
                        Ok(()) => {
                            write_app_log(
                                layout.root_path(),
                                "INFO",
                                "已安装并信任 Moka Local Dev CA 到当前用户受信任根存储",
                            );
                            "已信任 Moka Local Dev CA（重开浏览器后本地 HTTPS 自动绿锁）"
                                .to_string()
                        }
                        Err(e) => {
                            write_app_log(
                                layout.root_path(),
                                "WARN",
                                &format!("安装本地根证书未完成: {e}"),
                            );
                            format!("安装本地 CA 未完成: {e}")
                        }
                    };
                    let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
                    s.ca_busy = false;
                    s.ca_trusted_update = Some(trusted);
                    s.toast = Some((msg, Instant::now()));
                    c.notify();
                });
            }
            UiAction::UninstallLocalCa => {
                let shared = self.shared.clone();
                let layout = self.layout.clone();
                let c = ctx.clone();
                {
                    let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
                    if s.ca_busy {
                        return;
                    }
                    s.ca_busy = true;
                }
                self.rt.spawn_blocking(move || {
                    let res = uninstall_user_root_ca();
                    let trusted = is_user_root_ca_installed();
                    let msg = match res {
                        Ok(()) => {
                            write_app_log(
                                layout.root_path(),
                                "INFO",
                                "已从当前用户受信任根存储移除 Moka Local Dev CA",
                            );
                            "已移除 Moka Local Dev CA 信任".to_string()
                        }
                        Err(e) => {
                            write_app_log(
                                layout.root_path(),
                                "WARN",
                                &format!("移除本地根证书失败: {e}"),
                            );
                            format!("移除本地 CA 失败: {e}")
                        }
                    };
                    let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
                    s.ca_busy = false;
                    s.ca_trusted_update = Some(trusted);
                    s.toast = Some((msg, Instant::now()));
                    c.notify();
                });
            }
            UiAction::OpenDbBackup(svc) => {
                let bdir = self
                    .layout
                    .root_path()
                    .join("backups")
                    .join(&svc.manifest.id);
                self.backup_files = list_db_backups(&bdir);
                self.backup_modal_svc = Some(svc);
            }
            UiAction::SetDevMirror(kind, use_china) => match set_dev_mirror(kind, use_china) {
                Ok(path) => {
                    self.dev_mirrors = inspect_dev_mirrors();
                    let mode_lbl = if use_china {
                        "国内高速镜像"
                    } else {
                        "官方默认源"
                    };
                    write_app_log(
                        self.layout.root_path(),
                        "INFO",
                        &format!(
                            "已切换 {} 为 {} ({})",
                            kind.label(),
                            mode_lbl,
                            path.display()
                        ),
                    );
                    self.set_toast(format!("已将 {} 切换为{}", kind.label(), mode_lbl));
                }
                Err(e) => {
                    write_app_log(
                        self.layout.root_path(),
                        "ERROR",
                        &format!("切换 {} 镜像失败: {e}", kind.label()),
                    );
                    self.set_toast(format!("切换 {} 失败: {e}", kind.label()));
                }
            },
            UiAction::SetAllDevMirrors(use_china) => {
                let mut errs = Vec::new();
                for kind in DevMirrorKind::ALL {
                    if let Err(e) = set_dev_mirror(kind, use_china) {
                        errs.push(format!("{}: {e}", kind.label()));
                    }
                }
                self.dev_mirrors = inspect_dev_mirrors();
                let mode_lbl = if use_china {
                    "国内高速镜像"
                } else {
                    "官方默认源"
                };
                if errs.is_empty() {
                    write_app_log(
                        self.layout.root_path(),
                        "INFO",
                        &format!("已将全部 4 项包管理器切换为{mode_lbl}"),
                    );
                    self.set_toast(format!("已将 npm / pip / Go / Maven 全部切换为{mode_lbl}"));
                } else {
                    self.set_toast(format!("部分镜像切换失败: {}", errs.join("；")));
                }
            }
        }
    }
}

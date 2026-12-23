use super::*;
use widgets::*;

pub(super) enum Confirm {
    Kill(PortOccupancy),
    Uninstall(Box<SoftwareManifest>),
    Site(usize),
    Trust,
    Cache,
    Catalog,
    RemoveBackup(PathBuf),
    Restore(PathBuf),
    ClearLogs,
    RemovePreset,
    Discard,
}
impl Confirm {
    fn message(&self, s: &MokaApp) -> String {
        match self {
            Self::Kill(v) => format!(
                "结束 {}（PID {}）将中断该进程的所有任务。",
                v.process_name, v.pid
            ),
            Self::Uninstall(m) => {
                format!("卸载 {} {} 将移除这个版本的程序目录。", m.name, m.version)
            }
            Self::Site(i) => format!("删除站点 {} 后会同步 Nginx 配置。", s.sites[*i].domain),
            Self::Trust => {
                "将 Moka 本地开发根证书添加到当前用户的受信任根存储。请妥善保管根证书私钥。".into()
            }
            Self::Cache => "删除下载目录中的缓存文件。已安装的程序和数据会保留。".into(),
            Self::Catalog => "恢复内置软件源会移除当前的本地自定义清单。".into(),
            Self::Restore(path) => format!(
                "恢复 {} 会修改当前数据库，请确保已有独立备份。",
                path.display()
            ),
            Self::RemoveBackup(path) => format!("永久删除备份文件 {}？", path.display()),
            Self::ClearLogs => "清空当前服务的内存日志和磁盘日志文件？".into(),
            Self::RemovePreset => "删除这个启动场景？已安装的服务会保留。".into(),
            Self::Discard => "关闭编辑器会丢失未保存的配置修改。".into(),
        }
    }
}
impl MokaApp {
    fn confirm_action(&mut self) {
        let Some(action) = self.confirm.take() else {
            return;
        };
        match action {
            Confirm::Trust => self.act(UiAction::InstallLocalCa),
            Confirm::Uninstall(m) => self.act(UiAction::Uninstall(*m)),
            Confirm::Site(i) => self.act(UiAction::DeleteSite(i)),
            Confirm::Kill(v) => self.act(UiAction::KillPort(v)),
            Confirm::Cache => {
                if !self.shared.lock().unwrap().downloads.is_empty() {
                    self.set_toast("请等待当前下载完成");
                    return;
                }
                let dir = self.layout.root_path().join("downloads");
                for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                    if entry.path().is_file() {
                        let _ = std::fs::remove_file(entry.path());
                    }
                }
                self.cache_size_bytes = calc_dir_size(&dir);
                self.set_toast(format!("剩余缓存 {}", format_bytes(self.cache_size_bytes)));
            }
            Confirm::Catalog => match std::fs::remove_file(self.layout.catalog_file()) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => self.set_toast(e.to_string()),
                _ => self.reload_local_catalog(self.wake.clone()),
            },
            Confirm::Restore(path) => self.run_backup(Some(path)),
            Confirm::RemoveBackup(path) => {
                if let Some(parent) = path.parent() {
                    match std::fs::remove_file(&path) {
                        Ok(()) => self.backup_files = list_db_backups(parent),
                        Err(e) => self.set_toast(e.to_string()),
                    }
                }
            }
            Confirm::ClearLogs => {
                if let Some(id) = &self.log_target_id {
                    match std::fs::write(self.layout.log_file(id), "") {
                        Ok(()) => {
                            self.process_mgr.clear_logs(id);
                            self.log_lines.clear();
                        }
                        Err(e) => self.set_toast(e.to_string()),
                    }
                }
            }
            Confirm::RemovePreset => self.save_preset(true),
            Confirm::Discard => {
                self.config_editor_dirty = false;
                self.dismiss();
            }
        }
    }
    pub(super) fn dismiss(&mut self) {
        if self.confirm.take().is_some() {
            return;
        }
        if self.config_editor_view.is_some() && self.config_editor_dirty {
            self.confirm = Some(Confirm::Discard);
            return;
        }
        self.config_editor_view = None;
        self.config_editor_visual = None;
        self.config_editor_path = None;
        self.config_editor_error = None;
        self.config_editor_text.clear();
        self.db_new_pwd_input.clear();
        self.backup_modal_svc = None;
        self.log_target_id = None;
        self.site_modal_open = false;
        self.preset_modal_open = false;
        self.edits.clear();
    }
    pub(super) fn modal(&self, p: P) -> Option<El> {
        let (title, body, footer) = if let Some(confirm) = &self.confirm {
            (
                "请确认操作".into(),
                stack().child(p.body(confirm.message(self)).wrap()),
                line()
                    .child(p.btn("取消", Self::dismiss))
                    .child(p.danger("确认", Self::confirm_action)),
            )
        } else if self.preset_modal_open {
            self.preset_form(p)
        } else if self.site_modal_open {
            self.site_form(p)
        } else if let Some(v) = &self.config_editor_view {
            self.config_form(p, v)
        } else if let Some(id) = &self.log_target_id {
            self.logs(p, id)
        } else if let Some(svc) = &self.backup_modal_svc {
            self.backups(p, svc)
        } else {
            return None;
        };
        let confirm = self.confirm.is_some();
        let key = if confirm {
            "confirm"
        } else if self.log_target_id.is_some() {
            "logs"
        } else if self.site_modal_open {
            "site"
        } else if self.preset_modal_open {
            "preset"
        } else if self.backup_modal_svc.is_some() {
            "backups"
        } else {
            "config"
        };
        let head = line()
            .w_full()
            .child(
                label(title.clone(), 18., 630., p.text_primary)
                    .grow(1.)
                    .truncate(),
            )
            .child(p.btn("关闭", Self::dismiss).key("close-dialog"));
        let mut dialog = col()
            .key(format!("dialog-{key}"))
            .role("dialog")
            .label(title)
            .modal(true, Self::dismiss)
            .on_escape(|s: &mut Self, _| s.dismiss())
            .w(if confirm {
                440.
            } else if self.preset_modal_open {
                560.
            } else {
                790.
            })
            .max_w_frac(0.94)
            .max_h_frac(0.88)
            .radius(16.)
            .padding(22.)
            .gap(16.)
            .fill(p.bg_card)
            .border(1., p.border_subtle)
            .shadow(12., 36., Color::BLACK.alpha(0.16))
            .child(head);
        dialog = if confirm {
            dialog.child(body)
        } else {
            let content = if self.log_target_id.is_some() {
                body
            } else {
                scroll(format!("scroll-{key}"), false).child(body.pr(8.).pb(8.))
            };
            dialog.h_frac(0.84).child(content)
        };
        Some(
            el().key("dialog-backdrop")
                .absolute(0., 0.)
                .w_full()
                .h_full()
                .fill(Color::BLACK.alpha(0.34))
                .center()
                .child(
                    dialog
                        .child(p.rule())
                        .child(line().w_full().child(spacer()).child(footer)),
                ),
        )
    }

    fn preset_form(&self, p: P) -> (String, El, El) {
        let mut form = stack()
            .child(p.sub("场景名称"))
            .child(
                self.field(
                    "preset-name",
                    "例如，本地开发",
                    &self.preset_name_input,
                    |s, v| s.preset_name_input = v,
                )
                .w_full(),
            )
            .child(p.rule())
            .child(
                p.sub("选择随场景启动的服务，未安装的服务将在启动时提示。")
                    .wrap(),
            );
        for v in self.software_views.iter().filter(|v| v.manifest.is_service) {
            let id = v.manifest.id.clone();
            let checked = self.preset_selected_ids.contains(&id);
            form = form.child(p.toggle(
                format!(
                    "{} {}  {}",
                    v.manifest.name,
                    v.manifest.version,
                    if v.installed { "" } else { "· 未安装" }
                ),
                checked,
                move |s| {
                    if !s.preset_selected_ids.remove(&id) {
                        s.preset_selected_ids.insert(id.clone());
                    }
                },
            ));
        }
        let mut foot = line();
        if self.preset_editing_idx.is_some() {
            foot = foot.child(p.danger("删除场景", |s| s.confirm = Some(Confirm::RemovePreset)));
        }
        (
            "启动场景".into(),
            form,
            foot.child(
                p.primary("保存场景", |s| s.save_preset(false))
                    .key("save-preset"),
            ),
        )
    }
    fn save_preset(&mut self, remove: bool) {
        let mut items = self.presets.clone();
        let name = self.preset_name_input.trim().to_owned();
        let mut auto = self.auto_start_preset.clone();
        if let Some(i) = self.preset_editing_idx {
            if items[i].name == auto {
                auto = if remove { String::new() } else { name.clone() };
            }
            items.remove(i);
        }
        if !remove {
            if name.is_empty() || items.iter().any(|p| p.name == name) {
                self.set_toast("请输入未被其他场景使用的名称");
                return;
            }
            let service_ids: Vec<_> = self
                .software_views
                .iter()
                .filter(|v| {
                    v.manifest.is_service && self.preset_selected_ids.contains(&v.manifest.id)
                })
                .map(|v| v.manifest.id.clone())
                .collect();
            if service_ids.is_empty() {
                self.set_toast("请至少选择一个服务");
                return;
            }
            items.insert(
                self.preset_editing_idx.unwrap_or(items.len()),
                ServicePreset { name, service_ids },
            );
        }
        match save_presets(self.layout.root_path(), &items) {
            Ok(()) => {
                self.presets = items;
                self.auto_start_preset = auto;
                self.persist_settings();
                self.dismiss();
                self.set_toast("已更新启动场景");
            }
            Err(e) => self.set_toast(format!("保存场景失败：{e}")),
        }
    }

    fn site_form(&self, p: P) -> (String, El, El) {
        let mut body = stack()
            .child(p.sub("域名和 HTTP 端口"))
            .child(
                line()
                    .w_full()
                    .child(
                        self.field(
                            "site-domain",
                            "api.local",
                            &self.site_domain_input,
                            |s, v| s.site_domain_input = v,
                        )
                        .grow(1.)
                        .min_w(0.),
                    )
                    .child(
                        self.field("site-port", "HTTP", &self.site_port_input, |s, v| {
                            s.site_port_input = v
                        })
                        .w(100.),
                    ),
            )
            .child(p.sub("站点根目录（可选）"))
            .child(
                self.field(
                    "site-root",
                    "留空使用默认目录",
                    &self.site_root_input,
                    |s, v| s.site_root_input = v,
                )
                .w_full(),
            )
            .child(
                p.toggle("同步写入 Windows Hosts", self.site_sync_hosts, |s| {
                    s.site_sync_hosts = !s.site_sync_hosts
                }),
            )
            .child(p.toggle("启用本地 HTTPS", self.site_ssl_enabled, |s| {
                s.site_ssl_enabled = !s.site_ssl_enabled
            }));
        if self.site_ssl_enabled {
            body = body
                .child(
                    line()
                        .child(p.body("HTTPS 端口"))
                        .child(
                            self.field(
                                "site-ssl-port",
                                "443",
                                &self.site_ssl_port_input,
                                |s, v| s.site_ssl_port_input = v,
                            )
                            .w(90.),
                        )
                        .child(p.btn("生成本地证书", Self::generate_site_cert)),
                )
                .child(
                    self.field(
                        "site-cert",
                        "证书文件",
                        &self.site_ssl_cert_input,
                        |s, v| s.site_ssl_cert_input = v,
                    )
                    .w_full(),
                )
                .child(
                    self.field(
                        "site-key",
                        "私钥文件",
                        &self.site_ssl_key_input,
                        |s, v| s.site_ssl_key_input = v,
                    )
                    .w_full(),
                );
        }
        body = body.child(p.rule()).child(self.proxy_form(p, true));
        (
            "站点配置".into(),
            body,
            line().child(p.primary("保存站点", Self::save_site).key("save-site")),
        )
    }
    fn generate_site_cert(&mut self) {
        let dom = if self.site_domain_input.trim().is_empty() {
            "localhost"
        } else {
            self.site_domain_input.trim()
        };
        let ssl_dir = self.layout.conf_dir("nginx-1.26").join("ssl");
        match generate_local_ssl_cert(&ssl_dir, dom) {
            Ok((cp, kp)) => {
                self.site_ssl_cert_input = cp.to_string_lossy().replace('\\', "/");
                self.site_ssl_key_input = kp.to_string_lossy().replace('\\', "/");
                self.set_toast(format!("已为 {dom} 生成本地 SSL 证书"));
            }
            Err(e) => self.set_toast(format!("生成证书失败: {e}")),
        }
    }
    fn save_site(&mut self) {
        let ctx = self.wake.clone();
        let domain = self.site_domain_input.trim().to_string();
        let port = self.site_port_input.trim().parse::<u16>().unwrap_or(0);
        let ssl_port = self.site_ssl_port_input.trim().parse::<u16>().unwrap_or(0);
        if self.site_ssl_enabled && ssl_port == 0 {
            self.set_toast("请输入有效的 HTTPS 端口");
            return;
        }
        if domain.is_empty()
            || domain.contains(['/', '\\', ' ', ';', '{', '}', '\r', '\n'])
            || domain.contains("..")
        {
            self.set_toast("请输入站点域名（例如 api.local）");
        } else if port == 0 {
            self.set_toast("HTTP 端口无效，请输入 1 ~ 65535");
        } else {
            let enabled = self
                .site_editing_idx
                .and_then(|i| self.sites.get(i))
                .map(|s| s.enabled)
                .unwrap_or(true);
            let id = self
                .site_editing_idx
                .and_then(|i| self.sites.get(i))
                .map(|s| s.id.clone())
                .unwrap_or_else(|| format!("site_{}", chrono::Local::now().timestamp_millis()));
            let cfg = SiteConfig {
                id,
                domain: domain.clone(),
                port,
                root_dir: self.site_root_input.trim().to_string(),
                enabled,
                ssl_enabled: self.site_ssl_enabled,
                ssl_port,
                ssl_cert: self.site_ssl_cert_input.trim().to_string(),
                ssl_key: self.site_ssl_key_input.trim().to_string(),
                proxy_rules: self.site_proxy_rules.clone(),
            };
            if let Some(idx) = self.site_editing_idx {
                if idx < self.sites.len() {
                    self.sites[idx] = cfg;
                }
            } else {
                self.sites.push(cfg);
            }
            let sync_dom = if self.site_sync_hosts {
                Some(domain)
            } else {
                None
            };
            self.dismiss();
            self.sync_sites_and_reload(sync_dom, ctx);
        }
    }

    fn logs(&self, p: P, id: &str) -> (String, El, El) {
        let mut controls = line().w_full().child(
            self.field("log-filter", "搜索日志", &self.log_filter, |s, v| {
                s.log_filter = v
            })
            .grow(1.)
            .min_w(0.),
        );
        for (level, name) in [
            (LogLevelFilter::All, "全部"),
            (LogLevelFilter::Errors, "错误"),
            (LogLevelFilter::Warnings, "警告"),
        ] {
            controls = controls.child(p.choose(name, self.log_level_filter == level, move |s| {
                s.log_level_filter = level
            }));
        }
        controls = controls.child(p.choose("自动滚动", self.log_auto_scroll, |s| {
            s.log_auto_scroll = !s.log_auto_scroll
        }));
        let kw = self.log_filter.to_lowercase();
        let mut indices = Vec::new();
        for (i, l) in self.log_lines.iter().enumerate() {
            if !kw.is_empty() && !l.to_lowercase().contains(&kw) {
                continue;
            }
            let err = is_error_log(l);
            let warn = is_warn_log(l);
            if (self.log_level_filter == LogLevelFilter::Errors && !err)
                || (self.log_level_filter == LogLevelFilter::Warnings && !warn)
            {
                continue;
            }
            indices.push((
                i,
                if err {
                    p.danger_text
                } else if warn {
                    p.accent_text
                } else {
                    p.text_secondary
                },
            ));
        }
        let count = indices.len();
        let rows = if count == 0 {
            stack().padding(12.).child(p.muted("没有匹配的日志"))
        } else {
            let keys: Vec<_> = indices.iter().map(|(index, _)| *index).collect();
            stack()
                .key("log-list")
                .gap(3.)
                .growth(rune::GrowthSpec::default())
                .virtual_rows(
                    count,
                    16.,
                    move |_: &Self, i| format!("log-{}", keys[i]).into(),
                    move |s: &Self, i| {
                        let (index, ink) = indices[i];
                        text(s.log_lines[index].clone())
                            .font(TextStyle::new(12., 400.).mono())
                            .color(ink)
                            .selectable(true)
                            .w_full()
                            .wrap_anywhere()
                    },
                )
        };
        let path = self.layout.log_file(id);
        let body = stack().grow(1.).min_h(0.).child(controls).child(
            scroll("log-rows", self.log_auto_scroll)
                .padding(12.)
                .radius(9.)
                .fill(p.bg_root)
                .child(rows),
        );
        (
            self.log_target_title.clone(),
            body,
            line()
                .child(p.muted(format!("{count} 行")))
                .child(p.btn("复制全部", |s| s.copy(s.log_lines.join("\n"))))
                .child(p.btn("打开文件", move |s| {
                    if path.exists() {
                        actions::open_file_default(&path)
                    } else {
                        s.set_toast("日志文件尚未生成")
                    }
                }))
                .child(p.danger("清空日志", |s| s.confirm = Some(Confirm::ClearLogs))),
        )
    }
    fn backups(&self, p: P, v: &SoftwareStatusView) -> (String, El, El) {
        let busy = self.shared.lock().unwrap().backup_busy;
        let dir = self.layout.root_path().join("backups").join(&v.manifest.id);
        let mut body = stack().child(p.sub(dir.display().to_string()).selectable(true).wrap());
        if !v.running {
            body = body.child(p.sub("请启动数据库后再导出或恢复 SQL 快照。"));
        }
        if self.backup_files.is_empty() {
            body = body.child(p.muted("暂无备份"));
        }
        for b in &self.backup_files {
            let path = b.path.clone();
            let del = path.clone();
            let mut r = line().w_full().child(
                col()
                    .grow(1.)
                    .shrink()
                    .gap(5.)
                    .child(p.body(b.file_name.clone()).truncate())
                    .child(p.sub(format!(
                        "{}  ·  {}",
                        b.modified_label,
                        format_bytes(b.size_bytes)
                    ))),
            );
            if !busy {
                if v.running {
                    r = r.child(p.btn("恢复", move |s| {
                        s.confirm = Some(Confirm::Restore(path.clone()))
                    }));
                }
                r = r.child(p.danger("删除", move |s| {
                    s.confirm = Some(Confirm::RemoveBackup(del.clone()))
                }));
            }
            body = body.child(r);
        }
        let mut foot =
            line().child(p.btn(
                "打开备份目录",
                move |s| match std::fs::create_dir_all(&dir) {
                    Ok(()) => actions::open_in_explorer(&dir),
                    Err(e) => s.set_toast(e.to_string()),
                },
            ));
        if busy {
            foot = foot.child(p.muted("处理中…"));
        } else if v.running {
            foot = foot.child(p.primary("立即备份", |s| s.run_backup(None)));
        }
        (format!("{} · 数据库备份", v.manifest.name), body, foot)
    }
    fn run_backup(&self, restore: Option<PathBuf>) {
        let Some(v) = &self.backup_modal_svc else {
            return;
        };
        let id = v.manifest.id.clone();
        let dir = self.layout.root_path().join("backups").join(&id);
        let kind = v.manifest.config_kind.clone().unwrap_or_default();
        let app = self.layout.app_dir(&id);
        let Some(port) = self.effective_port(v) else {
            return;
        };
        let pwd = self.db_passwords.get(&id).cloned().unwrap_or_default();
        let wake = self.wake.app.clone();
        {
            let mut shared = self.shared.lock().unwrap();
            if shared.backup_busy {
                return;
            }
            shared.backup_busy = true;
        }
        self.rt.spawn_blocking(move || {
            let result = match restore {
                Some(path) => {
                    restore_database(&kind, &app, port, &pwd, &path).map(|_| "数据库已恢复".into())
                }
                None => backup_database(&kind, &app, port, &pwd, &dir, &id)
                    .map(|path| format!("已备份到 {}", path.display())),
            };
            let files = list_db_backups(&dir);
            wake.update(move |s, _| {
                s.shared.lock().unwrap().backup_busy = false;
                if s.backup_modal_svc
                    .as_ref()
                    .is_some_and(|v| v.manifest.id == id)
                {
                    s.backup_files = files;
                }
                s.set_toast(result.unwrap_or_else(|e| format!("数据库操作失败：{e:#}")));
            });
        });
    }
}

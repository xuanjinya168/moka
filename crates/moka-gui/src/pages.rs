use super::*;
use actions::{category_label, service_quick_action};
use modals::Confirm;
use widgets::*;

pub(super) fn view(s: &MokaApp, _: &mut Cx<MokaApp>) -> El {
    let p = s.palette();
    let mut nav = col()
        .w(220.)
        .h_full()
        .fill(p.bg_sidebar)
        .px(10.)
        .pb(12.)
        .gap(5.)
        .child(
            line()
                .w_full()
                .h(64.)
                .px(10.)
                .window_drag()
                .gap(11.)
                .child(
                    el().size(28., 28.)
                        .center()
                        .radius(10.)
                        .fill(p.primary_bg)
                        .child(
                            rune::icon(&rune_theme_opencode::icons::WORKSPACE, 16.)
                                .color(p.primary_fg),
                        ),
                )
                .child(label("Moka", 15., 600., p.text_primary)),
        );
    for tab in NavTab::ALL {
        if tab == NavTab::Settings {
            nav = nav.child(spacer()).child(p.rule());
        }
        let selected = tab == s.active_tab;
        nav = nav.child(
            line()
                .key(format!("nav-{tab:?}"))
                .w_full()
                .h(36.)
                .px(12.)
                .gap(12.)
                .radius(12.)
                .role("button")
                .label(tab.title())
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .fill(if selected {
                    p.selection
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(if selected { p.selection } else { p.hover })
                .motion(rune::tok::motion::SNAPPY)
                .on_press(move |s: &mut MokaApp| s.act(UiAction::SwitchTab(tab)))
                .child(
                    el().size(24., 24.)
                        .radius(6.)
                        .center()
                        .fill(if selected {
                            p.primary_bg
                        } else {
                            p.bg_card_alt
                        })
                        .child(tab.icon(if selected {
                            p.primary_fg
                        } else {
                            p.text_secondary
                        })),
                )
                .child(label(
                    tab.title(),
                    13.,
                    if selected { 560. } else { 450. },
                    if selected {
                        p.text_primary
                    } else {
                        p.text_secondary
                    },
                )),
        );
    }
    nav = nav.child(
        line()
            .w_full()
            .px(12.)
            .h(32.)
            .child(p.muted(format!("v{APP_VERSION}")))
            .child(spacer())
            .child(p.muted(if p.is_dark { "深色" } else { "浅色" }))
            .child(rune::icon(&rune_theme_opencode::icons::APPEARANCE, 16.).color(p.text_muted))
            .key("toggle-theme")
            .role("button")
            .label("切换外观")
            .focusable(true)
            .cursor(Cursor::Pointer)
            .on_press(MokaApp::toggle_theme),
    );
    let mut tools = line();
    let (desc, body) = match s.active_tab {
        NavTab::Dashboard | NavTab::Services => {
            tools = tools
                .child(
                    p.btn("刷新状态", |s| {
                        s.spawn_refresh_views_manual(s.wake.clone())
                    })
                    .key("refresh"),
                )
                .child(p.primary("打开终端", |s| s.act(UiAction::OpenMokaTerminal)));
            if s.active_tab == NavTab::Dashboard {
                ("查看本地运行环境，快速启动常用服务", s.dashboard(p))
            } else {
                ("配置端口、查看日志和管理本地服务", s.services(p))
            }
        }
        NavTab::Sites => {
            tools = tools
                .child(p.action("重载 Nginx", UiAction::ReloadNginx))
                .child(
                    p.primary("+ 新建站点", |s| s.act(UiAction::OpenSiteEditor(None)))
                        .key("new-site"),
                );
            ("通过 Nginx 管理域名、反向代理与本地 HTTPS", s.sites_page(p))
        }
        NavTab::Store => {
            tools = tools
                .child(p.btn("管理软件源", |s| {
                    s.active_tab = NavTab::Settings;
                    s.settings_tab = SettingsSubTab::Sources;
                }))
                .child(p.btn(
                    if s.mirror_region == MirrorRegion::China {
                        "大陆镜像优先"
                    } else {
                        "国际官方优先"
                    },
                    MokaApp::toggle_mirror,
                ));
            ("安装开发工具与服务，按项目切换版本", s.store(p))
        }
        NavTab::Toolbox => {
            tools = tools.child(p.btn("重新扫描端口", |s| {
                s.spawn_refresh_toolbox(s.wake.clone())
            }));
            ("管理包管理器镜像、监听端口与 Hosts", s.toolbox(p))
        }
        NavTab::Settings => ("自定义偏好、软件源和版本更新", s.settings(p)),
    };
    let header = line()
        .w_full()
        .px(28.)
        .pb(20.)
        .child(
            col()
                .gap(6.)
                .grow(1.)
                .shrink()
                .child(
                    label(s.active_tab.title(), 15., 560., p.text_primary)
                        .role("heading")
                        .level(1),
                )
                .child(p.sub(desc).truncate()),
        )
        .child(tools);
    let mut main = col()
        .grow(1.)
        .min_w(0.)
        .h_full()
        .child(row().h(38.).w_full().window_drag())
        .child(header);
    if s.active_tab == NavTab::Store {
        main = main.child(s.filters(p));
    }
    if s.active_tab == NavTab::Settings {
        main = main.child(s.settings_tabs(p));
    }
    let key = if s.active_tab == NavTab::Settings {
        format!("settings-{:?}", s.settings_tab)
    } else {
        format!("page-{:?}", s.active_tab)
    };
    main = main.child(scroll(key, false).child(body.px(28.).pb(28.)));
    let mut root = row()
        .w_full()
        .h_full()
        .fill(p.bg_root)
        .child(nav)
        .child(el().w(1.).h_full().fill(p.border_subtle))
        .child(main);
    if let Some(modal) = s.modal(p) {
        root = root.child(modal);
    }
    let toast = s
        .shared
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .toast
        .clone();
    if let Some((msg, _)) = toast {
        root = root.child(
            row()
                .key("toast-host")
                .absolute(0., 6.)
                .w_full()
                .center()
                .child(
                    el().key("toast")
                        .role("status")
                        .max_w(610.)
                        .fill(p.text_primary)
                        .radius(9.)
                        .px(15.)
                        .py(9.)
                        .child(label(msg, 12., 500., p.bg_root).wrap()),
                ),
        );
    }
    root
}

impl MokaApp {
    pub(super) fn toggle_theme(&mut self, tx: &mut Tx) {
        self.theme_mode = if self.theme_mode == ThemeMode::ClaudeDark {
            ThemeMode::ClaudeLight
        } else {
            ThemeMode::ClaudeDark
        };
        let scheme = if self.theme_mode == ThemeMode::ClaudeDark {
            rune::ColorScheme::Dark
        } else {
            rune::ColorScheme::Light
        };
        tx.set_color_scheme(scheme);
        self.wake.app.set_color_scheme(scheme);
        self.persist_settings();
    }
    pub(super) fn toggle_mirror(&mut self) {
        self.mirror_region = if self.mirror_region == MirrorRegion::China {
            MirrorRegion::Global
        } else {
            MirrorRegion::China
        };
        self.persist_settings();
    }
    fn dashboard(&self, p: P) -> El {
        let installed = self.software_views.iter().filter(|v| v.installed).count();
        let active: Vec<_> = self.software_views.iter().filter(|v| v.running).collect();
        let memory = active
            .iter()
            .filter_map(|v| v.pid.and_then(|pid| self.proc_metrics.get(&pid)))
            .map(|m| m.memory_bytes)
            .sum();
        let mut stats = line().w_full().gap(12.);
        for (name, num, icon, ink) in [
            (
                "运行中服务",
                active.len().to_string(),
                NavTab::Services,
                p.success_text,
            ),
            (
                "已安装软件",
                installed.to_string(),
                NavTab::Store,
                p.accent_text,
            ),
            (
                "服务内存",
                if !active.is_empty() && memory == 0 {
                    "采集中".into()
                } else {
                    format_bytes(memory)
                },
                NavTab::Dashboard,
                if p.is_dark {
                    Color::srgb(0xb6b7fb)
                } else {
                    Color::srgb(0x6261a8)
                },
            ),
        ] {
            stats = stats.child(
                col()
                    .w(0.)
                    .grow(1.)
                    .gap(6.)
                    .padding(18.)
                    .radius(14.)
                    .fill(p.bg_card)
                    .border(1., p.border_subtle)
                    .child(
                        line().w_full().child(p.sub(name)).child(spacer()).child(
                            el().size(30., 30.)
                                .radius(9.)
                                .fill(ink.alpha(0.1))
                                .center()
                                .child(icon.icon(ink)),
                        ),
                    )
                    .child(label(num, 26., 650., p.text_primary)),
            );
        }
        let mut scene = p.card().child(
            line()
                .w_full()
                .child(p.title("快捷启动"))
                .child(spacer())
                .child(
                    p.action("+ 新建场景", UiAction::OpenPresetEditor(None))
                        .key("new-preset"),
                ),
        );
        for (i, preset) in self.presets.iter().enumerate() {
            let names = preset
                .service_ids
                .iter()
                .map(|id| {
                    self.software_views
                        .iter()
                        .find(|v| v.manifest.id == *id)
                        .map(|v| v.manifest.name.as_str())
                        .unwrap_or(id)
                })
                .collect::<Vec<_>>()
                .join("  ·  ");
            scene = scene.child(
                line()
                    .w_full()
                    .key(format!("preset-{i}"))
                    .child(
                        col()
                            .grow(1.)
                            .shrink()
                            .gap(4.)
                            .child(p.body(preset.name.clone()))
                            .child(p.muted(names).truncate()),
                    )
                    .child(p.action("编辑", UiAction::OpenPresetEditor(Some(i))))
                    .child(p.action(
                        "启动场景",
                        UiAction::StartPreset(preset.name.clone(), preset.service_ids.clone()),
                    )),
            );
        }
        let mut env = p.card().child(
            line()
                .w_full()
                .child(p.title("语言与构建工具"))
                .child(spacer())
                .child(p.action("软件商店", UiAction::SwitchTab(NavTab::Store))),
        );
        let mut empty = true;
        for v in self
            .software_views
            .iter()
            .filter(|v| v.installed && v.manifest.env_link_name.is_some())
        {
            empty = false;
            let status = if v.active_env {
                p.badge("当前版本", p.success_text)
            } else {
                p.action("切换版本", UiAction::ActivateEnv(v.manifest.clone()))
            };
            env = env.child(
                line()
                    .w_full()
                    .child(p.body(format!("{}  {}", v.manifest.name, v.manifest.version)))
                    .child(spacer())
                    .child(status),
            );
        }
        if empty {
            env = env.child(
                p.sub("尚未安装运行时。可从软件商店添加 Node.js、JDK、Go 等开发工具。")
                    .wrap(),
            );
        }
        let path = self.layout.root_path().to_path_buf();
        env = env.child(p.rule()).child(
            line()
                .w_full()
                .child(p.muted("运行目录"))
                .child(
                    p.sub(path.display().to_string())
                        .grow(1.)
                        .truncate()
                        .selectable(true),
                )
                .child(p.btn("复制", |s| {
                    let path = s.layout.root_path().display().to_string();
                    s.copy(path);
                }))
                .child(p.action("打开", UiAction::OpenDir(path))),
        );
        stack()
            .gap(16.)
            .child(stats)
            .child(scene)
            .child(env)
            .child(self.service_list(p, true))
    }
    pub(super) fn copy(&self, t: String) {
        self.wake.app.update(move |s, tx| {
            tx.copy(t);
            s.set_toast("已复制到剪贴板");
        });
    }
    pub(super) fn service_button(&self, v: &SoftwareStatusView) -> El {
        let p = self.palette();
        let id = v.manifest.id.clone();
        if self.busy(&id) {
            return p.badge("处理中", p.text_muted);
        }
        let action = move |s: &mut Self| {
            if let Some(v) = s
                .software_views
                .iter()
                .find(|v| v.manifest.id == id)
                .cloned()
            {
                if !v.running
                    && s.port_overrides
                        .get(&id)
                        .is_some_and(|v| !v.is_empty() && v.parse::<u16>().unwrap_or(0) == 0)
                {
                    s.set_toast("请输入 1 至 65535 的有效端口");
                    return;
                }
                s.act(UiAction::ToggleService(v));
            }
        };
        if v.running {
            p.danger("停止", action)
        } else {
            p.primary("启动", action)
        }
    }
    fn services(&self, p: P) -> El {
        stack().child(self.service_list(p, false))
    }
    fn service_list(&self, p: P, compact: bool) -> El {
        let mut list = p.card().child(
            line()
                .w_full()
                .child(p.title(if compact {
                    "本地服务"
                } else {
                    "已安装服务"
                }))
                .child(spacer())
                .child(p.action("全部启动", UiAction::StartAllServices))
                .child(p.action("全部停止", UiAction::StopAllServices)),
        );
        let mut count = 0;
        for v in self
            .software_views
            .iter()
            .filter(|v| v.manifest.is_service && v.installed)
        {
            count += 1;
            let m = &v.manifest;
            let id = m.id.clone();
            let mut r = line()
                .w_full()
                .key(format!("service-{id}"))
                .child(p.title(m.name.clone()))
                .child(p.muted(m.version.clone()))
                .child(if v.running {
                    p.badge("运行中", p.success_text)
                } else {
                    p.badge("已停止", p.text_muted)
                })
                .child(spacer());
            if let Some(pid) = v.pid {
                r = r.child(p.sub(format!("PID {pid}")).key("pid"));
                if let Some(metrics) = self.proc_metrics.get(&pid) {
                    r = r.child(
                        p.sub(format!(
                            "{}  ·  {}",
                            format_bytes(metrics.memory_bytes),
                            format_uptime(metrics.uptime_secs)
                        ))
                        .key("metrics"),
                    );
                }
            }
            if v.port.is_some() || m.default_port.is_some() {
                if v.running || compact {
                    r = r.child(p.body(format!(
                        ":{}",
                        v.port.or(self.effective_port(v)).unwrap_or_default()
                    )));
                } else {
                    let val = self
                        .effective_port(v)
                        .map(|v| v.to_string())
                        .unwrap_or_default();
                    r = r.child(p.muted("端口")).child(
                        self.field(
                            format!("port-{id}"),
                            "端口",
                            self.port_overrides.get(&id).unwrap_or(&val),
                            move |s, value| {
                                s.port_overrides.insert(id.clone(), value);
                            },
                        )
                        .w(76.),
                    );
                }
            }
            r = r.child(self.service_button(v).key(format!("toggle-{}", m.id)));
            list = list.child(p.rule()).child(r);
            if !compact {
                let mut ops = line().key(format!("actions-{}", m.id)).w_full().child(
                    p.muted(v.install_path.clone())
                        .selectable(true)
                        .grow(1.)
                        .shrink()
                        .truncate(),
                );
                if v.running {
                    if let Some((title, url, value)) =
                        service_quick_action(v, self.db_passwords.get(&m.id).map(String::as_str))
                    {
                        ops = ops.child(
                            p.action(
                                title,
                                if url {
                                    UiAction::OpenUrl(value)
                                } else {
                                    UiAction::CopyConnStr(value)
                                },
                            )
                            .key("quick"),
                        );
                    }
                }
                if matches!(m.config_kind.as_deref(), Some("mysql" | "postgres")) {
                    ops = ops.child(p.action("备份", UiAction::OpenDbBackup(v.clone())));
                }
                list = list.child(
                    ops.child(
                        p.action("目录", UiAction::OpenDir(v.install_path.clone().into()))
                            .key("service-dir"),
                    )
                    .child(
                        p.action("日志", UiAction::OpenLogs(v.clone()))
                            .key(format!("log-{}", m.id)),
                    )
                    .child(
                        p.action("配置", UiAction::OpenConfig(v.clone()))
                            .key(format!("config-{}", m.id)),
                    ),
                );
            }
        }
        if count == 0 {
            list = list.child(
                line()
                    .w_full()
                    .child(p.sub("还没有本地服务，安装后即可在这里管理。"))
                    .child(spacer())
                    .child(p.action("去安装", UiAction::SwitchTab(NavTab::Store))),
            );
        }
        if compact && count > 0 {
            list = list.child(p.action("管理所有服务", UiAction::SwitchTab(NavTab::Services)));
        }
        list
    }

    fn sites_page(&self, p: P) -> El {
        let mut status = line().w_full().child(p.title("Nginx"));
        if let Some(v) = self
            .software_views
            .iter()
            .find(|v| v.installed && v.manifest.config_kind.as_deref() == Some("nginx"))
        {
            status = status
                .child(p.sub(if v.running { "运行中" } else { "已停止" }))
                .child(spacer())
                .child(p.action("配置", UiAction::OpenConfig(v.clone())))
                .child(self.service_button(v));
        } else {
            status = status
                .child(p.sub("尚未安装，站点会先保存在本地"))
                .child(spacer())
                .child(p.action("去安装", UiAction::SwitchTab(NavTab::Store)));
        }
        let mut cert = line()
            .w_full()
            .child(p.body("本地 HTTPS 根证书"))
            .child(spacer());
        cert = cert.child(if self.shared.lock().unwrap().ca_busy {
            p.muted("处理中")
        } else if self.ca_trusted {
            p.action("移除信任", UiAction::UninstallLocalCa)
        } else {
            p.btn("安装并信任", |s| s.confirm = Some(Confirm::Trust))
        });
        let mut sites = p
            .card()
            .child(line().w_full().child(p.title("站点")).child(spacer()));
        if self.sites.is_empty() {
            sites = sites.child(p.sub("新建站点可配置静态目录、反向代理和本地 HTTPS。"));
        }
        for (i, v) in self.sites.iter().enumerate() {
            let url = if v.ssl_enabled {
                format!("https://{}:{}", v.domain, v.ssl_port)
            } else {
                format!("http://{}:{}", v.domain, v.port)
            };
            let mut ops = line()
                .w_full()
                .child(p.title(v.domain.clone()).truncate().shrink())
                .child(p.badge(
                    if v.enabled { "已启用" } else { "已停用" },
                    if v.enabled {
                        p.success_text
                    } else {
                        p.text_muted
                    },
                ))
                .child(spacer());
            if v.enabled {
                ops = ops.child(p.action("访问", UiAction::OpenUrl(url.clone())));
            }
            sites = sites
                .child(p.rule())
                .child(
                    ops.child(p.action(
                        if v.enabled { "停用" } else { "启用" },
                        UiAction::ToggleSiteEnabled(i),
                    ))
                    .child(p.action("编辑", UiAction::OpenSiteEditor(Some(i))))
                    .child(p.danger("删除", move |s| s.confirm = Some(Confirm::Site(i)))),
                )
                .child(
                    p.sub(format!(
                        "{url}   ·   {} 条代理规则    {}",
                        v.proxy_rules.len(),
                        v.root_dir
                    ))
                    .wrap(),
                );
        }
        stack()
            .child(p.card().child(status).child(p.rule()).child(cert))
            .child(sites)
    }

    fn filters(&self, p: P) -> El {
        use SoftwareCategory::*;
        let mut cats = line()
            .gap(4.)
            .child(p.choose("全部", self.store_filter.is_none(), |s| {
                s.store_filter = None
            }));
        for cat in [Runtime, BuildTool, Database, Cache, Web, Middleware] {
            cats = cats.child(p.choose(
                category_label(&cat),
                self.store_filter.as_ref() == Some(&cat),
                move |s| s.store_filter = Some(cat.clone()),
            ));
        }
        stack()
            .px(28.)
            .pb(16.)
            .child(
                self.field(
                    "store-search",
                    "搜索软件、版本或描述",
                    &self.store_search,
                    |s, t| s.store_search = t,
                )
                .w_full(),
            )
            .child(cats)
    }
    fn store(&self, p: P) -> El {
        let kw = self.store_search.trim().to_lowercase();

        // 按软件名称自动分组（同名多版本合并为一张卡片，卡片内切换版本）
        let mut group_order: Vec<String> = Vec::new();
        let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
        for (idx, item) in self.software_views.iter().enumerate() {
            if let Some(ref f) = self.store_filter {
                if &item.manifest.category != f {
                    continue;
                }
            }
            if !kw.is_empty()
                && !item.manifest.name.to_lowercase().contains(&kw)
                && !item.manifest.version.to_lowercase().contains(&kw)
                && !item.manifest.description.to_lowercase().contains(&kw)
            {
                continue;
            }
            let key = item.manifest.name.clone();
            if !groups.contains_key(&key) {
                group_order.push(key.clone());
            }
            groups.entry(key).or_default().push(idx);
        }
        if group_order.is_empty() {
            return p.card().child(p.sub("没有符合条件的软件"));
        }
        let mut body = p.card();
        let mut first = true;
        for name in group_order {
            let indices = &groups[&name];
            let v = indices
                .iter()
                .map(|&i| &self.software_views[i])
                .find(|v| self.store_selected_versions.get(&name) == Some(&v.manifest.id))
                .unwrap_or(&self.software_views[indices[0]]);
            let m = &v.manifest;
            let mut top = line()
                .w_full()
                .child(p.title(name.clone()))
                .child(p.badge(category_label(&m.category), p.text_secondary));
            if v.installed {
                top = top.child(p.badge(
                    if v.active_env {
                        "当前版本"
                    } else {
                        "已安装"
                    },
                    p.success_text,
                ));
            }
            top = top.child(spacer());
            let prog = self.shared.lock().unwrap().downloads.get(&m.id).cloned();
            if self.busy(&m.id) {
                top = top.child(if prog.is_some() {
                    p.action("取消下载", UiAction::CancelDownload(m.id.clone()))
                } else {
                    p.sub("处理中")
                });
            } else if v.installed {
                top = top
                    .child(p.action("打开目录", UiAction::OpenDir(v.install_path.clone().into())));
                if m.env_link_name.is_some() && !v.active_env {
                    top = top.child(p.action("切换到此版本", UiAction::ActivateEnv(m.clone())));
                }
                if !v.running {
                    let manifest = m.clone();
                    top = top.child(p.danger("卸载", move |s| {
                        s.confirm = Some(Confirm::Uninstall(Box::new(manifest.clone())))
                    }));
                } else {
                    top = top.child(p.action("管理服务", UiAction::SwitchTab(NavTab::Services)));
                }
            } else {
                let m = m.clone();
                top = top.child(p.primary("安装", move |s| s.act(UiAction::Install(m.clone()))));
            }
            if !first {
                body = body.child(p.rule());
            }
            first = false;
            let mut section = col()
                .w_full()
                .gap(8.)
                .key(format!("software-{name}"))
                .child(top)
                .child(p.sub(m.description.clone()).wrap());
            for chunk in indices.chunks(6) {
                let mut versions = line();
                for &i in chunk {
                    let it = &self.software_views[i];
                    let (key, id) = (name.clone(), it.manifest.id.clone());
                    versions = versions.child(p.choose(
                        format!(
                            "{}{}",
                            it.manifest.version,
                            if it.installed { "  ✓" } else { "" }
                        ),
                        id == m.id,
                        move |s| {
                            s.store_selected_versions.insert(key.clone(), id.clone());
                        },
                    ));
                }
                section = section.child(versions);
            }
            if let Some(prog) = prog {
                let frac = (prog.percent / 100.).clamp(0., 1.);
                section = section
                    .child(p.sub(format!("{}  ·  {:.0}%", prog.message, prog.percent)))
                    .child(
                        row()
                            .h(5.)
                            .w_full()
                            .fill(p.bg_sidebar)
                            .radius(3.)
                            .child(
                                el().w(0.)
                                    .grow(frac)
                                    .h_full()
                                    .fill(p.text_primary)
                                    .radius(3.),
                            )
                            .child(el().w(0.).grow(1. - frac)),
                    );
            }
            body = body.child(section);
        }
        body
    }
}

use super::*;
use modals::Confirm;
use updater::UpdateStatus;
use widgets::*;

impl MokaApp {
    pub(super) fn toolbox(&self, p: P) -> El {
        let mut mirrors = p.card().child(
            line()
                .w_full()
                .child(p.title("包管理器镜像"))
                .child(spacer())
                .child(p.action("全部使用国内镜像", UiAction::SetAllDevMirrors(true)))
                .child(p.action("全部恢复官方源", UiAction::SetAllDevMirrors(false))),
        );
        for m in &self.dev_mirrors {
            mirrors = mirrors.child(
                line()
                    .w_full()
                    .child(p.body(m.kind.label()).w(112.))
                    .child(
                        p.sub(m.current_url.clone())
                            .grow(1.)
                            .shrink()
                            .truncate()
                            .selectable(true),
                    )
                    .child(p.badge(
                        if m.is_china { "镜像" } else { "官方" },
                        if m.is_china {
                            p.success_text
                        } else {
                            p.text_muted
                        },
                    ))
                    .child(p.action(
                        if m.is_china {
                            "恢复官方源"
                        } else {
                            "切换国内镜像"
                        },
                        UiAction::SetDevMirror(m.kind, !m.is_china),
                    )),
            );
        }
        let loading = self.shared.lock().unwrap().toolbox_loading;
        let mut ports = p.card().child(
            line()
                .w_full()
                .child(p.title("监听端口"))
                .child(p.muted(format!("{} 项", self.filtered_port_indices.len())))
                .child(spacer())
                .child(
                    self.field(
                        "port-filter",
                        "搜索端口、PID 或进程名",
                        &self.port_filter,
                        |s, v| {
                            s.port_filter = v;
                            s.rebuild_port_filter_cache();
                        },
                    )
                    .w(252.),
                ),
        );
        if loading {
            ports = ports.child(p.sub("正在扫描本机端口…"));
        } else if self.filtered_port_indices.is_empty() {
            ports = ports.child(p.muted("没有匹配的监听端口"));
        } else {
            let rows = stack()
                .key("port-list")
                .gap(6.)
                .growth(rune::GrowthSpec::default())
                .virtual_rows(
                    self.filtered_port_indices.len(),
                    32.,
                    |s: &Self, i| format!("port-{}", s.filtered_port_indices[i]).into(),
                    move |s: &Self, i| {
                        let v = &s.ports[s.filtered_port_indices[i]];
                        let item = v.clone();
                        line()
                            .w_full()
                            .child(
                                p.badge(format!("{}  {}", v.protocol, v.port), p.accent_text)
                                    .w(112.),
                            )
                            .child(p.body(v.process_name.clone()).grow(1.).shrink().truncate())
                            .child(p.muted(v.local_addr.clone()).w(130.).truncate())
                            .child(p.sub(format!("PID {}", v.pid)).w(88.))
                            .child(p.danger("结束进程", move |s| {
                                s.confirm = Some(Confirm::Kill(item.clone()))
                            }))
                    },
                );
            ports = ports.child(
                col()
                    .h(248.)
                    .w_full()
                    .child(scroll("ports", false).child(rows)),
            );
        }
        let mut hosts = p.card().child(
            line()
                .w_full()
                .child(p.title("Hosts"))
                .child(spacer())
                .child(
                    p.action(
                        "打开目录",
                        UiAction::OpenDir(
                            PathBuf::from(
                                std::env::var_os("SystemRoot")
                                    .unwrap_or_else(|| "C:\\Windows".into()),
                            )
                            .join("System32/drivers/etc"),
                        ),
                    ),
                )
                .child(if self.hosts_dirty {
                    p.primary("保存修改", |s| s.spawn_save_hosts(s.wake.clone()))
                } else {
                    p.muted("系统域名映射")
                }),
        );
        if !self.toolbox_loaded {
            return stack()
                .child(mirrors)
                .child(ports)
                .child(hosts.child(p.muted("正在读取…")));
        }
        if self.hosts_text.starts_with("读取 Hosts 文件失败") {
            return stack()
                .child(mirrors)
                .child(ports)
                .child(hosts.child(p.sub(self.hosts_text.clone())));
        }
        hosts = hosts.child(
            line()
                .w_full()
                .child(
                    self.field("host-ip", "IP 地址", &self.host_new_ip, |s, v| {
                        s.host_new_ip = v
                    })
                    .w(135.),
                )
                .child(
                    self.field("host-name", "域名", &self.host_new_domain, |s, v| {
                        s.host_new_domain = v
                    })
                    .grow(1.)
                    .min_w(0.),
                )
                .child(
                    self.field("host-note", "备注", &self.host_new_comment, |s, v| {
                        s.host_new_comment = v
                    })
                    .w(160.),
                )
                .child(p.btn("+ 添加", |s| {
                    let (ip, name) = (s.host_new_ip.trim(), s.host_new_domain.trim());
                    if ip.parse::<std::net::IpAddr>().is_err()
                        || name.is_empty()
                        || name.contains(char::is_whitespace)
                        || name.contains('#')
                    {
                        s.set_toast("请输入有效的 IP 和域名");
                        return;
                    }
                    s.host_entries.push(HostEntry {
                        ip: ip.into(),
                        domain: name.into(),
                        comment: s.host_new_comment.trim().into(),
                        enabled: true,
                    });
                    s.hosts_dirty = true;
                    s.host_new_domain.clear();
                    s.host_new_comment.clear();
                })),
        );
        for (i, h) in self.host_entries.iter().enumerate() {
            hosts = hosts.child(
                line()
                    .w_full()
                    .child(p.choose(
                        if h.enabled { "已启用" } else { "已禁用" },
                        h.enabled,
                        move |s| {
                            s.host_entries[i].enabled = !s.host_entries[i].enabled;
                            s.hosts_dirty = true;
                        },
                    ))
                    .child(
                        self.field(format!("ip-{i}"), "IP 地址", &h.ip, move |s, v| {
                            s.host_entries[i].ip = v;
                            s.hosts_dirty = true;
                        })
                        .w(130.),
                    )
                    .child(
                        self.field(format!("domain-{i}"), "域名", &h.domain, move |s, v| {
                            s.host_entries[i].domain = v;
                            s.hosts_dirty = true;
                        })
                        .min_w(0.)
                        .grow(1.),
                    )
                    .child(
                        self.field(format!("note-{i}"), "备注", &h.comment, move |s, v| {
                            s.host_entries[i].comment = v;
                            s.hosts_dirty = true;
                        })
                        .w(120.),
                    )
                    .child(p.danger("移除", move |s| {
                        s.host_entries.remove(i);
                        s.hosts_dirty = true;
                    })),
            );
        }
        stack().child(mirrors).child(ports).child(hosts)
    }

    pub(super) fn settings_tabs(&self, p: P) -> El {
        use SettingsSubTab::*;
        let mut tabs = line().px(28.).pb(16.);
        for (tab, name) in [
            (General, "通用"),
            (Sources, "软件源与路径"),
            (Guide, "使用指南"),
            (About, "关于与更新"),
        ] {
            tabs = tabs.child(
                p.choose(name, self.settings_tab == tab, move |s| {
                    s.settings_tab = tab
                })
                .key(format!("settings-{tab:?}")),
            );
        }
        tabs
    }
    pub(super) fn settings(&self, p: P) -> El {
        match self.settings_tab {
            SettingsSubTab::General => {
                let panel = self.tray_style == TrayStyle::Panel;
                let appearance =
                    p.card()
                        .child(p.title("外观与窗口"))
                        .child(p.toggle_tx("深色外观", p.is_dark, Self::toggle_theme))
                        .child(p.toggle(
                            "关闭主窗口时隐藏到系统托盘",
                            self.minimize_to_tray,
                            |s| {
                                s.minimize_to_tray = !s.minimize_to_tray;
                                s.persist_settings();
                            },
                        ))
                        .child(
                            line()
                                .w_full()
                                .child(p.body("托盘右键操作"))
                                .child(spacer())
                                .child(p.choose("快捷面板", panel, |s| {
                                    s.change_tray(TrayStyle::Panel)
                                }))
                                .child(p.choose("原生菜单", !panel, |s| {
                                    s.change_tray(TrayStyle::Menu)
                                })),
                        );
                let mut behavior = p
                    .card()
                    .child(p.title("启动与退出"))
                    .child(p.toggle("登录 Windows 时启动 Moka", self.auto_start, |s| {
                        match set_auto_start(!s.auto_start) {
                            Ok(()) => {
                                s.auto_start = !s.auto_start;
                                s.persist_settings();
                            }
                            Err(e) => s.set_toast(format!("设置失败：{e}")),
                        }
                    }))
                    .child(p.toggle(
                        "彻底退出时停止托管服务",
                        self.stop_on_exit,
                        |s| {
                            s.stop_on_exit = !s.stop_on_exit;
                            s.persist_settings();
                        },
                    ))
                    .child(p.rule())
                    .child(p.sub("启动 Moka 时自动运行的场景"));
                let mut choices = vec![String::new()];
                choices.extend(self.presets.iter().map(|p| p.name.clone()));
                for group in choices.chunks(3) {
                    let mut r = line();
                    for name in group {
                        let key = name.clone();
                        r = r.child(p.choose(
                            if name.is_empty() {
                                "不启动"
                            } else {
                                name.as_str()
                            },
                            self.auto_start_preset == *name,
                            move |s| {
                                s.auto_start_preset = key.clone();
                                s.persist_settings();
                            },
                        ));
                    }
                    behavior = behavior.child(r);
                }
                let root = self.layout.root_path();
                let storage = p
                    .card()
                    .child(p.title("文件与缓存"))
                    .child(p.sub(root.display().to_string()).selectable(true).wrap())
                    .child(
                        line()
                            .w_full()
                            .child(p.action("运行目录", UiAction::OpenDir(root.into())))
                            .child(p.btn("诊断日志", |s| {
                                actions::open_file_default(
                                    &s.layout.root_path().join("logs/moka-app.log"),
                                )
                            }))
                            .child(spacer())
                            .child(p.muted(format_bytes(self.cache_size_bytes)))
                            .child(p.btn("清理下载缓存", |s| s.confirm = Some(Confirm::Cache))),
                    );
                stack().child(appearance).child(behavior).child(storage)
            }
            SettingsSubTab::Sources => self.sources(p),
            SettingsSubTab::Guide => {
                let mut body = stack();
                for (name,desc) in [
                    ("快速上手","在软件商店选择版本并安装，在服务管理中配置端口并启动。环境总览可将常用服务组合为场景，一键批量启动。"),
                    ("多版本切换","在软件商店安装多个版本，点击切换版本后打开新的 Moka 终端。已有终端的环境变量保持不变。"),
                    ("站点与 HTTPS","安装 Nginx 后新建站点，填写域名、根目录或代理规则。可生成本地证书并选择是否信任本机根证书。写入 Hosts 可能需要管理员权限。"),
                    ("维护与备份","服务配置支持可视化和源码模式。保存前会备份原文件。数据库启动后可导出 SQL，恢复前请另存当前数据。"),
                    ("托盘与退出","左键托盘图标显示主窗口，右键可控制服务。关闭窗口后是否驻留，以及彻底退出时是否停止服务，均可在通用设置中调整。")
                ] {body=body.child(p.card().child(p.title(name)).child(p.sub(desc).wrap()));}
                body
            }
            SettingsSubTab::About => self.about(p),
        }
    }

    fn sources(&self, p: P) -> El {
        let path = self.layout.catalog_file();
        let local = p
            .card()
            .child(p.title("软件目录"))
            .child(p.toggle(
                "优先使用中国大陆镜像，失败后回退到官方源",
                self.mirror_region == MirrorRegion::China,
                Self::toggle_mirror,
            ))
            .child(
                p.sub("远程清单包含软件安装地址和启动命令，请仅使用可信来源。")
                    .wrap(),
            )
            .child(
                self.field(
                    "catalog-url",
                    "HTTPS 清单地址",
                    &self.catalog_url_input,
                    |s, v| s.catalog_url_input = v,
                )
                .w_full(),
            )
            .child(
                line()
                    .child(if self.shared.lock().unwrap().catalog_updating {
                        p.sub("更新中…")
                    } else {
                        p.primary("在线更新", |s| {
                            s.spawn_update_remote_catalog(s.wake.clone())
                        })
                    })
                    .child(p.btn("编辑本地清单", move |s| {
                        if !path.exists() {
                            if let Err(e) = std::fs::write(&path, builtin_catalog_json()) {
                                s.set_toast(e.to_string());
                                return;
                            }
                        }
                        actions::open_file_default(&path);
                    }))
                    .child(p.btn("重新加载", |s| s.reload_local_catalog(s.wake.clone())))
                    .child(p.btn("恢复内置清单", |s| s.confirm = Some(Confirm::Catalog))),
            );
        let cur = self.layout.root_path().join("current");
        let mut paths = p.card().child(p.title("运行时 PATH")).child(
            p.sub("可手动把以下目录放在用户 PATH 前面，或直接使用 Moka 终端。")
                .wrap(),
        );
        let mut all = vec![];
        for (name, sub) in [
            ("Node.js", "node"),
            ("OpenJDK", "jdk/bin"),
            ("Go", "go/bin"),
            ("Python", "python"),
            ("Maven", "maven/bin"),
            ("Gradle", "gradle/bin"),
        ] {
            let path = cur.join(sub.replace('/', "\\")).display().to_string();
            all.push(path.clone());
            paths = paths.child(
                line()
                    .w_full()
                    .child(p.body(name).w(85.))
                    .child(
                        p.sub(path.clone())
                            .selectable(true)
                            .grow(1.)
                            .shrink()
                            .truncate(),
                    )
                    .child(p.btn("复制", move |s| s.copy(path.clone()))),
            );
        }
        stack()
            .child(local)
            .child(paths.child(p.btn("复制全部路径", move |s| s.copy(all.join(";")))))
    }

    fn about(&self, p: P) -> El {
        let repo = format!(
            "https://github.com/{}",
            self.release_repo_input.trim().trim_matches('/')
        );
        let mut card = p
            .card()
            .child(p.title(format!("Moka  v{APP_VERSION}")))
            .child(p.sub("本地开发环境管理器   ·   Rust / Rune   ·   MIT"))
            .child(
                line()
                    .child(p.action("项目主页", UiAction::OpenUrl(repo.clone())))
                    .child(p.action("反馈问题", UiAction::OpenUrl(format!("{repo}/issues")))),
            )
            .child(p.rule())
            .child(p.title("版本更新"))
            .child(p.sub("GitHub 发布仓库"))
            .child(
                line()
                    .w_full()
                    .child(
                        self.field("repo", "owner/repo", &self.release_repo_input, |s, v| {
                            s.release_repo_input = v
                        })
                        .grow(1.)
                        .min_w(0.),
                    )
                    .child(p.btn("保存", |s| {
                        s.persist_settings();
                        s.set_toast("已保存更新源");
                    })),
            )
            .child(p.toggle("自动检查更新", self.auto_check_update, |s| {
                s.auto_check_update = !s.auto_check_update;
                s.persist_settings();
                if s.auto_check_update {
                    s.updater.trigger_check_now(
                        &s.rt,
                        &s.wake,
                        &s.release_repo_input,
                        s.layout.root_path(),
                    );
                }
            }));
        if !updater::is_installed_copy() {
            card = card.child(
                p.muted("升级会运行 Windows 安装程序，请核对安装目录。")
                    .wrap(),
            );
        }
        let status = self.updater.status();
        let mut ops = line();
        if !status.is_busy() {
            ops = ops.child(p.btn("检查更新", |s| {
                s.persist_settings();
                s.updater.check(
                    &s.rt,
                    &s.wake,
                    s.release_repo_input.trim(),
                    s.layout.root_path(),
                    false,
                );
            }));
        }
        let msg = match status {
            UpdateStatus::Idle => "尚未检查更新".into(),
            UpdateStatus::Checking => "正在检查…".into(),
            UpdateStatus::UpToDate { checked_at } => format!("已是最新版本  ·  {checked_at}"),
            UpdateStatus::Failed(err) => err,
            UpdateStatus::Installing(info) => format!("正在安装 v{}", info.version),
            UpdateStatus::Downloading {
                info,
                downloaded,
                total,
            } => format!(
                "正在下载 v{}  ·  {} / {}",
                info.version,
                format_bytes(downloaded),
                total.map(format_bytes).unwrap_or_else(|| "未知".into())
            ),
            UpdateStatus::Available(info) => {
                ops = ops.child(p.action("查看发布页", UiAction::OpenUrl(info.html_url.clone())));
                if info.can_download() {
                    ops = ops.child(p.primary("下载并校验", |s| {
                        if let UpdateStatus::Available(info) = s.updater.status() {
                            s.updater
                                .download(&s.rt, &s.wake, info, s.layout.root_path());
                        }
                    }));
                }
                format!("发现新版本 v{}", info.version)
            }
            UpdateStatus::Ready { info, .. } => {
                ops = ops.child(p.primary("安装并重启", |s| {
                    if let UpdateStatus::Ready { info, installer } = s.updater.status() {
                        s.install_downloaded_update(&s.wake.clone(), &info, &installer);
                    }
                }));
                format!("v{} 下载并校验完成", info.version)
            }
        };
        card = card.child(p.sub(msg).wrap()).child(ops);
        stack().child(card)
    }
}

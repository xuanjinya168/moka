use super::*;
use moka_config::NginxProxyRule;
use widgets::*;

fn suggestions(field: &str) -> &'static [&'static str] {
    match field {
        "bind_address" => &["127.0.0.1", "0.0.0.0"],
        "charset" => &["utf8mb4", "utf8"],
        "time_zone" => &["SYSTEM", "+0:00", "+8:00"],
        "max_connections" => &["100", "200", "500", "1000"],
        "innodb_buffer_pool_size" => &["128M", "256M", "512M", "1G"],
        "max_allowed_packet" => &["16M", "64M", "256M"],
        "long_query_time" => &["1", "2", "5"],
        "bind" => &["127.0.0.1", "0.0.0.0"],
        "databases" => &["16", "32", "64"],
        "maxmemory" => &["128mb", "256mb", "512mb", "1gb"],
        "maxmemory_policy" => &["allkeys-lru", "volatile-lru", "noeviction"],
        "appendfsync" => &["everysec", "always", "no"],
        "timeout" => &["0", "300", "600"],
        "loglevel" => &["notice", "verbose", "warning"],
        "worker_processes" => &["auto", "1", "2", "4"],
        "worker_connections" => &["1024", "2048", "4096"],
        "client_max_body_size" => &["10m", "50m", "100m", "500m"],
        "log_statement" => &["none", "ddl", "mod", "all"],
        "listen_addresses" => &["localhost", "*"],
        "timezone" => &["UTC", "Asia/Shanghai"],
        "bind_ip" => &["127.0.0.1", "0.0.0.0"],
        "bind_host" => &["127.0.0.1", "0.0.0.0"],
        "uri_encoding" => &["UTF-8", "GBK"],
        _ => &[],
    }
}

impl MokaApp {
    pub(super) fn config_form(&self, p: P, v: &SoftwareStatusView) -> (String, El, El) {
        let mut toolbar = line().w_full();
        if self.config_editor_visual.is_some() {
            toolbar = toolbar
                .child(
                    p.choose("可视化", !self.config_editor_advanced, |s| {
                        s.switch_editor(false)
                    })
                    .key("visual"),
                )
                .child(
                    p.choose("源码", self.config_editor_advanced, |s| {
                        s.switch_editor(true)
                    })
                    .key("source"),
                );
        }
        if self.config_editor_advanced {
            toolbar = toolbar.child(p.btn("校验并格式化", Self::format_config).key("format"));
        }
        toolbar = toolbar
            .child(spacer())
            .child(p.btn("打开文件", |s| {
                if let Some(path) = &s.config_editor_path {
                    actions::open_file_default(path)
                }
            }))
            .child(p.btn("恢复默认模板", Self::reset_config_editor_default));
        let mut body = stack().child(toolbar);
        if let Some(error) = &self.config_editor_error {
            body = body.child(label(error.clone(), 13., 500., p.danger_text).wrap());
        }
        if self.config_editor_advanced {
            body = body.child(
                self.editor(
                    "source-editor".into(),
                    "配置源码",
                    &self.config_editor_text,
                    true,
                    false,
                    |s, v| {
                        s.config_editor_text = v;
                        s.config_editor_dirty = true;
                        s.config_editor_error = None;
                    },
                )
                .w_full(),
            );
        } else if let Some(cfg) = &self.config_editor_visual {
            if matches!(cfg, VisualConfig::Mysql { .. }) {
                let can_change = v.running && !self.shared.lock().unwrap().pwd_updating;
                let mut auth = line().w_full().child(p.body("root 密码").w(145.)).child(
                    self.editor(
                        "mysql-root".into(),
                        "留空将设置为免密",
                        &self.db_new_pwd_input,
                        false,
                        true,
                        |s, v| s.db_new_pwd_input = v,
                    )
                    .w(0.)
                    .grow(1.),
                );
                auth = auth.child(if can_change {
                    p.btn("立即修改密码", |s| {
                        if let Some(v) = s.config_editor_view.clone() {
                            s.spawn_change_mysql_pwd(v, s.wake.clone());
                        }
                    })
                } else {
                    p.muted(if v.running {
                        "修改中…"
                    } else {
                        "请先启动服务"
                    })
                });
                body = body.child(auth).child(p.rule());
            }
            body = body.child(self.visual_fields(p, cfg));
        }
        let mut foot = line();
        if self.config_editor_dirty {
            foot = foot.child(p.badge("有未保存的更改", p.accent_text));
        }
        foot = foot
            .child(
                p.btn("保存配置", |s| {
                    s.save_config_editor();
                })
                .key("save-config"),
            )
            .child(p.primary(
                if v.running {
                    "保存并重启"
                } else {
                    "保存并启动"
                },
                |s| {
                    if s.save_config_editor() {
                        if let Some(view) = s.config_editor_view.clone() {
                            s.dismiss();
                            s.trigger_restart_service(view, s.wake.clone());
                        }
                    }
                },
            ));
        (
            format!("{} {} · 服务配置", v.manifest.name, v.manifest.version),
            body,
            foot,
        )
    }

    fn config_field(
        &self,
        name: &str,
        label: &str,
        value: &str,
        secure: bool,
        set: fn(&mut Self, String),
    ) -> El {
        let p = self.palette();
        let mut r = line().w_full().child(p.body(label).w(145.)).child(
            self.editor(format!("config-{name}"), name, value, false, secure, set)
                .w(0.)
                .min_w(0.)
                .grow(1.),
        );
        for &choice in suggestions(name) {
            r = r.child(p.choose(choice, choice == value, move |s| set(s, choice.into())));
        }
        r
    }

    fn visual_fields(&self, p: P, cfg: &VisualConfig) -> El {
        let mut form = stack();
        // 各控件通过枚举变体直接更新原有配置模型，避免复制或序列化配置。
        macro_rules! control {
            ($kind:ident,toggle,$field:ident,$label:literal) => {
                form = form.child(p.toggle($label, *$field, |s| {
                    if let Some(VisualConfig::$kind { $field, .. }) =
                        s.config_editor_visual.as_mut()
                    {
                        *$field = !*$field;
                        s.config_editor_dirty = true;
                    }
                }));
            };
            ($kind:ident,$ty:ident,$field:ident,$label:literal) => {
                form = form.child(self.config_field(
                    stringify!($field),
                    $label,
                    $field,
                    stringify!($ty) == "secret",
                    |s, value| {
                        if let Some(VisualConfig::$kind { $field, .. }) =
                            s.config_editor_visual.as_mut()
                        {
                            *$field = value;
                            s.config_editor_dirty = true;
                        }
                    },
                ));
            };
        }
        match cfg {
            VisualConfig::Mysql {
                port,
                bind_address,
                charset,
                time_zone,
                relaxed_sql_mode,
                max_connections,
                innodb_buffer_pool_size,
                max_allowed_packet,
                slow_query_log,
                long_query_time,
                ..
            } => {
                control!(Mysql, field, port, "服务端口");
                control!(Mysql, field, bind_address, "监听地址");
                control!(Mysql, field, charset, "字符集");
                control!(Mysql, field, time_zone, "默认时区");
                control!(Mysql, toggle, relaxed_sql_mode, "宽松 SQL 模式");
                control!(Mysql, field, max_connections, "最大连接数");
                control!(Mysql, field, innodb_buffer_pool_size, "InnoDB 缓冲池");
                control!(Mysql, field, max_allowed_packet, "最大数据包");
                control!(Mysql, toggle, slow_query_log, "慢查询日志");
                control!(Mysql, field, long_query_time, "慢查询阈值（秒）");
            }
            VisualConfig::Redis {
                port,
                bind,
                password,
                protected_mode,
                databases,
                maxmemory,
                maxmemory_policy,
                appendonly,
                appendfsync,
                timeout,
                loglevel,
                ..
            } => {
                control!(Redis, field, port, "服务端口");
                control!(Redis, field, bind, "监听地址");
                control!(Redis, secret, password, "访问密码");
                control!(Redis, toggle, protected_mode, "保护模式");
                control!(Redis, field, databases, "数据库数量");
                control!(Redis, field, maxmemory, "内存上限");
                control!(Redis, field, maxmemory_policy, "内存淘汰策略");
                control!(Redis, toggle, appendonly, "开启 AOF 持久化");
                control!(Redis, field, appendfsync, "AOF 同步策略");
                control!(Redis, field, timeout, "连接超时（秒）");
                control!(Redis, field, loglevel, "日志级别");
            }
            VisualConfig::Nginx {
                worker_processes,
                worker_connections,
                client_max_body_size,
                gzip,
                port,
                server_name,
                root_dir,
                ssl_enabled,
                ssl_port,
                ssl_cert,
                ssl_key,
                ..
            } => {
                control!(Nginx, field, worker_processes, "工作进程数");
                control!(Nginx, field, worker_connections, "单进程最大连接");
                control!(Nginx, field, client_max_body_size, "请求体大小上限");
                control!(Nginx, toggle, gzip, "启用 gzip 压缩");
                control!(Nginx, field, port, "服务端口");
                control!(Nginx, field, server_name, "服务器域名");
                control!(Nginx, field, root_dir, "站点根目录");
                control!(Nginx, toggle, ssl_enabled, "启用 HTTPS");
                control!(Nginx, field, ssl_port, "HTTPS 端口");
                control!(Nginx, field, ssl_cert, "证书路径");
                control!(Nginx, field, ssl_key, "私钥路径");
                form = form
                    .child(p.btn("生成本地证书", Self::generate_nginx_cert))
                    .child(p.rule())
                    .child(self.proxy_form(p, false));
            }
            VisualConfig::Nacos {
                port,
                context_path,
                auth_enabled,
                auth_secret_key,
                use_mysql,
                mysql_url,
                mysql_user,
                mysql_password,
                ..
            } => {
                control!(Nacos, field, port, "服务端口");
                control!(Nacos, field, context_path, "上下文路径");
                control!(Nacos, toggle, auth_enabled, "启用身份验证");
                control!(Nacos, secret, auth_secret_key, "鉴权密钥");
                control!(Nacos, toggle, use_mysql, "使用 MySQL");
                control!(Nacos, field, mysql_url, "MySQL 地址");
                control!(Nacos, field, mysql_user, "数据库用户");
                control!(Nacos, secret, mysql_password, "数据库密码");
            }
            VisualConfig::Postgres {
                port,
                listen_addresses,
                max_connections,
                shared_buffers,
                work_mem,
                timezone,
                log_statement,
                ..
            } => {
                control!(Postgres, field, port, "服务端口");
                control!(Postgres, field, listen_addresses, "监听地址");
                control!(Postgres, field, max_connections, "最大连接数");
                control!(Postgres, field, shared_buffers, "共享缓冲区");
                control!(Postgres, field, work_mem, "工作内存");
                control!(Postgres, field, timezone, "时区");
                control!(Postgres, field, log_statement, "记录 SQL 语句");
            }
            VisualConfig::Tomcat {
                port,
                shutdown_port,
                uri_encoding,
                max_threads,
                connection_timeout,
                ..
            } => {
                control!(Tomcat, field, port, "服务端口");
                control!(Tomcat, field, shutdown_port, "关闭端口");
                control!(Tomcat, field, uri_encoding, "URI 编码");
                control!(Tomcat, field, max_threads, "最大线程数");
                control!(Tomcat, field, connection_timeout, "连接超时（毫秒）");
            }
            VisualConfig::MongoDb {
                port,
                bind_ip,
                db_path,
                auth_enabled,
                ..
            } => {
                control!(MongoDb, field, port, "服务端口");
                control!(MongoDb, field, bind_ip, "监听地址");
                control!(MongoDb, field, db_path, "数据目录");
                control!(MongoDb, toggle, auth_enabled, "启用身份验证");
            }
            VisualConfig::Mailpit {
                port,
                smtp_port,
                bind_host,
                max_messages,
                accept_any_auth,
                ..
            } => {
                control!(Mailpit, field, port, "服务端口");
                control!(Mailpit, field, smtp_port, "SMTP 端口");
                control!(Mailpit, field, bind_host, "监听地址");
                control!(Mailpit, field, max_messages, "最大消息数");
                control!(Mailpit, toggle, accept_any_auth, "接受任意身份验证");
            }
        }
        form
    }
    fn switch_editor(&mut self, advanced: bool) {
        if self.config_editor_advanced == advanced {
            return;
        }
        if advanced {
            if let Some(cfg) = &self.config_editor_visual {
                self.config_editor_text = apply_visual_config(&self.config_editor_text, cfg);
            }
        } else if let Some(v) = &self.config_editor_view {
            let Some(cfg) = parse_visual_config(
                v.manifest.config_kind.as_deref(),
                &self.config_editor_text,
                self.effective_port(v).unwrap_or_default(),
            ) else {
                self.set_toast("无法解析当前配置");
                return;
            };
            self.config_editor_visual = Some(cfg);
        }
        self.config_editor_advanced = advanced;
        self.config_editor_error = None;
    }
    fn format_config(&mut self) {
        let cfg_kind_owned = self
            .config_editor_view
            .as_ref()
            .and_then(|v| v.manifest.config_kind.clone());
        let fmt_label = config_format_label(cfg_kind_owned.as_deref());
        match format_and_validate_config(cfg_kind_owned.as_deref(), &self.config_editor_text) {
            Ok(formatted) => {
                // Nginx 额外调用真实 nginx -t 做语义校验
                let mut semantic_err: Option<String> = None;
                if cfg_kind_owned.as_deref() == Some("nginx") {
                    if let (Some(ref view), Some(ref conf_path)) =
                        (&self.config_editor_view, &self.config_editor_path)
                    {
                        let app_dir = self.layout.app_dir(&view.manifest.id);
                        if let Err(e) = validate_nginx_config_text(&app_dir, conf_path, &formatted)
                        {
                            semantic_err = Some(e.to_string());
                        }
                    }
                }
                if let Some(err) = semantic_err {
                    self.config_editor_error = Some(err.clone());
                    self.set_toast(format!("Nginx 校验未通过：{err}"));
                } else {
                    let changed = formatted != self.config_editor_text;
                    self.config_editor_text = formatted;
                    self.config_editor_error = None;
                    if changed {
                        self.config_editor_dirty = true;
                    }
                    self.set_toast(format!("已完成 {fmt_label} 语法校验与格式化"));
                }
            }
            Err(err) => {
                self.config_editor_error = Some(err.clone());
                self.set_toast(format!("{fmt_label} 语法错误：{err}"));
            }
        }
    }
    fn generate_nginx_cert(&mut self) {
        let Some(VisualConfig::Nginx {
            server_name,
            ssl_cert,
            ssl_key,
            ssl_enabled,
            ..
        }) = self.config_editor_visual.as_mut()
        else {
            return;
        };
        let Some(dir) = self.config_editor_path.as_deref().and_then(Path::parent) else {
            return;
        };
        match generate_local_ssl_cert(&dir.join("ssl"), server_name) {
            Ok((cert, key)) => {
                *ssl_cert = cert.display().to_string().replace('\\', "/");
                *ssl_key = key.display().to_string().replace('\\', "/");
                *ssl_enabled = true;
                self.config_editor_dirty = true;
                self.set_toast("已生成证书，请保存配置");
            }
            Err(e) => self.set_toast(format!("生成证书失败：{e}")),
        }
    }

    fn rules(&self, site: bool) -> Vec<SiteProxyRule> {
        if site {
            self.site_proxy_rules.clone()
        } else if let Some(VisualConfig::Nginx { proxy_rules, .. }) = &self.config_editor_visual {
            proxy_rules
                .iter()
                .map(|r| SiteProxyRule {
                    prefix: r.prefix.clone(),
                    target: r.target.clone(),
                    cors: r.cors,
                    websocket: r.websocket,
                })
                .collect()
        } else {
            vec![]
        }
    }
    fn edit_rules(&mut self, site: bool, edit: impl FnOnce(&mut Vec<SiteProxyRule>)) {
        let mut items = self.rules(site);
        edit(&mut items);
        if site {
            self.site_proxy_rules = items;
        } else if let Some(VisualConfig::Nginx { proxy_rules, .. }) = &mut self.config_editor_visual
        {
            *proxy_rules = items
                .into_iter()
                .map(|r| NginxProxyRule {
                    prefix: r.prefix,
                    target: r.target,
                    cors: r.cors,
                    websocket: r.websocket,
                })
                .collect();
            self.config_editor_dirty = true;
        }
    }
    pub(super) fn proxy_form(&self, p: P, site: bool) -> El {
        let mut form = stack().child(
            line()
                .w_full()
                .child(p.title("反向代理"))
                .child(spacer())
                .child(
                    p.btn("+ 添加规则", move |s| {
                        s.edit_rules(site, |rules| {
                            let n = rules.len() + 1;
                            rules.push(SiteProxyRule {
                                prefix: if n == 1 {
                                    "/api/".into()
                                } else {
                                    format!("/api{n}/")
                                },
                                target: "http://127.0.0.1:8080".into(),
                                cors: false,
                                websocket: false,
                            });
                        })
                    })
                    .key("add-proxy"),
                ),
        );
        for (i, rule) in self.rules(site).iter().enumerate() {
            form = form.child(
                line()
                    .w_full()
                    .key(format!("rule-{i}"))
                    .child(
                        self.field(format!("prefix-{i}"), "/api/", &rule.prefix, move |s, v| {
                            s.edit_rules(site, |r| r[i].prefix = v)
                        })
                        .w(110.),
                    )
                    .child(
                        self.field(
                            format!("target-{i}"),
                            "代理目标",
                            &rule.target,
                            move |s, v| s.edit_rules(site, |r| r[i].target = v),
                        )
                        .grow(1.)
                        .min_w(0.)
                        .w(0.),
                    )
                    .child(p.choose("CORS", rule.cors, move |s| {
                        s.edit_rules(site, |r| r[i].cors = !r[i].cors)
                    }))
                    .child(p.choose("WebSocket", rule.websocket, move |s| {
                        s.edit_rules(site, |r| r[i].websocket = !r[i].websocket)
                    }))
                    .child(p.danger("移除", move |s| {
                        s.edit_rules(site, |r| {
                            r.remove(i);
                        })
                    })),
            );
        }
        form
    }
}

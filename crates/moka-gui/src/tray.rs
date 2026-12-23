use super::*;
use rune::{SharedWindowSpec, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};
use widgets::*;

fn menu(style: TrayStyle) -> Vec<TrayItem> {
    if style == TrayStyle::Panel {
        return vec![];
    }
    vec![
        TrayItem::action("show", "打开 Moka"),
        TrayItem::Separator,
        TrayItem::action("stop", "停止全部服务"),
        TrayItem::action("quit", "彻底退出"),
    ]
}

const SIZE: (f32, f32) = (354., 454.);

fn panel_position(rect: Option<[i32; 4]>) -> Option<(i32, i32)> {
    let displays = rune::displays();
    let [x, y, w, h] = rect.unwrap_or_default();
    let d = displays
        .iter()
        .find(|d| {
            x >= d.position.0
                && y >= d.position.1
                && x < d.position.0 + d.size.0 as i32
                && y < d.position.1 + d.size.1 as i32
        })
        .or_else(|| displays.first())?;
    let ((left, top), (width, height)) = d.work_area();
    let pw = (SIZE.0 as f64 * d.scale).round() as i32;
    let ph = (SIZE.1 as f64 * d.scale).round() as i32;
    let right = left + width as i32;
    let bottom = top + height as i32;
    let px = if rect.is_some() {
        x + w / 2 - pw / 2
    } else {
        right - pw
    };
    let py = if rect.is_none() {
        bottom - ph
    } else if y - ph - 8 >= top {
        y - ph - 8
    } else {
        y + h + 8
    };
    Some((
        px.clamp(left + 8, (right - pw - 8).max(left + 8)),
        py.clamp(top + 8, (bottom - ph - 8).max(top + 8)),
    ))
}

impl MokaApp {
    pub(super) fn install_tray(&mut self) {
        if self.tray.is_some() {
            return;
        }
        let app = self.wake.app.clone();
        let spec = TraySpec::new(
            "dev.moka.desktop",
            "Moka",
            TrayIcon::rgba(32, 32, theme::build_moka_icon()),
        )
        .tooltip("Moka · 本地开发环境管理器")
        .menu(menu(self.tray_style));
        match Tray::new(spec, move |event| match event {
            TrayEvent::Activate { .. } => app.open(),
            TrayEvent::MenuOpened => app.update(|s, _| {
                if s.tray_style == TrayStyle::Panel {
                    s.toggle_panel();
                }
            }),
            TrayEvent::Menu(id) => match id.as_str() {
                "show" => app.open(),
                "stop" => app.update(|s, _| s.stop_from_tray()),
                "quit" => app.request_quit(),
                _ => {}
            },
            _ => {}
        }) {
            Ok(tray) => self.tray = Some(tray),
            Err(e) => self.set_toast(format!("系统托盘不可用，关闭窗口将退出应用。{e}")),
        }
    }
    pub(super) fn change_tray(&mut self, style: TrayStyle) {
        self.tray_style = style;
        if let Some(t) = &self.tray {
            t.set_menu(menu(style));
        }
        if let Some(p) = self.panel.take() {
            p.close();
        }
        self.persist_settings();
    }
    fn stop_from_tray(&self) {
        let mgr = self.process_mgr.clone();
        let layout = self.layout.clone();
        let catalog = self
            .catalog
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let app = self.wake.app.clone();
        self.rt.spawn(async move {
            mgr.stop_all_graceful(&layout, &catalog).await;
            app.update(|s, _| {
                s.spawn_refresh_views(s.wake.clone());
                s.set_toast("已通过托盘停止全部服务");
            });
        });
    }
    pub(super) fn toggle_panel(&mut self) {
        if let Some(old) = self.panel.take().filter(|p| !p.is_closed()) {
            old.close();
            return;
        }
        self.tray_popover_search.clear();
        let mut opts = WindowOptions::default()
            .borderless(true)
            .always_on_top(true)
            .resizable(false)
            .min_size((280., 260.))
            .windows(|w| w.skip_taskbar(true).tool_window(true));
        if let Some(pt) = panel_position(self.tray.as_ref().and_then(|t| t.rect())) {
            opts = opts.position(pt);
        }
        let spec = SharedWindowSpec::new("tray-panel", "Moka 托盘面板", SIZE, panel_view)
            .options(opts)
            .on_focus(|_, focused, tx| {
                if !focused {
                    tx.close_window();
                }
            });
        self.panel = Some(self.wake.app.open_shared_window(spec));
        self.spawn_refresh_views(self.wake.clone());
    }
}

pub(super) fn panel_view(s: &MokaApp, _: &mut Cx<MokaApp>) -> El {
    let p = s.palette();
    let mut list = stack().gap(8.);
    let kw = s.tray_popover_search.trim().to_lowercase();
    let matches = |v: &&SoftwareStatusView| {
        v.installed
            && (v.manifest.name.to_lowercase().contains(&kw)
                || v.manifest.id.to_lowercase().contains(&kw))
    };
    let mut count = 0;
    for v in s
        .software_views
        .iter()
        .filter(matches)
        .filter(|v| v.manifest.is_service)
    {
        count += 1;
        let mut r = line()
            .w_full()
            .key(v.manifest.id.clone())
            .child(el().size(7., 7.).radius(4.).fill(if v.running {
                p.success_text
            } else {
                p.text_muted
            }))
            .child(
                p.body(format!("{} {}", v.manifest.name, v.manifest.version))
                    .grow(1.)
                    .truncate(),
            );
        if let Some(port) = s.effective_port(v) {
            r = r.child(p.muted(format!(":{port}")));
        }
        list = list.child(r.child(s.service_button(v)));
    }
    for v in s
        .software_views
        .iter()
        .filter(matches)
        .filter(|v| v.manifest.env_link_name.is_some())
    {
        count += 1;
        let m = &v.manifest;
        let action = if v.active_env {
            p.badge("当前版本", p.success_text)
        } else {
            p.action("切换", UiAction::ActivateEnv(m.clone()))
        };
        list = list.child(
            line()
                .w_full()
                .key(format!("runtime-{}", m.id))
                .child(
                    p.body(format!("{} {}", m.name, m.version))
                        .grow(1.)
                        .shrink()
                        .truncate(),
                )
                .child(action),
        );
    }
    if count == 0 {
        list = list.child(p.muted("没有匹配的已安装软件"));
    }
    stack()
        .h_full()
        .fill(p.bg_card)
        .padding(16.)
        .border(1., p.border_subtle)
        .child(
            line()
                .w_full()
                .child(p.title("Moka"))
                .child(spacer())
                .child(p.btn("打开主窗口", |s| s.wake.app.open())),
        )
        .child(
            s.field(
                "tray-filter",
                "搜索服务或运行时",
                &s.tray_popover_search,
                |s, t| s.tray_popover_search = t,
            )
            .w_full(),
        )
        .child(scroll("tray-list", false).child(list))
        .child(
            line()
                .child(p.action("全部启动", UiAction::StartAllServices))
                .child(p.btn("全部停止", |s| s.stop_from_tray())),
        )
        .child(p.rule())
        .child(
            line()
                .w_full()
                .child(p.action("开发终端", UiAction::OpenMokaTerminal))
                .child(spacer())
                .child(p.danger("彻底退出", |s| s.wake.app.request_quit())),
        )
}

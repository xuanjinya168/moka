use super::*;
use rune::{Env, Key, KeyEvent, Runtime};
use std::fs;
use tempfile::TempDir;

const STEP: f64 = 1.0 / 60.0;
fn fixture(dir: &TempDir) -> Runtime<MokaApp> {
    let root = dir.path().to_owned();
    let settings = load_settings(&root);
    let app = App::new(AppSpec {
        poll: Some(MokaApp::poll),
        ..AppSpec::without_init("Moka UI test", (1000., 650.), pages::view)
    });
    let handle = app.handle();
    let mut rt = app
        .init(move || MokaApp::new(handle, root, settings))
        .headless_runtime((1000., 650.), Env::new(false, 1.));
    rt.frame(0.);
    rt
}
fn type_into(rt: &mut Runtime<MokaApp>, key: &str, value: &str) {
    rt.click(key);
    for c in value.chars() {
        rt.key(KeyEvent::from(Key::Text(c.to_string())));
        rt.frame(STEP);
    }
}

#[test]
fn navigation_search_and_settings_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let mut rt = fixture(&dir);
    rt.click("nav-Store");
    assert_eq!(rt.state.active_tab, NavTab::Store);
    type_into(&mut rt, "store-search", "redis");
    assert_eq!(rt.state.store_search, "redis");
    rt.click("nav-Settings");
    rt.click("toggle-theme");
    assert!(load_settings(dir.path()).dark_mode);
    rt.click("settings-Sources");
    assert_eq!(rt.state.settings_tab, SettingsSubTab::Sources);
    rt.click("nav-Store");
    assert_eq!(rt.state.store_search, "redis");
    assert!(rt.duplicate_keys().is_empty());
}

#[test]
fn site_and_preset_persist_in_original_layout() {
    let dir = tempfile::tempdir().unwrap();
    let mut rt = fixture(&dir);
    rt.click("nav-Sites");
    rt.click("new-site");
    rt.click("save-site");
    assert!(rt.state.site_modal_open);
    type_into(&mut rt, "site-domain", "demo.test");
    rt.click("add-proxy");
    assert_eq!(rt.state.site_domain_input, "demo.test");
    rt.click("save-site");
    let sites = load_sites(dir.path());
    assert_eq!(sites.len(), 1);
    assert_eq!(sites[0].domain, "demo.test");
    assert_eq!(sites[0].proxy_rules.len(), 1);
    rt.click("nav-Dashboard");
    rt.click("new-preset");
    type_into(&mut rt, "preset-name", "本地开发");
    rt.update(|s, _| {
        s.preset_selected_ids.insert("mysql-8.4".into());
    });
    rt.frame(STEP);
    rt.click("save-preset");
    let items = load_presets(dir.path());
    assert!(items
        .iter()
        .any(|p| p.name == "本地开发" && p.service_ids == ["mysql-8.4"]));
    assert!(rt.duplicate_keys().is_empty());
}

#[test]
fn mysql_config_and_logs_in_isolated_runtime() {
    let dir = tempfile::tempdir().unwrap();
    let layout = RuntimeLayout::new(dir.path().to_owned());
    layout.ensure_dirs().unwrap();
    let path = layout.app_dir("mysql-8.4");
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("marker"), "").unwrap();
    fs::write(
        layout.log_file("mysql-8.4"),
        "[INFO] started\n[ERROR] test\n",
    )
    .unwrap();
    let mut rt = fixture(&dir);
    rt.click("nav-Services");
    rt.click("config-mysql-8.4");
    assert!(matches!(
        rt.state.config_editor_visual,
        Some(VisualConfig::Mysql { .. })
    ));
    let ini = layout.conf_dir("mysql-8.4").join("my.ini");
    let original = fs::read_to_string(&ini).unwrap();
    rt.update(|s, _| {
        if let Some(VisualConfig::Mysql { port, .. }) = &mut s.config_editor_visual {
            *port = "0".into();
        }
    });
    rt.frame(STEP);
    rt.click("save-config");
    assert_eq!(fs::read_to_string(&ini).unwrap(), original);
    rt.update(|s, _| {
        if let Some(VisualConfig::Mysql { port, .. }) = &mut s.config_editor_visual {
            *port = "13306".into();
        }
    });
    rt.frame(STEP);
    rt.click("source");
    assert!(rt.state.config_editor_advanced);
    assert!(rt.state.config_editor_text.contains("port=13306"));
    rt.click("visual");
    rt.click("save-config");
    assert!(fs::read_to_string(&ini).unwrap().contains("port=13306"));
    assert_eq!(
        fs::read_to_string(ini.with_extension("ini.bak")).unwrap(),
        original
    );
    rt.click("close-dialog");
    rt.click("log-mysql-8.4");
    assert_eq!(rt.state.log_target_id.as_deref(), Some("mysql-8.4"));
    assert!(rt.state.log_lines.iter().any(|line| line.contains("test")));
    rt.click("close-dialog");
    assert!(rt.state.log_target_id.is_none());
    assert!(rt.duplicate_keys().is_empty());
}

#[test]
fn all_config_editors_render_and_reparse() {
    let dir = tempfile::tempdir().unwrap();
    let mut rt = fixture(&dir);
    for kind in [
        "mysql", "redis", "nginx", "nacos", "postgres", "tomcat", "mongodb", "mailpit",
    ] {
        let mut v = rt
            .state
            .software_views
            .iter()
            .find(|v| v.manifest.is_service)
            .unwrap()
            .clone();
        v.manifest.config_kind = Some(kind.into());
        let content =
            default_service_config_content(Some(kind), dir.path(), dir.path(), 8123).unwrap();
        rt.update(move |s, _| {
            s.config_editor_view = Some(v);
            s.config_editor_text = content;
            s.config_editor_visual = parse_visual_config(Some(kind), &s.config_editor_text, 8123);
            s.config_editor_advanced = false;
        });
        rt.frame(STEP);
        assert!(rt.state.config_editor_visual.is_some(), "{kind}");
        rt.click("source");
        assert!(rt.state.config_editor_advanced, "{kind}");
        rt.click("visual");
        assert!(!rt.state.config_editor_advanced, "{kind}");
        assert!(rt.duplicate_keys().is_empty(), "{kind}");
        rt.click("close-dialog");
    }
}

#[cfg(windows)]
#[test]
#[ignore = "Set MOKA_TEST_NGINX to a local nginx.exe. Uses an isolated copy and a loopback-only ephemeral port."]
fn nginx_service_buttons_start_and_stop() {
    use std::net::{TcpListener, TcpStream};
    let dir = tempfile::tempdir().unwrap();
    let layout = RuntimeLayout::new(dir.path().to_owned());
    layout.ensure_dirs().unwrap();
    let id = "nginx-1.26";
    let app = layout.app_dir(id);
    fs::create_dir_all(app.join("logs")).unwrap();
    fs::create_dir_all(app.join("temp")).unwrap();
    fs::create_dir_all(layout.conf_dir(id)).unwrap();
    let exe = std::env::var_os("MOKA_TEST_NGINX").expect("MOKA_TEST_NGINX");
    fs::copy(exe, app.join("nginx.exe")).unwrap();
    let port = TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let conf = layout.conf_dir(id).join("nginx.conf");
    let text=format!("worker_processes 1;\nevents {{ worker_connections 128; }}\nhttp {{\nserver {{\nlisten 127.0.0.1:{port};\nlocation / {{ return 200 'Moka test'; }}\n}}\n}}\n");
    fs::write(&conf, &text).unwrap();
    validate_nginx_config_text(&app, &conf, &text).unwrap();
    let mut rt = fixture(&dir);
    rt.update(move |s, _| {
        s.port_overrides.insert(id.into(), port.to_string());
    });
    rt.frame(STEP);
    rt.click("nav-Services");
    rt.click("toggle-nginx-1.26");
    let running = |rt: &Runtime<MokaApp>| {
        rt.state
            .software_views
            .iter()
            .any(|v| v.manifest.id == id && v.running)
    };
    let wait = |rt: &mut Runtime<MokaApp>, target| {
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            rt.frame(STEP);
            if running(rt) == target && !rt.state.busy(id) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        false
    };
    let started = wait(&mut rt, true);
    let listening = TcpStream::connect(("127.0.0.1", port)).is_ok();
    if started {
        rt.click("toggle-nginx-1.26");
    }
    let stopped = started && wait(&mut rt, false);
    if !stopped {
        let v = rt
            .state
            .software_views
            .iter()
            .find(|v| v.manifest.id == id)
            .unwrap();
        let _ = rt
            .state
            .rt
            .block_on(rt.state.process_mgr.stop_service(&v.manifest, &layout));
    }
    assert!(
        started && listening && stopped,
        "start {started}, listen {listening}, stop {stopped}: {:?}",
        rt.state.shared.lock().unwrap().toast
    );
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
}

#[test]
fn large_ports_list_filters_and_renders() {
    let dir = tempfile::tempdir().unwrap();
    let mut rt = fixture(&dir);
    rt.update(|s, _| {
        s.active_tab = NavTab::Toolbox;
        s.toolbox_loaded = true;
        s.ports = (0..600)
            .map(|i| PortOccupancy {
                pid: 10000 + i,
                port: 20000 + i as u16,
                protocol: "TCP".into(),
                process_name: format!("worker-{i}"),
                local_addr: "127.0.0.1".into(),
            })
            .collect();
        s.rebuild_port_filter_cache();
    });
    rt.frame(STEP);
    type_into(&mut rt, "port-filter", "worker-520");
    assert_eq!(rt.state.filtered_port_indices, vec![520]);
    assert!(rt.duplicate_keys().is_empty());
}

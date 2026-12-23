# Moka 的 Rune 界面

`crates/moka-gui` 生成唯一的 `moka.exe`。主窗口、托盘面板和表单都使用 Rune。更换 Rune 版本时，同时修改 `Cargo.toml` 里 `rune` 和 `rune-kit` 的 Git 提交号，并更新工作区锁文件。

## 从哪里开始修改

| 模块 | 用途 |
| --- | --- |
| `main.rs` | 窗口生命周期、单实例、共享状态、后台任务结果和定时唤醒 |
| `actions.rs` | 服务、软件包、站点、证书和工具箱操作，调用四个后端 crate |
| `pages.rs`、`settings.rs` | 六个页面、导航和设置 |
| `modals.rs`、`config_form.rs` | 场景、站点、日志、备份、确认框和八类服务配置 |
| `widgets.rs`、`theme.rs` | 操作按钮、输入状态、Rune Kit 开关、图标和深浅配色 |
| `tray.rs` | 托盘图标、系统菜单与共享应用状态的快捷面板 |
| `storage.rs`、`updater.rs` | 现有 JSON 文件和 GitHub Release 更新流程 |

耗时操作尽量放到 Tokio 任务中。后台任务可用 `UiWake::notify` 通知主窗口在下一次 `poll` 取出结果。需要在界面线程上更改状态时使用 `AppHandle::update`。托盘隐藏保留主窗口，彻底退出才按用户偏好停止服务。

## 在 Windows 上验证

使用 Rust MSVC 和 Visual Studio C++ Build Tools。开发验证使用 Rust 1.99.1。以下命令在仓库根目录运行。

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo run --locked -p moka -- --snap target/overview.png --tree target/overview.json --scale 1
```

调试版的截图会使用临时运行目录，不会加载已安装版的服务或用户配置。Rune 脚本会触发真实按钮，测试时避免执行修改系统设置的操作。

如需验证 Nginx 的真实启停，设置 `MOKA_TEST_NGINX` 为本机可信的 `nginx.exe` 路径，再运行以下测试。测试会复制该程序，在独立临时目录创建配置，使用回环地址和动态端口。

```powershell
cargo test --locked -p moka nginx_service_buttons_start_and_stop -- --ignored
```

桌面回归时，检查隐藏至托盘、再次启动唤醒、两种右键样式、面板失焦关闭和彻底退出。当前版本沿用旧版的 Windows 互斥锁，旧版驻留时，新进程会唤醒旧窗口。准备体验新版本前，请先确认旧版退出时是否会停止服务。

## 打包

```powershell
cargo build --release --locked -p moka
pwsh -File scripts/package-windows.ps1 -SkipBuild
```

便携包使用程序同目录的 `runtime`。若需复用原数据，安装时核对安装目录。安装包沿用原有 Inno Setup 应用标识、图标和目录规则。

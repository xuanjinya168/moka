fn main() {
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=assets/app.ico");
        // Win32 在主线程创建 Rune 共享窗口。为首次布局及调试构建预留栈空间。
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg=/STACK:8388608");
        }

        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        res.set("ProductName", "Moka");
        res.set("FileDescription", "Moka");
        res.set("LegalCopyright", "Copyright (c) Moka");
        res.compile().expect("failed to compile Windows resources");
    }
}

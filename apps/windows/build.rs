fn main() {
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut resource = winresource::WindowsResource::new();
        resource.set("ProductName", "AI Gauge");
        resource.set("FileDescription", "AI Gauge Windows Client");
        resource.set_icon("assets/icon.ico");
        resource.compile().expect("编译 Windows 资源失败");
    }
}

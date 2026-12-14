fn main() {
    slint_build::compile_with_config(
        "ui/gauge.slint",
        slint_build::CompilerConfiguration::new().with_style("fluent-dark".into()),
    )
    .expect("编译 Slint 界面失败");
}

fn main() {
    target();
    build_mode();
}

fn target() {
    println!(
        "cargo::rustc-env=UPDATER_TARGET={}",
        std::env::var("TARGET").expect("cargo 会在 build script 中注入 TARGET")
    );
}

/// 构建态，`release` 档为 `prod`，其余为 `dev`
fn build_mode() {
    // Rust 1.80+ 默认开启 unexpected_cfgs 警告，此处必须写 rustc-check-cfg
    println!("cargo::rustc-check-cfg=cfg(mode, values(\"dev\", \"prod\"))");
    let profile = std::env::var("PROFILE").expect("cargo 会在 build script 中注入 PROFILE");
    let mode = if profile == "release" { "prod" } else { "dev" };
    println!("cargo::rustc-cfg=mode=\"{mode}\"");
}

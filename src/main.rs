//! Runs Sundae directly on the machine's native desktop backend.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

#[cfg(target_os = "windows")]
fn main() -> impl std::process::Termination {
    env_logger::init();
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<nsh_app_sundae::App>()),
        platform::AppOptions {
            title: "Sundae".to_owned(),
            app_id: "com.xcmm.sundae".to_owned(),
            single_instance: true,
            size: (1080, 720),
            ..Default::default()
        },
    )
}

#[cfg(not(target_os = "windows"))]
compile_error!("Sundae is a Windows-only Scoop package manager.");

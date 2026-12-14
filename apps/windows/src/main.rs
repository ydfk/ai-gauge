#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod shell;
mod updater;

use std::{ffi::OsStr, os::windows::ffi::OsStrExt, sync::Arc};

use shell::WindowsDesktopBackend;
use updater::WindowsUpdater;
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::Threading::CreateMutexW,
    },
};

/// 供 Inno Setup 安装、静默自动更新与卸载流程检测进程退出的命名互斥体名称
const APP_MUTEX_NAME: &str = "Local\\AIGaugeAppMutex";

/// 持有应用级命名互斥体并在退出时释放，避免与便携版多开冲突的同时确保安装程序可准确等待进程退出
struct AppMutexGuard(Option<HANDLE>);

impl AppMutexGuard {
    fn acquire() -> Self {
        let name_wide: Vec<u16> = OsStr::new(APP_MUTEX_NAME)
            .encode_wide()
            .chain(Some(0))
            .collect();
        let handle = unsafe { CreateMutexW(None, false, PCWSTR(name_wide.as_ptr())) }.ok();
        Self(handle)
    }
}

impl Drop for AppMutexGuard {
    fn drop(&mut self) {
        if let Some(handle) = self.0.take() {
            if !handle.is_invalid() {
                unsafe {
                    let _ = CloseHandle(handle);
                }
            }
        }
    }
}

fn main() {
    if updater::run_replacement_helper() {
        return;
    }

    let _mutex_guard = AppMutexGuard::acquire();
    let window_backend = Arc::new(WindowsDesktopBackend);
    let updater_backend = Arc::new(WindowsUpdater);

    if let Err(error) =
        ai_gauge_ui_slint::run(env!("CARGO_PKG_VERSION"), window_backend, updater_backend)
    {
        eprintln!("application_error={error}");
    }
}

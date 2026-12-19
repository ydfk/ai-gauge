use slint::Window;

/// 平台窗口宿主后端契约（Windows Win32/DWM、未来 Linux Wayland/X11 分别实现）
pub trait DesktopWindowBackend: Send + Sync + 'static {
    fn desktop_section_title(&self) -> &'static str;
    fn initialize_dpi_awareness(&self);
    fn apply_native_style(&self, window: &Window, topmost: bool) -> Result<(), String>;
    fn apply_hover_style(&self, window: &Window) -> Result<(), String>;
    fn show_no_activate(&self, window: &Window);
    fn hide_native(&self, window: &Window);
    fn begin_horizontal_drag(&self, window: &Window, panel: Option<&Window>);
    fn bring_to_front(&self, window: &Window);
    fn position(&self, window: &Window) -> Option<(i32, i32)>;
    fn set_position(&self, window: &Window, x: i32, y: i32);
    fn place_below(&self, anchor: &Window, panel: &Window);
    fn scaled_size(&self, width: i32, height: i32) -> (i32, i32);
    fn default_main_position(&self, width: i32, height: i32) -> (i32, i32);
    fn default_top_position(&self, width: i32) -> (i32, i32);
    fn valid_saved_position(&self, x: i32, y: i32) -> bool;
}

/// 跨平台应用更新元数据
#[derive(Debug, Clone)]
pub struct UpdateRelease {
    pub version: String,
    pub url: String,
    pub signature: String,
}

/// 更新检查与安装错误类别
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateBackendError {
    Network,
    Manifest,
    NoPlatformAsset,
    SignatureConfig,
    SignatureKeyMismatch,
    SignatureInvalid,
    Package,
    Install,
}

impl UpdateBackendError {
    pub fn category(self) -> &'static str {
        match self {
            Self::Network => "network",
            Self::Manifest => "manifest",
            Self::NoPlatformAsset => "no_platform_asset",
            Self::SignatureConfig => "signature_config",
            Self::SignatureKeyMismatch => "signature_key_mismatch",
            Self::SignatureInvalid => "signature_invalid",
            Self::Package => "package",
            Self::Install => "install",
        }
    }

    pub fn user_message(self) -> &'static str {
        match self {
            Self::SignatureConfig => "更新公钥缺失或格式无效",
            Self::SignatureKeyMismatch => "更新包签名与当前更新源的公钥不匹配，已停止安装",
            Self::SignatureInvalid => "更新包签名验证失败",
            Self::NoPlatformAsset => "Release 中没有当前平台更新包",
            _ => "下载或安装更新失败，请查看 update.log",
        }
    }
}

/// 桌面端自更新后端契约
pub trait UpdaterBackend: Send + Sync + 'static {
    fn check(&self, endpoint: &str) -> Result<Option<UpdateRelease>, UpdateBackendError>;
    fn download_and_launch(
        &self,
        release: &UpdateRelease,
        public_key: &str,
    ) -> Result<(), UpdateBackendError>;
}

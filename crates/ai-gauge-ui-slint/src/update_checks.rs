use crate::backend::UpdateRelease;

#[derive(Default)]
pub(super) struct UpdateChecks {
    generation: u64,
    available: Option<UpdateRelease>,
}

impl UpdateChecks {
    /// 地址被编辑或发起新检查时，旧结果和旧安装入口同时失效。
    pub fn invalidate(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.available = None;
        self.generation
    }

    pub fn complete(&mut self, request: u64, release: Option<UpdateRelease>) -> bool {
        if request != self.generation {
            return false;
        }
        self.available = release;
        true
    }

    pub fn available(&self) -> Option<&UpdateRelease> {
        self.available.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release() -> UpdateRelease {
        UpdateRelease {
            version: "0.3.3".into(),
            url: "https://example.com/setup.exe".into(),
            signature: String::new(),
        }
    }

    #[test]
    fn delayed_startup_result_cannot_overwrite_manual_check() {
        let mut checks = UpdateChecks::default();
        let startup = checks.invalidate();
        let manual = checks.invalidate();
        assert!(checks.complete(manual, Some(release())));
        assert!(!checks.complete(startup, None));
        assert_eq!(checks.available().unwrap().version, "0.3.3");
    }

    #[test]
    fn editing_endpoint_invalidates_pending_and_available_updates() {
        let mut checks = UpdateChecks::default();
        let first = checks.invalidate();
        assert!(checks.complete(first, Some(release())));
        let next = checks.invalidate();
        assert!(checks.available().is_none());
        checks.invalidate();
        assert!(!checks.complete(next, Some(release())));
        assert!(checks.available().is_none());
    }
}

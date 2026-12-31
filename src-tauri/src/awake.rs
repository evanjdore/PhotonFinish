//! Keeping the computer awake while the engraver works.
//!
//! The engraver is fed its moves a few at a time, so a computer that dozes off in the
//! middle of an engraving stops it. Holding an [`Awake`] asks the system not to sleep,
//! or dim the screen, from being left alone. Nothing here can stop a sleep somebody
//! asks for, such as closing a laptop's lid.

/// The computer stays awake for as long as this is held.
pub struct Awake {
    #[cfg(target_os = "macos")]
    helper: Option<std::process::Child>,
    #[cfg(windows)]
    release: Option<std::sync::mpsc::Sender<()>>,
}

impl Awake {
    #[cfg(target_os = "macos")]
    pub fn hold() -> Self {
        // The system's own tool for this. `-w` ends it with us, so it cannot be left
        // behind keeping the computer awake if PhotonFinish goes away without letting go.
        let helper = std::process::Command::new("/usr/bin/caffeinate")
            .args(["-d", "-i", "-w", &std::process::id().to_string()])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok();
        Self { helper }
    }

    #[cfg(windows)]
    pub fn hold() -> Self {
        const CONTINUOUS: u32 = 0x8000_0000;
        const SYSTEM_REQUIRED: u32 = 0x0000_0001;
        const DISPLAY_REQUIRED: u32 = 0x0000_0002;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn SetThreadExecutionState(flags: u32) -> u32;
        }
        // Windows keeps the request for as long as the thread that made it lives, so it
        // gets a thread of its own that waits to be told to let go.
        let (release, told) = std::sync::mpsc::channel::<()>();
        let started = std::thread::Builder::new().name("keep-awake".into()).spawn(move || {
            // SAFETY: a plain system call that takes flags and touches no memory of ours.
            unsafe { SetThreadExecutionState(CONTINUOUS | SYSTEM_REQUIRED | DISPLAY_REQUIRED) };
            let _ = told.recv();
            unsafe { SetThreadExecutionState(CONTINUOUS) };
        });
        Self { release: started.is_ok().then_some(release) }
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    pub fn hold() -> Self {
        Self {}
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        if let Some(mut helper) = self.helper.take() {
            let _ = helper.kill();
            let _ = helper.wait();
        }
        #[cfg(windows)]
        drop(self.release.take());
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    #[test]
    fn the_helper_runs_only_while_held() {
        let mut awake = super::Awake::hold();
        let helper = awake.helper.as_mut().expect("caffeinate should start");
        assert!(helper.try_wait().unwrap().is_none(), "it should still be running");
        let id = helper.id().to_string();
        drop(awake);
        let listed = std::process::Command::new("/bin/ps").args(["-p", &id]).output().unwrap();
        assert!(!listed.status.success(), "it should be gone once let go");
    }
}

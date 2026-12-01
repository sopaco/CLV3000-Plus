use clv_core::{AppSettings, ScanProgress, ScanReport, Scanner};
use std::sync::{Arc, atomic::AtomicBool, mpsc};

pub enum ScanEvent {
    Progress(ScanProgress),
    Done(ScanReport),
}

pub struct ScanSpawn {
    pub rx: mpsc::Receiver<ScanEvent>,
}

pub enum ScanPoll {
    Progress(ScanProgress),
    Done(ScanReport),
    Disconnected,
    Idle,
}

pub fn spawn_scan(settings: AppSettings, cancel: Arc<AtomicBool>) -> ScanSpawn {
    let (tx, rx) = mpsc::sync_channel::<ScanEvent>(64);

    std::thread::spawn(move || {
        // Registry / AppData inputs are a platform concern. On non-Windows
        // hosts this returns an empty value, so the injection is a no-op.
        let mut windows = clv_platform::collect_windows_scan_inputs();
        // The Installer cache census is only needed by the Clean-page scan,
        // never by the apps view, so it is collected here rather than inside
        // `collect_windows_scan_inputs`. Skipped entirely when the feature is
        // off, and empty on non-Windows hosts.
        if settings.include_installer_cache {
            windows.installer_cache = clv_platform::collect_installer_cache_census();
        }
        let scanner = Scanner::new(settings).with_windows_inputs(windows);
        let report = scanner.scan_cancellable(
            |progress| {
                let _ = tx.try_send(ScanEvent::Progress(progress));
            },
            &cancel,
        );
        let _ = tx.send(ScanEvent::Done(report));
    });

    ScanSpawn { rx }
}

pub fn poll_scan(rx: &mpsc::Receiver<ScanEvent>) -> ScanPoll {
    let mut latest_progress = None;
    loop {
        match rx.try_recv() {
            Ok(ScanEvent::Progress(progress)) => latest_progress = Some(progress),
            Ok(ScanEvent::Done(report)) => return ScanPoll::Done(report),
            Err(mpsc::TryRecvError::Empty) => {
                return latest_progress
                    .map(ScanPoll::Progress)
                    .unwrap_or(ScanPoll::Idle);
            }
            Err(mpsc::TryRecvError::Disconnected) => return ScanPoll::Disconnected,
        }
    }
}

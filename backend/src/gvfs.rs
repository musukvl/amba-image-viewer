//! Reading the FUSE directory can block every discovery worker if a remote
//! mount stops responding. Ask GIO for the mounts over D-Bus instead.
use gio::{glib, prelude::*};
use std::{
    path::PathBuf,
    sync::{Once, mpsc},
    time::Duration,
};

fn ensure_loop() {
    static START: Once = Once::new();
    START.call_once(|| {
        std::thread::spawn(|| glib::MainLoop::new(None, false).run());
    });
}

pub fn mounts() -> Vec<PathBuf> {
    let Some(root) = crate::network::gvfs_root() else {
        return Vec::new();
    };
    ensure_loop();
    let (tx, rx) = mpsc::channel();
    // GVolumeMonitor must be used on one thread with the default context.
    glib::idle_add_once(move || {
        let mounts = gio::VolumeMonitor::get()
            .mounts()
            .into_iter()
            .filter_map(|mount| mount.root().path())
            .filter(|path| path.parent() == Some(root.as_path()))
            .collect();
        let _ = tx.send(mounts);
    });
    rx.recv_timeout(Duration::from_secs(3)).unwrap_or_default()
}

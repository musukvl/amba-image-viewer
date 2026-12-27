// Fixed lanes reserve capacity for the viewer and file operations even during a scan.
use std::cell::Cell;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
    mpsc,
};

static GENERATION: AtomicU64 = AtomicU64::new(0);
thread_local! { static REQUEST: Cell<Option<u64>> = const { Cell::new(None) }; }

pub fn checkpoint() -> Result<(), String> {
    if REQUEST
        .get()
        .is_some_and(|id| id != GENERATION.load(Ordering::Acquire))
    {
        Err("Read cancelled by navigation".into())
    } else {
        Ok(())
    }
}

type Job = Box<dyn FnOnce() + Send>;
struct Lane {
    tx: Option<mpsc::SyncSender<Job>>,
    workers: Vec<std::thread::JoinHandle<()>>,
}

impl Lane {
    fn new(count: usize) -> Self {
        let (tx, rx) = mpsc::sync_channel::<Job>(64);
        let rx = Arc::new(Mutex::new(rx));
        let workers = (0..count)
            .map(|_| {
                let rx = rx.clone();
                std::thread::spawn(move || {
                    loop {
                        let job = rx.lock().unwrap().recv();
                        match job {
                            Ok(run) => run(),
                            Err(_) => break,
                        }
                    }
                })
            })
            .collect();
        Self {
            tx: Some(tx),
            workers,
        }
    }
}

impl Drop for Lane {
    fn drop(&mut self) {
        self.tx.take();
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

pub struct Workers {
    foreground: Lane,
    background: Lane,
    scans: Lane,
    changes: Lane,
    control: Lane,
    discovery: Lane,
}
impl Workers {
    pub fn new() -> Self {
        Self {
            foreground: Lane::new(2),
            background: Lane::new(3),
            scans: Lane::new(1),
            changes: Lane::new(1),
            control: Lane::new(2),
            discovery: Lane::new(2),
        }
    }
    pub fn submit(
        &self,
        cmd: &str,
        navigation: bool,
        run: impl FnOnce(Result<(), String>) + Send + 'static,
    ) {
        if navigation {
            GENERATION.fetch_add(1, Ordering::AcqRel);
        }
        let (lane, cancel) = match cmd {
            // A disconnected share or device must leave local navigation available.
            "list_roots" | "list_network" | "list_storage" => (&self.discovery, false),
            "read_image_path" | "image_histogram" | "read_metadata" | "photo_geo_point" => (&self.foreground, true),
            "load_thumbnail" | "try_embedded_thumbnail" | "read_metadata_fields" => (&self.background, true),
            "folder_geo_points" => (&self.scans, true),
            "set_photo_positions"
            | "delete_paths"
            | "rename_path"
            | "copy_paths"
            | "move_paths"
            | "create_folder" => (&self.changes, false),
            "open_folder" if navigation => (&self.control, true),
            _ => (&self.control, false),
        };
        let id = cancel.then(|| GENERATION.load(Ordering::Acquire));
        let job: Job = Box::new(move || {
            REQUEST.set(id);
            run(checkpoint());
            REQUEST.set(None);
        });
        // Bounded backpressure on stdin. All accepted requests get a response.
        let _ = lane.tx.as_ref().unwrap().send(job);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_discovery_does_not_block_local_navigation() {
        let workers = Workers::new();
        let (ready, started) = mpsc::channel();
        let mut releases = Vec::new();
        for cmd in ["list_storage", "list_network"] {
            let (release, wait) = mpsc::channel::<()>();
            releases.push(release);
            let ready = ready.clone();
            workers.submit(cmd, false, move |_| {
                ready.send(()).unwrap();
                let _ = wait.recv();
            });
        }
        let timeout = std::time::Duration::from_secs(3);
        started.recv_timeout(timeout).unwrap();
        started.recv_timeout(timeout).unwrap();
        workers.submit("open_folder", false, move |_| ready.send(()).unwrap());
        let opened = started.recv_timeout(timeout);
        drop(releases);
        opened.unwrap();
    }

    #[test]
    fn navigation_settles_obsolete_reads_but_keeps_writes() {
        let workers = Workers::new();
        let (tx, rx) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        let (release, wait) = mpsc::channel();
        workers.submit("folder_geo_points", false, move |ok| {
            ok.unwrap();
            ready.send(()).unwrap();
            wait.recv().unwrap();
            assert!(checkpoint().is_err());
        });
        started.recv().unwrap();
        for _ in 0..10 {
            let tx = tx.clone();
            workers.submit("folder_geo_points", false, move |ok| {
                tx.send(ok.is_err()).unwrap()
            });
        }
        workers.submit("copy_paths", false, move |ok| tx.send(ok.is_ok()).unwrap());
        workers.submit("open_folder", true, |_| {});
        release.send(()).unwrap();
        drop(workers);
        assert_eq!(rx.iter().collect::<Vec<_>>(), vec![true; 11]);
    }
}

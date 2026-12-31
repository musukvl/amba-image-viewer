use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdout, Command, Stdio};

struct Backend {
    child: Child,
    output: BufReader<ChildStdout>,
    next_id: u64,
}

impl Backend {
    fn start() -> Self {
        Self::spawn(&mut Command::new(env!("CARGO_BIN_EXE_amba-backend")))
    }

    #[cfg(target_os = "linux")]
    fn gvfs(runtime: &std::path::Path) -> Self {
        // Only this child sees the synthetic mount and cannot invoke mount tools.
        Self::spawn(
            Command::new(env!("CARGO_BIN_EXE_amba-backend"))
                .env("XDG_RUNTIME_DIR", runtime)
                .env("XDG_CACHE_HOME", runtime.join("cache"))
                .env("GIO_USE_VFS", "local")
                .env("PATH", runtime),
        )
    }

    fn spawn(command: &mut Command) -> Self {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            output,
            next_id: 1,
        }
    }

    fn reply(&mut self, cmd: &str, args: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        let request = json!({"id": id, "cmd": cmd, "args": args});
        writeln!(self.child.stdin.as_mut().unwrap(), "{request}").unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["id"], id, "{cmd}: {reply}");
        reply
    }

    fn request(&mut self, cmd: &str, args: Value) -> Value {
        let mut reply = self.reply(cmd, args);
        assert_eq!(reply["ok"], true, "{cmd}: {reply}");
        reply["result"].take()
    }

    fn finish(mut self) {
        assert!(self.child.wait().unwrap().success());
    }
}

#[cfg(windows)]
#[test]
fn hidden_companion_and_locked_camera_retry() {
    use std::{fs, os::windows::fs::OpenOptionsExt};
    let dir = match std::env::var_os("AMBA_TEST_SHARE") {
        Some(share) => tempfile::tempdir_in(share).unwrap(),
        None => tempfile::tempdir().unwrap(),
    };
    let raw = dir.path().join("A.ARW");
    let camera = dir.path().join("A.jpg");
    let processed = dir.path().join("A.ARW.jpg");
    let xmp = dir.path().join("A.xmp");
    fs::write(&raw, b"fixture").unwrap();
    image::RgbImage::new(12, 8).save(&camera).unwrap();
    image::RgbImage::new(16, 8).save(&processed).unwrap();
    fs::write(&xmp,r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about=""/></rdf:RDF></x:xmpmeta>"#).unwrap();
    assert!(
        Command::new("attrib.exe")
            .arg("+H")
            .arg(&xmp)
            .status()
            .unwrap()
            .success()
    );
    use std::os::windows::fs::MetadataExt;
    assert_ne!(fs::metadata(&xmp).unwrap().file_attributes() & 2, 0);
    let mut backend = Backend::start();
    let names = |values: &Value| {
        let mut paths: Vec<_> = values
            .as_array()
            .unwrap()
            .iter()
            .map(|f| {
                std::path::Path::new(f["path"].as_str().unwrap())
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        paths.sort();
        paths
    };
    let visible = backend.request("open_folder", json!({"path":dir.path(),"showHidden":false}));
    assert_eq!(names(&visible["entries"]), ["A.ARW", "A.ARW.jpg", "A.jpg"]);
    // The operation preview must include the hidden companion even when
    // the folder grid was just loaded with hidden files disabled.
    let warm = backend.request("preview_positions", json!({"paths":[raw]}));
    assert_eq!(names(&warm), ["A.ARW.jpg", "A.jpg", "A.xmp"]);
    let targets = backend.request("preview_delete", json!({"paths":[raw]}));
    assert_eq!(names(&targets), ["A.ARW", "A.ARW.jpg", "A.jpg", "A.xmp"]);
    let reviewed = backend.request("preview_positions", json!({"paths":[raw]}));
    assert_eq!(names(&reviewed), ["A.ARW.jpg", "A.jpg", "A.xmp"]);
    let exclusive = fs::File::options()
        .read(true)
        .share_mode(0)
        .open(&camera)
        .unwrap();
    let first = backend.request(
        "set_photo_positions",
        json!({"paths":[raw],"reviewed":reviewed,"latitude":2.0,"longitude":3.0}),
    );
    drop(exclusive);
    let failed: Vec<_> = first["outcomes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["status"] == "failed")
        .map(|o| o["path"].clone())
        .collect();
    assert_eq!(failed.len(), 1, "{first}");
    assert!(failed[0].as_str().unwrap().ends_with("A.jpg"));
    let stamp = |path: &std::path::Path| {
        (
            fs::metadata(path).unwrap().modified().unwrap(),
            fs::read(path).unwrap(),
        )
    };
    assert_ne!(
        fs::metadata(&xmp).unwrap().file_attributes() & 2,
        0,
        "GPS save must preserve hidden XMP"
    );
    let before = [stamp(&xmp), stamp(&processed)];
    let retry = backend.request(
        "set_photo_positions",
        json!({"paths":[raw],"reviewed":first["reviewed"],"retry":failed,"latitude":2.0,"longitude":3.0}),
    );
    assert_eq!(names(&retry["outcomes"]), ["A.jpg"]);
    assert_eq!(retry["outcomes"][0]["status"], "completed", "{retry}");
    assert_eq!(before, [stamp(&xmp), stamp(&processed)]);
    backend.finish();
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Review {
    path: String,
    revision: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_dir: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Outcome {
    path: String,
    status: String,
    step: String,
    code: Option<String>,
    affected_folders: Vec<String>,
    recovery_paths: Vec<String>,
}

#[test]
fn reviewed_commands_cross_the_json_lines_bridge() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("dest");
    std::fs::create_dir(&dest).unwrap();
    let photo = dir.path().join("image.jpg");
    image::RgbImage::new(8, 8).save(&photo).unwrap();
    let paths = [photo.clone()];
    let mut backend = Backend::start();
    let reviewed: Vec<Review> =
        serde_json::from_value(backend.request("preview_positions", json!({"paths": paths})))
            .unwrap();
    let saved = backend.request(
        "set_photo_positions",
        json!({"paths": paths, "reviewed": reviewed, "latitude": 10., "longitude": -5.}),
    );
    let plan = backend.request("plan_transfer", json!({"sources": paths, "destDir": dest}));
    assert_eq!(plan[0]["conflict"], false);
    let copied = backend.request(
        "copy_paths",
        json!({"sources": paths, "destDir": dest, "plan": plan, "choices": ["skip"]}),
    );
    let confirmed: Vec<Review> =
        serde_json::from_value(backend.request("preview_delete", json!({"paths": paths}))).unwrap();
    let deleted = backend.request(
        "delete_paths",
        json!({"paths": paths, "confirmed": confirmed}),
    );
    for (response, step) in [(saved, "writeJpeg"), (copied, "copy"), (deleted, "delete")] {
        let result: Outcome = serde_json::from_value(response["outcomes"][0].clone()).unwrap();
        assert_eq!(result.status, "completed");
        assert_eq!(result.step, step);
        assert!(result.path.ends_with("image.jpg"));
        assert!(!result.affected_folders.is_empty());
        assert!(result.recovery_paths.is_empty() && result.code.is_none());
    }
    assert!(dest.join("image.jpg").exists() && !photo.exists());
    backend.finish();
}

// The test process and the running viewer backend have separate handle tables.
// AMBA_TEST_SHARE may be a writable mounted SMB test directory or a UNC path.
#[test]
fn viewer_releases_original_for_independent_replace() {
    let dir = match std::env::var_os("AMBA_TEST_SHARE") {
        Some(share) => tempfile::tempdir_in(share).unwrap(),
        None => tempfile::tempdir().unwrap(),
    };
    let photo = dir.path().join("view.jpg");
    let other = dir.path().join("replacement.jpg");
    image::RgbImage::new(12, 8).save(&photo).unwrap();
    image::RgbImage::new(16, 8).save(&other).unwrap();
    let mut backend = Backend::start();
    for cmd in ["read_image_path", "image_histogram", "load_thumbnail"] {
        backend.request(cmd, json!({"path":photo}));
    }
    let before = std::fs::read(&photo).unwrap();
    let reviewed = backend.request("preview_positions", json!({"paths":[photo]}));
    let mut options = std::fs::File::options();
    options.read(true).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(0);
    }
    let exclusive = options.open(&photo).unwrap();
    #[cfg(windows)]
    {
        let response = backend.request(
            "set_photo_positions",
            json!({"paths":[photo],"reviewed":reviewed,"latitude":2.0,"longitude":3.0}),
        );
        assert_eq!(response["outcomes"][0]["status"], "failed");
    }
    drop(exclusive);
    assert_eq!(before, std::fs::read(&photo).unwrap());
    let saved = backend.request(
        "set_photo_positions",
        json!({"paths":[photo],"reviewed":reviewed,"latitude":2.0,"longitude":3.0}),
    );
    assert_eq!(saved["outcomes"][0]["status"], "completed");
    std::fs::rename(&other, &photo).unwrap();
    assert_eq!(image::image_dimensions(&photo).unwrap(), (16, 8));
    backend.finish();
}

#[cfg(target_os = "linux")]
#[test]
fn smb_folder_and_entries_round_trip_through_gvfs() {
    let runtime = tempfile::tempdir().unwrap();
    let folder = runtime
        .path()
        .join("gvfs/smb-share:server=nas.invalid,share=photo/album 1");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("test.jpg"), b"fixture").unwrap();
    let mut backend = Backend::gvfs(runtime.path());
    let uri = "smb://nas.invalid/photo/album%201";
    let result = backend.request("open_folder", json!({"path": uri, "showHidden": false}));
    assert_eq!(result["path"], uri);
    assert_eq!(result["entries"][0]["path"], format!("{uri}/test.jpg"));
    backend.finish();
}

#[cfg(target_os = "linux")]
#[test]
fn smb_zoom_replaces_the_default_preview_and_reuses_larger_sizes() {
    let runtime = tempfile::tempdir().unwrap();
    let share = runtime
        .path()
        .join("gvfs/smb-share:server=nas.invalid,share=photo");
    std::fs::create_dir_all(&share).unwrap();
    image::RgbImage::new(1200, 800)
        .save(share.join("shot.jpg"))
        .unwrap();
    let mut backend = Backend::gvfs(runtime.path());
    for size in [256, 512, 1024, 512] {
        let result = backend.request(
            "load_thumbnail",
            json!({"path":"smb://nas.invalid/photo/shot.jpg", "size":size}),
        );
        assert_eq!(result["source"], "os", "{result}");
        let preview = result["filePath"].as_str().unwrap();
        assert_eq!(image::image_dimensions(preview).unwrap().0, size);
    }
    backend.finish();
}

#[cfg(target_os = "linux")]
#[test]
fn onedrive_is_copy_only_even_via_aliases() {
    let runtime = tempfile::tempdir().unwrap();
    let runtime_alias = runtime.path().join("session");
    std::os::unix::fs::symlink(runtime.path(), &runtime_alias).unwrap();
    let root = runtime_alias.join("gvfs/onedrive:host=example.com,user=user");
    let folder = root.join("OneDrive/Я тут");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("1.jpg");
    std::fs::write(&file, b"photo").unwrap();
    let link = runtime.path().join("alias");
    std::os::unix::fs::symlink(&folder, &link).unwrap();
    let mut backend = Backend::gvfs(&runtime_alias);
    for path in [
        json!(folder),
        json!(link),
        json!("onedrive://user@example.com/OneDrive/%D0%AF%20%D1%82%D1%83%D1%82"),
    ] {
        for (cmd, args) in [
            ("create_folder", json!({"parent":path,"name":"new"})),
            (
                "rename_path",
                json!({"path":path,"newName":"x","kind":"folder"}),
            ),
            ("delete_paths", json!({"paths":[path]})),
            ("set_photo_positions", json!({"paths":[path]})),
            (
                "move_paths",
                json!({"destDir":runtime.path(),"sources":[path]}),
            ),
            ("copy_paths", json!({"destDir":path,"sources":[file]})),
        ] {
            let response = backend.reply(cmd, args);
            assert_eq!(response["ok"], false, "{cmd}: {response}");
            assert!(
                response["error"]
                    .as_str()
                    .is_some_and(|e| e.contains("read-only")),
                "{cmd}: {response}"
            );
        }
    }
    assert_eq!(
        backend.request("parent_folder", json!({"path":root})),
        json!(root)
    );
    assert_eq!(
        backend.request("parent_folder", json!({"path":folder})),
        json!(folder.parent())
    );
    assert!(
        backend.reply("open_folder", json!({"path":folder}))["error"]
            .as_str()
            .unwrap()
            .contains("Online Accounts")
    );
    assert_eq!(std::fs::read(file).unwrap(), b"photo");
    backend.finish();
}

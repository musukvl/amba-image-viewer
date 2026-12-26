use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

#[derive(Serialize)]
#[serde(tag = "cmd", content = "args", rename_all = "snake_case")]
enum Request {
    PreviewPositions {
        paths: Vec<String>,
    },
    SetPhotoPositions {
        paths: Vec<String>,
        reviewed: Vec<Review>,
        latitude: f64,
        longitude: f64,
    },
    CopyPaths {
        sources: Vec<String>,
        #[serde(rename = "destDir")]
        dest_dir: String,
        conflict: String,
    },
    PreviewDelete {
        paths: Vec<String>,
    },
    DeletePaths {
        paths: Vec<String>,
        confirmed: Vec<Review>,
    },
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
    let paths = vec![photo.to_string_lossy().to_string()];
    let mut child = Command::new(env!("CARGO_BIN_EXE_amba-backend"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut send = |command: Request| {
        let mut line = json!(command);
        line["id"] = json!(1);
        writeln!(child.stdin.as_mut().unwrap(), "{}", line).unwrap();
        let mut reply = String::new();
        reader.read_line(&mut reply).unwrap();
        let value: Value = serde_json::from_str(&reply).unwrap();
        assert_eq!(value["id"], 1);
        assert_eq!(value["ok"], true, "{reply}");
        value["result"].clone()
    };
    let reviewed = serde_json::from_value(send(Request::PreviewPositions {
        paths: paths.clone(),
    }))
    .unwrap();
    let saved = send(Request::SetPhotoPositions {
        paths: paths.clone(),
        reviewed,
        latitude: 10.,
        longitude: -5.,
    });
    let copied = send(Request::CopyPaths {
        sources: paths.clone(),
        dest_dir: dest.to_string_lossy().to_string(),
        conflict: "skip".into(),
    });
    let confirmed = serde_json::from_value(send(Request::PreviewDelete {
        paths: paths.clone(),
    }))
    .unwrap();
    let deleted = send(Request::DeletePaths { paths, confirmed });
    for (response, step) in [(saved, "writeJpeg"), (copied, "copy"), (deleted, "delete")] {
        let result: Outcome = serde_json::from_value(response["outcomes"][0].clone()).unwrap();
        assert_eq!(result.status, "completed");
        assert_eq!(result.step, step);
        assert!(result.path.ends_with("image.jpg"));
        assert!(!result.affected_folders.is_empty());
        assert!(result.recovery_paths.is_empty() && result.code.is_none());
    }
    assert!(dest.join("image.jpg").exists() && !photo.exists());
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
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
    let mut backend = Command::new(env!("CARGO_BIN_EXE_amba-backend"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(backend.stdout.take().unwrap());
    let mut request = |cmd: &str, args: Value| {
        writeln!(
            backend.stdin.as_mut().unwrap(),
            "{}",
            json!({"cmd":cmd,"args":args,"id":1})
        )
        .unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["ok"], true, "{line}");
        response["result"].clone()
    };
    for cmd in ["read_image_path", "image_histogram", "load_thumbnail"] {
        request(cmd, json!({"path":photo}));
    }
    let before = std::fs::read(&photo).unwrap();
    let reviewed = request("preview_positions", json!({"paths":[photo]}));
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
        let response = request(
            "set_photo_positions",
            json!({"paths":[photo],"reviewed":reviewed,"latitude":2.0,"longitude":3.0}),
        );
        assert_eq!(response["outcomes"][0]["status"], "failed");
    }
    drop(exclusive);
    assert_eq!(before, std::fs::read(&photo).unwrap());
    let saved = request(
        "set_photo_positions",
        json!({"paths":[photo],"reviewed":reviewed,"latitude":2.0,"longitude":3.0}),
    );
    assert_eq!(saved["outcomes"][0]["status"], "completed");
    std::fs::rename(&other, &photo).unwrap();
    assert_eq!(image::image_dimensions(&photo).unwrap(), (16, 8));
    drop(backend.stdin.take());
    assert!(backend.wait().unwrap().success());
}

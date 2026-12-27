use super::*;

#[test]
fn rename_rejects_late_file_and_folder_collisions() {
    for directory in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let a = root.path().join("source");
        let b = root.path().join("target");
        if directory {
            fs::create_dir(&a).unwrap();
            fs::write(a.join("child"), "original").unwrap();
        } else {
            fs::write(&a, "original").unwrap();
        }
        let result = apply_renames_with(vec![(a.clone(), b.clone())], |from, to| {
            if directory {
                fs::create_dir(to).unwrap();
            } else {
                fs::write(to, "late").unwrap();
            }
            rename_on_disk(from, to)
        });
        assert!(result.is_err());
        if directory {
            assert_eq!(fs::read(a.join("child")).unwrap(), b"original");
            assert!(b.read_dir().unwrap().next().is_none());
        } else {
            assert_eq!(fs::read(a).unwrap(), b"original");
            assert_eq!(fs::read(b).unwrap(), b"late");
        }
    }
}

#[test]
fn shot_collision_restores_or_reports_each_previous_member() {
    for occupied in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let [a, b, x, y] = ["a.jpg", "b.jpg", "a.xmp", "b.xmp"].map(|n| root.path().join(n));
        fs::write(&a, "photo").unwrap();
        fs::write(&x, "metadata").unwrap();
        let moves = vec![(a.clone(), b.clone()), (x.clone(), y.clone())];
        let error = apply_renames_with(moves, |from, to| {
            if to == y {
                fs::write(to, "late").unwrap();
                if occupied {
                    fs::write(&a, "another writer").unwrap();
                }
            }
            rename_on_disk(from, to)
        })
        .unwrap_err();
        assert_eq!(fs::read(x).unwrap(), b"metadata");
        assert_eq!(fs::read(y).unwrap(), b"late");
        if occupied {
            assert_eq!(fs::read(a).unwrap(), b"another writer");
            assert_eq!(fs::read(b).unwrap(), b"photo");
            assert!(error.contains("a.jpg") && error.contains("b.jpg"));
        } else {
            assert_eq!(fs::read(a).unwrap(), b"photo");
            assert!(!b.exists());
        }
    }
}

#[test]
fn case_rename_retains_staged_original_if_rollback_is_blocked() {
    let root = tempfile::tempdir().unwrap();
    let [a, b, tmp] = ["a.jpg", "A.jpg", "staged"].map(|n| root.path().join(n));
    fs::write(&tmp, "original").unwrap();
    fs::write(&b, "late").unwrap();
    if !a.exists() {
        fs::write(&a, "other").unwrap();
    }
    let error = finish_case_rename(&tmp, &a, &b).unwrap_err();
    assert!(error.contains("staged"));
    assert_eq!(fs::read(tmp).unwrap(), b"original");
    assert_eq!(fs::read(b).unwrap(), b"late");
}

#[test]
fn hard_links_are_distinct_entries_even_when_only_case_differs() {
    let root = tempfile::tempdir().unwrap();
    let a = root.path().join("a.jpg");
    fs::write(&a, "original").unwrap();
    let b = root.path().join(if root.path().join("A.jpg").exists() {
        "b.jpg"
    } else {
        "A.jpg"
    });
    fs::hard_link(&a, &b).unwrap();
    assert!(rename_target(&a, b.file_name().unwrap().to_str().unwrap(), "file").is_err());
    assert_eq!(fs::read(a).unwrap(), b"original");
    assert_eq!(fs::read(b).unwrap(), b"original");
    assert_eq!(root.path().read_dir().unwrap().count(), 2);
}

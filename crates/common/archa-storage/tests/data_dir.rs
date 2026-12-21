use std::ffi::OsString;
use std::path::PathBuf;

use archa_storage::data_dir::{Os, data_dir_for};
use archa_storage::{Storage, StorageError};

fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
    move |name| {
        pairs
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| OsString::from(v))
    }
}

#[test]
fn override_wins_on_every_os() {
    for os in [Os::Windows, Os::MacOs, Os::Other] {
        let dir = data_dir_for(os, env(&[("ARCHA_DATA_DIR", "custom"), ("APPDATA", "x")])).unwrap();
        assert_eq!(dir, PathBuf::from("custom"));
    }
}

#[test]
fn per_os_defaults() {
    let win = data_dir_for(Os::Windows, env(&[("APPDATA", "appdata")])).unwrap();
    assert_eq!(win, PathBuf::from("appdata").join("ArchaDev").join("v2"));
    let mac = data_dir_for(Os::MacOs, env(&[("HOME", "home")])).unwrap();
    assert_eq!(
        mac,
        PathBuf::from("home")
            .join("Library")
            .join("Application Support")
            .join("ArchaDev")
            .join("v2")
    );
    let xdg = data_dir_for(
        Os::Other,
        env(&[("XDG_DATA_HOME", "xdg"), ("HOME", "home")]),
    )
    .unwrap();
    assert_eq!(xdg, PathBuf::from("xdg").join("ArchaDev").join("v2"));
    let home = data_dir_for(Os::Other, env(&[("HOME", "home")])).unwrap();
    assert_eq!(
        home,
        PathBuf::from("home")
            .join(".local")
            .join("share")
            .join("ArchaDev")
            .join("v2")
    );
}

#[test]
fn missing_environment_is_an_error_not_a_guess() {
    assert!(matches!(
        data_dir_for(Os::Windows, env(&[])),
        Err(StorageError::NoDataDir("APPDATA"))
    ));
}

#[test]
fn two_handles_on_one_directory_share_the_database() {
    let dir = tempfile::tempdir().unwrap();
    let a = Storage::open_in_dir(dir.path()).unwrap();
    let b = Storage::open_in_dir(dir.path()).unwrap();
    a.documents()
        .save(&archa_models::Document::new("shared"))
        .unwrap();
    assert_eq!(b.documents().list().unwrap().len(), 1);
}

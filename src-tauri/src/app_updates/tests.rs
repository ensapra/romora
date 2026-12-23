use super::*;
use crate::apps::OnDevice;

fn release(version: &str, day: i64) -> Release {
    Release { version: version.into(), channel: releases::channel_of(version, "", false), published: Some(day * 86_400), assets: Vec::new(), repo: None }
}

/// Newest first, as `releases::list` gives them.
fn list(of: &[(&str, i64)]) -> Vec<Release> {
    of.iter().map(|(v, day)| release(v, *day)).collect()
}

fn update(i: &Installed, list: &[Release], prereleases: bool) -> Option<String> {
    newer(i, list, prereleases, |_| true).map(|r| r.version.clone())
}

fn desktop(version: &str) -> Installed {
    Installed { channel: releases::channel_of(version, "", false), ..Installed::new("x", version) }
}

/// An Android app: what Android says it is, and what Romora last downloaded for it.
fn android(reported: &str, downloaded: &str) -> Installed {
    Installed { package: "org.x".into(), downloaded: downloaded.into(), ..Installed::new("x", reported) }
}

#[test]
fn a_newer_release_is_found_and_the_installed_one_is_not() {
    let l = list(&[("v1.10", 30), ("v1.9", 20), ("v1.8", 10)]);
    assert_eq!(update(&desktop("v1.9"), &l, false).as_deref(), Some("v1.10"));
    assert_eq!(update(&desktop("v1.10"), &l, false), None);
    // Another Addon spelled it differently: still the same version.
    assert_eq!(update(&desktop("1.10.0"), &l, false), None);
    // Its project took the release down.
    assert_eq!(update(&desktop("build-abc"), &l, false).as_deref(), Some("v1.10"));
}

#[test]
fn a_fix_for_an_older_version_never_downgrades() {
    let l = list(&[("1.2.9", 40), ("2.0.0", 30), ("1.2.8", 10)]);
    assert_eq!(update(&desktop("2.0.0"), &l, false), None);
}

#[test]
fn projects_without_version_numbers_go_by_date() {
    let l = list(&[("winter", 30), ("autumn", 20)]);
    assert_eq!(update(&desktop("autumn"), &l, false).as_deref(), Some("winter"));
    assert_eq!(update(&desktop("winter"), &l, false), None);
    let undated: Vec<Release> = l.into_iter().map(|r| Release { published: None, ..r }).collect();
    assert_eq!(update(&desktop("autumn"), &undated, false).as_deref(), Some("winter"));
    // From dates to version numbers: the number is lower, the release is newer.
    let l = list(&[("1.0", 30), ("2024.12.15", 20)]);
    assert_eq!(update(&desktop("2024.12.15"), &l, false).as_deref(), Some("1.0"));
}

#[test]
fn an_install_stays_in_its_channel_unless_prereleases_are_on() {
    let l = list(&[("nightly", 50), ("1.3-beta", 40), ("1.2", 30), ("1.2-beta", 20)]);
    assert_eq!(update(&desktop("1.2"), &l, false), None);
    assert_eq!(update(&desktop("1.2"), &l, true).as_deref(), Some("1.3-beta"));
    let l = list(&[("nightly", 50), ("1.2", 30), ("1.2-beta", 20)]);
    assert_eq!(update(&desktop("1.2-beta"), &l, false), None);
    assert_eq!(update(&desktop("1.2-beta"), &l, true).as_deref(), Some("1.2"));
    assert_eq!(update(&desktop("nightly"), &l, true), None);
}

#[test]
fn a_release_without_a_file_for_this_device_is_passed_over() {
    let l = list(&[("1.3", 30), ("1.2", 20), ("1.1", 10)]);
    let found = newer(&desktop("1.1"), &l, false, |r| r.version != "1.3").map(|r| r.version.as_str());
    assert_eq!(found, Some("1.2"));
}

#[test]
fn android_apps_go_by_the_version_android_reports() {
    let l = list(&[("release-1.3", 30), ("release-1.2", 20)]);
    // Downloaded 1.3, but the install screen was closed: 1.2 is still what runs.
    assert_eq!(update(&android("1.2", "release-1.3"), &l, false).as_deref(), Some("release-1.3"));
    assert_eq!(update(&android("1.3", "release-1.3"), &l, false), None);
    // From a store, with a version name the project never used.
    assert_eq!(update(&android("winter", ""), &l, false), None);
    assert_eq!(update(&android("winter", "release-1.2"), &l, false).as_deref(), Some("release-1.3"));
}

#[test]
fn an_app_that_names_itself_oddly_is_not_updated_forever() {
    let l = list(&[("v1.3", 30), ("v1.2", 20)]);
    // Its developer never raised the version name: right after installing 1.3 it says 1.0.
    let mut i = Installed { on_device: Some(OnDevice { release: "v1.3".into(), reported: "1.0".into() }), ..android("1.0", "v1.3") };
    assert_eq!(update(&i, &l, false), None);
    // A later release still counts, also after a download that was never installed.
    let l = list(&[("v1.4", 40), ("v1.3", 30), ("v1.2", 20)]);
    i.downloaded = "v1.4".into();
    assert_eq!(update(&i, &l, false).as_deref(), Some("v1.4"));
    // Updated from somewhere else since: Android's word counts again.
    i.version = "1.4".into();
    assert_eq!(update(&i, &l, false), None);
}

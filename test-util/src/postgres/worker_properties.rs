//! Generated cases for release digests, manifest rows and worker discovery.

use std::{env, fmt::Write as _, path::PathBuf};

use proptest::prelude::*;

use super::super::{
    WORKER_BINARY_NAME,
    discover_worker_on_path,
    parse_pinned_release,
    validate_digest,
};

proptest! {
    #[test]
    fn digest_requires_lowercase_hex(
        value in prop_oneof!["[a-f0-9]{64}", "[A-F]{64}", "[g-z]{64}", "[a-f0-9]{60,68}", any::<String>()]
    ) {
        let expected = value.len() == 64 && value.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase());
        prop_assert_eq!(validate_digest(&value).is_ok(), expected, "digest accepted incorrectly: {:?}", value);
    }

    #[test]
    fn discovery_respects_search_order(entries in prop::collection::vec(0_u8..6, 0..32)) {
        let names = ["", ".", "absent", "first", "second", "absent"];
        let paths = entries.iter().map(|&index| names.get(usize::from(index)).expect("generated valid index"));
        let search = env::join_paths(paths).expect("fixture entries contain no path separator");
        let expected = entries.iter().find_map(|index| match index {
            3 => Some(PathBuf::from("first").join(WORKER_BINARY_NAME)),
            4 => Some(PathBuf::from("second").join(WORKER_BINARY_NAME)),
            _ => None,
        });
        // Even a current-directory hit must be ignored.
        let actual = discover_worker_on_path(Some(&search), &|path| !path.starts_with("absent"));
        prop_assert_eq!(actual, expected, "unexpected worker for entries {:?}", entries);
    }

    #[test]
    fn manifest_preserves_rows_and_rejects_bad_arity(
        version in "[0-9]{1,3}\\.[0-9]\\.[0-9]",
        rows in prop::collection::btree_map("[a-z]{2,6}", "[a-f0-9]{64}", 1..8),
        fields in prop_oneof![Just(1_usize), Just(2), 4_usize..9],
    ) {
        let mut manifest = format!("version {version}\n");
        for (target, digest) in &rows {
            writeln!(manifest, "{target} {digest} {digest}").expect("writing to a string");
        }
        let parsed = parse_pinned_release(&manifest).expect("generated valid manifest");
        prop_assert_eq!(parsed.version, version);
        prop_assert_eq!(parsed.targets.len(), rows.len());
        for (target, digest) in rows {
            prop_assert_eq!(parsed.targets.get(&target).map(|row| &row.worker_sha256), Some(&digest));
        }
        manifest.push_str(&"invalid ".repeat(fields));
        prop_assert!(parse_pinned_release(&manifest).is_err(), "accepted {} fields", fields);
    }
}

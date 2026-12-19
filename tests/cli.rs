// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]

use sigmaos_man::{build_index, lookup, search};
use std::process::Command;

#[test]
fn mandb_indexes_lookup_and_search_roff_page() {
    // Arrange
    let root = std::env::temp_dir().join(format!(
        "sigmaos-mandb-it-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let man1 = root.join("man1");
    std::fs::create_dir_all(&man1).unwrap();
    std::fs::write(
        man1.join("sigmafoo.1"),
        ".TH SIGMAFOO 1\n.SH NAME\nsigmafoo \\- manage sigma widgets\n.SH DESCRIPTION\nExample page.\n",
    )
    .unwrap();

    // Act
    let idx = build_index(std::slice::from_ref(&root)).expect("build index");
    let found = lookup(&idx, "sigmafoo", None);
    let hits = search(&idx, "widgets");

    // Assert
    assert!(found.is_some());
    assert_eq!(hits.len(), 1);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn cli_help_and_no_args_exit_codes() {
    // Arrange
    let bin = env!("CARGO_BIN_EXE_sigmaos-man");

    // Act
    let help = Command::new(bin).arg("--help").output().expect("help");
    let no_args = Command::new(bin).output().expect("no args");

    // Assert
    assert!(help.status.success());
    assert_eq!(no_args.status.code(), Some(2));
}

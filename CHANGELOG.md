# Changelog

## Unreleased

### Fixed

- --help prints usage to stdout and exits 0 for all subcommands (2026-12-15, `2dd99f9`)

### Changed

- use Iterator::find in lookup (2026-12-09, `2d48820`)
- man-db: fix section fallback and section-scoped lookup (2026-12-09, `6958afe`)
- unescape groff strings/comments; EPIPE-safe output (2026-12-08, `92647e8`)
- man-db: mandb index, man/whatis/apropos, roff renderer with gzip (2026-12-08, `6699ba1`)

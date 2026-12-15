// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]
//! sigmaos-man / mandb / whatis / apropos — manual pages.

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use sigmaos_man::{build_index, default_roots, lookup, render, search};

const USAGE: &str = "usage:\n\
     \x20 sigmaos-man <name>[.<section>]   show manual page\n\
     \x20 sigmaos-mandb [--dir DIR]...      rebuild the index (default: system manpath)\n\
     \x20 sigmaos-whatis <name>             one-line description\n\
     \x20 sigmaos-apropos <keyword>         search descriptions\n\
     \x20 index db: $SIGMAOS_MAN_DB or ~/.cache/sigmaos/man.db";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn help() -> ! {
    println!("{USAGE}");
    std::process::exit(0);
}

fn db_path() -> PathBuf {
    if let Ok(p) = env::var("SIGMAOS_MAN_DB") {
        return PathBuf::from(p);
    }
    let base = env::var("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            env::var("HOME")
                .map(|h| PathBuf::from(h).join(".cache"))
                .unwrap_or_else(|_| PathBuf::from("/tmp"))
        });
    base.join("sigmaos/man.db")
}

fn save_index(
    idx: &std::collections::BTreeMap<String, sigmaos_man::ManPage>,
) -> std::io::Result<()> {
    let db = db_path();
    if let Some(p) = db.parent() {
        std::fs::create_dir_all(p)?;
    }
    let mut lines = String::new();
    for (k, p) in idx {
        lines.push_str(&format!(
            "{}\t{}\t{}\t{}\n",
            k,
            p.name,
            p.section,
            p.path.display()
        ));
    }
    std::fs::write(&db, lines)
}

fn load_index() -> std::collections::BTreeMap<String, sigmaos_man::ManPage> {
    let mut idx = std::collections::BTreeMap::new();
    let db = db_path();
    if let Ok(data) = std::fs::read_to_string(&db) {
        for line in data.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() >= 4 {
                idx.insert(
                    f[0].to_string(),
                    sigmaos_man::ManPage {
                        name: f[1].to_string(),
                        section: f[2].to_string(),
                        description: String::new(),
                        path: PathBuf::from(f[3]),
                    },
                );
            }
        }
    }
    idx
}

fn roots(args: &[String]) -> Vec<PathBuf> {
    let mut r = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--dir" || args[i] == "-d" {
            if let Some(d) = args.get(i + 1) {
                r.push(PathBuf::from(d));
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    if r.is_empty() {
        r = default_roots();
    }
    r
}

fn cmd_mandb(args: &[String]) -> ExitCode {
    let r = roots(args);
    match build_index(&r) {
        Ok(idx) => {
            let n = idx.len();
            match save_index(&idx) {
                Ok(()) => {
                    println!("mandb: indexed {n} pages -> {}", db_path().display());
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("sigmaos-mandb: cannot write db: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        Err(e) => {
            eprintln!("sigmaos-mandb: {e}");
            ExitCode::FAILURE
        }
    }
}

fn resolve_page(name: &str) -> Option<sigmaos_man::ManPage> {
    // name may be "foo" or "foo.3" or "foo(3)"
    let (base, sec) = if let Some(i) = name.rfind('.') {
        (&name[..i], Some(&name[i + 1..]))
    } else if let Some(l) = name.strip_suffix(')') {
        if let Some(o) = l.rfind('(') {
            (&l[..o], Some(&l[o + 1..]))
        } else {
            (name, None)
        }
    } else {
        (name, None)
    };
    let idx = load_index();
    // re-parse descriptions lazily via path
    lookup(&idx, base, sec).map(|p| sigmaos_man::ManPage {
        name: p.name.clone(),
        section: p.section.clone(),
        description: String::new(),
        path: p.path.clone(),
    })
}

fn cmd_man(args: &[String]) -> ExitCode {
    let Some(name) = args.first() else {
        usage();
    };
    let Some(page) = resolve_page(name) else {
        // fallback: search filesystem directly
        for root in default_roots() {
            if let Ok(found) = find_page(&root, name) {
                return print_page(&found);
            }
        }
        eprintln!("sigmaos-man: no manual entry for {name}");
        return ExitCode::FAILURE;
    };
    print_page(&page.path)
}

fn find_page(root: &std::path::Path, name: &str) -> Result<PathBuf, std::io::Error> {
    let (base, _) = name.split_once('.').unwrap_or((name, ""));
    let mut found = None;
    find_in(root, base, &mut found);
    found.ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "not found"))
}

fn find_in(dir: &std::path::Path, base: &str, out: &mut Option<PathBuf>) {
    if out.is_some() {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if let Ok(ft) = e.file_type() {
            if ft.is_dir() {
                find_in(&p, base, out);
            } else if ft.is_file() {
                if let Some(stem) = p.file_stem() {
                    if stem.to_string_lossy() == base {
                        *out = Some(p);
                        return;
                    }
                }
            }
        }
        if out.is_some() {
            return;
        }
    }
}

fn print_page(path: &std::path::Path) -> ExitCode {
    use std::io::Write;
    match render(path) {
        Ok(text) => {
            // EPIPE-safe: pager/head closing the pipe must not panic
            let stdout = std::io::stdout();
            let mut w = std::io::BufWriter::new(stdout.lock());
            if writeln!(w, "{text}").is_err() || w.flush().is_err() {
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("sigmaos-man: {}: {e}", path.display());
            ExitCode::FAILURE
        }
    }
}

fn cmd_whatis(args: &[String]) -> ExitCode {
    let Some(needle) = args.first() else {
        usage();
    };
    // build fresh index over manpath for accurate descriptions
    let roots = default_roots();
    match build_index(&roots) {
        Ok(idx) => {
            let hits = search(&idx, needle);
            if hits.is_empty() {
                return ExitCode::FAILURE;
            }
            for p in hits {
                println!("{} ({}) - {}", p.name, p.section, p.description);
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("sigmaos-whatis: {e}");
            ExitCode::FAILURE
        }
    }
}

fn cmd_apropos(args: &[String]) -> ExitCode {
    cmd_whatis(args)
}

fn main() -> ExitCode {
    let argv: Vec<String> = env::args().collect();
    let exe = std::path::Path::new(&argv[0])
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (prog, rest): (String, &[String]) = match exe.as_str() {
        "man" | "sigmaos-man" | "mandb" | "sigmaos-mandb" | "whatis" | "sigmaos-whatis"
        | "apropos" | "sigmaos-apropos" => (exe, &argv[1..]),
        _ => match argv.get(1) {
            Some(p) => (p.clone(), &argv[2..]),
            None => usage(),
        },
    };
    // --help/-h anywhere in the operand list prints usage and exits 0,
    // for every subcommand (man, mandb, whatis, apropos).
    if rest.iter().any(|a| a == "-h" || a == "--help") {
        help();
    }
    // sigmaos-man multicall: `sigmaos-man mandb|whatis|apropos ...`
    if matches!(prog.as_str(), "man" | "sigmaos-man") {
        if let Some(sub) = rest.first() {
            match sub.as_str() {
                "mandb" => return cmd_mandb(&rest[1..]),
                "whatis" => return cmd_whatis(&rest[1..]),
                "apropos" => return cmd_apropos(&rest[1..]),
                _ => {}
            }
        }
    }
    match prog.as_str() {
        "man" | "sigmaos-man" => cmd_man(rest),
        "mandb" | "sigmaos-mandb" => cmd_mandb(rest),
        "whatis" | "sigmaos-whatis" => cmd_whatis(rest),
        "apropos" | "sigmaos-apropos" => cmd_apropos(rest),
        "-h" | "--help" | "help" => help(),
        other => {
            eprintln!("sigmaos-man-db: unknown subcommand {other}");
            usage();
        }
    }
}

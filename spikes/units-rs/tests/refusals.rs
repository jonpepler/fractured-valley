//! Things the unit system must refuse at compile time. Each snippet in
//! `tests/refused/` is built against this crate, and must fail with the
//! error its `.stderr` names, at the place it names (its first two lines:
//! `error[E0308]: …` and ` --> file:line:col`). Only the error code and
//! the place are compared, not the compiler's wording, which changes
//! between releases (Rust 1.100 began printing `typenum` paths shorter and
//! the saved full messages stopped matching). A snippet that fails for some
//! other reason (a typo, a renamed function) gives another error or place,
//! and fails this test. (Stable rustdoc ignores `compile_fail,E0308` codes,
//! so doc tests alone could pass for the wrong reason.)
use std::path::{Path, PathBuf};
use std::process::Command;

/// What a snippet's `.stderr` expects: the error code and `line:col`.
fn expected(stderr: &Path) -> (String, String) {
    let s = std::fs::read_to_string(stderr).unwrap();
    let mut lines = s.lines();
    let first = lines.next().unwrap_or_default();
    let code = first.strip_prefix("error[").and_then(|r| r.split(']').next()).unwrap_or_else(|| panic!("{}: first line is not `error[E…]`", stderr.display()));
    let at = lines.next().and_then(|l| l.trim().strip_prefix("--> ")).unwrap_or_else(|| panic!("{}: second line is not ` --> file:line:col`", stderr.display()));
    let place = at.rsplitn(3, ':').take(2).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(":");
    (code.to_string(), place)
}

#[test]
fn refused() {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut snippets: Vec<PathBuf> = std::fs::read_dir(here.join("tests/refused")).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "rs")).collect();
    snippets.sort();
    assert!(!snippets.is_empty());
    // A scratch crate with each snippet as a binary, against this crate.
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("refused");
    let _ = std::fs::remove_dir_all(tmp.join("src"));
    std::fs::create_dir_all(tmp.join("src/bin")).unwrap();
    std::fs::write(tmp.join("Cargo.toml"), format!("[package]\nname = \"refused\"\nversion = \"0.0.0\"\nedition = \"2021\"\npublish = false\n\n[dependencies]\nfv-units = {{ path = {:?} }}\n\n[workspace]\n", here.display().to_string())).unwrap();
    std::fs::copy(here.join("Cargo.lock"), tmp.join("Cargo.lock")).unwrap();
    for s in &snippets { std::fs::copy(s, tmp.join("src/bin").join(s.file_name().unwrap())).unwrap(); }
    let out = Command::new(env!("CARGO")).args(["check", "--bins", "--keep-going", "--message-format=short"]).current_dir(&tmp).env("CARGO_TARGET_DIR", tmp.join("target")).env_remove("CARGO_TERM_COLOR").output().unwrap();
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "every snippet must fail to build:\n{text}");
    let mut wrong = Vec::new();
    for s in &snippets {
        let name = s.file_name().unwrap().to_string_lossy().to_string();
        let (code, place) = expected(&s.with_extension("stderr"));
        // Short format: `src/bin/<name>:<line>:<col>: error[E0308]: …`.
        let errors: Vec<&str> = text.lines().filter(|l| l.starts_with(&format!("src/bin/{name}:")) && l.contains(": error")).collect();
        let want = format!("src/bin/{name}:{place}: error[{code}]");
        if errors.len() != 1 || !errors[0].starts_with(&want) { wrong.push(format!("{name}: wanted `{want}`, got {errors:?}")) }
    }
    assert!(wrong.is_empty(), "{}\n\nfull output:\n{text}", wrong.join("\n"));
}

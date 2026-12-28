//! Long sims (brief 18): checkpoints and the run harness. A run broken at day K, saved, loaded
//! and run on to day N ends with the same hash as one run straight through, for arms from stage
//! 5's village to every stage E switch; a corrupted or truncated file is refused; and the harness
//! resumes in a fresh process, even after being killed.
//! `cargo test --release --test long_checkpoint -- --nocapture`
use fv_mind_lab::hashes::checkpoint_runs;
use fv_mind_lab::long::checkpoint::{advance, load, save, RunSpec, MAGIC};
use fv_mind_lab::people::scenarios::DAY;

/// (mode, people, N, K, seed)
const ARMS: [(&str, usize, u32, u32, u64); 7] = [
    ("s5+once+sight", 12, 5, 2, 1),
    ("s5+habits+stranger", 12, 5, 2, 3),
    ("s5+once+sight+rh+grow+hb2+skip", 12, 8, 5, 4),
    ("s5+once+sight+rh0+cons+free+grow", 12, 14, 9, 2),
    ("s5+once+sight+rh0+cons+free+grow+settle+stored+judged+seeds", 12, 10, 3, 2),
    // Stage E: the pinned arm, and every switch on (the like-for-like clock and the null drift).
    ("s5+once+sight+rh0+cons+free+grow+clear+distance+clock+seeds+mimic", 12, 14, 6, 2),
    ("s5+once+sight+rh0+cons+free+grow+settle+stored+judged+clear+distance+clock+clockall+mimic+mimicnull", 20, 9, 4, 7),
];

#[test]
fn resumed_runs_end_as_unbroken_ones() {
    for (mode, people, n, k, seed) in ARMS {
        let spec = RunSpec::new(mode, seed, people, n);
        let s = spec.setup();
        let mut v = spec.build();
        advance(&mut v, &s, n * DAY, 1);
        let whole = v.state_hash();
        let mut v = spec.build();
        advance(&mut v, &s, k * DAY, 1);
        let at_k = v.state_hash();
        let b = save(&spec, &mut v, &[k as i64]);
        drop(v);
        let mut l = load(&b).unwrap_or_else(|e| panic!("{mode}: {e}"));
        assert_eq!((l.hash, l.valley.state_hash(), &l.extra[..], &l.spec), (at_k, at_k, &[k as i64][..], &spec));
        // (The rest on 4 threads: the threads can't matter either.)
        advance(&mut l.valley, &s, (n - k) * DAY, 4);
        println!("{mode}: {people} people, {n} days, broken at {k}: {whole:#018x}; file {} bytes ({} a person)", b.len(), b.len() / people);
        assert_eq!(l.valley.state_hash(), whole, "{mode}: the resumed run ended elsewhere");
        // Saving the loaded valley gives the same file (nothing is lost or added on the way).
        let mut v = load(&b).unwrap().valley;
        assert_eq!(save(&spec, &mut v, &[k as i64]), b, "{mode}: saving again gave another file");
    }
}

/// Stage E's pinned run (habits S3's ninth pin) is what `advance` gives too.
#[test]
fn advance_is_the_village_run() {
    let spec = RunSpec::new("s5+once+sight+rh0+cons+free+grow+clear+distance+clock+seeds+mimic", 2, 12, 14);
    let mut v = spec.build();
    advance(&mut v, &spec.setup(), 14 * DAY, 1);
    assert_eq!(v.state_hash(), 0x324410fc4c8c320d);
}

// Pinned (and run by the native-against-wasm32 comparison in determinism.rs). The file's pin moved
// with version 2 (28 Dec, uax2): only the version, the stored hash and the check changed
// (`a_version_1_checkpoint_is_the_old_file_and_still_opens`).
const PINNED: [u64; 2] = [0x46f8029096e115bf, 0x2be67425d82daedd];
#[test]
fn checkpoint_hashes_are_pinned() {
    let (a, b) = (checkpoint_runs(), checkpoint_runs());
    for (n, x) in &a { println!("{x:#018x}  {n}"); }
    assert_eq!(a, b);
    assert_eq!(a.iter().map(|x| x.1).collect::<Vec<_>>(), PINNED, "a pinned hash moved: the file format or behaviour changed");
}

#[test]
fn damaged_files_are_refused() {
    let spec = RunSpec::new("s5+once+sight+rh0+cons+free+grow+clear+distance+clock+seeds+mimic", 2, 12, 3);
    let mut v = spec.build();
    advance(&mut v, &spec.setup(), DAY + 40, 1);
    let good = save(&spec, &mut v, &[]);
    assert!(load(&good).is_ok());
    let refused = |b: &[u8], what: &str| { let e = load(b).err().unwrap_or_else(|| panic!("{what}: loaded")); println!("{what}: {e}"); };
    // Truncated anywhere, and padded.
    for cut in [0, 7, 20, 36, good.len() / 3, good.len() / 2, good.len() - 9, good.len() - 1] { refused(&good[..cut], &format!("cut to {cut} bytes")); }
    let mut long = good.clone(); long.push(0); refused(&long, "a byte added");
    // A flipped bit anywhere (header, body, stored hash, check).
    for at in [0, 9, 13, 25, good.len() / 4, good.len() / 2, good.len() - 12, good.len() - 3] { let mut b = good.clone(); b[at] ^= 0x10; refused(&b, &format!("bit flipped at {at}")); }
    // A format version this build doesn't read (the next one).
    let mut b = good.clone(); b[8] = fv_mind_lab::long::checkpoint::VERSION as u8 + 1; refused(&b, "the next version");
    // Damage that passes the check (the check recomputed): the state doesn't read, or the loaded
    // valley doesn't give the stored hash.
    let recheck = |mut b: Vec<u8>| -> Vec<u8> {
        let end = b.len() - 8; b.truncate(end);
        let mut h = fv_mind_lab::rng::mix(0xc4ec_4b01_17f1_1e00 ^ b.len() as u64);
        for ch in b.chunks(8) { let mut w = [0u8; 8]; w[..ch.len()].copy_from_slice(ch); h = fv_mind_lab::rng::mix(h ^ u64::from_le_bytes(w)); }
        b.extend_from_slice(&h.to_le_bytes()); b
    };
    assert!(load(&recheck(good.clone())).is_ok(), "the test's check is the file's");
    for at in [good.len() / 5, good.len() / 3, good.len() / 2, good.len() * 4 / 5] { let mut b = good.clone(); b[at] = b[at].wrapping_add(1); refused(&recheck(b), &format!("a value changed at {at}, check redone")); }
    let mut b = good.clone(); let h = good.len() - 16; b[h] ^= 1; refused(&recheck(b), "the stored hash changed, check redone");
    assert_eq!(&good[..8], MAGIC);
}

fn bin() -> std::path::PathBuf { std::path::PathBuf::from(env!("CARGO_BIN_EXE_long_run")) }
fn tmp(name: &str) -> std::path::PathBuf { let d = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name); let _ = std::fs::remove_dir_all(&d); d }
fn final_hash(out: &std::process::Output) -> u64 {
    let s = String::from_utf8_lossy(&out.stdout);
    let h = s.split_whitespace().skip_while(|w| *w != "hash").nth(1).unwrap_or_else(|| panic!("no hash in {s}"));
    u64::from_str_radix(h.trim_start_matches("0x"), 16).unwrap()
}

/// The harness in fresh processes: stopped at day 5, then resumed to day 9 by a second process
/// given only the directory; and killed at an arbitrary moment, then resumed. Both end where an
/// unbroken run does.
#[test]
fn harness_resumes_in_a_fresh_process_and_survives_a_kill() {
    let (mode, seed, people, days) = ("s5+once+sight+rh0+cons+free+grow+clear+distance+clock+seeds+mimic", 5, 12, 9u32);
    let spec = RunSpec::new(mode, seed, people, days);
    let mut v = spec.build();
    advance(&mut v, &spec.setup(), days * DAY, 1);
    let whole = v.state_hash();
    let args = |d: &std::path::Path| vec!["--dir".to_string(), d.display().to_string(), "--mode".into(), mode.into(), "--seed".into(), seed.to_string(), "--people".into(), people.to_string(), "--days".into(), days.to_string(), "--every".into(), "2".into()];

    let d = tmp("harness-stop");
    let o = std::process::Command::new(bin()).args(args(&d)).args(["--stop-at", "5"]).output().unwrap();
    assert!(o.status.success());
    let o = std::process::Command::new(bin()).args(["--dir", &d.display().to_string(), "--threads", "2"]).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stdout).contains("resumed_from Some(4)"), "{}", String::from_utf8_lossy(&o.stdout));
    assert_eq!(final_hash(&o), whole);
    let status = std::fs::read_to_string(d.join("status.json")).unwrap();
    assert!(status.contains(&format!("{whole:#018x}")) && status.contains("\"done\": true"), "{status}");

    // Killed part way (at some moment between its checkpoints or while writing one), then resumed.
    let d = tmp("harness-kill");
    for wait_ms in [700u64, 1300] {
        let mut c = std::process::Command::new(bin()).args(args(&d)).stdout(std::process::Stdio::null()).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(wait_ms));
        let _ = c.kill(); let _ = c.wait();
    }
    // A damaged newest checkpoint is skipped for an older one.
    let mut cks: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "bin")).collect();
    cks.sort();
    println!("after two kills: {cks:?}");
    if cks.len() >= 2 { let last = cks.last().unwrap(); let b = std::fs::read(last).unwrap(); std::fs::write(last, &b[..b.len() / 2]).unwrap(); }
    let o = std::process::Command::new(bin()).args(["--dir", &d.display().to_string()]).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    println!("{}{}", String::from_utf8_lossy(&o.stderr), String::from_utf8_lossy(&o.stdout));
    if cks.len() >= 2 { assert!(String::from_utf8_lossy(&o.stderr).contains("refused"), "the damaged checkpoint wasn't named"); }
    assert_eq!(final_hash(&o), whole);
}

/// uax2: old checkpoints still open. Version 2 hashes each mind's last think's report and
/// `fade_now`; a version 1 file written now is byte for byte the one earlier builds wrote (the
/// file pin before 28 Dec), and it loads, checked against its own hash, into the same run.
#[test]
fn a_version_1_checkpoint_is_the_old_file_and_still_opens() {
    use fv_mind_lab::long::checkpoint::save_version;
    let spec = RunSpec::new("s5+once+sight+rh0+cons+free+grow+clear+distance+clock+seeds+mimic", 2, 12, 5);
    let mut v = spec.build();
    advance(&mut v, &spec.setup(), 3 * DAY, 1);
    let old = save_version(&spec, &mut v, &[7, -7], 1);
    let mut h = fv_mind_lab::rng::StateHasher::new(0xc4);
    std::hash::Hasher::write(&mut h, &old);
    assert_eq!(std::hash::Hasher::finish(&h), 0x69658f06a60bfe37, "version 1 is no longer the file earlier builds wrote");
    let l = load(&old).expect("a version 1 file opens");
    assert_eq!(l.valley.state_hash(), v.state_hash());
    let new = save(&spec, &mut v, &[7, -7]);
    assert_eq!(new[..8], old[..8]);
    assert_eq!(&new[12..new.len() - 16], &old[12..old.len() - 16], "only the version and the hash and check differ");
}


#![cfg(all(feature = "ffi", target_os = "linux"))]

use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[test]
#[cfg(all(target_os = "linux", feature = "ffi"))]
fn alsa_output_writes_the_submitted_samples_through_the_real_libasound() {
    if !["/usr/lib/x86_64-linux-gnu/libasound.so.2", "/usr/lib/aarch64-linux-gnu/libasound.so.2", "/usr/lib64/libasound.so.2", "/usr/lib/libasound.so.2"].iter().any(|p| std::path::Path::new(p).exists()) {
        eprintln!("skipped: libasound is not installed");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("audio-tests");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let sink = dir.join("pcm.raw");
    fs::write(
        dir.join("asound.conf"),
        format!("pcm.capture {{\n    type file\n    slave.pcm {{ type null }}\n    file \"{}\"\n    format raw\n}}\n", sink.display()),
    )
    .unwrap();
    fs::write(
        dir.join("play.f"),
        "$out $[track::Output] >> track::output(->backend:\"alsa\", ->rate:48000, ->device:\"capture\")\n$block $[raw::Block] >> raw::alloc(->bytes:64 * 8)\nfor $k in 0 to 128 :: {\n    raw::store(->block:$block, ->offset:$k * 4, ->type:\"f32\", ->value:$k * 0.0078125)\n}\ntrack::submit(->output:$out, ->block:$block, ->offset:0, ->frames:64)\ntrack::output_free(move $out)\n",
    )
    .unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_fabric"))
        .args(["run", "--headless"])
        .arg(dir.join("play.f"))
        .env("ALSA_CONFIG_PATH", dir.join("asound.conf"))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
    assert!(run.status.success(), "{stderr}");
    let bytes = fs::read(&sink).unwrap();
    let floats: Vec<f32> = bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    assert!(floats.len() >= 128, "ALSA wrote {} floats", floats.len());
    for (index, value) in floats.iter().take(128).enumerate() {
        assert_eq!(*value, index as f32 * 0.0078125, "sample {index}");
    }
}

#[test]
fn a_missing_alsa_device_is_a_clear_error() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("audio-tests-missing");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("play.f"), "$out $[track::Output] >> track::output(->backend:\"alsa\", ->device:\"no_such_device\")\n").unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_fabric")).args(["run", "--headless"]).arg(dir.join("play.f")).output().unwrap();
    assert!(!run.status.success());
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
    assert!(stderr.contains("ALSA could not open `no_such_device`") || stderr.contains("libasound"), "{stderr}");
}

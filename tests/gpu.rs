#![cfg(feature = "gpu")]

use std::fs;
use std::path::PathBuf;
use std::process::Command;

const SUITE: &str = r#"* put io from fabric

$stdout $[io::Stdout] >> io::stdout()

def mapped($out $[io::Sink], $dev $[cast::Device], $input $[cast::Buffer], $result $[cast::Buffer], $op $[string], $label $[string]) :: {
    cast::map(->device:$dev, ->op:$op, ->input:$input, ->output:$result)
    emit $out {
        io::push(str::format("{} {} {}\n", $label, $op, cast::reduce(->device:$dev, ->op:"sum", ->input:$result)))
    }
}

def suite($out $[io::Sink], $dev $[cast::Device], $data $[raw::Block], $n $[number], $label $[string]) :: {
    $x $[cast::Buffer] >> cast::buffer(->device:$dev, ->count:$n)
    $y $[cast::Buffer] >> cast::buffer(->device:$dev, ->count:$n)
    $z $[cast::Buffer] >> cast::buffer(->device:$dev, ->count:$n)
    cast::upload(->device:$dev, ->buffer:$x, ->block:$data, ->count:$n)
    cast::fill(->device:$dev, ->buffer:$y, ->value:2.5)
    cast::saxpy(->device:$dev, ->scalar:-0.5, ->x:$x, ->y:$y)
    emit $out {
        io::push(str::format("{} saxpy {}\n", $label, cast::reduce(->device:$dev, ->op:"sum", ->input:$y)))
    }
    cast::zip(->device:$dev, ->op:"mul", ->a:$x, ->b:$y, ->output:$z)
    emit $out {
        io::push(str::format("{} zip {}\n", $label, cast::reduce(->device:$dev, ->op:"sum", ->input:$z)))
        io::push(str::format("{} min {}\n", $label, cast::reduce(->device:$dev, ->op:"min", ->input:$z)))
        io::push(str::format("{} max {}\n", $label, cast::reduce(->device:$dev, ->op:"max", ->input:$z)))
    }
    mapped($out, $dev, $x, $z, "abs", $label)
    mapped($out, $dev, $x, $z, "neg", $label)
    mapped($out, $dev, $x, $z, "sqrt", $label)
    mapped($out, $dev, $x, $z, "square", $label)
    mapped($out, $dev, $x, $z, "relu", $label)
    mapped($out, $dev, $x, $z, "floor", $label)
    mapped($out, $dev, $x, $z, "exp", $label)
    mapped($out, $dev, $x, $z, "ln", $label)
    mapped($out, $dev, $x, $z, "sin", $label)
    mapped($out, $dev, $x, $z, "cos", $label)
    $a $[cast::Buffer] >> cast::buffer(->device:$dev, ->count:6)
    $b $[cast::Buffer] >> cast::buffer(->device:$dev, ->count:6)
    $c $[cast::Buffer] >> cast::buffer(->device:$dev, ->count:4)
    cast::upload(->device:$dev, ->buffer:$a, ->block:$data, ->offset:16, ->count:6)
    cast::upload(->device:$dev, ->buffer:$b, ->block:$data, ->offset:40, ->count:6)
    cast::matmul(->device:$dev, ->a:$a, ->b:$b, ->output:$c, ->m:2, ->k:3, ->n:2)
    emit $out {
        io::push(str::format("{} matmul {}\n", $label, cast::reduce(->device:$dev, ->op:"sum", ->input:$c)))
    }
    $img $[cast::Buffer] >> cast::buffer(->device:$dev, ->count:$n)
    $blurred $[cast::Buffer] >> cast::buffer(->device:$dev, ->count:$n)
    cast::upload(->device:$dev, ->buffer:$img, ->block:$data, ->count:$n)
    cast::blur(->device:$dev, ->input:$img, ->output:$blurred, ->width:40, ->height:25, ->radius:2)
    emit $out {
        io::push(str::format("{} blur {}\n", $label, cast::reduce(->device:$dev, ->op:"sum", ->input:$blurred)))
        io::push(str::format("{} blurmax {}\n", $label, cast::reduce(->device:$dev, ->op:"max", ->input:$blurred)))
    }
}

$n = 1000
$data $[raw::Block] >> raw::alloc(->bytes:$n * 4)
for $k in 0 to $n :: {
    raw::store(->block:$data, ->offset:$k * 4, ->type:"f32", ->value:($k % 37) * 0.25 + 0.5)
}
$cpu $[cast::Device] >> cast::device(->backend:"cpu")
suite($stdout, $cpu, $data, $n, "cpu")
$gpu $[cast::Device] >> cast::device(->backend:"gpu")
emit $stdout {
    io::push("backend " + cast::backend(->device:$gpu) + "\n")
}
suite($stdout, $gpu, $data, $n, "gpu")
"#;

#[test]
fn gpu_results_match_the_cpu_backend() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("gpu-tests");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("suite.f"), SUITE).unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_fabric")).args(["run", "--headless"]).arg(dir.join("suite.f")).output().unwrap();
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
    if stderr.contains("no GPU adapter") {
        eprintln!("skipped: this machine has no GPU adapter\n{stderr}");
        return;
    }
    assert!(run.status.success(), "{stderr}");
    let text = String::from_utf8_lossy(&run.stdout).into_owned();
    let value = |label: &str, op: &str| -> f64 {
        text.lines()
            .find_map(|line| {
                let parts: Vec<&str> = line.split_whitespace().collect();
                (parts.len() == 3 && parts[0] == label && parts[1] == op).then(|| parts[2].parse::<f64>().unwrap())
            })
            .unwrap_or_else(|| panic!("{label} {op} missing in\n{text}"))
    };
    assert!(text.contains("backend gpu:"), "{text}");
    for op in ["saxpy", "zip", "min", "max", "abs", "neg", "sqrt", "square", "relu", "floor", "exp", "ln", "sin", "cos", "matmul", "blur", "blurmax"] {
        let (cpu, gpu) = (value("cpu", op), value("gpu", op));
        let tolerance = 1e-3 * cpu.abs().max(1.0);
        assert!((cpu - gpu).abs() <= tolerance, "{op}: cpu {cpu} gpu {gpu}\n{text}");
    }
}

#[test]
fn buffers_cannot_cross_between_a_cpu_and_a_gpu_device() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("gpu-tests-cross");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("cross.f"),
        "$cpu $[cast::Device] >> cast::device(->backend:\"cpu\")\n$gpu $[cast::Device] >> cast::device(->backend:\"gpu\")\n$x $[cast::Buffer] >> cast::buffer(->device:$gpu, ->count:8)\ncast::fill(->device:$cpu, ->buffer:$x, ->value:1)\n",
    )
    .unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_fabric")).args(["run", "--headless"]).arg(dir.join("cross.f")).output().unwrap();
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
    if stderr.contains("no GPU adapter") {
        return;
    }
    assert!(!run.status.success());
    assert!(stderr.contains("lives on a GPU device"), "{stderr}");
}

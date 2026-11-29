use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn exists(cmd: &str) -> bool {
    Command::new(cmd)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn pick(names: &[&str]) -> Option<String> {
    for n in names {
        if exists(n) {
            return Some((*n).to_string());
        }
    }
    None
}

fn run(cmd: &mut Command) {
    let status = cmd
        .status()
        .unwrap_or_else(|e| panic!("无法启动 {:?}: {}", cmd, e));
    if !status.success() {
        panic!("命令执行失败: {:?}", cmd);
    }
}

/// 返回 (编译器, 是否 clang)。UEFI 目标固定 x86_64，构建机可能是 aarch64。
fn select_c(names: &[&str], env_key: &str, fallback: &str, clang_fallback: &str) -> (String, bool) {
    if let Ok(v) = env::var(env_key) {
        let is_clang = v.contains("clang");
        return (v, is_clang);
    }
    if let Some(v) = pick(names) {
        return (v, false);
    }
    if let Some(v) = pick(&[clang_fallback]) {
        return (v, true);
    }
    (fallback.to_string(), false)
}

fn collect_tree(dir: &PathBuf, out: &mut Vec<PathBuf>) {
    let rd = match fs::read_dir(dir) {
        Ok(v) => v,
        Err(_) => return,
    };
    for ent in rd {
        let path = match ent {
            Ok(e) => e.path(),
            Err(_) => continue,
        };
        if path.is_dir() {
            collect_tree(&path, out);
        } else if path.extension().and_then(|s| s.to_str()) == Some("c") {
            out.push(path);
        }
    }
}

fn collect_sources(dir: &PathBuf) -> Vec<(PathBuf, bool)> {
    let mut out = Vec::new();
    let rd = fs::read_dir(dir).unwrap_or_else(|e| panic!("无法读取 {:?}: {}", dir, e));
    for ent in rd {
        let path = ent.expect("读取目录项失败").path();
        if !path.is_file() {
            continue;
        }
        match path.extension().and_then(|s| s.to_str()) {
            Some("c") => out.push((path, false)),
            Some("cpp") | Some("cc") => out.push((path, true)),
            _ => {}
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let kdir = manifest.join("kernel");
    let core = kdir.join("core");

    let (cc, cc_clang) = select_c(
        &[
            "x86_64-linux-gnu-gcc",
            "x86_64-openEuler-linux-gnu-gcc",
            "x86_64-unknown-linux-gnu-gcc",
        ],
        "HYW_CC",
        "gcc",
        "clang",
    );
    let (cxx, cxx_clang) = select_c(
        &[
            "x86_64-linux-gnu-g++",
            "x86_64-openEuler-linux-gnu-g++",
            "x86_64-unknown-linux-gnu-g++",
        ],
        "HYW_CXX",
        "g++",
        "clang++",
    );

    println!("cargo:rerun-if-changed=kernel/include/hyw_kernel.h");
    println!("cargo:rerun-if-changed=kernel/core");
    println!("cargo:rerun-if-changed=kernel/third_party/bearssl");
    println!("cargo:rerun-if-env-changed=HYW_CC");
    println!("cargo:rerun-if-env-changed=HYW_CXX");

    let files = collect_sources(&core);
    if files.is_empty() {
        panic!("kernel/core 下没有 C/C++ 源文件");
    }

    let mut objs: Vec<PathBuf> = Vec::new();
    for (src, is_cpp) in files.iter() {
        let stem = src
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("kernel")
            .replace('.', "_");
        let obj = out.join(format!("{}.o", stem));
        let mut cmd = Command::new(if *is_cpp { &cxx } else { &cc });
        let is_clang = if *is_cpp { cxx_clang } else { cc_clang };
        if is_clang {
            cmd.arg("--target=x86_64-pc-windows-msvc");
        }
        if *is_cpp {
            cmd.arg("-std=gnu++17")
                .arg("-nostdinc++")
                .arg("-fno-exceptions")
                .arg("-fno-rtti")
                .arg("-fno-threadsafe-statics")
                .arg("-fno-use-cxa-atexit");
        } else {
            cmd.arg("-std=gnu11");
        }
        cmd.arg("-c")
            .arg("-O2")
            .arg("-ffreestanding")
            .arg("-fno-stack-protector")
            .arg("-fno-builtin")
            .arg("-fno-asynchronous-unwind-tables")
            .arg("-fno-unwind-tables")
            .arg("-fno-pic")
            .arg("-mno-red-zone")
            .arg("-mno-stack-arg-probe")
            .arg("-fno-omit-frame-pointer")
            .arg("-Wall")
            .arg("-Wextra")
            .arg("-I")
            .arg(kdir.join("include"))
            .arg("-I")
            .arg(kdir.join("third_party").join("bearssl").join("inc"))
            .arg("-I")
            .arg(kdir.join("third_party").join("bearssl"))
            .arg("-o")
            .arg(&obj)
            .arg(src);
        run(&mut cmd);
        objs.push(obj);
    }

    /* BearSSL（TLS 1.2）单独编译，避免与内核 C 文件同名符号。 */
    let bs_root = kdir.join("third_party").join("bearssl");
    let mut bs_src: Vec<PathBuf> = Vec::new();
    collect_tree(&bs_root.join("src"), &mut bs_src);
    bs_src.sort();
    for src in bs_src.iter() {
        let name = src.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if name == "sysrng.c"
            || name.starts_with("aes_x86ni")
            || name.starts_with("aes_pwr8")
            || name == "ghash_pclmul.c"
            || name == "ghash_pwr8.c"
            || name == "chacha20_sse2.c"
            || name == "poly1305_ctmulq.c"

        {
            continue;
        }
        let rel = src
            .strip_prefix(&bs_root.join("src"))
            .unwrap_or(src)
            .to_string_lossy()
            .replace('/', "_")
            .replace('.', "_");
        let obj = out.join(format!("bs_{}.o", rel));
        let mut cmd = Command::new(&cc);
        if cc_clang {
            cmd.arg("--target=x86_64-pc-windows-msvc");
        }
        cmd.arg("-std=gnu11")
            .arg("-c")
            .arg("-O2")
            .arg("-w")
            .arg("-ffreestanding")
            .arg("-fno-stack-protector")
            .arg("-fno-builtin")
            .arg("-fno-asynchronous-unwind-tables")
            .arg("-fno-unwind-tables")
            .arg("-fno-pic")
            .arg("-mno-red-zone")
            .arg("-mno-stack-arg-probe")
            .arg("-fno-omit-frame-pointer")
            .arg("-I")
            .arg(kdir.join("include"))
            .arg("-I")
            .arg(bs_root.join("inc"))
            .arg("-I")
            .arg(bs_root.join("src"))
            .arg("-o")
            .arg(&obj)
            .arg(src);
        run(&mut cmd);
        objs.push(obj);
    }

    for o in objs.iter() {
        println!("cargo:rustc-link-arg={}", o.display());
    }
}
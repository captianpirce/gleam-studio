// 给 exe 嵌入 Windows 资源图标（资源管理器 / 任务栏 / 属性页显示的那个）
// 依赖 MinGW 的 windres；找不到时安静跳过，不影响构建。
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=../../assets/app.ico");

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let ico_src = PathBuf::from("../../assets/app.ico");
    let ico_dst = out.join("app.ico");
    if !ico_src.exists() {
        println!("cargo:warning=assets/app.ico 不存在，跳过图标");
        return;
    }
    if std::fs::copy(&ico_src, &ico_dst).is_err() {
        println!("cargo:warning=复制图标失败，跳过");
        return;
    }

    let rc = out.join("app.rc");
    let _ = std::fs::write(&rc, "1 ICON \"app.ico\"\n");
    let obj = out.join("app_icon.o");

    let windres = std::env::var("WINDRES").unwrap_or_else(|_| "windres".to_string());
    let is_x86_64 = std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64");
    let mut ok = false;
    if is_x86_64 {
        ok = Command::new(&windres)
            .current_dir(&out)
            .args(["-F", "pe-x86-64", "-i"])
            .arg(&rc)
            .arg("-o")
            .arg(&obj)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
    }
    if !ok {
        ok = Command::new(&windres)
            .current_dir(&out)
            .arg("-i")
            .arg(&rc)
            .arg("-o")
            .arg(&obj)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
    }

    if ok && obj.exists() {
        println!("cargo:rustc-link-arg={}", obj.display());
    } else {
        println!("cargo:warning=windres 不可用，exe 将使用默认图标");
    }
}

//! 临时诊断：验证 ICC 提取链路。
fn main() {
    let p = r"D:\DHS-Work\test\FrameStudio\review\audit\output\_cms\srgb.jpg";
    let d = match std::fs::read(p) {
        Ok(d) => d,
        Err(e) => {
            println!("read err {e}");
            return;
        }
    };
    println!("bytes {}", d.len());
    println!(
        "has APP2 sig {}",
        d.windows(12).any(|w| w == b"ICC_PROFILE\0")
    );
    match gleam_core::icc::extract_icc(&d) {
        Some(x) => println!("extract ok, raw = {:?}", x.to_raw().map(|v| v.len())),
        None => println!("extract -> None"),
    }
    println!(
        "read_icc_raw -> {:?}",
        gleam_core::icc::read_icc_raw(std::path::Path::new(p)).map(|v| v.len())
    );
    let srgb = gleam_core::icc::builtin_icc_bytes(
        gleam_core::icc::OutputColorSpace::Srgb,
    );
    println!("builtin srgb icc -> {:?}", srgb.map(|v| v.len()));
    let p3 = gleam_core::icc::builtin_icc_bytes(
        gleam_core::icc::OutputColorSpace::DisplayP3,
    );
    println!("builtin p3 icc -> {:?}", p3.map(|v| v.len()));
}

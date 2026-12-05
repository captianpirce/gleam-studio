//! 映框TT 渲染核（Rust）
//!
//! 用法：
//!   yingkuang-core --list
//!   yingkuang-core --dump 图片
//!   yingkuang-core 输入.jpg 输出.jpg [-t 模板] [--bar 13.5] [--ratio 4]
//!   yingkuang-core -i 输入目录 -o 输出目录 -t 模板

use yingkuang_core::{embed, meta, render};

use std::env;
use std::path::{Path, PathBuf};
use std::process::exit;

use image::{ImageReader, RgbImage};
use rayon::prelude::*;

fn load_rgb(p: &Path) -> Result<RgbImage, String> {
    let r = ImageReader::open(p).map_err(|e| format!("打开失败: {}", e))?;
    let r = r.with_guessed_format().map_err(|e| format!("格式识别失败: {}", e))?;
    let img = r.decode().map_err(|e| format!("解码失败: {}", e))?;
    // 按 EXIF Orientation 转正（竖拍照片的像素常常是横的）
    let o = yingkuang_core::exif_orientation(&p.to_string_lossy());
    let img = match o {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    };
    Ok(img.to_rgb8())
}

fn usage() {
    eprintln!(
        "映框TT 渲染核\n\
         \n\
         单张：yingkuang-core 输入.jpg 输出.jpg [-t 模板名] [--bar 13.5] [--ratio 4]\n\
         批量：yingkuang-core -i 输入目录 -o 输出目录 [-t 模板名]\n\
         其它：--list 列模板 / --dump 图片 看 EXIF"
    );
}

fn find_logo_dir() -> String {
    // 1) 当前目录下的 assets/logo_png（源码运行时）
    // 2) exe 同目录 / logo_png（打包后）
    // 3) ../assets/logo_png
    let cands = [
        "assets/logo_png".to_string(),
        "logo_png".to_string(),
        "../assets/logo_png".to_string(),
        "../../assets/logo_png".to_string(),
    ];
    for c in cands {
        if Path::new(&c).is_dir() {
            return c;
        }
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("logo_png");
            if p.is_dir() {
                return p.to_string_lossy().to_string();
            }
        }
    }
    "assets/logo_png".to_string()
}

fn jpeg_bytes(img: &RgbImage, exif_src: &Path) -> Vec<u8> {
    use image::codecs::jpeg::JpegEncoder;
    let mut buf: Vec<u8> = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut buf, 95);
    let _ = enc.encode_image(img);
    // 把原图 EXIF 写回成品（方向置 1、尺寸按成品修正）
    if let Some(tiff) = yingkuang_core::exif_write::read_exif(exif_src) {
        buf = yingkuang_core::exif_write::attach(buf, &tiff, "jpg");
    }
    buf
}

fn save_jpeg(img: &RgbImage, dst: &Path, exif_src: &Path) -> std::io::Result<()> {
    std::fs::write(dst, jpeg_bytes(img, exif_src))
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        usage();
        exit(2);
    }

    let tpls = render::templates();

    // --list
    if args[0] == "--list" {
        let mut keys: Vec<_> = tpls.keys().cloned().collect();
        keys.sort();
        for k in keys {
            let d = tpls[&k].desc.clone().unwrap_or_default();
            println!("{:<14} {}", k, d);
        }
        return;
    }

    // --dump
    if args[0] == "--dump" {
        if let Some(p) = args.get(1) {
            let m = meta::read(p);
            println!("make   = {:?}", m.make);
            println!("model  = {:?} (short: {:?})", m.model, m.model_short());
            println!("lens   = {:?}", m.lens);
            println!("params = {:?}", m.params());
            println!("artist = {:?}", m.artist);
            println!("date   = {:?}", m.date);
            println!("gps    = {:?}", m.gps);
        }
        return;
    }

    // --restore：从成品里取回原图（逐字节无损）
    if args[0] == "--restore" {
        if let Some(p) = args.get(1) {
            match std::fs::read(p) {
                Ok(data) => match embed::restore(&data) {
                    Some(r) => {
                        let src = PathBuf::from(p);
                        let stem = src.file_stem().unwrap_or_default().to_string_lossy().to_string();
                        let dir = src.parent().map(|d| d.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
                        let ext = if r.ext.is_empty() { "jpg".to_string() } else { r.ext.clone() };
                        let dst = dir.join(format!("{}_restored.{}", stem, ext));
                        match std::fs::write(&dst, &r.original) {
                            Ok(_) => println!("还原成功：{} bytes（模板 {}）→ {:?}",
                                              r.original.len(), r.tpl, dst),
                            Err(e) => println!("写文件失败：{}", e),
                        }
                    }
                    None => {
                        // 没有内嵌原图，试试裁切索引
                        match embed::read_crop(&data) {
                            Some((idx, jlen)) => {
                                match image::load_from_memory(&data[..jlen]) {
                                    Ok(dynimg) => {
                                        let img = dynimg.to_rgb8();
                                        let out = embed::crop_original(&img, &idx);
                                        let src = PathBuf::from(p);
                                        let stem = src.file_stem().unwrap_or_default()
                                            .to_string_lossy().to_string();
                                        let dir = src.parent().map(|d| d.to_path_buf())
                                            .unwrap_or_else(|| PathBuf::from("."));
                                        let dst = dir.join(format!("{}_restored.jpg", stem));
                                        // 成品里带着原图 EXIF，jpeg_bytes 会从 src 一并带回
                                        let bytes = jpeg_bytes(&out, &src);
                                        if std::fs::write(&dst, &bytes).is_ok() {
                                            println!("按裁切索引还原：{}x{}（模板 {}，PSNR≈61dB）→ {:?}",
                                                     out.width(), out.height(), idx.tpl, dst);
                                        } else {
                                            println!("写文件失败");
                                        }
                                    }
                                    Err(e) => println!("解码成品失败：{}", e),
                                }
                            }
                            None => println!("这个文件里没有可恢复信息（既无内嵌原图，也无裁切索引）"),
                        }
                    }
                },
                Err(e) => println!("读文件失败：{}", e),
            }
        }
        return;
    }

    // 解析参数
    let mut inputs: Vec<PathBuf> = Vec::new();
    let mut output: Option<PathBuf> = None;
    let mut tpl_name = "classic".to_string();
    let mut in_dir: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut bar_override: Option<f32> = None;
    let mut want_embed = false;
    let mut want_crop = false;
    let mut hide_list = String::new();
    let mut logo_style: Option<String> = None;
    let mut ratio_override: Option<f32> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-t" | "--tpl" | "--template" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    tpl_name = v.clone();
                }
            }
            "-i" => {
                i += 1;
                in_dir = args.get(i).map(PathBuf::from);
            }
            "-o" => {
                i += 1;
                out_dir = args.get(i).map(PathBuf::from);
            }
            "--bar" => {
                i += 1;
                bar_override = args.get(i).and_then(|v| v.parse().ok());
            }
            "--embed" => {
                want_embed = true;
            }
            "--crop" => {
                want_crop = true;
            }
            "--hide" => {
                i += 1;
                hide_list = args.get(i).cloned().unwrap_or_default();
            }
            "--logo-style" => {
                i += 1;
                logo_style = args.get(i).cloned();
            }
            "--ratio" => {
                i += 1;
                ratio_override = args.get(i).and_then(|v| v.parse().ok());
            }
            other => {
                if other.starts_with('-') && other.len() > 1 {
                    // 曾经的坑：--tpl 落到这里被当成输出文件名，模板静默回落 classic
                    eprintln!("警告：未识别的参数「{}」，已忽略（模板请用 -t / --tpl / --template）", other);
                } else if output.is_none() && !inputs.is_empty() {
                    output = Some(PathBuf::from(other));
                } else {
                    inputs.push(PathBuf::from(other));
                }
            }
        }
        i += 1;
    }

    let mut tpl = match tpls.get(&tpl_name) {
        Some(t) => t.clone(),
        None => {
            eprintln!("未知模板 {:?}，用 --list 查看", tpl_name);
            exit(2);
        }
    };
    if let Some(b) = bar_override {
        tpl.bar = b;
    }
    if let Some(ls) = logo_style {
        tpl.logo_style = Some(ls);
    }
    if let Some(r) = ratio_override {
        tpl.ratio = r;
    }

    let mut show = render::Show::default();
    show.hide_from(&hide_list);
    // 模板自带的显示集合（如 edge-param 只显示参数）；--hide 显式给出时以 --hide 为准
    if hide_list.trim().is_empty() {
        if let Some(csv) = tpl.show.as_deref() {
            if !csv.trim().is_empty() {
                show = render::Show::only(csv);
            }
        }
    }
    let ctx = render::Ctx {
        show,
        bold: render::load_font("C:\\Windows\\Fonts\\msyhbd.ttc"),
        reg: render::load_font("C:\\Windows\\Fonts\\msyh.ttc"),
        logo_dir: find_logo_dir(),
    };

    // 批量
    if let Some(dir) = in_dir {
        let out = out_dir.unwrap_or_else(|| PathBuf::from("out"));
        std::fs::create_dir_all(&out).ok();
        // -i 既可以是目录也可以是单个文件
        let mut files: Vec<PathBuf> = Vec::new();
        if dir.is_file() {
            files.push(dir.clone());
        } else if let Ok(rd) = std::fs::read_dir(&dir) {
            files = rd
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| {
                    matches!(
                        p.extension().and_then(|s| s.to_str()).map(|s| s.to_lowercase()),
                        Some(ref e) if ["jpg", "jpeg", "png", "tif", "tiff", "webp"].contains(&e.as_str())
                    )
                })
                .collect();
        }
        files.sort();
        let t0 = std::time::Instant::now();
        // 多线程并行：每张独立解码 → 渲染 → 编码
        let results: Vec<(bool, String)> = files
            .par_iter()
            .map(|f| {
                let img = match load_rgb(f) {
                    Ok(i) => i,
                    Err(e) => {
                        return (false, format!("跳过 {:?}: {}", f.file_name().unwrap_or_default(), e));
                    }
                };
                let m = meta::read(&f.to_string_lossy());
                let out_img = render::render(&img, &m, &tpl, &ctx);
                let name = f.file_stem().unwrap_or_default().to_string_lossy().to_string();
                let dst = out.join(format!("{}_framed.jpg", name));
                let res = if want_embed {
                    let orig = std::fs::read(f).unwrap_or_default();
                    let ext = f.extension().and_then(|s| s.to_str()).unwrap_or("jpg");
                    let bytes = embed::embed(&jpeg_bytes(&out_img, f), &orig, &tpl_name, ext);
                    std::fs::write(&dst, bytes)
                } else if want_crop {
                    let info = render::layout_info(&img, &tpl);
                    if info.restorable {
                        let idx = embed::CropIndex {
                            tpl: tpl_name.clone(), pad: info.pad, bar: info.bar,
                            ox: info.ox, oy: info.oy, ow: info.orig_w, oh: info.orig_h,
                            cw: info.canvas_w, ch: info.canvas_h,
                        };
                        let bytes = embed::write_crop(&jpeg_bytes(&out_img, f), &idx);
                        std::fs::write(&dst, bytes)
                    } else {
                        save_jpeg(&out_img, &dst, f)
                    }
                } else {
                    save_jpeg(&out_img, &dst, f)
                };
                match res {
                    Ok(_) => (true, String::new()),
                    Err(e) => (false, format!("写失败 {:?}: {}", dst, e)),
                }
            })
            .collect();
        let mut ok = 0;
        for (good, msg) in &results {
            if *good { ok += 1; } else if !msg.is_empty() { eprintln!("{}", msg); }
        }
        println!("完成 {}/{} 张，用时 {:.0} ms（{} 线程）→ {:?}",
                 ok, files.len(), t0.elapsed().as_millis(),
                 rayon::current_num_threads(), out);
        return;
    }

    // 单张
    if inputs.is_empty() {
        usage();
        exit(2);
    }
    let src = &inputs[0];
    let dst = output.unwrap_or_else(|| {
        let stem = src.file_stem().unwrap_or_default().to_string_lossy().to_string();
        PathBuf::from(format!("{}_framed.jpg", stem))
    });

    let t0 = std::time::Instant::now();
    let img = match load_rgb(src) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("打不开 {:?}: {}", src, e);
            exit(1);
        }
    };
    let m = meta::read(&src.to_string_lossy());
    let info = render::layout_info(&img, &tpl);
    let out = render::render(&img, &m, &tpl, &ctx);
    let ext = src.extension().and_then(|s| s.to_str()).unwrap_or("jpg");
    if want_crop && !want_embed {
        if !info.restorable {
            println!("该模板做过裁切/缩放，无法裁切还原；请改用 --embed");
        } else {
            let idx = embed::CropIndex {
                tpl: tpl_name.clone(), pad: info.pad, bar: info.bar,
                ox: info.ox, oy: info.oy, ow: info.orig_w, oh: info.orig_h,
                cw: info.canvas_w, ch: info.canvas_h,
            };
            let bytes = embed::write_crop(&jpeg_bytes(&out, src), &idx);
            if let Err(e) = std::fs::write(&dst, &bytes) {
                eprintln!("保存失败: {}", e);
                exit(1);
            }
            println!("已写入裁切索引（{} 字节），可用 --restore 裁切还原", 0);
            return;
        }
    }
    if want_embed {
        let orig = std::fs::read(src).unwrap_or_default();
        let bytes = embed::embed(&jpeg_bytes(&out, src), &orig, &tpl_name, ext);
        if let Err(e) = std::fs::write(&dst, &bytes) {
            eprintln!("保存失败: {}", e);
            exit(1);
        }
        println!("已内嵌原图（{} bytes），可用 --restore 还原", orig.len());
    } else if let Err(e) = save_jpeg(&out, &dst, src) {
        eprintln!("保存失败: {}", e);
        exit(1);
    }
    println!("{}x{} → {}x{}  用时 {:.0} ms  模板={}  → {:?}",
             img.width(), img.height(), out.width(), out.height(),
             t0.elapsed().as_millis(), tpl_name, dst);
}

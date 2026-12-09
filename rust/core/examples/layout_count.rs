fn main() {
    let ls = gleam_core::collage::builtin_layouts();
    println!("layouts={}", ls.len());
    for l in ls.iter().take(20) {
        println!("  {} | {} | {} | slots={}", l.id, l.name, l.group, l.slots.len());
    }
    let t = gleam_core::collage::text_style_presets();
    println!("text_presets={}", t.len());
    println!("stickers={}", gleam_core::collage::STICKERS.len());
}

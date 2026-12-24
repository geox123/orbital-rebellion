use egui::{FontData, FontDefinitions, FontFamily};

/// Keep the HUD legible in offline builds, independent of system font discovery.
pub fn game_fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    let faces: [(&str, FontFamily, &[u8]); 3] = [
        (
            "Condensed",
            FontFamily::Proportional,
            include_bytes!("../../../assets/fonts/DejaVuSansCondensed.ttf"),
        ),
        (
            "Mono",
            FontFamily::Monospace,
            include_bytes!("../../../assets/fonts/DejaVuSansMono.ttf"),
        ),
        (
            "Display",
            FontFamily::Name("Display".into()),
            include_bytes!("../../../assets/fonts/DejaVuSansCondensed-Bold.ttf"),
        ),
    ];
    for (name, family, bytes) in faces {
        fonts
            .font_data
            .insert(name.to_owned(), FontData::from_static(bytes).into());
        let names = fonts.families.entry(family).or_default();
        names.push(name.to_owned());
        if name != "Condensed" {
            names.push("Condensed".into());
        }
    }
    fonts
}

#[test]
fn bundled_faces_cover_menu_and_hud_text() {
    let fonts = game_fonts();
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts.clone());
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        for family in fonts.families.keys() {
            let id = egui::FontId::new(16.0, family.clone());
            ui.fonts_mut(|f| assert!(f.has_glyphs(&id, "ORBITAL REBELLION 0123456789 [Q] / Knox")));
        }
    });
    out.textures_delta.clear();
}

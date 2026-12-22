//! `cargo xtask icons` (plan 08) : toutes les déclinaisons des icônes et images
//! depuis les seules sources SVG de `assets/`. Rendu resvg, PNG optimisés (oxipng),
//! ICO, BMP 24 bits pour NSIS et WiX. Échoue si une source manque ou si une
//! sortie n'a pas la taille attendue.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

/// Tailles de l'icône Windows (`icon.ico`).
const ICO_SIZES: &[u32] = &[16, 20, 24, 32, 40, 48, 64, 256];
/// Tailles `hicolor` sous Linux.
const HICOLOR_SIZES: &[u32] = &[16, 22, 24, 32, 48, 64, 128, 256, 512];
/// Sous ce seuil, la source simplifiée `icon-small.svg` est utilisée.
const SMALL_MAX: u32 = 32;

type Result<T = ()> = std::result::Result<T, String>;

/// Une image produite et sa taille attendue, vérifiée après écriture.
#[derive(Debug)]
struct Output {
    path: PathBuf,
    size: (u32, u32),
}

pub struct Icons {
    assets: PathBuf,
    out: PathBuf,
    tauri: PathBuf,
    fonts: usvg::FontdbResolver,
    written: Vec<Output>,
}

impl Icons {
    /// `assets` : sources ; `out` : `assets/generated` ; `tauri` : `src-tauri/icons`.
    pub fn new(assets: &Path, out: &Path, tauri: &Path) -> Self {
        Self {
            assets: assets.to_path_buf(),
            out: out.to_path_buf(),
            tauri: tauri.to_path_buf(),
            fonts: usvg::FontdbResolver::system(),
            written: Vec::new(),
        }
    }

    /// Génère toutes les sorties. `taglines` : (langue, slogan) pour l'image de partage.
    pub fn generate(&mut self, taglines: &[(String, String)]) -> Result {
        for source in REQUIRED_SOURCES {
            if !self.assets.join(source).is_file() {
                return Err(format!("source manquante : assets/{source}"));
            }
        }
        fs::create_dir_all(&self.out).map_err(|e| e.to_string())?;

        // Windows et Tauri.
        let ico = self.ico(ICO_SIZES)?;
        self.save_bytes(&self.out.join("windows/icon.ico"), &ico)?;
        self.save_bytes(&self.tauri.join("icon.ico"), &ico)?;
        for (name, size) in [
            ("32x32.png", 32),
            ("128x128.png", 128),
            ("128x128@2x.png", 256),
            ("icon.png", 512),
        ] {
            let png = self.icon_png(size)?;
            self.save_png(&self.tauri.join(name), &png, (size, size))?;
        }

        // Linux.
        for &size in HICOLOR_SIZES {
            let png = self.icon_png(size)?;
            let path = self
                .out
                .join(format!("linux/hicolor/{size}x{size}/apps/u-fetch.png"));
            self.save_png(&path, &png, (size, size))?;
        }
        self.copy(
            "brand/icon.svg",
            &self.out.join("linux/hicolor/scalable/apps/u-fetch.svg"),
        )?;

        // Installeurs.
        for (source, name, size) in [
            ("installer/nsis-header.svg", "nsis/header.bmp", (150, 57)),
            ("installer/nsis-sidebar.svg", "nsis/sidebar.bmp", (164, 314)),
            ("installer/wix-banner.svg", "wix/banner.bmp", (493, 58)),
            ("installer/wix-dialog.svg", "wix/dialog.bmp", (493, 312)),
        ] {
            let pixmap = self.render(source, size)?;
            self.save_bmp(&self.out.join(name), &pixmap, size)?;
        }

        // Site et version web.
        let favicon = self.ico(&[16, 32, 48])?;
        self.save_bytes(&self.out.join("site/favicon.ico"), &favicon)?;
        self.copy("brand/icon.svg", &self.out.join("site/favicon.svg"))?;
        let touch = self.icon_png(180)?;
        self.save_png(
            &self.out.join("site/apple-touch-icon.png"),
            &touch,
            (180, 180),
        )?;
        for (lang, tagline) in taglines {
            let svg = og_image(tagline);
            let pixmap = self.render_str(&svg, (1200, 630))?;
            self.save_png(
                &self.out.join(format!("site/og-image.{lang}.png")),
                &pixmap,
                (1200, 630),
            )?;
        }
        for size in [192, 512] {
            let png = self.icon_png(size)?;
            self.save_png(
                &self.out.join(format!("pwa/icon-{size}.png")),
                &png,
                (size, size),
            )?;
        }
        let maskable = self.render_str(MASKABLE, (512, 512))?;
        self.save_png(
            &self.out.join("pwa/icon-maskable-512.png"),
            &maskable,
            (512, 512),
        )?;
        self.save_bytes(
            &self.out.join("pwa/manifest.webmanifest"),
            MANIFEST.as_bytes(),
        )?;

        self.verify()
    }

    fn read(&self, source: &str) -> Result<String> {
        fs::read_to_string(self.assets.join(source)).map_err(|e| format!("assets/{source} : {e}"))
    }

    fn options(&self, dir: &Path) -> usvg::Options {
        usvg::Options {
            resources_dir: Some(dir.to_path_buf()),
            font_family: "Inter".to_owned(),
            ..usvg::Options::default()
        }
    }

    fn render_str(&self, svg: &str, size: (u32, u32)) -> Result<Pixmap> {
        self.render_tree(svg, &self.assets.join("brand"), size)
    }

    /// Rend `source` à `size` ; `dir` des ressources = dossier de la source.
    fn render(&self, source: &str, size: (u32, u32)) -> Result<Pixmap> {
        let path = self.assets.join(source);
        let dir = path.parent().unwrap_or(&self.assets).to_path_buf();
        self.render_tree(&self.read(source)?, &dir, size)
    }

    fn render_tree(&self, svg: &str, dir: &Path, (w, h): (u32, u32)) -> Result<Pixmap> {
        let options = self.options(dir);
        let resolvers = usvg::Resolvers {
            font: &self.fonts,
            ..usvg::Resolvers::default()
        };
        let tree = usvg::Tree::from_str(svg, &options, &resolvers).map_err(|e| e.to_string())?;
        let mut pixmap = Pixmap::new(w, h).ok_or("taille invalide")?;
        let size = tree.size();
        let transform = Transform::from_scale(w as f32 / size.width(), h as f32 / size.height());
        resvg::render(&tree, transform, &mut pixmap.as_mut());
        Ok(pixmap)
    }

    /// Icône de l'app : source simplifiée jusqu'à 32 px.
    fn icon_png(&self, size: u32) -> Result<Pixmap> {
        let source = if size <= SMALL_MAX {
            "brand/icon-small.svg"
        } else {
            "brand/icon.svg"
        };
        self.render(source, (size, size))
    }

    fn ico(&self, sizes: &[u32]) -> Result<Vec<u8>> {
        let mut dir = ico::IconDir::new(ico::ResourceType::Icon);
        for &size in sizes {
            let pixmap = self.icon_png(size)?;
            let image = ico::IconImage::from_rgba_data(size, size, unpremultiply(&pixmap));
            dir.add_entry(ico::IconDirEntry::encode(&image).map_err(|e| e.to_string())?);
        }
        let mut bytes = Vec::new();
        dir.write(&mut bytes).map_err(|e| e.to_string())?;
        Ok(bytes)
    }

    fn save_bytes(&mut self, path: &Path, bytes: &[u8]) -> Result {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        fs::write(path, bytes).map_err(|e| format!("{} : {e}", path.display()))
    }

    fn save_png(&mut self, path: &Path, pixmap: &Pixmap, size: (u32, u32)) -> Result {
        let png = pixmap.encode_png().map_err(|e| e.to_string())?;
        let mut options = oxipng::Options::from_preset(2);
        if path.starts_with(&self.tauri) {
            // Sous Linux, `generate_context!` refuse un PNG qui n'est pas en RGBA.
            options.bit_depth_reduction = false;
            options.color_type_reduction = false;
            options.palette_reduction = false;
            options.grayscale_reduction = false;
        }
        let png = oxipng::optimize_from_memory(&png, &options).map_err(|e| e.to_string())?;
        self.save_bytes(path, &png)?;
        self.written.push(Output {
            path: path.to_path_buf(),
            size,
        });
        Ok(())
    }

    /// BMP 24 bits sur fond blanc (NSIS et WiX ne lisent pas l'alpha).
    fn save_bmp(&mut self, path: &Path, pixmap: &Pixmap, size: (u32, u32)) -> Result {
        let rgb: Vec<u8> = pixmap
            .pixels()
            .iter()
            .flat_map(|p| {
                let c = p.demultiply();
                let a = c.alpha() as u32;
                [c.red(), c.green(), c.blue()]
                    .map(|v| ((v as u32 * a + 255 * (255 - a)) / 255) as u8)
            })
            .collect();
        let image = image::RgbImage::from_raw(size.0, size.1, rgb).ok_or("BMP invalide")?;
        let mut bytes = Cursor::new(Vec::new());
        image
            .write_to(&mut bytes, image::ImageFormat::Bmp)
            .map_err(|e| e.to_string())?;
        self.save_bytes(path, bytes.get_ref())?;
        self.written.push(Output {
            path: path.to_path_buf(),
            size,
        });
        Ok(())
    }

    fn copy(&mut self, source: &str, to: &Path) -> Result {
        let text = self.read(source)?;
        self.save_bytes(to, text.as_bytes())
    }

    /// Relit chaque image produite et compare sa taille à l'attendue ; les PNG de
    /// Tauri doivent en plus être en RGBA.
    fn verify(&self) -> Result {
        for output in &self.written {
            let actual = image::image_dimensions(&output.path)
                .map_err(|e| format!("{} : {e}", output.path.display()))?;
            if actual != output.size {
                return Err(format!(
                    "{} : {}×{} au lieu de {}×{}",
                    output.path.display(),
                    actual.0,
                    actual.1,
                    output.size.0,
                    output.size.1
                ));
            }
            if output.path.starts_with(&self.tauri) {
                let png = fs::read(&output.path).map_err(|e| e.to_string())?;
                // En-tête IHDR : 8 bits par canal, type de couleur 6 (RGBA).
                if png.get(24..26) != Some(&[8, 6]) {
                    return Err(format!("{} : PNG non RGBA", output.path.display()));
                }
            }
        }
        for ico in [
            self.out.join("windows/icon.ico"),
            self.out.join("site/favicon.ico"),
        ] {
            let bytes = fs::read(&ico).map_err(|e| e.to_string())?;
            let dir = ico::IconDir::read(Cursor::new(bytes)).map_err(|e| e.to_string())?;
            if dir.entries().iter().any(|e| e.width() != e.height()) {
                return Err(format!("{} : entrée non carrée", ico.display()));
            }
        }
        Ok(())
    }

    /// Nombre d'images vérifiées (pour le résumé).
    pub fn count(&self) -> usize {
        self.written.len()
    }
}

const REQUIRED_SOURCES: &[&str] = &[
    "brand/icon.svg",
    "brand/icon-small.svg",
    "brand/icon-mono.svg",
    "brand/icon-mono-white.svg",
    "brand/logo.svg",
    "installer/nsis-header.svg",
    "installer/nsis-sidebar.svg",
    "installer/wix-banner.svg",
    "installer/wix-dialog.svg",
];

const MANIFEST: &str = r##"{
  "name": "u-fetch",
  "short_name": "u-fetch",
  "start_url": ".",
  "display": "standalone",
  "background_color": "#1b1d22",
  "theme_color": "#2f5fd0",
  "icons": [
    { "src": "icon-192.png", "sizes": "192x192", "type": "image/png" },
    { "src": "icon-512.png", "sizes": "512x512", "type": "image/png" },
    { "src": "icon-maskable-512.png", "sizes": "512x512", "type": "image/png", "purpose": "maskable" }
  ]
}
"##;

/// Image de partage 1200 × 630 : icône, nom, slogan traduit.
fn og_image(tagline: &str) -> String {
    let tagline = tagline
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 630">
  <rect width="1200" height="630" fill="#1b1d22"/>
  <image href="icon.svg" x="100" y="175" width="280" height="280"/>
  <text x="440" y="300" font-family="Inter, Segoe UI, DejaVu Sans, sans-serif" font-size="120" font-weight="700" fill="#e4e6eb">u-fetch</text>
  <text x="444" y="380" font-family="Inter, Segoe UI, DejaVu Sans, sans-serif" font-size="40" fill="#a0a6b2">{tagline}</text>
</svg>"##
    )
}

/// Variante « maskable » : fond plein et icône dans la zone sûre (80 %).
const MASKABLE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">
  <rect width="512" height="512" fill="#2f5fd0"/>
  <image href="icon.svg" x="76" y="76" width="360" height="360"/>
</svg>"##;

/// tiny-skia stocke en alpha prémultiplié ; PNG/ICO/BMP attendent du RGBA droit.
fn unpremultiply(pixmap: &Pixmap) -> Vec<u8> {
    pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .to_path_buf()
    }

    #[test]
    fn generates_every_output_at_the_right_size() {
        let tmp = std::env::temp_dir().join(format!("uf-icons-{}", std::process::id()));
        let mut icons = Icons::new(
            &root().join("assets"),
            &tmp.join("generated"),
            &tmp.join("tauri"),
        );
        icons
            .generate(&[("en".into(), "Local API client".into())])
            .unwrap();
        assert!(icons.count() > 20);
        let ico = fs::read(tmp.join("generated/windows/icon.ico")).unwrap();
        let dir = ico::IconDir::read(Cursor::new(ico)).unwrap();
        let sizes: Vec<u32> = dir.entries().iter().map(|e| e.width()).collect();
        assert_eq!(sizes, ICO_SIZES);
        assert_eq!(
            image::image_dimensions(tmp.join("generated/nsis/sidebar.bmp")).unwrap(),
            (164, 314)
        );
        // L'icône n'est pas vide : pixel central opaque.
        let center = Pixmap::load_png(tmp.join("tauri/icon.png")).unwrap();
        assert_eq!(center.pixel(256, 40).unwrap().alpha(), 255);
        fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn fails_when_a_source_is_missing() {
        let tmp = std::env::temp_dir().join(format!("uf-icons-missing-{}", std::process::id()));
        fs::create_dir_all(tmp.join("assets/brand")).unwrap();
        let mut icons = Icons::new(&tmp.join("assets"), &tmp.join("out"), &tmp.join("tauri"));
        let err = icons.generate(&[]).unwrap_err();
        assert!(err.contains("assets/brand/icon.svg"), "{err}");
        fs::remove_dir_all(&tmp).unwrap();
    }
}

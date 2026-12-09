//! add_image: place a picture as a reference image rectangle (the app's Image tool),
//! oriented like one of the standard views so it can be traced when modelling.
use super::*;
use benchup_core::{ImageAsset, ImageSettings, ReferenceImage};
use std::{io::Cursor, sync::Arc};

pub(super) fn definitions() -> Vec<ToolDefinition> {
    vec![def(
        "add_image",
        "Place a picture (PNG, JPEG or WebP file on this computer) as a flat reference rectangle, as the app's Image tool (J) does, to trace over when modelling, e.g. a cross-section or side view of a joint. view says how the picture is oriented: it reads upright and not mirrored when you look at the model in that view (front: x right, z up, rectangle faces -y; back; left; right; top: x right, y up; bottom). origin_mm is the picture's lower-left corner in that view. Give width_mm or height_mm (the other follows the picture's proportions), or both to stretch it to that frame. The picture lies in its own group named after the file (created[0]); it does not paint or split the surfaces under it. Returns width_mm, height_mm and mm_per_pixel. To scale a scanned drawing, measure one known length on it in pixels and choose width_mm so that length comes out right.",
        json!({
            "path": text(),
            "view": {"type": "string", "enum": ["front", "back", "left", "right", "top", "bottom"]},
            "origin_mm": vec3(),
            "width_mm": number(),
            "height_mm": number(),
            "name": text(),
            "opacity": {"type": "number", "minimum": 0, "maximum": 1},
            "grayscale": {"type": "boolean"},
            "brightness": {"type": "number", "minimum": 0, "maximum": 2},
            "contrast": {"type": "number", "minimum": 0, "maximum": 2},
        }),
        &["path", "view", "origin_mm"],
    )]
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum ViewArg {
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
}
impl ViewArg {
    /// Directions of the picture's right and up edges; right x up is the outward normal facing the viewer.
    fn axes(&self) -> (DVec3, DVec3) {
        match self {
            Self::Front => (DVec3::X, DVec3::Z),
            Self::Back => (-DVec3::X, DVec3::Z),
            Self::Right => (DVec3::Y, DVec3::Z),
            Self::Left => (-DVec3::Y, DVec3::Z),
            Self::Top => (DVec3::X, DVec3::Y),
            Self::Bottom => (DVec3::X, -DVec3::Y),
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AddImageArgs {
    path: String,
    view: ViewArg,
    origin_mm: V3,
    width_mm: Option<f64>,
    height_mm: Option<f64>,
    name: Option<String>,
    opacity: Option<f64>,
    grayscale: Option<bool>,
    brightness: Option<f64>,
    contrast: Option<f64>,
}

/// Same limits as the app's import: 32 MB files, at most 4096 px a side, stored as PNG.
fn decode(bytes: &[u8]) -> Result<ImageAsset, Fail> {
    use image::ImageDecoder as _;
    if bytes.len() > 32 * 1024 * 1024 {
        return Err(fail("the image file is larger than 32 MB", "Choose a smaller image."));
    }
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| fail(format!("could not read the image: {e}"), "Use a PNG, JPEG or WebP file."))?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader
        .into_decoder()
        .map_err(|e| fail(format!("could not open the image: {e}"), "Use a PNG, JPEG or WebP file."))?;
    let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut source = image::DynamicImage::from_decoder(decoder)
        .map_err(|e| fail(format!("could not open the image: {e}"), "Use a PNG, JPEG or WebP file."))?;
    source.apply_orientation(orientation);
    if source.width() > 4096 || source.height() > 4096 {
        source = source.resize(4096, 4096, image::imageops::FilterType::Lanczos3);
    }
    let pixels = [source.width(), source.height()];
    let mut png = Cursor::new(Vec::new());
    source
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|e| fail(e.to_string(), "The picture could not be stored."))?;
    if png.get_ref().len() > 32 * 1024 * 1024 {
        return Err(fail("the decoded image is too large", "Choose a smaller image."));
    }
    Ok(ImageAsset { png: Arc::from(png.into_inner()), pixels })
}

#[cfg(not(target_arch = "wasm32"))]
fn read_file(path: &str) -> Result<Vec<u8>, Fail> {
    std::fs::read(path).map_err(|e| fail(format!("cannot read {path}: {e}"), "Give the path of a PNG, JPEG or WebP file on this computer."))
}
#[cfg(target_arch = "wasm32")]
fn read_file(_path: &str) -> Result<Vec<u8>, Fail> {
    Err(fail("files cannot be read here", "add_image needs the desktop app or the CLI."))
}

pub(super) fn add_image(model: &mut Model, a: AddImageArgs) -> Res {
    let origin = point(a.origin_mm)?;
    let asset = decode(&read_file(&a.path)?)?;
    let aspect = asset.pixels[0] as f64 / asset.pixels[1] as f64;
    let positive = |value: Option<f64>, what: &str| -> Result<Option<f64>, Fail> {
        value
            .map(|mm| {
                let mm = finite(mm, what)?;
                (mm > 0. && mm <= MAX_COORDINATE_MM)
                    .then(|| from_mm(mm))
                    .ok_or_else(|| fail(format!("{what} out of range"), "Use a size between 0 and 100000 mm."))
            })
            .transpose()
    };
    let (width, height) = (positive(a.width_mm, "width_mm")?, positive(a.height_mm, "height_mm")?);
    let (width, height, stretch) = match (width, height) {
        (Some(w), Some(h)) => (w, h, true),
        (Some(w), None) => (w, w / aspect, false),
        (None, Some(h)) => (h * aspect, h, false),
        (None, None) => return Err(fail("give width_mm or height_mm", "The picture needs a size in millimetres.")),
    };
    let (right, up) = a.view.axes();
    let points = [origin, origin + right * width, origin + right * width + up * height, origin + up * height];
    let name = match a.name {
        Some(name) => checked_name(&name)?,
        None => std::path::Path::new(&a.path).file_name().map(|n| n.to_string_lossy().into_owned()).filter(|n| !n.is_empty()).unwrap_or_else(|| "image".into()),
    };
    let mut settings = ImageSettings::default();
    if stretch {
        settings.fit = benchup_core::ImageFit::Stretch;
    }
    settings.opacity = a.opacity.unwrap_or(settings.opacity);
    settings.grayscale = a.grayscale.unwrap_or(settings.grayscale);
    settings.brightness = a.brightness.unwrap_or(settings.brightness);
    settings.contrast = a.contrast.unwrap_or(settings.contrast);
    if !settings.valid() {
        return Err(fail("an image setting is out of range", "opacity 0-1, brightness and contrast 0-2."));
    }
    let image = ReferenceImage {
        name,
        asset: benchup_core::reference_images::ImageAssetId::new_v4(),
        vertices: [0; 4],
        settings,
        placement_offset: DVec3::ZERO,
    };
    let id = model.add_reference_image(points, image, asset.clone()).map_err(fail_plain)?;
    let mut done = Done { created: vec![id], ..Default::default() };
    let (w_mm, h_mm) = (scene::mm(width), scene::mm(height));
    done.extra.insert("width_mm".into(), json!(w_mm));
    done.extra.insert("height_mm".into(), json!(h_mm));
    done.extra.insert("pixels".into(), json!(asset.pixels));
    done.extra.insert("mm_per_pixel".into(), json!([w_mm / asset.pixels[0] as f64, h_mm / asset.pixels[1] as f64]));
    Ok(done)
}
fn fail_plain(message: &'static str) -> Fail {
    fail(message.to_string(), "The picture frame must be a flat rectangle with a size above 0.")
}

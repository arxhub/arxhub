use super::*;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::io::Cursor;

const MAX_BYTES: u64 = 8 * 1024 * 1024;

fn decode(bytes: &[u8]) -> Result<image::RgbaImage> {
    let reader = || image::ImageReader::new(Cursor::new(bytes)).with_guessed_format();
    let (width, height) = reader()?.into_dimensions()?;
    if u64::from(width) * u64::from(height) > 12_000_000 {
        return Err(arx_i18n::tr!("Image too large to preview").into());
    }
    let picture = reader()?.decode()?;
    let pixels = if width > 1440 || height > 1440 {
        picture.thumbnail(1440, 1440).into_rgba8()
    } else {
        picture.into_rgba8()
    };
    Ok(pixels)
}

fn display(pixels: image::RgbaImage) -> Image {
    Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        pixels.as_raw(),
        pixels.width(),
        pixels.height(),
    ))
}

pub(super) enum Source {
    Local { space: String, hash: String },
    Shared(crate::attachments::CacheLocation),
}

impl Source {
    pub(super) fn resolve(state: &Session, space: &str, path: &str) -> Option<Self> {
        if let Some(hash) = compose_assets::hash(state, space, path) {
            Some(Self::Local {
                space: space.to_owned(),
                hash: hash.to_owned(),
            })
        } else {
            state
                .documents
                .shared
                .as_ref()?
                .attachment_location(space, path)
                .ok()
                .map(Self::Shared)
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn location(self, store: &Store) -> Result<std::path::PathBuf> {
        Ok(match self {
            Self::Local { space, hash } => store.dir.join("vaults/assets").join(space).join(hash),
            Self::Shared(location) => arx_space::lfs_policy::cached_path(
                &store.dir.join("device/lfs-cache"),
                location.space,
                location.pointer,
            )
            .map_err(|e| e.to_string())?
            .ok_or(arx_i18n::tr!("Download the original attachment first"))?,
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn read(store: &Store, source: Source) -> Result<image::RgbaImage> {
    use std::io::Read;
    let path = source.location(store)?;
    let file = std::fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(arx_i18n::tr!("File too large to preview").into());
    }
    decode(&bytes)
}

#[cfg(target_arch = "wasm32")]
pub(super) async fn blob(source: Source) -> Result<web_sys::Blob> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let (cache, locator) = match source {
        Source::Local { space, hash } => (
            crate::vault_import::cache(&space).await?,
            format!("/.arxhub-local-assets/{hash}"),
        ),
        Source::Shared(location) => (
            crate::attachments::shared_cache().await?,
            format!("/.arxhub-attachment/{}", location.key),
        ),
    };
    let response: web_sys::Response = JsFuture::from(cache.match_with_str(&locator))
        .await
        .map_err(|_| arx_i18n::tr!("Cache read failed"))?
        .dyn_into()
        .map_err(|_| arx_i18n::tr!("File unavailable"))?;
    let blob: web_sys::Blob = JsFuture::from(
        response
            .blob()
            .map_err(|_| arx_i18n::tr!("Attachment error"))?,
    )
    .await
    .map_err(|_| arx_i18n::tr!("Attachment error"))?
    .dyn_into()
    .map_err(|_| arx_i18n::tr!("Attachment error"))?;
    Ok(blob)
}

#[cfg(target_arch = "wasm32")]
async fn read(source: Source) -> Result<image::RgbaImage> {
    use wasm_bindgen_futures::JsFuture;
    let blob = blob(source).await?;
    if blob.size() > MAX_BYTES as f64 {
        return Err(arx_i18n::tr!("File too large to preview").into());
    }
    let buffer = JsFuture::from(blob.array_buffer())
        .await
        .map_err(|_| arx_i18n::tr!("Could not read attachment"))?;
    decode(&js_sys::Uint8Array::new(&buffer).to_vec())
}

pub(super) fn wire(ui: &MainWindow, session: Rc<RefCell<Session>>) {
    let cache = Rc::new(RefCell::new(
        BTreeMap::<(String, String), (i32, Image)>::new(),
    ));
    let images = cache.clone();
    let controls = ui.global::<EditorControls>();
    controls.on_preview(move |file, path, _| {
        images
            .borrow()
            .get(&(file.to_string(), path.to_string()))
            .map(|(_, image)| image.clone())
            .unwrap_or_default()
    });
    let window = ui.as_weak();
    controls.on_request_preview(move |file, path, revision| {
        if path.is_empty() || file.is_empty() {
            return;
        }
        let key = (file.to_string(), path.to_string());
        if cache
            .borrow()
            .get(&key)
            .is_some_and(|(previous, image)| *previous == revision || image.size().width > 0)
        {
            return;
        }
        cache
            .borrow_mut()
            .insert(key.clone(), (revision, Image::default()));
        let session = session.clone();
        let cache = cache.clone();
        let window = window.clone();
        slint::Timer::single_shot(std::time::Duration::ZERO, move || {
            let state = session.borrow();
            cache.borrow_mut().retain(|(file, _), _| {
                state
                    .panels
                    .groups()
                    .iter()
                    .any(|g| g.tabs().contains(file))
            });
            if !cache.borrow().contains_key(&key) {
                return;
            }
            let space = address(&key.0).0.to_owned();
            let Some(source) = Source::resolve(&state, &space, &key.1) else {
                return;
            };
            if matches!(&source, Source::Shared(location) if location.pointer.bytes() > MAX_BYTES) {
                return;
            }
            let finish = move |result: Result<image::RgbaImage>| {
                let Ok(image) = result else { return };
                {
                    let mut cache = cache.borrow_mut();
                    let Some(slot) = cache.get_mut(&key) else {
                        return;
                    };
                    slot.1 = display(image);
                }
                if let Some(ui) = window.upgrade() {
                    let controls = ui.global::<EditorControls>();
                    controls.set_preview_revision(controls.get_preview_revision().wrapping_add(1));
                }
            };
            #[cfg(not(target_arch = "wasm32"))]
            if let Ok(store) = state.app.services().get::<Store>() {
                let store = store.clone();
                if let Err(error) =
                    crate::picker::background("image-preview", move || read(&store, source), finish)
                {
                    eprintln!("Не удалось прочитать изображение: {error}");
                }
            }
            #[cfg(target_arch = "wasm32")]
            wasm_bindgen_futures::spawn_local(async move {
                finish(read(source).await);
            });
        });
    });
}

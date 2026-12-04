//! Select an import archive or a document attachment through the platform file picker.
use crate::Result;
use std::io::{Read, Seek};

#[cfg(not(target_arch = "wasm32"))]
pub trait ReadSeek: Read + Seek + Send {}
#[cfg(not(target_arch = "wasm32"))]
impl<T: Read + Seek + Send> ReadSeek for T {}

#[cfg(target_arch = "wasm32")]
pub trait ReadSeek: Read + Seek {}
#[cfg(target_arch = "wasm32")]
impl<T: Read + Seek> ReadSeek for T {}

pub struct Archive {
    pub name: String,
    pub reader: Box<dyn ReadSeek>,
}

#[cfg(target_arch = "wasm32")]
pub use web::{pick, pick_asset, read_file};

#[cfg(not(target_arch = "wasm32"))]
pub use native::{background, pick_file};
#[cfg(not(target_arch = "wasm32"))]
pub fn pick(done: impl FnOnce(Result<Option<Archive>>) + 'static) -> Result<()> {
    pick_file(true, done)
}

#[cfg(target_os = "android")]
pub use native::{block_clipboard, init_android, save_android, system_locales};

#[cfg(target_arch = "wasm32")]
mod web {
    use super::*;
    use js_sys::{Array, Promise, Uint8Array};
    use std::io::{self, SeekFrom};
    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::{JsFuture, spawn_local};

    const CHUNK_SIZE: u64 = 8 * 1024 * 1024;

    #[wasm_bindgen(inline_js = r#"
export async function readChunks(file) {
    const chunks = [];
    const size = 8 * 1024 * 1024;
    for (let offset = 0; offset < file.size; offset += size) {
        chunks.push(new Uint8Array(await file.slice(offset, offset + size).arrayBuffer()));
    }
    return [file.name, file.size, chunks];
}

export function selectFile(accept, archive) {
    return new Promise((resolve, reject) => {
        const input = document.createElement('input');
        input.type = 'file';
        input.accept = accept;
        input.hidden = true;
        input.addEventListener('cancel', () => { input.remove(); resolve(null); }, {once: true});
        input.addEventListener('change', async () => {
            const file = input.files[0];
            input.remove();
            if (!file) { resolve(null); return; }
            if (!archive) { resolve(file); return; }
            try {
                resolve(await readChunks(file));
            } catch (error) { reject(error); }
        }, {once: true});
        document.body.append(input);
        try { input.click(); } catch (error) { input.remove(); reject(error); }
    });
}
"#)]
    extern "C" {
        #[wasm_bindgen(js_name = readChunks)]
        fn read_chunks(file: &web_sys::File) -> Promise;
        #[wasm_bindgen(js_name = selectFile)]
        fn select_file(accept: &str, archive: bool) -> Promise;
    }

    pub fn pick_asset(image: bool) -> Promise {
        select_file(if image { "image/*" } else { "" }, false)
    }

    pub fn pick(done: impl FnOnce(Result<Option<Archive>>) + 'static) -> Result<()> {
        // Call synchronously while the click's user activation is available.
        let promise = select_file(".zip,application/zip,application/x-zip-compressed", true);
        spawn_local(async move {
            let result = async {
                let selected = JsFuture::from(promise)
                    .await
                    .map_err(|_| arx_i18n::tr!("Could not read the selected ZIP"))?;
                if selected.is_null() {
                    return Ok(None);
                }
                Ok(Some(from_chunks(selected)?))
            }
            .await;
            done(result);
        });
        Ok(())
    }

    pub async fn read_file(file: &web_sys::File) -> Result<Archive> {
        from_chunks(
            JsFuture::from(read_chunks(file))
                .await
                .map_err(|_| arx_i18n::tr!("File read failed"))?,
        )
    }

    fn from_chunks(selected: JsValue) -> Result<Archive> {
        let parts = Array::from(&selected);
        let name = parts
            .get(0)
            .as_string()
            .ok_or(arx_i18n::tr!("Archive name unavailable"))?;
        let length = parts
            .get(1)
            .as_f64()
            .ok_or(arx_i18n::tr!("Archive size unavailable"))? as u64;
        Ok(Archive {
            name,
            reader: Box::new(BrowserArchive {
                chunks: Array::from(&parts.get(2)),
                length,
                position: 0,
            }),
        })
    }

    // Keep browser-owned chunks in JS. Copy only the bytes the ZIP reader requests.
    struct BrowserArchive {
        chunks: Array,
        length: u64,
        position: u64,
    }

    impl Read for BrowserArchive {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.position >= self.length || buf.is_empty() {
                return Ok(0);
            }
            let index = (self.position / CHUNK_SIZE) as u32;
            let offset = (self.position % CHUNK_SIZE) as u32;
            let chunk: Uint8Array = self.chunks.get(index).unchecked_into();
            let length = buf
                .len()
                .min(chunk.length().saturating_sub(offset) as usize);
            if length == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "missing ZIP chunk",
                ));
            }
            chunk
                .subarray(offset, offset + length as u32)
                .copy_to(&mut buf[..length]);
            self.position += length as u64;
            Ok(length)
        }
    }

    impl Seek for BrowserArchive {
        fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
            let position = match from {
                SeekFrom::Start(value) => Some(value),
                SeekFrom::End(delta) => self.length.checked_add_signed(delta),
                SeekFrom::Current(delta) => self.position.checked_add_signed(delta),
            };
            self.position = position
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid ZIP seek"))?;
            Ok(self.position)
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;
    use std::time::Duration;
    #[cfg(not(target_os = "android"))]
    use std::{fs::File, path::PathBuf};

    #[cfg(not(target_os = "android"))]
    fn open(path: PathBuf) -> Result<Archive> {
        let name = path
            .file_name()
            .ok_or(arx_i18n::tr!("Archive name unavailable"))?
            .to_string_lossy()
            .into_owned();
        let reader = File::open(path)?;
        Ok(Archive {
            name,
            reader: Box::new(reader),
        })
    }

    fn poll<T: 'static>(
        mut read: impl FnMut() -> Option<T> + 'static,
        done: impl FnOnce(T) + 'static,
    ) {
        slint::Timer::single_shot(Duration::from_millis(100), move || {
            if let Some(result) = read() {
                done(result);
            } else {
                poll(read, done);
            }
        });
    }

    pub fn background<T: Send + 'static>(
        name: &str,
        work: impl FnOnce() -> Result<T> + Send + 'static,
        done: impl FnOnce(Result<T>) + 'static,
    ) -> Result<()> {
        use std::sync::mpsc;
        let (send, receive) = mpsc::channel();
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let _ = send.send(work().map_err(|error| error.to_string()));
            })?;
        poll(
            move || match receive.try_recv() {
                Ok(result) => Some(result.map_err(Into::into)),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(arx_i18n::tr!(
                    "Could not complete the file operation"
                )
                .into())),
            },
            done,
        );
        Ok(())
    }

    #[cfg(not(target_os = "android"))]
    pub fn pick_file(
        zip: bool,
        done: impl FnOnce(Result<Option<Archive>>) + 'static,
    ) -> Result<()> {
        background(
            "file-picker",
            move || choose_path(zip)?.map(open).transpose(),
            done,
        )
    }

    #[cfg(target_os = "linux")]
    fn choose_path(zip: bool) -> Result<Option<PathBuf>> {
        match portal(zip) {
            Ok(path) => Ok(path),
            Err(portal_error) => {
                for (command, args) in [
                    (
                        "zenity",
                        &[
                            "--file-selection",
                            if zip {
                                arx_i18n::tr!("--title=Choose ZIP")
                            } else {
                                arx_i18n::tr!("--title=Choose file")
                            },
                            if zip {
                                "--file-filter=ZIP | *.zip"
                            } else {
                                arx_i18n::tr!("--file-filter=All files | *")
                            },
                        ] as &[&str],
                    ),
                    (
                        "kdialog",
                        &[
                            "--getopenfilename",
                            ".",
                            if zip {
                                "*.zip|ZIP"
                            } else {
                                arx_i18n::tr!("*|All files")
                            },
                            "--title",
                            if zip {
                                arx_i18n::tr!("Choose ZIP")
                            } else {
                                arx_i18n::tr!("Choose file")
                            },
                        ],
                    ),
                ] {
                    let mut dialog = std::process::Command::new(command);
                    dialog.args(args);
                    match command_selection(&mut dialog) {
                        Err(error)
                            if error
                                .downcast_ref::<std::io::Error>()
                                .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) => {}
                        result => return result,
                    }
                }
                Err(
                    arx_i18n::tr!("System file picker unavailable: {portal_error}"; portal_error)
                        .into(),
                )
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn portal(zip: bool) -> Result<Option<PathBuf>> {
        use std::collections::HashMap;
        use zbus::{
            blocking::{Connection, Proxy},
            zvariant::{OwnedObjectPath, OwnedValue, Value},
        };
        let connection = Connection::session()?;
        let bus = "org.freedesktop.portal.Desktop";
        let selector = Proxy::new(
            &connection,
            bus,
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.FileChooser",
        )?;
        let unique = connection
            .unique_name()
            .ok_or(arx_i18n::tr!("No D-Bus address"))?;
        let sender = unique.as_str().trim_start_matches(':').replace('.', "_");
        let token = format!("arx_zip_{}", std::process::id());
        let expected = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
        // Subscribe before opening the dialog so even an immediate cancel is received.
        let request = Proxy::new(
            &connection,
            bus,
            expected.as_str(),
            "org.freedesktop.portal.Request",
        )?;
        let mut responses = request.receive_signal("Response")?;
        let options: HashMap<&str, Value<'_>> = HashMap::from([
            ("handle_token", Value::from(token.as_str())),
            (
                "filters",
                Value::from(vec![if zip {
                    ("ZIP", vec![(0u32, "*.[zZ][iI][pP]")])
                } else {
                    (arx_i18n::tr!("All files"), vec![(0u32, "*")])
                }]),
            ),
        ]);
        let actual: OwnedObjectPath = selector.call(
            "OpenFile",
            &(
                "",
                if zip {
                    arx_i18n::tr!("Choose ZIP")
                } else {
                    arx_i18n::tr!("Choose file")
                },
                options,
            ),
        )?;
        let message = if actual.as_str() == expected {
            responses.next()
        } else {
            Proxy::new(
                &connection,
                bus,
                actual.as_str(),
                "org.freedesktop.portal.Request",
            )?
            .receive_signal("Response")?
            .next()
        }
        .ok_or(arx_i18n::tr!("File picker interrupted"))?;
        let (status, mut results): (u32, HashMap<String, OwnedValue>) =
            message.body().deserialize()?;
        match status {
            0 => {
                let uris: Vec<String> = results
                    .remove("uris")
                    .ok_or(arx_i18n::tr!("No file selected"))?
                    .try_into()?;
                let uri = uris.first().ok_or(arx_i18n::tr!("No file selected"))?;
                let path = url::Url::parse(uri)?
                    .to_file_path()
                    .map_err(|_| arx_i18n::tr!("Choose a local file"))?;
                Ok(Some(path))
            }
            1 => Ok(None),
            _ => Err(arx_i18n::tr!("System dialog could not choose a file").into()),
        }
    }

    #[cfg(target_os = "macos")]
    fn choose_path(zip: bool) -> Result<Option<PathBuf>> {
        let prompt = if zip {
            arx_i18n::tr!("Choose ZIP")
        } else {
            arx_i18n::tr!("Choose file")
        };
        let types = if zip {
            r#" of type {"public.zip-archive"}"#
        } else {
            ""
        };
        let script = format!(r#"POSIX path of (choose file with prompt "{prompt}"{types})"#);
        command_selection(std::process::Command::new("osascript").args(["-e", &script]))
    }

    #[cfg(target_os = "windows")]
    fn choose_path(zip: bool) -> Result<Option<PathBuf>> {
        command_selection(std::process::Command::new("powershell.exe").args([
            "-NoProfile", "-STA", "-Command", &format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8; Add-Type -AssemblyName System.Windows.Forms; $d=New-Object Windows.Forms.OpenFileDialog; $d.Filter='{}'; if ($d.ShowDialog() -eq 'OK') {{ $d.FileName }}", if zip { "ZIP (*.zip)|*.zip".to_owned() } else { format!("{}|*.*", arx_i18n::tr!("All files")) }),
        ]))
    }

    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn command_selection(command: &mut std::process::Command) -> Result<Option<PathBuf>> {
        let output = command.output()?;
        if output.status.success() {
            let path = String::from_utf8(output.stdout)?;
            let path = path.trim_end_matches(['\n', '\r']);
            return Ok((!path.is_empty()).then(|| PathBuf::from(path)));
        }
        if output.status.code() == Some(1) {
            return Ok(None);
        }
        Err(arx_i18n::tr!("Could not open the system file picker").into())
    }

    #[cfg(not(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "windows",
        target_os = "android"
    )))]
    fn choose_path(zip: bool) -> Result<Option<PathBuf>> {
        Err(arx_i18n::tr!("System file picker unavailable").into())
    }

    #[cfg(target_os = "android")]
    mod android;
    #[cfg(target_os = "android")]
    pub use android::{block_clipboard, init_android, pick_file, save_android, system_locales};
}

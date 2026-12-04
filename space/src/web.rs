//! Browser transport for signed relay requests and authenticated, resumable downloads.
use arx_relay::{Identity, LfsPointer, Response, SignedRequest, SpaceId, SpaceKey};
use sha2::{Digest, Sha256};

pub async fn fetch(url: &str, request: &SignedRequest) -> std::result::Result<Response, String> {
    fetch_with_timeout(url, request, 5000).await
}

pub async fn fetch_upload(
    url: &str,
    request: &SignedRequest,
) -> std::result::Result<Response, String> {
    fetch_with_timeout(url, request, 60_000).await
}

async fn fetch_with_timeout(
    url: &str,
    request: &SignedRequest,
    timeout: u32,
) -> std::result::Result<Response, String> {
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;
    let body = serde_json::to_string(request).map_err(|error| error.to_string())?;
    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    init.set_redirect(web_sys::RequestRedirect::Error);
    init.set_signal(Some(&web_sys::AbortSignal::timeout_with_u32(timeout)));
    init.set_body(&JsValue::from_str(&body));
    let request = web_sys::Request::new_with_str_and_init(url, &init)
        .map_err(|_| arx_i18n::tr!("Invalid relay address"))?;
    request
        .headers()
        .set("Content-Type", "application/json")
        .map_err(|_| arx_i18n::tr!("Could not prepare request"))?;
    let window = web_sys::window().ok_or(arx_i18n::tr!("Browser window unavailable"))?;
    let response = JsFuture::from(window.fetch_with_request(&request))
        .await
        .map_err(|_| arx_i18n::tr!("Relay unavailable"))?
        .dyn_into::<web_sys::Response>()
        .map_err(|_| arx_i18n::tr!("Invalid relay response"))?;
    let body = JsFuture::from(
        response
            .text()
            .map_err(|_| arx_i18n::tr!("Empty relay response"))?,
    )
    .await
    .map_err(|_| arx_i18n::tr!("Could not read response"))?
    .as_string()
    .ok_or(arx_i18n::tr!("Invalid response"))?;
    if !response.ok() {
        return Err(serde_json::from_str::<arx_relay::Error>(&body)
            .map(|error| error.to_string())
            .unwrap_or_else(|_| format!("HTTP {}", response.status())));
    }
    serde_json::from_str::<Response>(&body).map_err(|error| error.to_string())
}

pub async fn download_blob(
    cache: &web_sys::Cache,
    relay: &str,
    identity: &Identity,
    space: SpaceId,
    key: &SpaceKey,
    pointer: LfsPointer,
) -> std::result::Result<web_sys::Blob, String> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    let mut stream = arx_relay::LfsDownload::new(identity, space, key, pointer, None)
        .map_err(|error| error.to_string())?;
    let scope =
        serde_json::to_vec(&(space, identity.member())).map_err(|error| error.to_string())?;
    let scope = format!("{:x}", Sha256::digest(scope));

    // The browser consumes verified chunks as they arrive, applying stream backpressure.
    let pipe = web_sys::TransformStream::new()
        .map_err(|_| arx_i18n::tr!("Could not create file stream"))?;
    let writer = pipe
        .writable()
        .get_writer()
        .map_err(|_| arx_i18n::tr!("Could not open file stream"))?;
    let response = web_sys::Response::new_with_opt_readable_stream(Some(&pipe.readable()))
        .map_err(|_| arx_i18n::tr!("Could not open attachment stream"))?;
    let blob = JsFuture::from(
        response
            .blob()
            .map_err(|_| arx_i18n::tr!("Could not create file"))?,
    );
    let transfer = async {
        while let Some(request) = stream.next_request().map_err(|error| error.to_string())? {
            let chunk_url = stream
                .pending_cache_key()
                .map(|key| format!("/.arxhub-chunk/{scope}/{key}"));
            if let Some(url) = &chunk_url
                && let Ok(value) = JsFuture::from(cache.match_with_str(url)).await
                && let Ok(wire) = value.dyn_into::<web_sys::Response>()
                && let Ok(text) = wire.text()
                && let Ok(raw) = JsFuture::from(text).await
                && let Some(raw) = raw.as_string()
                && let Ok(response) = serde_json::from_str(&raw)
                && let Ok(Some(chunk)) = stream.accept(response)
            {
                write_chunk(&writer, &chunk).await?;
                continue;
            }
            let response = fetch(relay, &request).await?;
            let encoded = chunk_url
                .as_ref()
                .and_then(|_| serde_json::to_string(&response).ok());
            if let Some(chunk) = stream.accept(response).map_err(|error| error.to_string())? {
                if let Some(url) = &chunk_url
                    && let Some(encoded) = &encoded
                    && let Ok(wire) = web_sys::Response::new_with_opt_str(Some(encoded))
                {
                    let _ = JsFuture::from(cache.put_with_str(url, &wire)).await;
                }
                write_chunk(&writer, &chunk).await?;
            }
        }
        Ok::<(), String>(())
    }
    .await;
    if let Err(error) = transfer {
        let _ = JsFuture::from(writer.abort()).await;
        return Err(error);
    }
    JsFuture::from(writer.close())
        .await
        .map_err(|_| arx_i18n::tr!("Could not finish writing attachment"))?;
    blob.await
        .map_err(|_| arx_i18n::tr!("Could not save file in the browser"))?
        .dyn_into::<web_sys::Blob>()
        .map_err(|_| arx_i18n::tr!("Invalid attachment body").into())
}

async fn write_chunk(
    writer: &web_sys::WritableStreamDefaultWriter,
    bytes: &[u8],
) -> std::result::Result<(), String> {
    let chunk = js_sys::Uint8Array::from(bytes);
    wasm_bindgen_futures::JsFuture::from(writer.write_with_chunk(chunk.as_ref()))
        .await
        .map(|_| ())
        .map_err(|_| arx_i18n::tr!("Could not write part of the attachment").into())
}

use js_sys::{Array, Function, Object, Promise, Reflect};
use std::{cell::RefCell, fmt, rc::Rc};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserLockError {
    Unavailable,
    Busy,
    Failed,
}

impl fmt::Display for BrowserLockError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::Unavailable => arx_i18n::tr!("This browser cannot lock the local copy"),
            Self::Busy => arx_i18n::tr!("Local copy is already open"),
            Self::Failed => arx_i18n::tr!("Could not lock the local copy"),
        })
    }
}

impl std::error::Error for BrowserLockError {}

/// Keeps the browser's exclusive lease until the owning session drops it.
pub struct BrowserLock {
    release: Rc<RefCell<Option<Function>>>,
}

impl Drop for BrowserLock {
    fn drop(&mut self) {
        if let Some(release) = self.release.borrow_mut().take() {
            let _ = release.call0(&JsValue::UNDEFINED);
        }
    }
}

pub async fn try_exclusive_lock(name: &str) -> Result<BrowserLock, BrowserLockError> {
    acquire(name, true).await
}

pub async fn with_exclusive_lock<T>(
    name: &str,
    task: impl FnOnce() -> T,
) -> Result<T, BrowserLockError> {
    let _lock = acquire(name, false).await?;
    Ok(task())
}

async fn acquire(name: &str, immediately: bool) -> Result<BrowserLock, BrowserLockError> {
    let window = web_sys::window().ok_or(BrowserLockError::Unavailable)?;
    let manager = Reflect::get(window.navigator().as_ref(), &"locks".into())
        .map_err(|_| BrowserLockError::Unavailable)?;
    if manager.is_undefined() || manager.is_null() {
        return Err(BrowserLockError::Unavailable);
    }
    let request = Reflect::get(&manager, &"request".into())
        .map_err(|_| BrowserLockError::Unavailable)?
        .dyn_into::<Function>()
        .map_err(|_| BrowserLockError::Unavailable)?;
    let options = Object::new();
    if immediately {
        Reflect::set(&options, &"ifAvailable".into(), &true.into())
            .map_err(|_| BrowserLockError::Failed)?;
    }

    let release = Rc::new(RefCell::new(None));
    let lock = BrowserLock {
        release: Rc::clone(&release),
    };
    let (acquired, notify) = deferred();
    let callback = Closure::once(move |granted: JsValue| -> JsValue {
        if granted.is_null() || granted.is_undefined() {
            let _ = notify.call1(&JsValue::UNDEFINED, &false.into());
            return JsValue::UNDEFINED;
        }
        let (held, unlock) = deferred();
        *release.borrow_mut() = Some(unlock);
        let _ = notify.call1(&JsValue::UNDEFINED, &true.into());
        held.into()
    });
    let requested = request
        .call3(&manager, &name.into(), &options, callback.as_ref())
        .map_err(|_| BrowserLockError::Failed)?
        .dyn_into::<Promise>()
        .map_err(|_| BrowserLockError::Failed)?;
    // The request promise may reject before calling back. On success it stays pending until Drop.
    let settled = JsFuture::from(Promise::race(&Array::of2(&acquired, &requested)))
        .await
        .map_err(|_| BrowserLockError::Failed)?;
    let holding_lease = lock.release.borrow().is_some();
    match (settled.as_bool(), holding_lease) {
        (Some(true), true) => Ok(lock),
        (Some(false), _) => Err(BrowserLockError::Busy),
        _ => Err(BrowserLockError::Failed),
    }
}

fn deferred() -> (Promise, Function) {
    let mut resolve = None;
    let promise = Promise::new(&mut |resolver, _| resolve = Some(resolver));
    (
        promise,
        resolve.expect("Promise executor runs synchronously"),
    )
}

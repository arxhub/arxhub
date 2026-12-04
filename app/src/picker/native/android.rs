use super::{Archive, Result, poll};
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JClass, JObject, JObjectArray, JString, JValue},
};
use slint::android::AndroidApp;
use std::{cell::RefCell, fs::File, rc::Rc};

const DEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/archive-picker.dex"));

thread_local! {
    static CONTEXT: RefCell<Option<Context>> = const { RefCell::new(None) };
}

enum Context {
    Launch(AndroidApp),
    Ready(Rc<Bridge>),
}

struct Bridge {
    vm: JavaVM,
    activity: GlobalRef,
    picker: GlobalRef,
}

pub fn init_android(app: &AndroidApp) {
    CONTEXT.with(|context| context.replace(Some(Context::Launch(app.clone()))));
}

impl Bridge {
    fn load(app: &AndroidApp) -> Result<Self> {
        // AndroidApp owns the activity and VM references throughout NativeActivity.
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }?;
        let (activity, picker) = {
            let mut env = vm.attach_current_thread()?;
            let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
            (
                env.new_global_ref(&activity)?,
                Self::load_picker_class(&mut env, &activity)?,
            )
        };
        Ok(Self {
            vm,
            activity,
            picker,
        })
    }

    fn load_picker_class(env: &mut JNIEnv<'_>, activity: &JObject<'_>) -> Result<GlobalRef> {
        let loader = env
            .call_method(activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?
            .l()?;
        // The class loader only reads the static dex bytes.
        let bytes = unsafe { env.new_direct_byte_buffer(DEX.as_ptr().cast_mut(), DEX.len()) }?;
        let loader = env.new_object(
            "dalvik/system/InMemoryDexClassLoader",
            "(Ljava/nio/ByteBuffer;Ljava/lang/ClassLoader;)V",
            &[JValue::Object(&bytes), JValue::Object(&loader)],
        )?;
        let name = env.new_string("org.arxhub.slintdemo.ArchivePicker")?;
        let picker = env
            .call_method(
                &loader,
                "loadClass",
                "(Ljava/lang/String;)Ljava/lang/Class;",
                &[JValue::Object(&name)],
            )?
            .l()?;
        Ok(env.new_global_ref(picker)?)
    }

    fn start(&self, zip: bool) -> Result<()> {
        let mut env = self.vm.attach_current_thread()?;
        let picker = unsafe { JClass::from_raw(self.picker.as_obj().as_raw()) };
        env.call_static_method(
            &picker,
            "start",
            "(Landroid/app/Activity;Z)V",
            &[
                JValue::Object(self.activity.as_obj()),
                JValue::Bool(zip.into()),
            ],
        )?;
        Ok(())
    }

    fn take(&self) -> Result<Option<Result<Option<Archive>>>> {
        let mut env = self.vm.attach_current_thread()?;
        let picker = unsafe { JClass::from_raw(self.picker.as_obj().as_raw()) };
        let output = env
            .call_static_method(&picker, "takeResult", "()[Ljava/lang/String;", &[])?
            .l()?;
        if output.is_null() {
            return Ok(None);
        }
        let result = JObjectArray::from(output);
        let mut value = |index| -> Result<String> {
            let item = JString::from(env.get_object_array_element(&result, index)?);
            Ok(env.get_string(&item)?.into())
        };
        let completed = match value(0)?.as_str() {
            "cancel" => Ok(None),
            "error" => Err(arx_i18n::translate(&value(1)?).to_owned().into()),
            "ok" => {
                let name = value(1)?;
                let path = value(2)?;
                let opened = File::open(&path);
                // The selected copy is private. The open descriptor keeps it readable.
                let _ = std::fs::remove_file(path);
                Ok(Some(Archive {
                    name,
                    reader: Box::new(opened?),
                }))
            }
            _ => Err(arx_i18n::tr!("Invalid ZIP picker result").into()),
        };
        Ok(Some(completed))
    }
}

fn bridge() -> Result<Rc<Bridge>> {
    CONTEXT.with(|context| -> Result<Rc<Bridge>> {
        let mut context = context.borrow_mut();
        match context
            .as_ref()
            .ok_or(arx_i18n::tr!("Android file picker was not initialized"))?
        {
            Context::Ready(bridge) => Ok(bridge.clone()),
            Context::Launch(app) => {
                let bridge = Rc::new(Bridge::load(app)?);
                *context = Some(Context::Ready(bridge.clone()));
                Ok(bridge)
            }
        }
    })
}

pub fn save_android(source: &std::path::Path, name: &str) -> Result<()> {
    if !source.is_file() {
        return Err(arx_i18n::tr!("Local attachment copy unavailable").into());
    }
    let bridge = bridge()?;
    let mut env = bridge.vm.attach_current_thread()?;
    let picker = unsafe { JClass::from_raw(bridge.picker.as_obj().as_raw()) };
    let path = env.new_string(
        source
            .to_str()
            .ok_or(arx_i18n::tr!("Invalid path to attachment"))?,
    )?;
    let mime = env.new_string(arx_siyuan::attachment_mime(name))?;
    let name = env.new_string(name)?;
    let open_error = env.new_string(arx_i18n::tr!("Could not open file for saving"))?;
    let save_error = env.new_string(arx_i18n::tr!("Could not save attachment"))?;
    env.call_static_method(
        &picker,
        "save",
        "(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V",
        &[
            JValue::Object(bridge.activity.as_obj()),
            JValue::Object(&path),
            JValue::Object(&name),
            JValue::Object(&mime),
            JValue::Object(&open_error),
            JValue::Object(&save_error),
        ],
    )?;
    Ok(())
}

pub fn pick_file(zip: bool, done: impl FnOnce(Result<Option<Archive>>) + 'static) -> Result<()> {
    let bridge = bridge()?;
    bridge.start(zip)?;
    poll(
        move || match bridge.take() {
            Ok(output) => output,
            Err(error) => Some(Err(error)),
        },
        done,
    );
    Ok(())
}

pub fn block_clipboard(data: Option<(String, String)>) -> Result<(String, String)> {
    let bridge = bridge()?;
    let mut env = bridge.vm.attach_current_thread()?;
    let class = unsafe { JClass::from_raw(bridge.picker.as_obj().as_raw()) };
    let write = data.is_some();
    let (text, rich) = data.unwrap_or_default();
    let text = env.new_string(text)?;
    let rich = env.new_string(rich)?;
    let result = env
        .call_static_method(
            &class,
            "blockClipboard",
            "(Landroid/app/Activity;ZLjava/lang/String;Ljava/lang/String;)[Ljava/lang/String;",
            &[
                JValue::Object(bridge.activity.as_obj()),
                JValue::Bool(write.into()),
                JValue::Object(&text),
                JValue::Object(&rich),
            ],
        )?
        .l()?;
    let array = JObjectArray::from(result);
    let mut value = |i| -> Result<String> {
        let text = JString::from(env.get_object_array_element(&array, i)?);
        Ok(env.get_string(&text)?.into())
    };
    Ok((value(0)?, value(1)?))
}

pub fn system_locales() -> Result<Vec<String>> {
    let bridge = bridge()?;
    let mut env = bridge.vm.attach_current_thread()?;
    let list = env
        .call_static_method(
            "android/os/LocaleList",
            "getDefault",
            "()Landroid/os/LocaleList;",
            &[],
        )?
        .l()?;
    let tags = JString::from(
        env.call_method(list, "toLanguageTags", "()Ljava/lang/String;", &[])?
            .l()?,
    );
    let tags: String = env.get_string(&tags)?.into();
    Ok(tags.split(',').map(str::to_owned).collect())
}

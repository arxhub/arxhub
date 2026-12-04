"""Adapt Slint's Android text input and touch selection."""

import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

metadata = subprocess.check_output([
    "cargo", "metadata", "--locked", "--format-version", "1",
    "--filter-platform", "x86_64-linux-android",
])
backend = next(p for p in json.loads(metadata)["packages"] if p["name"] == "i-slint-backend-android-activity")
if backend["version"] != "1.18.1":
    raise SystemExit("Review the Android IME override for this Slint version")
source = Path(backend["manifest_path"]).parent

java = "java/SlintAndroidJavaHelper.java"
fixes = (
    # TextInput acquires focus on release. Keep an expired hold until that event
    # when the timer could not select text in the previously focused item.
    ("androidwindowadapter.rs", "let Some(current) = adaptor.long_press.take() else { return };",
     "let Some(position) = adaptor.long_press.borrow().as_ref().map(|hold| hold.position) else { return };", 1),
    ("androidwindowadapter.rs", "logical_point_from_api(current.position)", "logical_point_from_api(position)", 1),
    ("androidwindowadapter.rs", "            let (cursor, anchor) = text_input.selection_anchor_and_cursor();",
     "            adaptor.long_press.take();\n            let (cursor, anchor) = text_input.selection_anchor_and_cursor();", 1),
    ("androidwindowadapter.rs", "MotionAction::Up => {\n                            self.long_press.take();",
     "MotionAction::Up => {", 1),
    ("androidwindowadapter.rs", """                            InputStatus::Handled
                        }
                        MotionAction::Move =>""", """                            if self.long_press.borrow().as_ref().is_some_and(|hold| !hold._timer.running()) {
                                long_press_timeout();
                            }
                            self.long_press.take();
                            InputStatus::Handled
                        }
                        MotionAction::Move =>""", 1),
    (java, "outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI;", """outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI;
        if (mMultiline) {
            // Reserve Return for an editor action. commitText still handles all pasted text.
            outAttrs.imeOptions |= EditorInfo.IME_ACTION_DONE;
            outAttrs.actionLabel = "\u21b5";
            outAttrs.actionId = EditorInfo.IME_ACTION_DONE;
        }""", 1),
    (java, "    public SlintInputView(Context context) {", """    private boolean mMultiline;
    private boolean mReturnPending;

    public SlintInputView(Context context) {""", 1),
    (java, """            @Override
            public boolean beginBatchEdit() {""", """            @Override
            public boolean finishComposingText() {
                boolean composing = BaseInputConnection.getComposingSpanStart(mEditable) >= 0;
                boolean result = super.finishComposingText();
                if (composing && BaseInputConnection.getComposingSpanStart(mEditable) < 0) {
                    if (mInBatch == 0) {
                        mEditable.update();
                    } else {
                        mPending = true;
                    }
                }
                return result;
            }

            @Override
            public boolean performEditorAction(int actionCode) {
                if (mMultiline && actionCode == EditorInfo.IME_ACTION_DONE) {
                    finishComposingText();
                    if (mInBatch == 0) {
                        SlintAndroidJavaHelper.onImeReturn();
                    } else {
                        mReturnPending = true;
                    }
                    return true;
                }
                return super.performEditorAction(actionCode);
            }

            @Override
            public boolean beginBatchEdit() {""", 1),
    (java, """                if (mInBatch == 0 && mPending) {
                    mEditable.update();
                }
                return super.endBatchEdit();""", """                if (mInBatch == 0) {
                    if (mPending) {
                        mEditable.update();
                    }
                    if (mReturnPending) {
                        mReturnPending = false;
                        SlintAndroidJavaHelper.onImeReturn();
                    }
                }
                return super.endBatchEdit();""", 1),
    (java, """            int inputType) {
        boolean typeChanged = mInputType != inputType;""", """            int inputType, boolean multiline) {
        boolean typeChanged = mInputType != inputType || mMultiline != multiline;""", 1),
    (java, "        mInputType = inputType;", """        mInputType = inputType;
        mMultiline = multiline;""", 1),
    (java, "    static public native void onBackInvoked();", """    static public native void onBackInvoked();

    static public native void onImeReturn();""", 1),
    (java, "            boolean show_cursor_handles) {", "            boolean show_cursor_handles, boolean multiline) {", 1),
    (java, "mInputView.setText(text, selStart, selEnd, preedit_start, preedit_end, input_type);",
     "mInputView.setText(text, selStart, selEnd, preedit_start, preedit_end, input_type, multiline);", 1),
    ("androidwindowadapter.rs", """    #[cfg(feature = "native-activity")]
    fn input_method_request(&self, request: InputMethodRequest) {
        match request {""", """    #[cfg(feature = "native-activity")]
    fn input_method_request(&self, request: InputMethodRequest) {
        let multiline = WindowInner::from_pub(&self.window)
            .focus_item
            .borrow()
            .upgrade()
            .and_then(|item| item.downcast::<i_slint_core::items::TextInput>())
            .is_some_and(|input| !input.as_pin_ref().single_line());
        match request {""", 1),
    ("androidwindowadapter.rs", "                        self.show_cursor_handles.get(),",
     "                        self.show_cursor_handles.get(),\n                        multiline,", 2),
    ("javahelper.rs", "                show_cursor_handles: jboolean\n",
     "                show_cursor_handles: jboolean,\n                multiline: jboolean\n", 1),
    ("javahelper.rs", "        pub static fn update_text {", """        pub static fn on_ime_return {
            name = "onImeReturn",
            sig = () -> (),
            fn = callback_ime_return,
        },
        pub static fn update_text {""", 1),
    ("javahelper.rs", """        show_cursor_handles: bool,
    ) -> Result<(), jni::errors::Error> {
        self.with_jni_env(|env, helper| {""", """        show_cursor_handles: bool,
        multiline: bool,
    ) -> Result<(), jni::errors::Error> {
        self.with_jni_env(|env, helper| {""", 1),
    ("javahelper.rs", """                show_cursor_handles,
            )?;""", """                show_cursor_handles,
                multiline,
            )?;""", 1),
    ("javahelper.rs", "fn callback_update_text<'local>(", """fn callback_ime_return<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
) -> Result<(), jni::errors::Error> {
    i_slint_core::api::invoke_from_event_loop(move || {
        if let Some(adaptor) = CURRENT_WINDOW.with_borrow(|x| x.upgrade()) {
            adaptor.window.dispatch_event(WindowEvent::KeyPressed { text: Key::Return.into() });
            adaptor.window.dispatch_event(WindowEvent::KeyReleased { text: Key::Return.into() });
        }
    })
    .unwrap();
    Ok(())
}

fn callback_update_text<'local>(""", 1),
)

patched = {}
for file, before, after, count in fixes:
    original = patched.get(file, (source / file).read_text())
    if original.count(before) != count:
        raise SystemExit(f"Review the Android IME override for {file}")
    patched[file] = original.replace(before, after)

# The generated Cargo config contains an absolute override path.
digest = hashlib.sha256("\0".join([str(Path.cwd()), *patched.values()]).encode()).hexdigest()[:12]
destination = Path(f"target/android-overrides/{backend['version']}-{digest}").resolve()
if not destination.is_dir():
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination.parent) as temp:
        stage = Path(temp) / "build"
        copy = stage / "backend"
        shutil.copytree(source, copy)
        for file, text in patched.items():
            (copy / file).write_text(text)
        (stage / ".cargo").mkdir()
        (stage / ".cargo/config.toml").write_text(
            "paths = " + json.dumps([str(destination / "backend")]) + "\n"
        )
        try:
            stage.rename(destination)
        except OSError:
            if not destination.is_dir():
                raise
print(destination)

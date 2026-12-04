package org.arxhub.slintdemo;

import android.app.Activity;
import android.app.Fragment;
import android.content.ContentResolver;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.widget.Toast;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileOutputStream;
import java.io.FileInputStream;
import java.io.OutputStream;
import java.io.InputStream;
import java.io.IOException;
import java.util.concurrent.atomic.AtomicReference;

/** Android Storage Access Framework bridge for the native Slint activity. */
@SuppressWarnings("deprecation")
public final class ArchivePicker extends Fragment {
    private static final AtomicReference<String[]> result = new AtomicReference<>();
    private static final String TAG = "arx-archive-picker";
    private static final int PICK_FILE = 1;
    private static final int SAVE_FILE = 2;
    private String saveSource;
    private String saveError;

    private static ArchivePicker attach(Activity activity) {
        ArchivePicker picker = (ArchivePicker) activity.getFragmentManager().findFragmentByTag(TAG);
        if (picker == null) {
            picker = new ArchivePicker();
            activity.getFragmentManager().beginTransaction().add(picker, TAG).commitNowAllowingStateLoss();
        }
        return picker;
    }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        if (state != null) {
            saveSource = state.getString("save-source");
            saveError = state.getString("save-error");
        }
    }

    @Override public void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        state.putString("save-source", saveSource);
        state.putString("save-error", saveError);
    }

    public static String[] blockClipboard(Activity activity, boolean write, String text, String rich) {
        android.content.ClipboardManager clipboard = activity.getSystemService(android.content.ClipboardManager.class);
        if (write) {
            clipboard.setPrimaryClip(android.content.ClipData.newHtmlText("ArxCompose", text, rich));
            return new String[]{text, rich};
        }
        android.content.ClipData clip = clipboard.getPrimaryClip();
        if (clip == null || clip.getItemCount() == 0) return new String[]{"", ""};
        android.content.ClipData.Item item = clip.getItemAt(0);
        CharSequence plain = item.getText();
        return new String[]{plain == null ? "" : plain.toString(), item.getHtmlText() == null ? "" : item.getHtmlText()};
    }

    public static void save(Activity activity, String source, String name, String mime, String openError, String saveError) {
        activity.runOnUiThread(() -> {
            ArchivePicker picker = attach(activity);
            if (picker.saveSource != null) return;
            try {
                Intent create = new Intent(Intent.ACTION_CREATE_DOCUMENT);
                create.addCategory(Intent.CATEGORY_OPENABLE);
                create.setType(mime);
                create.putExtra(Intent.EXTRA_TITLE, name);
                picker.saveSource = source;
                picker.saveError = saveError;
                picker.startActivityForResult(create, SAVE_FILE);
            } catch (RuntimeException error) {
                picker.saveSource = null;
                Toast.makeText(activity, openError, Toast.LENGTH_LONG).show();
            }
        });
    }

    public static void start(Activity activity, boolean zip) {
        result.set(null);
        activity.runOnUiThread(() -> {
            try {
                ArchivePicker picker = attach(activity);
                Intent select = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                select.addCategory(Intent.CATEGORY_OPENABLE);
                select.setType("*/*");
                if (zip) select.putExtra(Intent.EXTRA_MIME_TYPES, new String[] {
                    "application/zip", "application/x-zip-compressed", "application/octet-stream"
                });
                picker.startActivityForResult(select, PICK_FILE);
            } catch (RuntimeException error) {
                result.set(new String[] {"error", "System file picker unavailable"});
            }
        });
    }

    public static String[] takeResult() {
        return result.getAndSet(null);
    }

    @Override public void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode == SAVE_FILE) {
            String source = saveSource;
            String failure = saveError;
            saveSource = null;
            Activity activity = getActivity();
            if (resultCode != Activity.RESULT_OK || data == null || data.getData() == null || source == null || activity == null) return;
            Uri uri = data.getData();
            new Thread(() -> {
                try (InputStream input = new FileInputStream(source);
                     OutputStream out = activity.getContentResolver().openOutputStream(uri, "wt")) {
                    if (out == null) throw new IOException("Destination is unavailable");
                    copy(input, out);
                } catch (IOException | RuntimeException error) {
                    activity.runOnUiThread(() -> Toast.makeText(activity, failure, Toast.LENGTH_LONG).show());
                }
            }, "arx-save-attachment").start();
            return;
        }
        if (requestCode != PICK_FILE) return;
        if (resultCode != Activity.RESULT_OK || data == null || data.getData() == null) {
            result.set(new String[] {"cancel"});
            return;
        }
        Activity activity = getActivity();
        if (activity == null) {
            result.set(new String[] {"error", "Could not access the selected file"});
            return;
        }
        Uri uri = data.getData();
        new Thread(() -> stage(activity, uri), "arx-archive-picker").start();
    }

    private static void copy(InputStream input, OutputStream output) throws IOException {
        byte[] chunk = new byte[128 * 1024];
        for (int count; (count = input.read(chunk)) != -1;) output.write(chunk, 0, count);
    }

    private static void stage(Activity activity, Uri uri) {
        File output = null;
        try {
            ContentResolver resolver = activity.getContentResolver();
            String name = "attachment";
            try (Cursor metadata = resolver.query(uri, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
                if (metadata != null && metadata.moveToFirst() && !metadata.isNull(0)) {
                    name = metadata.getString(0);
                }
            } catch (UnsupportedOperationException error) {
                // Some document providers open streams without optional metadata.
            }
            output = File.createTempFile("arx-archive-", ".tmp", activity.getCacheDir());
            try (InputStream input = resolver.openInputStream(uri);
                 FileOutputStream archive = new FileOutputStream(output)) {
                if (input == null) throw new IOException("Document stream is unavailable");
                copy(input, archive);
            }
            result.set(new String[] {"ok", name, output.getAbsolutePath()});
        } catch (IOException | RuntimeException error) {
            if (output != null) output.delete();
            result.set(new String[] {"error", "Could not read the selected file"});
        }
    }
}

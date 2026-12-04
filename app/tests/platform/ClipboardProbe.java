package org.arxhub.keyprobe;

import android.app.Activity;
import android.content.ClipData;
import android.content.ClipboardManager;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;

/** A separate foreground Android client, so tests observe the actual service. */
public class ClipboardProbe extends Activity {
    private boolean done;
    @Override public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (!focused || done) return;
        done = true;
        getWindow().getDecorView().postDelayed(() -> {
            ClipboardManager manager = getSystemService(ClipboardManager.class);
            String write = getIntent().getStringExtra("write");
            if (write != null) manager.setPrimaryClip(ClipData.newPlainText("arx test", write));
            ClipData clip = manager.getPrimaryClip();
            String value = clip == null || clip.getItemCount() == 0 ? "" : clip.getItemAt(0).coerceToText(this).toString();
            String token = getIntent().getStringExtra("token");
            try (FileOutputStream stream = openFileOutput("result", MODE_PRIVATE)) {
                stream.write((token + "\n" + value).getBytes(StandardCharsets.UTF_8));
            } catch (Exception e) { throw new RuntimeException(e); }
            finish();
        }, 200);
    }
}

package org.sketchcraft.rust;

import android.app.NativeActivity;
import android.content.Intent;
import android.net.Uri;

// NativeActivity's NDK callbacks omit onActivityResult. This adapter only
// dispatches an Intent on Android's UI thread and hands its result back to Rust.
public final class FileActivity extends NativeActivity implements Runnable {
    private static final int DOCUMENT = 47;
    private Intent request;
    public Uri selected;
    public volatile int outcome; // 0 waiting, 1 selected, 2 cancelled, 3 unavailable

    public void choose(Intent intent) {
        selected = null;
        outcome = 0;
        request = intent;
        runOnUiThread(this);
    }

    @Override public void run() {
        try {
            startActivityForResult(request, DOCUMENT);
        } catch (RuntimeException unavailable) {
            outcome = 3;
        } finally {
            request = null;
        }
    }

    @Override protected void onActivityResult(int code, int result, Intent data) {
        super.onActivityResult(code, result, data);
        if (code == DOCUMENT) {
            selected = result == RESULT_OK && data != null ? data.getData() : null;
            outcome = selected == null ? 2 : 1;
        }
    }
}

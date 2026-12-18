// SPDX-License-Identifier: MPL-2.0
package org.sketchcraft;

import android.content.Context;
import android.graphics.SurfaceTexture;
import android.os.Handler;
import android.os.HandlerThread;
import android.util.Log;
import android.view.Surface;
import android.view.TextureView;
import android.webkit.WebView;

/** One Vulkan window behind the transparent editor shell. All JNI calls share a render thread. */
final class GpuView extends TextureView implements TextureView.SurfaceTextureListener {
    private static native String attach(Surface surface, int width, int height);
    private static native String drawFrame(String json, int width, int height);
    private static native void detach();

    private final WebView ui;
    private final HandlerThread thread = new HandlerThread("SketchCraft Vulkan");
    private final Handler render;
    private volatile int generation, width, height;
    private volatile boolean closed;
    private boolean requested;
    private Surface surface;

    GpuView(Context context, WebView ui) {
        super(context);
        this.ui = ui;
        thread.start();
        render = new Handler(thread.getLooper());
        setOpaque(true);
        setSurfaceTextureListener(this);
    }
    private void notifyUi(int epoch, String state) {
        ui.post(() -> {
            if (!closed && epoch == generation)
                ui.evaluateJavascript("window.gpuStatus && window.gpuStatus("+epoch+",'"+state+"')", null);
        });
    }
    // UI thread. A new page or an explicit retry gets a fresh cache.
    void enable(boolean value) {
        if (closed) return;
        requested = value;
        int epoch = ++generation;
        Surface target = surface;
        render.post(() -> {
            detach();
            if (closed || generation != epoch || !value || target == null) return;
            String error = attach(target, width, height);
            if (error != null) Log.w("SketchCraft", error);
            notifyUi(epoch, error == null ? "ready" : "failed");
        });
    }
    // WebView's JS bridge thread. Only one unacknowledged frame per generation.
    void submit(int epoch, String frame) {
        if (closed || generation != epoch) return;
        render.post(() -> {
            if (closed || generation != epoch) return;
            String error = drawFrame(frame, width, height);
            if (error == null) notifyUi(epoch, "presented");
            else if ("retry".equals(error)) notifyUi(epoch, "retry");
            else {
                Log.w("SketchCraft", error);
                detach();
                notifyUi(epoch,"failed");
            }
        });
    }
    @Override public void onSurfaceTextureAvailable(SurfaceTexture texture, int w, int h) {
        if (closed) return;
        width = w; height = h;
        surface = new Surface(texture);
        if (requested) enable(true);
    }
    @Override public void onSurfaceTextureSizeChanged(SurfaceTexture texture, int w, int h) {
        width = w; height = h;
        notifyUi(generation, "resize");
    }
    @Override public void onSurfaceTextureUpdated(SurfaceTexture texture) {}
    @Override public boolean onSurfaceTextureDestroyed(SurfaceTexture texture) {
        if (closed) return true;
        int epoch = ++generation;
        notifyUi(epoch, "paused");
        releaseWindow(texture);
        return false;
    }
    private void releaseWindow(SurfaceTexture texture) {
        Surface old = surface;
        surface = null;
        render.post(() -> {
            detach();
            if (old != null) old.release();
            if (texture != null) texture.release();
        });
    }
    void close() {
        closed = true;
        generation++;
        releaseWindow(null);
        thread.quitSafely();
    }
}

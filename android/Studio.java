// SPDX-License-Identifier: MPL-2.0
package org.sketchcraft;

import android.app.Activity;
import android.content.*;
import android.content.res.Configuration;
import android.database.Cursor;
import android.database.sqlite.SQLiteDatabase;
import android.net.Uri;
import android.os.Bundle;
import android.util.Base64;
import android.view.*;
import android.webkit.*;
import android.widget.*;
import java.io.*;
import org.json.*;

/** Only packaged resources are served to the WebView. No network permission. */
public final class Studio extends Activity {
    static { System.loadLibrary("sketchcraft"); }
    private static native String kernel(String request);
    private WebView view;
    private GpuView gpu;
    private PenInput pen;
    private SQLiteDatabase db;
    private ValueCallback<Uri[]> picker;
    private volatile byte[] pending;
    private static final String ROOT="https://local.sketchcraft.invalid/";
    private void notice(String text){runOnUiThread(()->Toast.makeText(this,text,Toast.LENGTH_LONG).show());}

    @Override public void onConfigurationChanged(Configuration config){
        super.onConfigurationChanged(config);
        if(view!=null)view.evaluateJavascript("window.syncTheme && window.syncTheme()",null);
    }
    public final class Bridge {
        @JavascriptInterface public boolean night(){
            return (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)==Configuration.UI_MODE_NIGHT_YES;
        }
        @JavascriptInterface public void darkBars(boolean dark){
            runOnUiThread(()->{
                Window window=getWindow();
                int color=dark?0xff22272c:0xffffffff;
                window.setStatusBarColor(color);
                window.setNavigationBarColor(color);
                View decor=window.getDecorView();
                decor.setBackgroundColor(color);
                int light=View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR|View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
                int flags=decor.getSystemUiVisibility();
                decor.setSystemUiVisibility(dark?flags&~light:flags|light);
            });
        }
        @JavascriptInterface public void prediction(boolean enabled){pen.predict(enabled);}
        @JavascriptInterface public void enableGpu(boolean enabled){runOnUiThread(()->gpu.enable(enabled));}
        @JavascriptInterface public void render(int epoch,String frame){gpu.submit(epoch,frame);}
        @JavascriptInterface public String command(String request){return kernel(request);}
        @JavascriptInterface public String last(){
            // Chunk reads stay below CursorWindow's row size.
            StringBuilder result=new StringBuilder();
            try(Cursor c=db.rawQuery("SELECT data FROM recovery ORDER BY part",null)){
                while(c.moveToNext())result.append(c.getString(0));
            }
            return result.toString();
        }
        @JavascriptInterface public boolean save(String text){
            try{
                db.beginTransaction();
                try{
                    db.delete("recovery",null,null);
                    for(int pos=0;pos<text.length();){
                        int end=Math.min(text.length(),pos+262144);
                        if(Character.isHighSurrogate(text.charAt(end-1)))end--;
                        db.execSQL("INSERT INTO recovery VALUES(?,?)",new Object[]{pos,text.substring(pos,end)});
                        pos=end;
                    }
                    db.setTransactionSuccessful();
                }finally{db.endTransaction();}
                return true;
            }catch(RuntimeException e){return false;}
        }
        // HEIF and AVIF support depends on the tablet image codecs.
        @JavascriptInterface public String decodePhoto(String encoded){
            if(android.os.Build.VERSION.SDK_INT<28 || encoded.length()>22000000)return "";
            try{return PhotoReader.decode(Base64.decode(encoded,Base64.DEFAULT));}
            catch(IOException|RuntimeException badPhoto){return "";}
        }
        // The bridge thread assembles bounded chunks, avoiding a whole-file
        // Base64 string (and multiple copies of it) in the Java heap.
        private byte[] transfer;
        private int written;
        @JavascriptInterface public void cancelExport(){transfer=null;written=0;}
        @JavascriptInterface public boolean exportChunk(String name,String mime,int size,int offset,String data){
            if(pending!=null || size<1 || size>64000000 || data.length()>524288)return false;
            if(offset==0){transfer=new byte[size];written=0;}
            if(transfer==null || transfer.length!=size || written!=offset)return false;
            byte[] chunk=Base64.decode(data,Base64.DEFAULT);
            if(chunk.length==0 || chunk.length>size-written)return false;
            System.arraycopy(chunk,0,transfer,written,chunk.length);
            written+=chunk.length;
            if(written<size)return true;
            pending=transfer;
            cancelExport();
            runOnUiThread(()->{
                Intent intent=new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                    .setType(mime).putExtra(Intent.EXTRA_TITLE,name.replace('/','_'));
                try{startActivityForResult(intent,2);}catch(ActivityNotFoundException e){pending=null;notice("File picker unavailable");}
            });
            return true;
        }
    }
    private static final class PhotoReader {
        static String decode(byte[] bytes) throws IOException {
            android.graphics.ImageDecoder.Source source=android.graphics.ImageDecoder.createSource(java.nio.ByteBuffer.wrap(bytes));
            android.graphics.Bitmap image=android.graphics.ImageDecoder.decodeBitmap(source,(decoder,info,src)->{
                int w=info.getSize().getWidth(),h=info.getSize().getHeight();
                double scale=Math.min(1,Math.min(4096.0/Math.max(w,h),Math.sqrt(12000000.0/w/h)));
                decoder.setTargetSize(Math.max(1,(int)(w*scale)),Math.max(1,(int)(h*scale)));
                decoder.setAllocator(android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE);
            });
            try{
                ByteArrayOutputStream out=new ByteArrayOutputStream();
                if(!image.compress(android.graphics.Bitmap.CompressFormat.PNG,100,out)||out.size()>23000000)return "";
                return Base64.encodeToString(out.toByteArray(),Base64.NO_WRAP);
            }finally{image.recycle();}
        }
    }
    @Override protected void onCreate(Bundle state){
        super.onCreate(state);
        db=openOrCreateDatabase("studio.db",MODE_PRIVATE,null);
        db.enableWriteAheadLogging();
        db.execSQL("PRAGMA synchronous=FULL");
        db.execSQL("CREATE TABLE IF NOT EXISTS recovery(part INTEGER PRIMARY KEY, data TEXT NOT NULL)");
        FrameLayout frame=new FrameLayout(this);
        frame.setFitsSystemWindows(true);
        view=new WebView(this){
            @Override public boolean onTouchEvent(MotionEvent e){
                pen.touch(e);
                return super.onTouchEvent(e);
            }
            @Override public boolean onGenericMotionEvent(MotionEvent e){
                if(pen.button(e))return true;
                return super.onGenericMotionEvent(e);
            }
            @Override public boolean onHoverEvent(MotionEvent e){
                pen.hover(e);
                return super.onHoverEvent(e);
            }
        };
        pen=new PenInput(view);
        gpu=new GpuView(this,view);
        view.setBackgroundColor(android.graphics.Color.TRANSPARENT);
        frame.addView(gpu);
        frame.addView(view);setContentView(frame);
        WebSettings s=view.getSettings();
        s.setJavaScriptEnabled(true);s.setAllowFileAccess(false);s.setAllowContentAccess(false);
        s.setSupportZoom(false);s.setDomStorageEnabled(true);
        view.addJavascriptInterface(new Bridge(),"Studio");
        view.setWebViewClient(new WebViewClient(){
            @Override public boolean shouldOverrideUrlLoading(WebView v,WebResourceRequest r){
                return !r.getUrl().toString().equals(ROOT+"licenses.txt");
            }
            @Override public WebResourceResponse shouldInterceptRequest(WebView v,WebResourceRequest r){
                String url=r.getUrl().toString();
                if(url.startsWith(ROOT)){
                    String file=url.substring(ROOT.length());
                    if(file.matches("[a-z]+[.](html|css|js|svg|txt)")){
                        String mime=file.endsWith(".js")?"application/javascript":file.endsWith(".css")?"text/css":
                            file.endsWith(".svg")?"image/svg+xml":file.endsWith(".txt")?"text/plain":"text/html";
                        try{return new WebResourceResponse(mime,"UTF-8",getAssets().open(file));}catch(IOException ignored){}
                    }
                }
                return new WebResourceResponse("text/plain","UTF-8",null);
            }
        });
        view.setWebChromeClient(new WebChromeClient(){
            @Override public boolean onShowFileChooser(WebView v,ValueCallback<Uri[]> cb,FileChooserParams p){
                if(picker!=null)picker.onReceiveValue(null);
                picker=cb;
                try{startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*"),1);return true;}
                catch(ActivityNotFoundException e){picker=null;return false;}
            }
        });
        view.loadUrl(ROOT+"index.html");
    }
    @Override protected void onPause(){
        pen.cancel();
        super.onPause();
    }
    @Override public void onWindowFocusChanged(boolean focused){
        super.onWindowFocusChanged(focused);
        if(!focused && pen!=null)pen.cancel();
    }
    @Override protected void onActivityResult(int code,int result,Intent data){
        super.onActivityResult(code,result,data);
        Uri uri=result==RESULT_OK&&data!=null?data.getData():null;
        if(code==1&&picker!=null){picker.onReceiveValue(uri==null?null:new Uri[]{uri});picker=null;}
        if(code==2){
            byte[] bytes=pending;pending=null;
            if(uri!=null&&bytes!=null)new Thread(()->{
                try(OutputStream out=getContentResolver().openOutputStream(uri,"wt")){
                    if(out==null)throw new IOException();
                    out.write(bytes);
                }catch(Exception e){notice("Export failed");return;}
                notice("Exported");
            }).start();
        }
    }
    private void leaveEditor(){super.onBackPressed();}
    @Override public void onBackPressed(){
        if(view.canGoBack()){view.goBack();return;}
        view.evaluateJavascript("typeof dismissOverlay === 'function' && dismissOverlay()",result->{
            if(!isFinishing()&&!isDestroyed()&&!"true".equals(result))leaveEditor();
        });
    }
    @Override protected void onDestroy(){gpu.close();view.destroy();db.close();super.onDestroy();}
}

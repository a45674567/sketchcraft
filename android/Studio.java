// SPDX-License-Identifier: MPL-2.0
package org.sketchcraft;

import android.app.Activity;
import android.content.*;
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
    private SQLiteDatabase db;
    private ValueCallback<Uri[]> picker;
    private byte[] pending;
    private static final String ROOT="https://local.sketchcraft.invalid/";
    private void notice(String text){runOnUiThread(()->Toast.makeText(this,text,Toast.LENGTH_LONG).show());}

    public final class Bridge {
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
        @JavascriptInterface public void exportFile(String name,String mime,String data){
            byte[] file=Base64.decode(data,Base64.DEFAULT);
            runOnUiThread(()->{
                if(pending!=null)return;
                pending=file;
                Intent intent=new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                    .setType(mime).putExtra(Intent.EXTRA_TITLE,name.replace('/','_'));
                try{startActivityForResult(intent,2);}catch(ActivityNotFoundException e){pending=null;notice("File picker unavailable");}
            });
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
                sendPenSamples(e);
                return super.onTouchEvent(e);
            }
        };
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
    private void sendPenSamples(MotionEvent e){
        int a=e.getActionMasked();
        JSONArray events=new JSONArray();
        for(int i=0;i<e.getPointerCount();i++){
            int type=e.getToolType(i);
            if(type!=MotionEvent.TOOL_TYPE_STYLUS&&type!=MotionEvent.TOOL_TYPE_ERASER)continue;
            if(a!=MotionEvent.ACTION_CANCEL&&a!=MotionEvent.ACTION_MOVE&&e.getActionIndex()!=i)continue;
            boolean down=a==MotionEvent.ACTION_DOWN||a==MotionEvent.ACTION_POINTER_DOWN;
            boolean up=a==MotionEvent.ACTION_UP||a==MotionEvent.ACTION_POINTER_UP;
            boolean cancel=a==MotionEvent.ACTION_CANCEL||(up&&(e.getFlags()&MotionEvent.FLAG_CANCELED)!=0);
            if(down)view.requestUnbufferedDispatch(e);
            for(int h=0;h<=e.getHistorySize();h++){
                boolean past=h<e.getHistorySize();
                double tilt=past?e.getHistoricalAxisValue(MotionEvent.AXIS_TILT,i,h):e.getAxisValue(MotionEvent.AXIS_TILT,i);
                double theta=past?e.getHistoricalOrientation(i,h):e.getOrientation(i);
                try{
                    events.put(new JSONObject().put("phase",past?"move":cancel?"cancel":down?"down":up?"up":"move")
                        .put("type","pen").put("id",-1-e.getPointerId(i))
                        .put("x",past?e.getHistoricalX(i,h):e.getX(i)).put("y",past?e.getHistoricalY(i,h):e.getY(i))
                        .put("pressure",past?e.getHistoricalPressure(i,h):e.getPressure(i))
                        .put("time",past?e.getHistoricalEventTime(h):e.getEventTime())
                        .put("tx",Math.toDegrees(Math.atan(Math.tan(tilt)*Math.sin(theta))))
                        .put("ty",Math.toDegrees(Math.atan(-Math.tan(tilt)*Math.cos(theta))))
                        .put("erase",type==MotionEvent.TOOL_TYPE_ERASER||e.isButtonPressed(MotionEvent.BUTTON_STYLUS_PRIMARY)));
                }catch(JSONException ignored){}
            }
        }
        if(events.length()>0)view.evaluateJavascript("window.penBatch && window.penBatch("+events+")",null);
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
    @Override public void onBackPressed(){if(view.canGoBack())view.goBack();else super.onBackPressed();}
    @Override protected void onDestroy(){view.destroy();db.close();super.onDestroy();}
}

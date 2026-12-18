// SPDX-License-Identifier: MPL-2.0
package org.sketchcraft;

import android.os.Build;
import android.os.SystemClock;
import android.view.InputDevice;
import android.view.MotionEvent;
import android.view.MotionPredictor;
import android.webkit.WebView;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Preserve Android's historical samples and pointer identity. The WebView still handles its UI. */
final class PenInput {
    private final WebView view;
    private Prediction prediction;
    private int active = -1;
    private float pressureMax = 1;
    private boolean hovering;
    private volatile boolean predict = true;
    PenInput(WebView view) { this.view=view; }
    void predict(boolean enabled) { predict=enabled; }

    private static boolean stylus(MotionEvent event,int i) {
        int t=event.getToolType(i);
        return t==MotionEvent.TOOL_TYPE_STYLUS || t==MotionEvent.TOOL_TYPE_ERASER;
    }
    private void dispatch(JSONArray data) {
        if(data.length()>0)view.evaluateJavascript("window.penBatch && window.penBatch("+data+")",null);
    }
    private JSONObject sample(MotionEvent e,int i,int h,String phase) throws JSONException {
        boolean past=h>=0;
        double tilt=past?e.getHistoricalAxisValue(MotionEvent.AXIS_TILT,i,h):e.getAxisValue(MotionEvent.AXIS_TILT,i);
        double azimuth=past?e.getHistoricalOrientation(i,h):e.getOrientation(i);
        float raw=past?e.getHistoricalPressure(i,h):e.getPressure(i);
        boolean side=e.isButtonPressed(MotionEvent.BUTTON_STYLUS_PRIMARY)
            || e.isButtonPressed(MotionEvent.BUTTON_STYLUS_SECONDARY)
            || e.isButtonPressed(MotionEvent.BUTTON_SECONDARY);
        return new JSONObject().put("phase",phase).put("type","pen").put("id",-1-e.getPointerId(i))
            .put("x",past?e.getHistoricalX(i,h):e.getX(i)).put("y",past?e.getHistoricalY(i,h):e.getY(i))
            .put("pressure",Math.max(0,Math.min(1,raw/pressureMax)))
            .put("time",past?e.getHistoricalEventTime(h):e.getEventTime())
            .put("tx",Math.toDegrees(Math.atan(Math.tan(tilt)*Math.sin(azimuth))))
            .put("ty",Math.toDegrees(Math.atan(-Math.tan(tilt)*Math.cos(azimuth))))
            .put("side",side).put("erase",e.getToolType(i)==MotionEvent.TOOL_TYPE_ERASER);
    }
    private boolean buttonInAir;
    boolean button(MotionEvent e){
        if(!stylus(e,0) || active!=-1)return false;
        int button=e.getActionButton();
        if(button!=MotionEvent.BUTTON_STYLUS_PRIMARY && button!=MotionEvent.BUTTON_STYLUS_SECONDARY && button!=MotionEvent.BUTTON_SECONDARY)return false;
        if(e.getActionMasked()==MotionEvent.ACTION_BUTTON_PRESS){
            buttonInAir=true;
            return true;
        }
        if(e.getActionMasked()!=MotionEvent.ACTION_BUTTON_RELEASE || !buttonInAir)return false;
        buttonInAir=false;
        try{dispatch(new JSONArray().put(sample(e,0,-1,"button")));}
        catch(JSONException badSample){cancel();}
        return true;
    }
    void hover(MotionEvent e) {
        if(active!=-1 || !stylus(e,0))return;
        hovering=e.getActionMasked()!=MotionEvent.ACTION_HOVER_EXIT;
        try{dispatch(new JSONArray().put(sample(e,0,-1,hovering?"hover":"leave")));}
        catch(JSONException badSample){cancel();}
    }
    void cancel(){
        if(active!=-1||hovering)view.evaluateJavascript("window.cancelPen && window.cancelPen()",null);
        prediction=null;active=-1;hovering=false;buttonInAir=false;
    }
    void touch(MotionEvent e) {
        int a=e.getActionMasked();
        if(a==MotionEvent.ACTION_CANCEL){cancel();return;}
        boolean down=a==MotionEvent.ACTION_DOWN||a==MotionEvent.ACTION_POINTER_DOWN;
        boolean up=a==MotionEvent.ACTION_UP||a==MotionEvent.ACTION_POINTER_UP;
        if(!down&&!up&&a!=MotionEvent.ACTION_MOVE)return;
        if(e.getPointerCount()!=1)prediction=null;
        int i=a==MotionEvent.ACTION_MOVE?e.findPointerIndex(active):e.getActionIndex();
        if(i<0||!stylus(e,i))return;
        if(down){
            if(active!=-1)cancel();
            buttonInAir=false;
            active=e.getPointerId(i);
            hovering=false;
            view.requestUnbufferedDispatch(e);
            InputDevice device=e.getDevice();
            InputDevice.MotionRange range=device==null?null:device.getMotionRange(MotionEvent.AXIS_PRESSURE,e.getSource());
            pressureMax=range!=null&&range.getMax()>0?range.getMax():1;
            if(predict && Build.VERSION.SDK_INT>=34 && e.getPointerCount()==1)
                prediction=Prediction.start(view,e);
        }
        if(e.getPointerId(i)!=active)return;
        if(up&&(e.getFlags()&MotionEvent.FLAG_CANCELED)!=0){cancel();return;}
        JSONArray data=new JSONArray();
        try{
            if(!down)for(int h=0;h<e.getHistorySize();h++)data.put(sample(e,i,h,"move"));
            data.put(sample(e,i,-1,down?"down":up?"up":"move"));
            if(prediction!=null && predict){
                MotionEvent candidate=prediction.update(e);
                if(candidate!=null){
                    try{
                        if(candidate.getEventTime()>e.getEventTime() && candidate.getPointerCount()==1
                            && candidate.getPointerId(0)==active)data.put(sample(candidate,0,-1,"prediction"));
                    }finally{candidate.recycle();}
                }
            }
            dispatch(data);
        }catch(JSONException badSample){cancel();}
        if(up){prediction=null;active=-1;}
    }

    // Keep API 34 symbols out of the input path on older devices.
    private static final class Prediction {
        private final MotionPredictor predictor;
        Prediction(MotionPredictor p){predictor=p;}
        static Prediction start(WebView view,MotionEvent e){
            try{
                MotionPredictor p=new MotionPredictor(view.getContext());
                if(p.isPredictionAvailable(e.getDeviceId(),e.getSource()))return new Prediction(p);
            }catch(RuntimeException unavailable){/* Always deliver real samples. */}
            return null;
        }
        MotionEvent update(MotionEvent e){
            try{
                predictor.record(e);
                if(e.getActionMasked()==MotionEvent.ACTION_MOVE)
                    return predictor.predict((SystemClock.uptimeMillis()+8L)*1000000L);
            }catch(RuntimeException unavailable){/* No estimated tail for this event. */}
            return null;
        }
    }
}

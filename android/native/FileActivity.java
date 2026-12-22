package org.sketchcraft.rust;

import android.app.NativeActivity;
import android.app.AlertDialog;
import android.content.DialogInterface;
import android.text.InputType;
import android.view.WindowManager;
import android.widget.EditText;
import android.content.Intent;
import android.net.Uri;

// Platform callbacks for the document picker and Android IME. The native
// editor owns field validation and applies only explicitly accepted edits.
public final class FileActivity extends NativeActivity implements Runnable,
        DialogInterface.OnClickListener, DialogInterface.OnDismissListener {
    private EditText editor;
    private String title;
    private boolean numeric;
    public volatile int editOutcome;
    public String value;

    public void edit(String label, String initial, boolean numbers) {
        title = label;
        value = initial;
        numeric = numbers;
        editOutcome = 0;
        runOnUiThread(this);
    }

    private void showEditor() {
        editor = new EditText(this);
        editor.setSingleLine();
        editor.setInputType(numeric ? InputType.TYPE_CLASS_NUMBER :
            InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        editor.setText(value);
        editor.selectAll();
        AlertDialog dialog = new AlertDialog.Builder(this)
            .setTitle(title).setView(editor)
            .setNegativeButton(android.R.string.cancel, null)
            .setPositiveButton(android.R.string.ok, this)
            .setOnDismissListener(this).create();
        editor.requestFocus();
        dialog.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE);
        dialog.show();
    }

    @Override public void onClick(DialogInterface dialog, int which) {
        value = editor.getText().toString();
        editOutcome = 1;
    }

    @Override public void onDismiss(DialogInterface dialog) {
        editor = null;
        if (editOutcome == 0) editOutcome = 2;
    }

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
            if (request != null) startActivityForResult(request, DOCUMENT);
            else showEditor();
        } catch (RuntimeException unavailable) {
            if (request != null) outcome = 3;
            else editOutcome = 3;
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

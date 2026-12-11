package dev.and.home;

import android.content.Intent;
import android.os.Bundle;

public class HomeActivity extends android.app.NativeActivity {
    static {
        System.loadLibrary("and_home");
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        onHome();
    }

    @Override
    protected void onResume() {
        super.onResume();
        onHome();
    }

    private static native void onHome();
}

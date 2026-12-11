package dev.and.home;

import android.app.admin.DevicePolicyManager;
import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.os.Bundle;
import android.os.PowerManager;
import android.os.SystemClock;
import android.provider.Settings;
import android.util.Log;

public class HomeActivity extends android.app.NativeActivity {
    private static final String TAG = "and_home";
    private long screenOnAt = SystemClock.uptimeMillis();
    private boolean askedToLock;
    private boolean stopped = true;

    static {
        System.loadLibrary("and_home");
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        enableRecents();
        registerReceiver(new BroadcastReceiver() {
            @Override
            public void onReceive(Context context, Intent intent) {
                screenOnAt = SystemClock.uptimeMillis();
            }
        }, new IntentFilter(Intent.ACTION_SCREEN_ON));
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        // End call sends Home. Android pauses this activity before that intent
        // arrives, so pause is not "left home". Stop is.
        if (!stopped
                && intent.hasCategory(Intent.CATEGORY_HOME)
                && screenOn()
                && SystemClock.uptimeMillis() - screenOnAt >= 800) {
            onPlainHome();
        }
        onHome();
    }

    @Override
    protected void onStart() {
        super.onStart();
        stopped = false;
    }

    @Override
    protected void onResume() {
        super.onResume();
        onHome();
    }

    @Override
    protected void onStop() {
        stopped = true;
        super.onStop();
    }

    public boolean screenOn() {
        PowerManager power = (PowerManager) getSystemService(POWER_SERVICE);
        return power.isInteractive();
    }

    public void openRecents() {
        if (!RecentsAccess.open()) {
            Log.i(TAG, "recents service not connected");
        }
    }

    private void enableRecents() {
        String component = getPackageName() + "/" + RecentsAccess.class.getName();
        try {
            String enabled = Settings.Secure.getString(
                    getContentResolver(),
                    Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES);
            if (enabled == null || !enabled.contains(component)) {
                String next = enabled == null || enabled.isEmpty()
                        ? component
                        : enabled + ":" + component;
                Settings.Secure.putString(
                        getContentResolver(),
                        Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES,
                        next);
            }
            Settings.Secure.putInt(
                    getContentResolver(),
                    Settings.Secure.ACCESSIBILITY_ENABLED,
                    1);
        } catch (SecurityException err) {
            Log.i(TAG, "could not enable recents", err);
        }
    }

    public void wakeScreen() {
        PowerManager power = (PowerManager) getSystemService(POWER_SERVICE);
        PowerManager.WakeLock lock = power.newWakeLock(
                PowerManager.SCREEN_BRIGHT_WAKE_LOCK | PowerManager.ACQUIRE_CAUSES_WAKEUP,
                "and:wake");
        lock.acquire(500);
    }

    public void lockScreen() {
        PowerManager power = (PowerManager) getSystemService(POWER_SERVICE);
        try {
            power.getClass()
                    .getMethod("goToSleep", long.class)
                    .invoke(power, SystemClock.uptimeMillis());
            return;
        } catch (ReflectiveOperationException err) {
            Log.i(TAG, "goToSleep failed", err);
        }
        DevicePolicyManager policy = (DevicePolicyManager) getSystemService(DEVICE_POLICY_SERVICE);
        ComponentName admin = new ComponentName(this, HomeAdmin.class);
        if (policy.isAdminActive(admin)) {
            policy.lockNow();
            return;
        }
        if (askedToLock) {
            return;
        }
        askedToLock = true;
        Intent intent = new Intent(DevicePolicyManager.ACTION_ADD_DEVICE_ADMIN);
        intent.putExtra(DevicePolicyManager.EXTRA_DEVICE_ADMIN, admin);
        intent.putExtra(
                DevicePolicyManager.EXTRA_ADD_EXPLANATION,
                "Allows the end call key to lock the phone.");
        startActivity(intent);
    }

    private static native void onHome();

    private static native void onPlainHome();
}

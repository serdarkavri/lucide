package com.lucide.bridge;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.net.ConnectivityManager;
import android.net.Network;
import android.os.Build;
import android.os.IBinder;

import androidx.annotation.Nullable;

import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.ScheduledFuture;
import java.util.concurrent.TimeUnit;
import androidx.core.app.ServiceCompat;
import androidx.core.content.ContextCompat;

/**
 * Faz 4.1: hafif pil dostu foreground servis.
 *
 * ConnectivityManager.NetworkCallback ile Wi-Fi &lt;-&gt; 4.5G/5G ag gecislerini
 * dinler ve aktif Rust cekirdegine LucideNode.onNetworkChanged() bildirimini
 * iletir. Dinleyici AppViewModel tarafindan kaydedilir; servis kendi
 * is parcacigi uzerinde sadece tetikleme yapar.
 */
public final class P2PForegroundService extends Service {
    private static final String CHANNEL_ID = "lucide_p2p";
    private static final int NOTIFICATION_ID = 7;

    /** Rust core'a ag degisimi bildirecek callback (AppViewModel kurar). */
    private static volatile Runnable networkChangeListener;

    private static final long NETWORK_CHANGE_DEBOUNCE_MS = 1200L;

    private ConnectivityManager connectivityManager;
    private ConnectivityManager.NetworkCallback networkCallback;
    private ScheduledExecutorService notifyExecutor;
    private ScheduledFuture<?> pendingNotify;

    /**
     * Ag degisimi dinleyicisini kurar. null verilirse bildirimler devre disi kalir.
     */
    public static void setNetworkChangeListener(@Nullable Runnable listener) {
        networkChangeListener = listener;
    }

    /** Servisi baslatir (Android 8+ icin foreground zorunlu). */
    public static void start(Context context) {
        ContextCompat.startForegroundService(
                context, new Intent(context, P2PForegroundService.class));
    }

    /** Servisi durdurur. */
    public static void stop(Context context) {
        context.stopService(new Intent(context, P2PForegroundService.class));
    }

    @Override
    public void onCreate() {
        super.onCreate();
        createChannel();
        Notification notification = buildNotification();
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            ServiceCompat.startForeground(
                    this, NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC);
        } else {
            startForeground(NOTIFICATION_ID, notification);
        }
        notifyExecutor = Executors.newSingleThreadScheduledExecutor();
        connectivityManager = (ConnectivityManager) getSystemService(Context.CONNECTIVITY_SERVICE);
        networkCallback = new ConnectivityManager.NetworkCallback() {
            @Override
            public void onAvailable(Network network) {
                scheduleNetworkChanged();
            }

            @Override
            public void onLost(Network network) {
                scheduleNetworkChanged();
            }
        };
        if (connectivityManager != null) {
            connectivityManager.registerDefaultNetworkCallback(networkCallback);
        }
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        // Sistem servisi oldurse yeniden baslatilip ag takibi surer.
        return START_STICKY;
    }

    @Override
    public void onDestroy() {
        if (connectivityManager != null && networkCallback != null) {
            try {
                connectivityManager.unregisterNetworkCallback(networkCallback);
            } catch (IllegalArgumentException ignored) {
                // Callback zaten kayitsiz olabilir.
            }
        }
        if (notifyExecutor != null) {
            notifyExecutor.shutdownNow();
            notifyExecutor = null;
        }
        super.onDestroy();
    }

    @Nullable
    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    private synchronized void scheduleNetworkChanged() {
        if (notifyExecutor == null || notifyExecutor.isShutdown()) {
            return;
        }
        if (pendingNotify != null) {
            pendingNotify.cancel(false);
        }
        pendingNotify = notifyExecutor.schedule(() -> {
            Runnable listener = networkChangeListener;
            if (listener != null) {
                listener.run();
            }
        }, NETWORK_CHANGE_DEBOUNCE_MS, TimeUnit.MILLISECONDS);
    }

    private void createChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            NotificationChannel channel = new NotificationChannel(
                    CHANNEL_ID, "Lucide P2P", NotificationManager.IMPORTANCE_LOW);
            channel.setDescription("P2P ag baglantisi takibi");
            NotificationManager manager =
                    (NotificationManager) getSystemService(Context.NOTIFICATION_SERVICE);
            if (manager != null) {
                manager.createNotificationChannel(channel);
            }
        }
    }

    private Notification buildNotification() {
        Notification.Builder builder;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            builder = new Notification.Builder(this, CHANNEL_ID);
        } else {
            builder = new Notification.Builder(this);
        }
        return builder
                .setContentTitle("Lucide")
                .setContentText("P2P ag baglantisi izleniyor")
                .setSmallIcon(android.R.drawable.stat_sys_download_done)
                .setOngoing(true)
                .build();
    }
}

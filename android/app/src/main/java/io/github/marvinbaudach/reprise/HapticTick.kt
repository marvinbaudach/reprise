package io.github.marvinbaudach.reprise

import android.content.Context
import android.os.Build
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager

/** One short, perceptible buzz for a skip made from the hardware volume keys. */
internal fun Context.vibrateSkipTick() {
    val vibrator = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
        getSystemService(VibratorManager::class.java)?.defaultVibrator
    } else {
        @Suppress("DEPRECATION")
        getSystemService(Vibrator::class.java)
    } ?: return
    // EFFECT_TICK is delivered but not felt: measured 2026-09-20 on a Pixel
    // 10 Pro XL, `dumpsys vibrator_manager` showed the vibration finishing
    // right after a skip, yet nobody could feel it. A side-by-side of
    // TICK/CLICK/HEAVY_CLICK/DOUBLE_CLICK on that device picked DOUBLE_CLICK
    // as the one that is actually perceptible. The pre-Q fallback mirrors
    // its two-pulse shape instead of a single short buzz.
    val effect = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
        VibrationEffect.createPredefined(VibrationEffect.EFFECT_DOUBLE_CLICK)
    } else {
        VibrationEffect.createWaveform(longArrayOf(0, 20, 60, 20), -1)
    }
    vibrator.vibrate(effect)
}

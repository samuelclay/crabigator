package com.crabigator.app

import android.Manifest
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.test.platform.app.InstrumentationRegistry
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test

class VoiceAudioFocusTest {
    @get:Rule val activity = createAndroidComposeRule<ComponentActivity>()

    @Test fun finishingAndCancellingReturnFocusToMusic() {
        val context = activity.activity
        InstrumentationRegistry.getInstrumentation().uiAutomation.grantRuntimePermission(context.packageName, Manifest.permission.RECORD_AUDIO)
        val audio = context.getSystemService(AudioManager::class.java)
        val changes = LinkedBlockingQueue<Int>()
        val music = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).build())
            .setOnAudioFocusChangeListener { changes.offer(it) }.build()
        val recorder = VoiceRecorder(context)
        assertEquals(AudioManager.AUDIOFOCUS_REQUEST_GRANTED, audio.requestAudioFocus(music))
        try {
            for (cancel in listOf(false, true)) {
                recorder.start()
                assertEquals(AudioManager.AUDIOFOCUS_LOSS_TRANSIENT, changes.poll(3, TimeUnit.SECONDS))
                if (cancel) recorder.cancel() else {
                    // MediaRecorder needs encoded samples before it can finalize an AAC file.
                    Thread.sleep(500)
                    recorder.finish().delete()
                }
                assertEquals(AudioManager.AUDIOFOCUS_GAIN, changes.poll(3, TimeUnit.SECONDS))
            }
        } finally {
            recorder.cancel()
            audio.abandonAudioFocusRequest(music)
        }
    }
}

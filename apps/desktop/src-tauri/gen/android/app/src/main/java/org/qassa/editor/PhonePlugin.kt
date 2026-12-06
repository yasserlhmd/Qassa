package org.qassa.editor

import android.Manifest
import android.app.Activity
import android.content.ContentValues
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import androidx.annotation.RequiresApi
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File

@InvokeArg
class KeepArgs {
  lateinit var path: String
}

/**
 * What only Android's own side can do for Qassa (see src/phone.rs):
 * asking for the microphone while the app runs (the manifest entry alone is
 * not enough since Android 6; Tauri's requestPermissions does it with the
 * alias below), and putting a finished video in the phone's Movies › Qassa
 * folder, where the gallery and the Files app show it and where it stays
 * when Qassa is uninstalled.
 */
@TauriPlugin(
  permissions = [
    Permission(strings = [Manifest.permission.RECORD_AUDIO], alias = "microphone")
  ]
)
class PhonePlugin(private val activity: Activity) : Plugin(activity) {

  /** Copies a finished video into Movies/Qassa. Android 9 and older keep it in the app's folder, which the Files app shows there. */
  @Command
  fun keepVideo(invoke: Invoke) {
    val args = invoke.parseArgs(KeepArgs::class.java)
    val file = File(args.path)
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
      invoke.resolve(JSObject().put("saved", false))
      return
    }
    // Copying a long video takes a while: not on the app's main thread.
    Thread {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) copyToMovies(invoke, file)
    }.start()
  }

  @RequiresApi(Build.VERSION_CODES.Q)
  private fun copyToMovies(invoke: Invoke, file: File) {
    try {
      val resolver = activity.contentResolver
      val folder = Environment.DIRECTORY_MOVIES + "/Qassa"
      val values = ContentValues().apply {
        put(MediaStore.MediaColumns.DISPLAY_NAME, file.name)
        put(MediaStore.MediaColumns.MIME_TYPE, if (file.name.endsWith(".mov", true)) "video/quicktime" else "video/mp4")
        put(MediaStore.MediaColumns.RELATIVE_PATH, folder)
        put(MediaStore.MediaColumns.IS_PENDING, 1)
      }
      val collection = MediaStore.Video.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
      val uri = resolver.insert(collection, values) ?: throw IllegalStateException("Movies is not available")
      try {
        val out = resolver.openOutputStream(uri) ?: throw IllegalStateException("Movies is not available")
        out.use { o -> file.inputStream().use { it.copyTo(o) } }
        val done = ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }
        resolver.update(uri, done, null, null)
      } catch (e: Exception) {
        resolver.delete(uri, null, null)
        throw e
      }
      // Android adds " (1)" when the name is taken: say the name it chose.
      var name = file.name
      resolver.query(uri, arrayOf(MediaStore.MediaColumns.DISPLAY_NAME), null, null, null)?.use { c ->
        if (c.moveToFirst()) c.getString(0)?.let { name = it }
      }
      invoke.resolve(JSObject().put("saved", true).put("place", "$folder/$name").put("uri", uri.toString()))
    } catch (e: Exception) {
      invoke.reject(e.message ?: "could not save the video in Movies")
    }
  }
}

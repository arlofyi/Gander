package fyi.arlo.gander.screenshots

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Shader
import coil3.ImageLoader
import coil3.asImage
import coil3.decode.DataSource
import coil3.intercept.Interceptor
import coil3.request.ImageResult
import coil3.request.SuccessResult
import fyi.arlo.gander.core.data.thumbs.ThumbRef
import fyi.arlo.gander.ui.browser.ThumbnailScope

/**
 * Thumbnails for the screenshots: an image loader that answers every [ThumbRef] with a picture
 * drawn from the file's name (a photo, a document page, a slide), so rows and tiles show what the
 * real ones look like once the computer has rendered them. No host, no network.
 */
fun fakeThumbnailScope(context: Context, hostId: String = "host", shareId: String = "shr_projects"): ThumbnailScope {
    val loader = ImageLoader.Builder(context)
        .components { add(FakeThumbnailInterceptor()) }
        .build()
    return ThumbnailScope(hostId, shareId, imageLoader = loader)
}

private class FakeThumbnailInterceptor : Interceptor {
    override suspend fun intercept(chain: Interceptor.Chain): ImageResult {
        val ref = chain.request.data as? ThumbRef ?: return chain.proceed()
        return SuccessResult(
            image = drawThumbnail(ref.path).asImage(),
            request = chain.request,
            // As a memory-cache hit, so Coil draws it at once instead of cross-fading in over the next 100 ms.
            dataSource = DataSource.MEMORY_CACHE,
        )
    }
}

private const val W = 192
private const val H = 144

/** A 4:3 picture whose look follows the extension of [path]. */
internal fun drawThumbnail(path: String): Bitmap {
    val bitmap = Bitmap.createBitmap(W, H, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(bitmap)
    val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    when (path.substringAfterLast('.').lowercase()) {
        "jpg", "jpeg", "png" -> photo(canvas, paint)
        "pdf" -> page(canvas, paint)
        "pptx" -> slide(canvas, paint)
        else -> page(canvas, paint)
    }
    return bitmap
}

private fun photo(canvas: Canvas, paint: Paint) {
    paint.shader = LinearGradient(0f, 0f, 0f, H * 0.7f, Color.rgb(246, 168, 96), Color.rgb(74, 108, 150), Shader.TileMode.CLAMP)
    canvas.drawRect(0f, 0f, W.toFloat(), H.toFloat(), paint)
    paint.shader = null
    paint.color = Color.rgb(255, 226, 170)
    canvas.drawCircle(W * 0.68f, H * 0.5f, 17f, paint)
    paint.color = Color.rgb(44, 64, 82)
    canvas.drawPath(
        android.graphics.Path().apply {
            moveTo(0f, H.toFloat())
            lineTo(0f, H * 0.72f)
            lineTo(W * 0.28f, H * 0.5f)
            lineTo(W * 0.5f, H * 0.7f)
            lineTo(W * 0.74f, H * 0.56f)
            lineTo(W.toFloat(), H * 0.74f)
            lineTo(W.toFloat(), H.toFloat())
            close()
        },
        paint,
    )
}

private fun page(canvas: Canvas, paint: Paint) {
    canvas.drawColor(Color.rgb(236, 239, 241))
    paint.color = Color.WHITE
    canvas.drawRoundRect(RectF(36f, 6f, W - 36f, H - 6f), 3f, 3f, paint)
    paint.color = Color.rgb(35, 112, 138)
    canvas.drawRect(48f, 18f, 110f, 24f, paint)
    paint.color = Color.rgb(196, 204, 209)
    var y = 36f
    repeat(8) { i ->
        canvas.drawRect(48f, y, if (i % 3 == 2) 120f else W - 48f, y + 3f, paint)
        y += 10f
    }
}

private fun slide(canvas: Canvas, paint: Paint) {
    canvas.drawColor(Color.rgb(29, 42, 48))
    // A pale slate tab, not the live orange: orange means "someone is looking" and must not turn up in a sample file.
    paint.color = Color.rgb(214, 222, 226)
    canvas.drawRect(14f, 14f, 22f, 44f, paint)
    paint.color = Color.WHITE
    canvas.drawRect(32f, 18f, 130f, 28f, paint)
    paint.color = Color.rgb(169, 182, 188)
    canvas.drawRect(32f, 36f, 100f, 42f, paint)
    paint.color = Color.rgb(108, 183, 207)
    canvas.drawRect(32f, 70f, 70f, 126f, paint)
    paint.color = Color.rgb(80, 138, 160)
    canvas.drawRect(78f, 90f, 116f, 126f, paint)
    paint.color = Color.rgb(58, 100, 118)
    canvas.drawRect(124f, 56f, 162f, 126f, paint)
}

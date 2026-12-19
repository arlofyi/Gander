package fyi.arlo.gander.screenshots

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import fyi.arlo.gander.R
import fyi.arlo.gander.ui.preview.LocalPreviewChromeAutoHide
import fyi.arlo.gander.ui.preview.LocalPreviewHero
import fyi.arlo.gander.ui.preview.PreviewHeroSpec
import fyi.arlo.gander.ui.preview.PreviewProgress
import fyi.arlo.gander.ui.preview.PreviewRail
import fyi.arlo.gander.ui.preview.PreviewScaffold
import androidx.compose.ui.res.stringResource
import org.junit.Test

/**
 * The viewer frame as it opens from a thumbnail: the cached thumbnail is the first frame with the
 * progress over it, then the page replaces it, and a few seconds later the bars have faded.
 */
class PreviewShotTest : ScreenshotTest() {
    private val variants = listOf(Variant.PHONE_DARK, Variant.PHONE_LIGHT, Variant.TABLET_DARK)

    @Composable
    private fun Viewer(loaded: Boolean, autoHide: Boolean) {
        val picture = drawThumbnail("Q3 review.pdf").asImageBitmap()
        CompositionLocalProvider(
            LocalPreviewHero provides PreviewHeroSpec("thumb:host:shr_projects:Q3 review.pdf", picture),
            LocalPreviewChromeAutoHide provides autoHide,
        ) {
            PreviewScaffold(
                title = "Q3 review.pdf",
                onBack = {},
                onFetch = {},
                subtitle = "Page 1 of 12",
                footer = {
                    PreviewRail(
                        caption = stringResource(R.string.rail_pages, "studio-pc"),
                        trailing = stringResource(R.string.preview_pinch_hint),
                    )
                },
            ) { padding ->
                Box(Modifier.fillMaxSize().padding(padding), contentAlignment = Alignment.Center) {
                    if (loaded) {
                        Image(picture, contentDescription = null, contentScale = ContentScale.Fit, modifier = Modifier.fillMaxSize())
                    } else {
                        PreviewProgress(stringResource(R.string.preview_rendering, "studio-pc"))
                    }
                }
            }
        }
    }

    @Test
    fun preview() {
        shoot("preview", "first-frame", variants) { Viewer(loaded = false, autoHide = false) }
        shoot("preview", "loaded", variants) { Viewer(loaded = true, autoHide = false) }
        shoot("preview", "bars-faded", variants, settleMillis = 4_500) { Viewer(loaded = true, autoHide = true) }
    }
}

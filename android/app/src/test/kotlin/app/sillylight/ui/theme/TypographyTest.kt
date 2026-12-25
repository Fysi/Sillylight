package app.sillylight.ui.theme

import androidx.compose.material3.Typography
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class TypographyTest {
    @Test fun `emphasized styles are heavier than plain ones`() = with(SillylightTypography) {
        val pairs = listOf(titleLarge to titleLargeEmphasized, titleMedium to titleMediumEmphasized, headlineMedium to headlineMediumEmphasized)
        for ((plain, emphasized) in pairs) {
            assertTrue(checkNotNull(emphasized.fontWeight) > checkNotNull(plain.fontWeight))
        }
    }

    /** When this fails, Material has fixed its default and SillylightTypography can go. */
    @Test fun `Material's own default still has no emphasis`() {
        assertEquals(Typography().titleLarge.fontWeight, Typography().titleLargeEmphasized.fontWeight)
    }
}

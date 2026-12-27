package app.vasyan.android.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

private val VasyanDarkColorScheme = darkColorScheme(
    primary = VasyanColors.AccentPrimary,
    onPrimary = VasyanColors.BtnPrimaryText,
    secondary = VasyanColors.AccentSecondary,
    onSecondary = VasyanColors.BtnPrimaryText,
    background = VasyanColors.AmbientBase,
    onBackground = VasyanColors.TextPrimary,
    surface = VasyanColors.SurfaceGlass,
    onSurface = VasyanColors.TextPrimary,
    surfaceVariant = VasyanColors.BgPanel,
    onSurfaceVariant = VasyanColors.TextSecondary,
    surfaceContainerHigh = VasyanColors.BgElevated,
    outline = Color.Transparent,
    outlineVariant = VasyanColors.BorderAlpha20,
    error = VasyanColors.AccentWarning,
    onError = VasyanColors.BtnPrimaryText
)

@Composable
fun VasyanTheme(
    content: @Composable () -> Unit
) {
    MaterialTheme(
        colorScheme = VasyanDarkColorScheme,
        typography = VasyanTypography,
        shapes = VasyanMaterialShapes,
        content = content
    )
}

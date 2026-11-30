package `fun`.tryliner.android.ui.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import `fun`.tryliner.android.playback.PlaybackPreferences
import `fun`.tryliner.android.playback.PreferredPlatform
import `fun`.tryliner.android.ui.theme.LinerColors
import `fun`.tryliner.android.ui.theme.LinerShapes

@Composable
fun PlaybackSettingsDialog(
    preferences: PlaybackPreferences,
    downloadedCount: Int,
    onTogglePriority: (Boolean) -> Unit,
    onSelectPlatform: (PreferredPlatform) -> Unit,
    onRedownloadAndClearCache: () -> Unit,
    onDismiss: () -> Unit,
) {
    Dialog(onDismissRequest = onDismiss) {
        LinerPanel(
            shape = LinerShapes.Panel,
            containerColor = LinerColors.BgPanel,
            borderColor = Color.Transparent,
            modifier = Modifier.fillMaxWidth()
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp)
            ) {
                Text(
                    text = "Настройки",
                    style = MaterialTheme.typography.titleLarge.copy(fontWeight = FontWeight.Bold),
                    color = LinerColors.TextPrimary
                )

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
                        Text(
                            text = "Приоритет платформы",
                            style = MaterialTheme.typography.bodyLarge.copy(fontWeight = FontWeight.SemiBold),
                            color = LinerColors.TextPrimary
                        )
                        Text(
                            text = if (preferences.hasPlatformPriority) {
                                "Сначала выбранная платформа, затем запасная"
                            } else {
                                "Авто: кто быстрее ответит (YouTube или SoundCloud)"
                            },
                            style = MaterialTheme.typography.bodySmall,
                            color = LinerColors.TextSecondary
                        )
                    }
                    Switch(
                        checked = preferences.hasPlatformPriority,
                        onCheckedChange = onTogglePriority,
                        colors = SwitchDefaults.colors(
                            checkedThumbColor = LinerColors.BtnPrimaryText,
                            checkedTrackColor = LinerColors.BtnPrimaryBg,
                            uncheckedThumbColor = LinerColors.TextSecondary,
                            uncheckedTrackColor = LinerColors.FillStrong,
                            uncheckedBorderColor = Color.Transparent
                        )
                    )
                }

                if (preferences.hasPlatformPriority) {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(
                            text = "Предпочитаемая платформа",
                            style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.Medium),
                            color = LinerColors.TextSecondary
                        )
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            PreferredPlatform.entries.forEach { platform ->
                                val selected = preferences.preferredPlatform == platform
                                Surface(
                                    onClick = { onSelectPlatform(platform) },
                                    shape = LinerShapes.Pill,
                                    color = if (selected) LinerColors.BtnPrimaryBg else LinerColors.Fill,
                                    modifier = Modifier.weight(1f)
                                ) {
                                    Box(
                                        modifier = Modifier.padding(vertical = 10.dp),
                                        contentAlignment = Alignment.Center
                                    ) {
                                        Text(
                                            text = platform.label,
                                            style = MaterialTheme.typography.labelLarge.copy(
                                                fontWeight = FontWeight.SemiBold
                                            ),
                                            color = if (selected) LinerColors.BtnPrimaryText else LinerColors.TextPrimary
                                        )
                                    }
                                }
                            }
                        }
                    }
                }

                Button(
                    onClick = onRedownloadAndClearCache,
                    shape = LinerShapes.Pill,
                    colors = ButtonDefaults.buttonColors(
                        containerColor = LinerColors.FillHover,
                        contentColor = LinerColors.TextPrimary
                    ),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(
                        text = if (downloadedCount > 0) {
                            "Перекачать загрузки ($downloadedCount) и очистить кэш"
                        } else {
                            "Очистить кэш потоков"
                        },
                        style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.SemiBold)
                    )
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.End
                ) {
                    TextButton(onClick = onDismiss) {
                        Text("Готово", color = LinerColors.TextSecondary)
                    }
                }
            }
        }
    }
}

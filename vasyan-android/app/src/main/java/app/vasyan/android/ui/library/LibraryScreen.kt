package app.vasyan.android.ui.library

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Logout
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.CreateNewFolder
import androidx.compose.material.icons.rounded.DownloadForOffline
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.History
import androidx.compose.material.icons.rounded.SystemUpdateAlt
import androidx.compose.material.icons.rounded.WifiOff
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.PullToRefreshDefaults
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.vasyan.android.core.model.UserPlaylist
import app.vasyan.android.playback.TrackDownloadState
import app.vasyan.android.ui.components.PlaybackSettingsDialog
import app.vasyan.android.ui.components.VasyanTopActionsCapsule
import app.vasyan.android.ui.theme.VasyanColors
import app.vasyan.android.ui.theme.VasyanMotion
import app.vasyan.android.ui.theme.VasyanShapes
import app.vasyan.android.ui.theme.pressScale
import app.vasyan.android.ui.theme.rememberReducedMotion
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map

private const val PLAYLIST_TITLE_MAX_LENGTH = 40

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LibraryScreen(
    viewModel: LibraryViewModel,
    onOpenLikedTracks: () -> Unit,
    onOpenPlaylist: (String) -> Unit,
    onOpenDeviceTracks: () -> Unit = {},
    onOpenHistory: () -> Unit = {},
    onOpenOfflineMix: () -> Unit = {},
    onOpenImportPlaylist: () -> Unit = {},
    bottomContentPadding: PaddingValues = PaddingValues(0.dp)
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val downloadedTracks by viewModel.downloadedTracks.collectAsStateWithLifecycle()
    val downloadStates by viewModel.downloadStates.collectAsStateWithLifecycle()
    val playbackPrefs by viewModel.playbackPreferences.collectAsStateWithLifecycle()
    val session by viewModel.session.collectAsStateWithLifecycle()
    val remoteState by viewModel.remoteState.collectAsStateWithLifecycle()
    val isLocalSlave by viewModel.isLocalSlave.collectAsStateWithLifecycle()
    val currentTrackId by remember(viewModel) {
        viewModel.playbackState.map { it.currentTrack?.id }.distinctUntilChanged()
    }.collectAsStateWithLifecycle(initialValue = viewModel.playbackState.value.currentTrack?.id)

    val activeRemote = remoteState?.takeIf { !isLocalSlave && (it.isPlaying || it.isSlave || it.track != null) }
    val downloadingCount = remember(downloadStates) {
        downloadStates.values.count { it is TrackDownloadState.Downloading }
    }

    var isSettingsOpen by rememberSaveable { mutableStateOf(false) }
    var isDevicesDialogOpen by rememberSaveable { mutableStateOf(false) }

    val context = LocalContext.current
    val haptics = LocalHapticFeedback.current
    val statusBarTop = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val pullRefreshState = rememberPullToRefreshState()
    val isRefreshing = state.isLoading && (state.playlists.isNotEmpty() || state.likedTracks.isNotEmpty())

    val audioPicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenMultipleDocuments()
    ) { uris ->
        if (uris.isNotEmpty()) {
            viewModel.importLocalAudioUris(context, uris)
        }
    }

    PullToRefreshBox(
        isRefreshing = isRefreshing,
        onRefresh = {
            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
            viewModel.refresh()
        },
        state = pullRefreshState,
        indicator = {
            PullToRefreshDefaults.Indicator(
                state = pullRefreshState,
                isRefreshing = isRefreshing,
                containerColor = VasyanColors.BgElevated,
                color = VasyanColors.TextPrimary,
                modifier = Modifier
                    .align(Alignment.TopCenter)
                    .padding(top = statusBarTop + 8.dp)
            )
        },
        modifier = Modifier.fillMaxSize()
    ) {
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(
                top = statusBarTop + 10.dp,
                bottom = (bottomContentPadding.calculateBottomPadding() + 28.dp).coerceAtLeast(152.dp)
            ),
            verticalArrangement = Arrangement.spacedBy(18.dp)
        ) {
            // Transparent scrollable header matching HomeScreen & iOS Shelf.swift
            item(key = "library_header") {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 18.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Text(
                        text = "Медиатека",
                        style = MaterialTheme.typography.headlineMedium.copy(
                            fontSize = 30.sp,
                            fontWeight = FontWeight.Bold
                        ),
                        color = VasyanColors.TextPrimary
                    )
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        VasyanTopActionsCapsule(
                            user = session?.user,
                            connectedDeviceName = activeRemote?.deviceName,
                            onDevicesClick = { isDevicesDialogOpen = true },
                            onProfileClick = { isSettingsOpen = true }
                        )
                        IconButton(
                            onClick = {
                                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                viewModel.logout()
                            },
                            modifier = Modifier.size(36.dp)
                        ) {
                            Icon(
                                imageVector = Icons.AutoMirrored.Rounded.Logout,
                                contentDescription = "Выйти",
                                tint = Color.White.copy(alpha = 0.72f),
                                modifier = Modifier.size(19.dp)
                            )
                        }
                    }
                }
            }

            // 2 glass tiles: "Избранное" & "На устройстве"
            item(key = "library_tiles") {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 18.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp)
                ) {
                    LibraryTile(
                        title = "Избранное",
                        icon = Icons.Rounded.Favorite,
                        caption = "Треков · ${state.likedTracksCount}",
                        onClick = onOpenLikedTracks,
                        modifier = Modifier.weight(1f)
                    )
                    LibraryTile(
                        title = "На устройстве",
                        icon = Icons.Rounded.DownloadForOffline,
                        caption = "Треков · ${downloadedTracks.size}",
                        onClick = onOpenDeviceTracks,
                        modifier = Modifier.weight(1f)
                    )
                }
            }

            if (state.importStatus != null || state.isImportingFiles) {
                item(key = "import_status") {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 18.dp)
                            .clip(RoundedCornerShape(14.dp))
                            .background(Color.White.copy(alpha = 0.07f))
                            .padding(horizontal = 14.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp)
                    ) {
                        if (state.isImportingFiles) {
                            CircularProgressIndicator(
                                color = VasyanColors.MintAccent,
                                strokeWidth = 2.dp,
                                modifier = Modifier.size(16.dp)
                            )
                        }
                        Text(
                            text = state.importStatus.orEmpty(),
                            style = MaterialTheme.typography.bodySmall,
                            color = VasyanColors.TextSecondary,
                            modifier = Modifier.weight(1f)
                        )
                        if (!state.isImportingFiles) {
                            TextButton(onClick = viewModel::clearImportStatus) {
                                Text("ОК", color = VasyanColors.MintAccent)
                            }
                        }
                    }
                }
            }

            // Active download queue banner (iOS Shelf.swift:51-58)
            if (downloadingCount > 0) {
                item(key = "download_banner") {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 18.dp)
                            .clip(RoundedCornerShape(16.dp))
                            .background(Color.White.copy(alpha = 0.07f))
                            .padding(horizontal = 14.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp)
                    ) {
                        CircularProgressIndicator(
                            color = VasyanColors.MintAccent,
                            strokeWidth = 2.dp,
                            modifier = Modifier.size(16.dp)
                        )
                        Text(
                            text = "Загрузка · $downloadingCount",
                            style = MaterialTheme.typography.bodySmall.copy(fontWeight = FontWeight.Medium),
                            color = VasyanColors.TextPrimary,
                            modifier = Modifier.weight(1f)
                        )
                        TextButton(onClick = viewModel::stopDownloadBatch) {
                            Text("Стоп", color = VasyanColors.MintAccent)
                        }
                    }
                }
            }

            // Glass shortcuts panel (iOS Shelf.swift:59-69)
            item(key = "shortcuts_panel") {
                Surface(
                    shape = RoundedCornerShape(21.dp),
                    color = Color.White.copy(alpha = 0.07f),
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 18.dp)
                ) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 16.dp, vertical = 4.dp)
                    ) {
                        ShortcutRow(
                            title = "История",
                            icon = Icons.Rounded.History,
                            onClick = onOpenHistory
                        )
                        ShortcutDivider()
                        ShortcutRow(
                            title = "Офлайн-микс",
                            icon = Icons.Rounded.WifiOff,
                            onClick = onOpenOfflineMix
                        )
                        ShortcutDivider()
                        ShortcutRow(
                            title = "Импорт плейлиста",
                            icon = Icons.Rounded.SystemUpdateAlt,
                            onClick = onOpenImportPlaylist
                        )
                        ShortcutDivider()
                        ShortcutRow(
                            title = "Добавить из Файлов",
                            icon = Icons.Rounded.CreateNewFolder,
                            onClick = { audioPicker.launch(arrayOf("audio/*")) }
                        )
                    }
                }
            }

            // "Плейлисты" header + "+" button (iOS Shelf.swift:71-76)
            item(key = "playlists_header") {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 18.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Text(
                        text = "Плейлисты",
                        style = MaterialTheme.typography.titleLarge.copy(fontWeight = FontWeight.Bold),
                        color = VasyanColors.TextPrimary
                    )
                    val addInteraction = remember { MutableInteractionSource() }
                    Surface(
                        onClick = {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            viewModel.openCreatePlaylistDialog()
                        },
                        interactionSource = addInteraction,
                        shape = CircleShape,
                        color = Color.White.copy(alpha = 0.14f),
                        modifier = Modifier
                            .size(34.dp)
                            .pressScale(addInteraction)
                    ) {
                        Box(contentAlignment = Alignment.Center) {
                            Icon(
                                imageVector = Icons.Rounded.Add,
                                contentDescription = "Создать плейлист",
                                tint = Color.White,
                                modifier = Modifier.size(20.dp)
                            )
                        }
                    }
                }
            }

            if (state.errorMessage != null && state.playlists.isEmpty()) {
                item(key = "playlists_error") {
                    Text(
                        text = state.errorMessage.orEmpty(),
                        style = MaterialTheme.typography.bodySmall,
                        color = VasyanColors.TextSecondary,
                        modifier = Modifier.padding(horizontal = 18.dp)
                    )
                }
            } else if (state.playlists.isEmpty() && !state.isLoading) {
                item(key = "playlists_empty") {
                    Box(modifier = Modifier.padding(horizontal = 18.dp)) {
                        Surface(
                            onClick = viewModel::openCreatePlaylistDialog,
                            shape = CircleShape,
                            color = Color.White.copy(alpha = 0.10f)
                        ) {
                            Text(
                                text = "Создать первый плейлист",
                                style = MaterialTheme.typography.labelLarge,
                                color = VasyanColors.TextPrimary,
                                modifier = Modifier.padding(horizontal = 18.dp, vertical = 10.dp)
                            )
                        }
                    }
                }
            } else {
                val rows = state.playlists.chunked(2)
                items(
                    count = rows.size,
                    key = { rowIndex -> "pl_row_${rowIndex}_${rows[rowIndex].first().id}" }
                ) { rowIndex ->
                    val pair = rows[rowIndex]
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 18.dp),
                        horizontalArrangement = Arrangement.spacedBy(14.dp)
                    ) {
                        pair.forEach { playlist ->
                            PlaylistGridCard(
                                playlist = playlist,
                                onClick = { onOpenPlaylist(playlist.id) },
                                modifier = Modifier.weight(1f)
                            )
                        }
                        if (pair.size == 1) {
                            Spacer(modifier = Modifier.weight(1f))
                        }
                    }
                }
            }

            // "Добавлено на устройство" CoverRail (iOS Shelf.swift:95)
            if (downloadedTracks.isNotEmpty()) {
                item(key = "device_rail") {
                    LibraryCoverRail(
                        title = "Добавлено на устройство",
                        tracks = downloadedTracks,
                        currentTrackId = currentTrackId,
                        onHeaderClick = onOpenDeviceTracks,
                        onTrackClick = { idx -> viewModel.playDownloaded(idx) }
                    )
                }
            }

            // Footer caption (iOS Shelf.swift:96-97)
            item(key = "library_footer") {
                Text(
                    text = "Загрузки и файлы видны всем аккаунтам на этом устройстве.",
                    style = MaterialTheme.typography.labelSmall,
                    color = VasyanColors.TextSecondary,
                    modifier = Modifier.padding(horizontal = 18.dp, vertical = 4.dp)
                )
            }
        }
    }

    if (state.isCreatePlaylistDialogOpen) {
        CreatePlaylistDialog(
            isCreating = state.isCreatingPlaylist,
            errorMessage = state.createPlaylistError,
            onDismiss = viewModel::dismissCreatePlaylistDialog,
            onCreate = viewModel::createPlaylist
        )
    }

    if (isSettingsOpen) {
        PlaybackSettingsDialog(
            preferences = playbackPrefs,
            downloadedCount = downloadedTracks.size,
            onTogglePriority = viewModel::setHasPlatformPriority,
            onSelectPlatform = viewModel::setPreferredPlatform,
            onRedownloadAndClearCache = viewModel::redownloadAllAndClearCache,
            onDismiss = { isSettingsOpen = false }
        )
    }

    if (isDevicesDialogOpen) {
        AlertDialog(
            onDismissRequest = { isDevicesDialogOpen = false },
            containerColor = Color(0xFF171B24),
            title = { Text("Устройства", color = Color.White) },
            text = {
                val peerName = activeRemote?.deviceName
                Text(
                    text = if (!peerName.isNullOrBlank()) {
                        "Подключено к: $peerName"
                    } else {
                        "Устройства в локальной сети появятся автоматически."
                    },
                    color = VasyanColors.TextSecondary
                )
            },
            confirmButton = {
                TextButton(onClick = { isDevicesDialogOpen = false }) {
                    Text("Закрыть", color = VasyanColors.MintAccent)
                }
            }
        )
    }
}

@Composable
private fun ShortcutRow(
    title: String,
    icon: ImageVector,
    onClick: () -> Unit
) {
    val interactionSource = remember { MutableInteractionSource() }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(52.dp)
            .pressScale(interactionSource, targetScale = 0.98f)
            .clickable(
                interactionSource = interactionSource,
                indication = null,
                onClick = onClick
            ),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = Color.White.copy(alpha = 0.92f),
            modifier = Modifier.size(22.dp)
        )
        Text(
            text = title,
            style = MaterialTheme.typography.bodyLarge,
            color = VasyanColors.TextPrimary,
            modifier = Modifier.weight(1f)
        )
        Icon(
            imageVector = Icons.Rounded.ChevronRight,
            contentDescription = null,
            tint = Color.White.copy(alpha = 0.4f),
            modifier = Modifier.size(18.dp)
        )
    }
}

@Composable
private fun ShortcutDivider() {
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(0.5.dp)
            .background(Color.White.copy(alpha = 0.08f))
    )
}

@Composable
private fun PlaylistGridCard(
    playlist: UserPlaylist,
    onClick: () -> Unit,
    modifier: Modifier = Modifier
) {
    val interactionSource = remember { MutableInteractionSource() }
    Column(
        modifier = modifier
            .pressScale(interactionSource, targetScale = 0.96f)
            .clickable(
                interactionSource = interactionSource,
                indication = null,
                onClick = onClick
            ),
        verticalArrangement = Arrangement.spacedBy(4.dp)
    ) {
        PlaylistMosaic(
            coverUrls = playlist.coverUrls,
            contentDescription = playlist.title,
            cornerRadius = 15.dp,
            modifier = Modifier
                .fillMaxWidth()
                .padding(bottom = 4.dp)
        )
        Text(
            text = playlist.title,
            style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.Bold),
            color = VasyanColors.TextPrimary,
            softWrap = true,
            maxLines = 2
        )
        Text(
            text = "Треков · ${playlist.trackCount ?: 0}",
            style = MaterialTheme.typography.labelSmall,
            color = VasyanColors.TextSecondary,
            maxLines = 1
        )
    }
}

@Composable
private fun CreatePlaylistDialog(
    isCreating: Boolean,
    errorMessage: String?,
    onDismiss: () -> Unit,
    onCreate: (title: String, description: String?) -> Unit
) {
    var title by rememberSaveable { mutableStateOf("") }
    var description by rememberSaveable { mutableStateOf("") }
    val reducedMotion = rememberReducedMotion()

    Dialog(onDismissRequest = onDismiss) {
        Surface(
            shape = VasyanShapes.Panel,
            color = Color(0xFF14161C),
            modifier = Modifier.fillMaxWidth()
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(20.dp)
                    .animateContentSize(
                        animationSpec = if (reducedMotion) tween(0) else VasyanMotion.appleDefaultSpring()
                    )
            ) {
                Text(
                    text = "Новый плейлист",
                    style = MaterialTheme.typography.titleLarge.copy(fontWeight = FontWeight.Bold),
                    color = VasyanColors.TextPrimary
                )
                Spacer(modifier = Modifier.height(4.dp))
                Text(
                    text = "Создать свой плейлист",
                    style = MaterialTheme.typography.bodySmall,
                    color = VasyanColors.TextSecondary
                )

                Spacer(modifier = Modifier.height(16.dp))

                val fieldColors = OutlinedTextFieldDefaults.colors(
                    focusedBorderColor = Color.Transparent,
                    unfocusedBorderColor = Color.Transparent,
                    disabledBorderColor = Color.Transparent,
                    focusedContainerColor = Color.White.copy(alpha = 0.08f),
                    unfocusedContainerColor = Color.White.copy(alpha = 0.08f),
                    disabledContainerColor = Color.White.copy(alpha = 0.05f),
                    focusedTextColor = VasyanColors.TextPrimary,
                    unfocusedTextColor = VasyanColors.TextPrimary,
                    disabledTextColor = VasyanColors.TextSecondary,
                    cursorColor = Color.White
                )

                OutlinedTextField(
                    value = title,
                    onValueChange = { next ->
                        if (next.length <= PLAYLIST_TITLE_MAX_LENGTH) {
                            title = next
                        }
                    },
                    placeholder = {
                        Text(
                            text = "Название плейлиста",
                            color = Color.White.copy(alpha = 0.45f)
                        )
                    },
                    trailingIcon = {
                        Text(
                            text = "${title.length}/$PLAYLIST_TITLE_MAX_LENGTH",
                            style = MaterialTheme.typography.labelSmall,
                            color = VasyanColors.TextTertiary,
                            modifier = Modifier.padding(end = 10.dp)
                        )
                    },
                    singleLine = true,
                    enabled = !isCreating,
                    shape = VasyanShapes.Item,
                    colors = fieldColors,
                    modifier = Modifier.fillMaxWidth()
                )

                Spacer(modifier = Modifier.height(10.dp))

                OutlinedTextField(
                    value = description,
                    onValueChange = { next ->
                        if (next.length <= 300) {
                            description = next
                        }
                    },
                    placeholder = {
                        Text(
                            text = "Описание (необязательно)",
                            color = Color.White.copy(alpha = 0.45f)
                        )
                    },
                    minLines = 2,
                    maxLines = 3,
                    enabled = !isCreating,
                    shape = VasyanShapes.Item,
                    colors = fieldColors,
                    modifier = Modifier.fillMaxWidth()
                )

                if (!errorMessage.isNullOrBlank()) {
                    Spacer(modifier = Modifier.height(10.dp))
                    Text(
                        text = errorMessage,
                        style = MaterialTheme.typography.bodySmall,
                        color = VasyanColors.AccentWarning
                    )
                }

                Spacer(modifier = Modifier.height(18.dp))

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.End,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    TextButton(
                        onClick = onDismiss,
                        enabled = !isCreating
                    ) {
                        Text(
                            text = "Отмена",
                            color = VasyanColors.TextSecondary
                        )
                    }
                    Spacer(modifier = Modifier.width(8.dp))
                    Button(
                        onClick = { onCreate(title, description) },
                        enabled = !isCreating && title.trim().isNotEmpty(),
                        shape = CircleShape,
                        colors = ButtonDefaults.buttonColors(
                            containerColor = VasyanColors.BtnPrimaryBg,
                            contentColor = VasyanColors.BtnPrimaryText,
                            disabledContainerColor = Color.White.copy(alpha = 0.16f),
                            disabledContentColor = Color.White.copy(alpha = 0.45f)
                        )
                    ) {
                        if (isCreating) {
                            CircularProgressIndicator(
                                color = VasyanColors.BtnPrimaryText,
                                strokeWidth = 2.dp,
                                modifier = Modifier.size(16.dp)
                            )
                        } else {
                            Text(
                                text = "Создать",
                                style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.SemiBold)
                            )
                        }
                    }
                }
            }
        }
    }
}

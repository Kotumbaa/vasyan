package app.vasyan.android.ui

import android.app.Activity
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import app.vasyan.android.core.model.Track
import app.vasyan.android.ui.components.LocalAppHazeState
import app.vasyan.android.ui.components.LocalTrackMenuOpener
import app.vasyan.android.ui.components.TrackActionSheet
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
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
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import com.wexpa.liquidglass.Glass
import com.wexpa.liquidglass.GlassTabBar
import com.wexpa.liquidglass.GlassTabBarStyle
import com.wexpa.liquidglass.LiquidGlassTheme
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.layout.size
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.HazeStyle
import dev.chrisbanes.haze.HazeTint
import dev.chrisbanes.haze.hazeEffect
import dev.chrisbanes.haze.hazeSource
import app.vasyan.android.R
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation.NavController
import androidx.navigation.NavDestination
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import app.vasyan.android.AppContainer
import app.vasyan.android.ui.artist.ArtistScreen
import app.vasyan.android.ui.artist.ArtistViewModel
import app.vasyan.android.ui.components.AtmosphericBackdrop
import app.vasyan.android.ui.components.HumanCheckDialog
import app.vasyan.android.ui.components.LocalTrackDownloads
import app.vasyan.android.ui.components.UpdateAvailableDialog
import app.vasyan.android.ui.components.liquidGlassSurface
import app.vasyan.android.ui.home.HomeScreen
import app.vasyan.android.ui.home.HomeViewModel
import app.vasyan.android.ui.library.DeviceTracksScreen
import app.vasyan.android.ui.library.HistoryScreen
import app.vasyan.android.ui.library.ImportPlaylistScreen
import app.vasyan.android.ui.library.LibraryScreen
import app.vasyan.android.ui.library.LibraryViewModel
import app.vasyan.android.ui.library.OfflineMixScreen
import app.vasyan.android.ui.login.LoginScreen
import app.vasyan.android.ui.login.LoginViewModel
import app.vasyan.android.ui.player.MiniPlayerBar
import app.vasyan.android.ui.player.NowPlayingScreen
import app.vasyan.android.ui.playlist.ALBUM_PLAYLIST_PREFIX
import app.vasyan.android.ui.playlist.CATALOG_PLAYLIST_PREFIX
import app.vasyan.android.ui.playlist.DAILY_MIX_PREFIX
import app.vasyan.android.ui.playlist.LIKED_PLAYLIST_ID
import app.vasyan.android.ui.playlist.PlaylistDetailScreen
import app.vasyan.android.ui.playlist.PlaylistDetailViewModel
import app.vasyan.android.ui.search.SearchScreen
import app.vasyan.android.ui.search.SearchViewModel
import app.vasyan.android.ui.theme.VasyanColors
import app.vasyan.android.ui.theme.VasyanMotion
import app.vasyan.android.ui.theme.LocalReducedMotion
import app.vasyan.android.ui.theme.pressScale
import app.vasyan.android.ui.theme.rememberReducedMotion

object VasyanRoutes {
    const val TAB_HOME = "tab_home"
    const val TAB_SEARCH = "tab_search"
    const val TAB_LIBRARY = "tab_library"

    const val HOME = "home"
    const val LIBRARY = "library"
    const val SEARCH = "search"

    const val LIBRARY_HISTORY = "library/history"
    const val LIBRARY_OFFLINE_MIX = "library/offline_mix"
    const val LIBRARY_DEVICE = "library/device"
    const val LIBRARY_IMPORT = "library/import"
    const val SEARCH_IMPORT = "search/import"

    fun playlistRoutePattern(tabPrefix: String): String = "$tabPrefix/playlist/{playlistId}"
    fun artistRoutePattern(tabPrefix: String): String = "$tabPrefix/artist/{artistId}"

    fun playlistDetail(tabPrefix: String, playlistId: String): String =
        "$tabPrefix/playlist/${Uri.encode(playlistId)}"
    fun albumDetail(tabPrefix: String, albumId: String): String =
        playlistDetail(tabPrefix, "$ALBUM_PLAYLIST_PREFIX$albumId")
    fun catalogPlaylistDetail(tabPrefix: String, playlistId: String): String =
        playlistDetail(tabPrefix, "$CATALOG_PLAYLIST_PREFIX$playlistId")
    fun dailyMixDetail(tabPrefix: String, mixId: String): String =
        playlistDetail(tabPrefix, "$DAILY_MIX_PREFIX$mixId")
    fun artistDetail(tabPrefix: String, artistId: String): String =
        "$tabPrefix/artist/${Uri.encode(artistId)}"
}

@Composable
fun VasyanApp(container: AppContainer) {
    CompositionLocalProvider(LocalTrackDownloads provides container.downloadManager) {
        VasyanAppContent(container)
    }
}

@Composable
private fun VasyanAppContent(container: AppContainer) {
    val session by container.sessionStorage.sessionFlow.collectAsStateWithLifecycle()
    val pendingHumanCheck by container.pendingHumanCheck.collectAsStateWithLifecycle()
    val availableUpdate by container.availableUpdate.collectAsStateWithLifecycle()

    if (session == null) {
        val loginViewModel: LoginViewModel = viewModel(
            factory = LoginViewModel.Factory(container.apiClient)
        )
        LoginScreen(viewModel = loginViewModel)
    } else {
        val homeNavController = rememberNavController()
        val libraryNavController = rememberNavController()
        val searchNavController = rememberNavController()
        var selectedTabIndex by rememberSaveable { mutableIntStateOf(0) }
        // Bitmask of mounted tabs: bit 0 = Home, bit 1 = Library, bit 2 = Search.
        // Home mounts immediately; Library and Search pre-warm gently after startup and stay alive forever.
        var mountedTabMask by rememberSaveable { mutableIntStateOf(1) }
        LaunchedEffect(Unit) {
            delay(650L)
            mountedTabMask = mountedTabMask or (1 shl 1)
            delay(350L)
            mountedTabMask = mountedTabMask or (1 shl 2)
        }

        val activeNavController = when (selectedTabIndex) {
            0 -> homeNavController
            1 -> libraryNavController
            else -> searchNavController
        }
        val activeTabPrefix = when (selectedTabIndex) {
            0 -> VasyanRoutes.TAB_HOME
            1 -> VasyanRoutes.TAB_LIBRARY
            else -> VasyanRoutes.TAB_SEARCH
        }

        var homeCanGoBack by remember { mutableStateOf(false) }
        var libraryCanGoBack by remember { mutableStateOf(false) }
        var searchCanGoBack by remember { mutableStateOf(false) }
        DisposableEffect(homeNavController, libraryNavController, searchNavController) {
            val homeListener = NavController.OnDestinationChangedListener { c, _, _ ->
                homeCanGoBack = c.previousBackStackEntry != null
            }
            val libraryListener = NavController.OnDestinationChangedListener { c, _, _ ->
                libraryCanGoBack = c.previousBackStackEntry != null
            }
            val searchListener = NavController.OnDestinationChangedListener { c, _, _ ->
                searchCanGoBack = c.previousBackStackEntry != null
            }
            homeNavController.addOnDestinationChangedListener(homeListener)
            libraryNavController.addOnDestinationChangedListener(libraryListener)
            searchNavController.addOnDestinationChangedListener(searchListener)
            onDispose {
                homeNavController.removeOnDestinationChangedListener(homeListener)
                libraryNavController.removeOnDestinationChangedListener(libraryListener)
                searchNavController.removeOnDestinationChangedListener(searchListener)
            }
        }
        val activeCanGoBack = when (selectedTabIndex) {
            0 -> homeCanGoBack
            1 -> libraryCanGoBack
            else -> searchCanGoBack
        }
        val anyTabCanGoBack = homeCanGoBack || libraryCanGoBack || searchCanGoBack
        val context = LocalContext.current
        val reducedMotion = rememberReducedMotion()

        val currentTrack by remember(container) {
            container.playerController.state.map { it.currentTrack }.distinctUntilChanged()
        }.collectAsStateWithLifecycle(initialValue = container.playerController.state.value.currentTrack)
        val remoteState by container.lanConnectManager.remoteState.collectAsStateWithLifecycle()
        val isLocalSlave by container.lanConnectManager.isLocalSlave.collectAsStateWithLifecycle()
        val likedIds by container.likedTrackIds.collectAsStateWithLifecycle()
        var isNowPlayingOpen by rememberSaveable { mutableStateOf(false) }
        var menuTrack by remember { mutableStateOf<Track?>(null) }
        val tabBarStyle = remember { GlassTabBarStyle.Calm(dark = true) }
        val haptics = LocalHapticFeedback.current
        val bottomBarHazeState = remember { HazeState() }

        val isCurrentTrackLiked = currentTrack != null && likedIds.contains(currentTrack!!.id)
        val activeRemote = remoteState?.takeIf { remote ->
            remote.track != null && !isLocalSlave && (remote.isSlave || remote.isPlaying)
        }

        val activeCoverUrl = currentTrack?.cover?.url
            ?: currentTrack?.cover?.fallbackUrl
            ?: activeRemote?.track?.coverUrl

        val hasPlayableTrack = currentTrack != null || activeRemote?.track != null
        val sheetProgress = remember { Animatable(1f) } // 0f = open, 1f = closed
        val scope = rememberCoroutineScope()
        val density = LocalDensity.current
        val screenHeightPx = with(density) { LocalConfiguration.current.screenHeightDp.dp.toPx().coerceAtLeast(1f) }

        LaunchedEffect(isNowPlayingOpen, hasPlayableTrack, reducedMotion) {
            val target = if (isNowPlayingOpen && hasPlayableTrack) 0f else 1f
            if (reducedMotion) {
                sheetProgress.snapTo(target)
            } else {
                sheetProgress.animateTo(
                    targetValue = target,
                    animationSpec = if (target == 0f) {
                        VasyanMotion.appleMomentumSpring()
                    } else {
                        VasyanMotion.appleDefaultSpring()
                    }
                )
            }
        }

        val isSheetMounted by remember {
            derivedStateOf { sheetProgress.value < 0.998f }
        }
        val trackMenuOpener = remember { { track: Track -> menuTrack = track } }
        val showMiniPlayer = currentTrack != null || activeRemote != null
        var retainedRemoteState by remember { mutableStateOf(activeRemote) }
        if (activeRemote != null) {
            retainedRemoteState = activeRemote
        }
        val navBarBottomInset = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
        val settledBottomPadding = navBarBottomInset + if (showMiniPlayer) 144.dp else 80.dp
        val onRemoteToggle = remember(container) { { container.lanConnectManager.sendCommand("toggle") } }
        val onRemotePrev = remember(container) { { container.lanConnectManager.sendCommand("prev") } }
        val onRemoteNext = remember(container) { { container.lanConnectManager.sendCommand("next") } }
        val onPlayOnPhone = remember(container) { { container.lanConnectManager.handoffToPhone() } }

        CompositionLocalProvider(
            LocalTrackMenuOpener provides trackMenuOpener,
            LocalAppHazeState provides bottomBarHazeState,
            LocalReducedMotion provides reducedMotion
        ) {
        Box(modifier = Modifier.fillMaxSize()) {
        // Layer 1: Main Shell inside its own LiquidGlassTheme so bottom capsules never bleed above NowPlayingScreen
        LiquidGlassTheme(
            dark = true,
            background = VasyanColors.AmbientBase,
            glass = Glass.Regular,
            renderScale = 0.65f
        ) {
        AtmosphericBackdrop(
            modifier = Modifier.fillMaxSize(),
            coverUrl = activeCoverUrl
        ) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .graphicsLayer {
                        val openFactor = (1f - sheetProgress.value).coerceIn(0f, 1f)
                        val bgScale = 1f - 0.055f * openFactor
                        scaleX = bgScale
                        scaleY = bgScale
                        alpha = 1f - 0.25f * openFactor
                        shape = RoundedCornerShape((18f * openFactor).dp)
                        clip = openFactor > 0.002f
                    }
            ) {
                KeepAliveTabDeck(
                    selectedIndex = selectedTabIndex,
                    mountedMask = mountedTabMask,
                    modifier = Modifier.fillMaxSize()
                ) { tab ->
                    when (tab) {
                        0 -> TabNavHost(
                            navController = homeNavController,
                            startDestination = VasyanRoutes.HOME,
                            reducedMotion = reducedMotion
                        ) {
                            composable(VasyanRoutes.HOME) {
                                val homeViewModel: HomeViewModel = viewModel(
                                    factory = HomeViewModel.Factory(container)
                                )
                                HomeScreen(
                                    viewModel = homeViewModel,
                                    onOpenDailyMix = { mix ->
                                        homeNavController.navigate(VasyanRoutes.dailyMixDetail(VasyanRoutes.TAB_HOME, mix.id))
                                    },
                                    onOpenLikedTracks = {
                                        homeNavController.navigate(VasyanRoutes.playlistDetail(VasyanRoutes.TAB_HOME, LIKED_PLAYLIST_ID))
                                    },
                                    bottomContentPadding = PaddingValues(bottom = settledBottomPadding)
                                )
                            }
                            addTabDetailDestinations(
                                tabPrefix = VasyanRoutes.TAB_HOME,
                                navController = homeNavController,
                                container = container,
                                reducedMotion = reducedMotion,
                                bottomPadding = settledBottomPadding
                            )
                        }
                        1 -> TabNavHost(
                            navController = libraryNavController,
                            startDestination = VasyanRoutes.LIBRARY,
                            reducedMotion = reducedMotion
                        ) {
                            composable(VasyanRoutes.LIBRARY) {
                                val libraryViewModel: LibraryViewModel = viewModel(
                                    factory = LibraryViewModel.Factory(container)
                                )
                                LibraryScreen(
                                    viewModel = libraryViewModel,
                                    onOpenLikedTracks = {
                                        libraryNavController.navigate(VasyanRoutes.playlistDetail(VasyanRoutes.TAB_LIBRARY, LIKED_PLAYLIST_ID))
                                    },
                                    onOpenPlaylist = { playlistId ->
                                        libraryNavController.navigate(VasyanRoutes.playlistDetail(VasyanRoutes.TAB_LIBRARY, playlistId))
                                    },
                                    onOpenDeviceTracks = {
                                        libraryNavController.navigate(VasyanRoutes.LIBRARY_DEVICE)
                                    },
                                    onOpenHistory = {
                                        libraryNavController.navigate(VasyanRoutes.LIBRARY_HISTORY)
                                    },
                                    onOpenOfflineMix = {
                                        libraryNavController.navigate(VasyanRoutes.LIBRARY_OFFLINE_MIX)
                                    },
                                    onOpenImportPlaylist = {
                                        libraryNavController.navigate(VasyanRoutes.LIBRARY_IMPORT)
                                    },
                                    bottomContentPadding = PaddingValues(bottom = settledBottomPadding)
                                )
                            }
                            composable(VasyanRoutes.LIBRARY_HISTORY) {
                                HistoryScreen(
                                    container = container,
                                    onBack = { libraryNavController.popBackStack() },
                                    bottomContentPadding = PaddingValues(bottom = settledBottomPadding)
                                )
                            }
                            composable(VasyanRoutes.LIBRARY_OFFLINE_MIX) {
                                OfflineMixScreen(
                                    container = container,
                                    onBack = { libraryNavController.popBackStack() },
                                    bottomContentPadding = PaddingValues(bottom = settledBottomPadding)
                                )
                            }
                            composable(VasyanRoutes.LIBRARY_DEVICE) {
                                DeviceTracksScreen(
                                    container = container,
                                    onBack = { libraryNavController.popBackStack() },
                                    bottomContentPadding = PaddingValues(bottom = settledBottomPadding)
                                )
                            }
                            composable(VasyanRoutes.LIBRARY_IMPORT) {
                                ImportPlaylistScreen(
                                    container = container,
                                    onBack = { libraryNavController.popBackStack() },
                                    bottomContentPadding = PaddingValues(bottom = settledBottomPadding)
                                )
                            }
                            addTabDetailDestinations(
                                tabPrefix = VasyanRoutes.TAB_LIBRARY,
                                navController = libraryNavController,
                                container = container,
                                reducedMotion = reducedMotion,
                                bottomPadding = settledBottomPadding
                            )
                        }
                        else -> TabNavHost(
                            navController = searchNavController,
                            startDestination = VasyanRoutes.SEARCH,
                            reducedMotion = reducedMotion
                        ) {
                            composable(VasyanRoutes.SEARCH) {
                                val searchViewModel: SearchViewModel = viewModel(
                                    factory = SearchViewModel.Factory(container, context)
                                )
                                SearchScreen(
                                    viewModel = searchViewModel,
                                    container = container,
                                    onOpenArtist = { artistId ->
                                        searchNavController.navigate(VasyanRoutes.artistDetail(VasyanRoutes.TAB_SEARCH, artistId))
                                    },
                                    onOpenAlbum = { albumId ->
                                        searchNavController.navigate(VasyanRoutes.albumDetail(VasyanRoutes.TAB_SEARCH, albumId))
                                    },
                                    onOpenCatalogPlaylist = { playlistId ->
                                        searchNavController.navigate(VasyanRoutes.catalogPlaylistDetail(VasyanRoutes.TAB_SEARCH, playlistId))
                                    },
                                    onOpenImportPlaylist = {
                                        searchNavController.navigate(VasyanRoutes.SEARCH_IMPORT)
                                    },
                                    bottomContentPadding = PaddingValues(bottom = settledBottomPadding)
                                )
                            }
                            composable(VasyanRoutes.SEARCH_IMPORT) {
                                ImportPlaylistScreen(
                                    container = container,
                                    onBack = { searchNavController.popBackStack() },
                                    bottomContentPadding = PaddingValues(bottom = settledBottomPadding)
                                )
                            }
                            addTabDetailDestinations(
                                tabPrefix = VasyanRoutes.TAB_SEARCH,
                                navController = searchNavController,
                                container = container,
                                reducedMotion = reducedMotion,
                                bottomPadding = settledBottomPadding
                            )
                        }
                    }
                }

                BackHandler(enabled = !isNowPlayingOpen && (selectedTabIndex != 0 || anyTabCanGoBack)) {
                    when {
                        activeCanGoBack -> activeNavController.popBackStack()
                        selectedTabIndex != 0 -> selectedTabIndex = 0
                        else -> (context as? Activity)?.moveTaskToBack(true)
                    }
                }

                Column(
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .navigationBarsPadding()
                        .padding(horizontal = 14.dp, vertical = 8.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    if (showMiniPlayer) {
                        val miniRemoteState = activeRemote ?: if (currentTrack == null) retainedRemoteState else null
                        MiniPlayerBar(
                            playbackStateFlow = container.playerController.state,
                            isLiked = isCurrentTrackLiked,
                            onToggleLike = { currentTrack?.let(container::toggleLike) },
                            onTogglePlayPause = container.playerController::togglePlayPause,
                            onClick = { isNowPlayingOpen = true },
                            onPrevious = container.playerController::previous,
                            onNext = container.playerController::next,
                            remoteState = miniRemoteState,
                            onRemoteTogglePlayPause = onRemoteToggle,
                            onRemotePrevious = onRemotePrev,
                            onRemoteNext = onRemoteNext,
                            onPlayOnPhone = onPlayOnPhone
                        )
                    }

                    // Real iOS 26/27 Liquid Glass Tab Bar with draggable lifting lens
                    GlassTabBar(
                        itemCount = 3,
                        selectedIndex = selectedTabIndex,
                        onSelected = { idx ->
                            if (selectedTabIndex == idx) {
                                val rootRoute = when (idx) {
                                    0 -> VasyanRoutes.HOME
                                    1 -> VasyanRoutes.LIBRARY
                                    else -> VasyanRoutes.SEARCH
                                }
                                if (activeNavController.currentDestination?.route != rootRoute) {
                                    activeNavController.popBackStack(rootRoute, inclusive = false)
                                }
                            } else {
                                mountedTabMask = mountedTabMask or (1 shl idx)
                                selectedTabIndex = idx
                            }
                        },
                        style = tabBarStyle,
                        motionEnabled = !reducedMotion,
                        modifier = Modifier
                            .fillMaxWidth()
                            .shadow(15.dp, CircleShape, clip = false)
                    ) { index, selected ->
                        val (label, iconRes) = when (index) {
                            0 -> "Главная" to R.drawable.ic_mgc_home_fill
                            1 -> "Медиатека" to R.drawable.ic_mgc_library_fill
                            else -> "Поиск" to R.drawable.ic_mgc_search_fill
                        }
                        val tint = if (selected) Color.White else Color.White.copy(alpha = 0.62f)
                        Column(
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.Center,
                            modifier = Modifier.padding(vertical = 4.dp)
                        ) {
                            Icon(
                                painter = painterResource(iconRes),
                                contentDescription = label,
                                tint = tint,
                                modifier = Modifier.size(22.dp)
                            )
                            Spacer(modifier = Modifier.height(2.dp))
                            Text(
                                text = label,
                                style = MaterialTheme.typography.labelSmall.copy(
                                    fontSize = 11.sp,
                                    fontWeight = FontWeight.Medium
                                ),
                                color = tint,
                                maxLines = 1
                            )
                        }
                    }
                }
            }
        }
        } // end Layer 1 LiquidGlassTheme

        // Layer 2: NowPlayingScreen sibling OUTSIDE Layer 1 LiquidGlassTheme
        if (hasPlayableTrack && (isNowPlayingOpen || isSheetMounted)) {
                BackHandler(enabled = isNowPlayingOpen) {
                    isNowPlayingOpen = false
                }
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .graphicsLayer {
                            translationY = sheetProgress.value * screenHeightPx
                            alpha = if (reducedMotion) (1f - sheetProgress.value) else 1f
                        }
                ) {
                    val nowPlayingState by container.playerController.state.collectAsStateWithLifecycle()
                    NowPlayingScreen(
                        playbackState = nowPlayingState,
                        isLiked = isCurrentTrackLiked,
                        onCollapse = { isNowPlayingOpen = false },
                        onDragDelta = { deltaPx ->
                            scope.launch {
                                val next = (sheetProgress.value + deltaPx / screenHeightPx).coerceIn(0f, 1f)
                                sheetProgress.snapTo(next)
                            }
                        },
                        onDragRelease = { velocityYPx ->
                            val projected = sheetProgress.value +
                                VasyanMotion.projectMomentum(velocityYPx / screenHeightPx, 0.99f)
                            if (projected > 0.36f) {
                                scope.launch {
                                    if (reducedMotion) {
                                        sheetProgress.snapTo(1f)
                                    } else {
                                        sheetProgress.animateTo(
                                            targetValue = 1f,
                                            animationSpec = VasyanMotion.appleDefaultSpring(),
                                            initialVelocity = (velocityYPx / screenHeightPx).coerceAtLeast(0f)
                                        )
                                    }
                                    isNowPlayingOpen = false
                                }
                            } else {
                                scope.launch {
                                    if (reducedMotion) {
                                        sheetProgress.snapTo(0f)
                                    } else {
                                        sheetProgress.animateTo(
                                            targetValue = 0f,
                                            animationSpec = VasyanMotion.appleMomentumSpring(),
                                            initialVelocity = velocityYPx / screenHeightPx
                                        )
                                    }
                                }
                            }
                        },
                        onToggleLike = {
                            currentTrack?.let(container::toggleLike)
                        },
                        onTogglePlayPause = container.playerController::togglePlayPause,
                        onNext = container.playerController::next,
                        onPrevious = container.playerController::previous,
                        onToggleShuffle = container.playerController::toggleShuffle,
                        onSeekTo = container.playerController::seekTo,
                        onOpenArtist = { artistId ->
                            isNowPlayingOpen = false
                            activeNavController.navigate(VasyanRoutes.artistDetail(activeTabPrefix, artistId))
                        },
                        onOpenAlbum = { albumId ->
                            isNowPlayingOpen = false
                            activeNavController.navigate(VasyanRoutes.albumDetail(activeTabPrefix, albumId))
                        },
                        onCycleRepeat = container.playerController::cycleRepeatMode,
                        onPlayQueueIndex = container.playerController::playQueueIndex,
                        onRemoveQueueIndex = container.playerController::removeFromQueue,
                        onMoveQueueItem = container.playerController::moveQueueItem,
                        onSetPlaybackSpeed = container.playerController::setPlaybackSpeed,
                        onSetSleepTimerMinutes = container.playerController::setSleepTimerMinutes,
                        onSetLyricOffsetMs = container.playerController::setLyricOffsetMs,
                        onReloadLyrics = container.playerController::reloadLyrics,
                        onSavePersonalLyrics = container.playerController::savePersonalLyrics,
                        onOpenTrackMenu = { t -> menuTrack = t }
                    )
                }
            }

            menuTrack?.let { selectedTrack ->
                TrackActionSheet(
                    track = selectedTrack,
                    container = container,
                    onOpenArtist = { artistId ->
                        isNowPlayingOpen = false
                        activeNavController.navigate(VasyanRoutes.artistDetail(activeTabPrefix, artistId))
                    },
                    onDismiss = { menuTrack = null }
                )
            }
        } // end outer Box
        }
    }

    pendingHumanCheck?.let { request ->
        HumanCheckDialog(
            request = request,
            baseUrl = container.apiBaseUrl,
            userAgent = container.userAgent,
            onSolved = container::submitHumanCheckResult,
            onCancel = container::cancelHumanCheck
        )
    }

    availableUpdate?.let { updateInfo ->
        UpdateAvailableDialog(
            info = updateInfo,
            onDismiss = container::dismissAvailableUpdate
        )
    }
}

@Composable
private fun VasyanBottomNavItem(
    label: String,
    iconRes: Int,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier
) {
    val interactionSource = remember { MutableInteractionSource() }
    val reducedMotion = rememberReducedMotion()
    val fastDuration = if (reducedMotion) 0 else VasyanMotion.DURATION_FAST
    val contentColor by animateColorAsState(
        targetValue = if (selected) Color.White else Color.White.copy(alpha = 0.72f),
        animationSpec = VasyanMotion.easeOutTween(fastDuration),
        label = "bottomNavColor"
    )
    val pillBg by animateColorAsState(
        targetValue = if (selected) Color.White.copy(alpha = 0.16f) else Color.Transparent,
        animationSpec = VasyanMotion.easeOutTween(fastDuration),
        label = "bottomNavPillBg"
    )
    Column(
        modifier = modifier
            .fillMaxHeight()
            .pressScale(interactionSource, targetScale = 0.94f)
            .clip(CircleShape)
            .background(pillBg)
            .clickable(
                interactionSource = interactionSource,
                indication = null,
                onClick = onClick
            ),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center
    ) {
        Icon(
            painter = painterResource(iconRes),
            contentDescription = label,
            tint = contentColor,
            modifier = Modifier.size(22.dp)
        )
        Spacer(modifier = Modifier.height(2.dp))
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall.copy(
                fontSize = 11.sp,
                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium
            ),
            color = contentColor,
            maxLines = 1
        )
    }
}

private fun NavGraphBuilder.addTabDetailDestinations(
    tabPrefix: String,
    navController: NavHostController,
    container: AppContainer,
    reducedMotion: Boolean,
    bottomPadding: Dp
) {
    composable(
        route = VasyanRoutes.playlistRoutePattern(tabPrefix),
        arguments = listOf(navArgument("playlistId") { type = NavType.StringType }),
        enterTransition = {
            if (reducedMotion) {
                fadeIn(tween(0))
            } else {
                slideInHorizontally(VasyanMotion.easeOutTween(VasyanMotion.DURATION_NORMAL)) { it / 8 } +
                    fadeIn(VasyanMotion.easeOutTween(180))
            }
        },
        exitTransition = {
            if (reducedMotion) {
                fadeOut(tween(0))
            } else {
                slideOutHorizontally(VasyanMotion.easeOutTween(VasyanMotion.DURATION_NORMAL)) { -it / 12 } +
                    fadeOut(VasyanMotion.easeOutTween(180))
            }
        },
        popEnterTransition = {
            if (reducedMotion) {
                fadeIn(tween(0))
            } else {
                slideInHorizontally(VasyanMotion.easeOutTween(VasyanMotion.DURATION_NORMAL)) { -it / 12 } +
                    fadeIn(VasyanMotion.easeOutTween(VasyanMotion.DURATION_NORMAL))
            }
        },
        popExitTransition = {
            if (reducedMotion) {
                fadeOut(tween(0))
            } else {
                slideOutHorizontally(VasyanMotion.easeOutTween(200)) { it / 8 } +
                    fadeOut(VasyanMotion.easeOutTween(160))
            }
        }
    ) { backStackEntry ->
        val playlistId = backStackEntry.arguments?.getString("playlistId")
            ?: LIKED_PLAYLIST_ID
        val detailViewModel: PlaylistDetailViewModel = viewModel(
            key = "${tabPrefix}_playlist_$playlistId",
            factory = PlaylistDetailViewModel.Factory(playlistId, container)
        )
        PlaylistDetailScreen(
            viewModel = detailViewModel,
            container = container,
            onBack = { navController.popBackStack() },
            bottomContentPadding = PaddingValues(bottom = bottomPadding)
        )
    }

    composable(
        route = VasyanRoutes.artistRoutePattern(tabPrefix),
        arguments = listOf(navArgument("artistId") { type = NavType.StringType }),
        enterTransition = {
            if (reducedMotion) {
                fadeIn(tween(0))
            } else {
                slideInHorizontally(VasyanMotion.easeOutTween(VasyanMotion.DURATION_NORMAL)) { it / 8 } +
                    fadeIn(VasyanMotion.easeOutTween(180))
            }
        },
        exitTransition = {
            if (reducedMotion) {
                fadeOut(tween(0))
            } else {
                slideOutHorizontally(VasyanMotion.easeOutTween(VasyanMotion.DURATION_NORMAL)) { -it / 12 } +
                    fadeOut(VasyanMotion.easeOutTween(180))
            }
        },
        popEnterTransition = {
            if (reducedMotion) {
                fadeIn(tween(0))
            } else {
                slideInHorizontally(VasyanMotion.easeOutTween(VasyanMotion.DURATION_NORMAL)) { -it / 12 } +
                    fadeIn(VasyanMotion.easeOutTween(VasyanMotion.DURATION_NORMAL))
            }
        },
        popExitTransition = {
            if (reducedMotion) {
                fadeOut(tween(0))
            } else {
                slideOutHorizontally(VasyanMotion.easeOutTween(200)) { it / 8 } +
                    fadeOut(VasyanMotion.easeOutTween(160))
            }
        }
    ) { backStackEntry ->
        val artistId = backStackEntry.arguments?.getString("artistId").orEmpty()
        val artistViewModel: ArtistViewModel = viewModel(
            key = "${tabPrefix}_artist_$artistId",
            factory = ArtistViewModel.Factory(artistId, container)
        )
        ArtistScreen(
            viewModel = artistViewModel,
            container = container,
            onBack = { navController.popBackStack() },
            onOpenAlbum = { albumId ->
                navController.navigate(VasyanRoutes.albumDetail(tabPrefix, albumId))
            },
            bottomContentPadding = PaddingValues(bottom = bottomPadding)
        )
    }
}

@Composable
private fun KeepAliveTabDeck(
    selectedIndex: Int,
    mountedMask: Int,
    modifier: Modifier = Modifier,
    tabContent: @Composable (Int) -> Unit
) {
    Layout(
        content = {
            for (tab in 0..2) {
                if ((mountedMask and (1 shl tab)) != 0 || tab == selectedIndex) {
                    key(tab) {
                        Box(
                            modifier = Modifier
                                .fillMaxSize()
                                .layoutId(tab)
                        ) {
                            tabContent(tab)
                        }
                    }
                }
            }
        },
        modifier = modifier
    ) { measurables, constraints ->
        val activeMeasurable = measurables.firstOrNull { it.layoutId == selectedIndex }
        val placeable = activeMeasurable?.measure(constraints)
        layout(constraints.maxWidth, constraints.maxHeight) {
            placeable?.placeRelative(0, 0)
        }
    }
}

@Composable
private fun TabNavHost(
    navController: NavHostController,
    startDestination: String,
    reducedMotion: Boolean,
    builder: NavGraphBuilder.() -> Unit
) {
    NavHost(
        navController = navController,
        startDestination = startDestination,
        enterTransition = {
            if (reducedMotion) {
                fadeIn(tween(0))
            } else if (isDetailDestination(targetState.destination)) {
                slideInHorizontally(VasyanMotion.easeOutTween(VasyanMotion.DURATION_NORMAL)) { it / 8 } +
                    fadeIn(VasyanMotion.easeOutTween(180))
            } else {
                fadeIn(VasyanMotion.easeOutTween(VasyanMotion.DURATION_FAST))
            }
        },
        exitTransition = {
            if (reducedMotion) {
                fadeOut(tween(0))
            } else if (isDetailDestination(targetState.destination)) {
                slideOutHorizontally(VasyanMotion.easeOutTween(VasyanMotion.DURATION_NORMAL)) { -it / 12 } +
                    fadeOut(VasyanMotion.easeOutTween(180))
            } else {
                fadeOut(VasyanMotion.easeOutTween(VasyanMotion.DURATION_FAST))
            }
        },
        popEnterTransition = {
            if (reducedMotion) {
                fadeIn(tween(0))
            } else if (isDetailDestination(initialState.destination)) {
                slideInHorizontally(VasyanMotion.easeOutTween(VasyanMotion.DURATION_NORMAL)) { -it / 12 } +
                    fadeIn(VasyanMotion.easeOutTween(VasyanMotion.DURATION_NORMAL))
            } else {
                fadeIn(VasyanMotion.easeOutTween(VasyanMotion.DURATION_FAST))
            }
        },
        popExitTransition = {
            if (reducedMotion) {
                fadeOut(tween(0))
            } else if (isDetailDestination(initialState.destination)) {
                slideOutHorizontally(VasyanMotion.easeOutTween(200)) { it / 8 } +
                    fadeOut(VasyanMotion.easeOutTween(160))
            } else {
                fadeOut(VasyanMotion.easeOutTween(VasyanMotion.DURATION_FAST))
            }
        },
        modifier = Modifier.fillMaxSize(),
        builder = builder
    )
}

private fun isDetailDestination(dest: NavDestination?): Boolean {
    val route = dest?.route ?: return false
    return route.contains("/playlist/") ||
        route.contains("/artist/") ||
        route == VasyanRoutes.LIBRARY_HISTORY ||
        route == VasyanRoutes.LIBRARY_OFFLINE_MIX ||
        route == VasyanRoutes.LIBRARY_DEVICE ||
        route == VasyanRoutes.LIBRARY_IMPORT ||
        route == VasyanRoutes.SEARCH_IMPORT
}

package fyi.arlo.gander.ui.browser

import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.createSavedStateHandle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import androidx.navigation.NavController
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavType
import androidx.navigation.compose.composable
import androidx.navigation.navArgument
import fyi.arlo.gander.AppGraph
import fyi.arlo.gander.core.data.browse.EntryTarget
import fyi.arlo.gander.core.net.protocol.EntryKind
import fyi.arlo.gander.ui.filesheet.FileActionHandlers
import fyi.arlo.gander.ui.filesheet.FileDetailPaneHost
import fyi.arlo.gander.ui.filesheet.FileSheetHost
import fyi.arlo.gander.ui.filesheet.rememberFileSheetOpener
import fyi.arlo.gander.ui.navigation.Routes
import fyi.arlo.gander.ui.navigation.sharedComposable
import fyi.arlo.gander.ui.shell.ListDetailLayout
import fyi.arlo.gander.ui.shell.isTwoPane
import fyi.arlo.gander.ui.shell.screenGutter
import fyi.arlo.gander.ui.update.UpdateConsentCard
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

/**
 * Shares of a host and the browser of a share. The folder is browser state, not a destination:
 * going into a folder keeps the same screen (and ViewModel), back goes up one folder.
 *
 * A tapped file opens the file sheet (WP-25) over the browser; the sheet hands the chosen action to
 * [fileActions].
 */
fun NavGraphBuilder.browserGraph(
    graph: AppGraph,
    navController: NavController,
    fileActions: FileActionHandlers,
    onFetchSelected: ((List<EntryTarget>) -> Unit)?,
    onZipFolder: ((EntryTarget) -> Unit)? = null,
) {
    val args = listOf(
        navArgument(Routes.ARG_HOST_ID) { type = NavType.StringType },
        navArgument(Routes.ARG_SHARE_ID) { type = NavType.StringType },
    )
    val browserArgs = args + navArgument(Routes.ARG_PATH) {
        type = NavType.StringType
        nullable = true
        defaultValue = null
    }

    composable(Routes.SHARES, arguments = args.take(1)) { entry ->
        val hostId = requireNotNull(entry.arguments?.getString(Routes.ARG_HOST_ID))
        val viewModel: SharesViewModel = viewModel(
            factory = viewModelFactory {
                initializer { SharesViewModel(hostId, graph.hostRepository, graph.browseRepository) }
            },
        )
        val search: SearchEverywhereViewModel = viewModel(
            factory = viewModelFactory {
                initializer {
                    SearchEverywhereViewModel(hostId, graph.hostRepository, graph.browseRepository, graph.recentSearches)
                }
            },
        )
        // "Search all shares" from a folder hands its text over through this entry's saved state.
        val handedOver by entry.savedStateHandle.getStateFlow<String?>(KEY_SEARCH_ALL, null).collectAsStateWithLifecycle()
        LaunchedEffect(handedOver) {
            handedOver?.let {
                search.openWith(it)
                entry.savedStateHandle[KEY_SEARCH_ALL] = null
            }
        }
        val fileSheet = rememberFileSheetOpener()
        SharesScreen(
            viewModel = viewModel,
            onBack = { navController.popBackStack() },
            onOpenShare = { shareId -> navController.navigate(Routes.browser(hostId, shareId)) },
            header = { UpdateConsentCard(graph, Modifier.padding(horizontal = screenGutter(), vertical = 4.dp)) },
            search = search,
            onOpenResult = { target ->
                if (target.entry.kind == EntryKind.DIR) {
                    navController.navigate(Routes.browser(target.hostId, target.shareId, target.path))
                } else {
                    fileSheet.show(target)
                }
            },
            onConnectionHelp = { navController.navigate(Routes.hostDetails(hostId)) },
            rowScope = { rowHost, rowShare, content ->
                ThumbnailScopeProvider(rowHost, rowShare, graph.hostRepository, graph.imageLoader) { content() }
            },
        )
        FileSheetHost(opener = fileSheet, graph = graph, handlers = fileActions)
    }

    sharedComposable(Routes.BROWSER, browserArgs) { entry ->
        val hostId = requireNotNull(entry.arguments?.getString(Routes.ARG_HOST_ID))
        val shareId = requireNotNull(entry.arguments?.getString(Routes.ARG_SHARE_ID))
        val viewModel: BrowserViewModel = viewModel(
            factory = viewModelFactory {
                initializer {
                    BrowserViewModel(
                        hostId = hostId,
                        shareId = shareId,
                        hosts = graph.hostRepository,
                        repository = graph.browseRepository,
                        prefs = graph.browserPrefs,
                        saved = createSavedStateHandle(),
                        recentSearches = graph.recentSearches,
                    )
                }
            },
        )
        val fileSheet = rememberFileSheetOpener()
        // Preview grows out of the thumbnail on screen, so the sheet goes first. (The tablet's detail
        // pane is part of the screen, not a window over it, and stays.)
        val sheetHandlers = remember(fileActions, fileSheet) {
            FileActionHandlers(
                onPreview = { target ->
                    fileSheet.dismiss()
                    fileActions.onPreview(target)
                },
                onFetch = fileActions.onFetch,
                onStream = fileActions.onStream,
            )
        }
        val searchAllShares: (String) -> Unit = { text -> navController.searchAllShares(hostId, text) }
        val connectionHelp: () -> Unit = { navController.navigate(Routes.hostDetails(hostId)) }
        val twoPane = isTwoPane()
        ThumbnailScopeProvider(hostId, shareId, graph.hostRepository, graph.imageLoader) {
            if (twoPane) {
                // Tablet from Medium width up (mockup 35): the folder pane and an always-visible detail pane.
                ListDetailLayout(
                    list = {
                        BrowserScreen(
                            viewModel = viewModel,
                            onNavigateUp = { navController.popBackStack() },
                            onOpenFile = fileSheet::show,
                            onFetchSelected = onFetchSelected,
                            highlightedPath = fileSheet.opened?.target?.path,
                            onZipFolder = onZipFolder,
                            onSearchAllShares = searchAllShares,
                            onConnectionHelp = connectionHelp,
                        )
                    },
                    detail = {
                        FileDetailPaneHost(opener = fileSheet, graph = graph, handlers = fileActions) {
                            val state by viewModel.uiState.collectAsStateWithLifecycle()
                            FolderSummaryPane(state)
                        }
                    },
                )
            } else {
                BrowserScreen(
                    viewModel = viewModel,
                    onNavigateUp = { navController.popBackStack() },
                    onOpenFile = fileSheet::show,
                    onFetchSelected = onFetchSelected,
                    onZipFolder = onZipFolder,
                    onSearchAllShares = searchAllShares,
                    onConnectionHelp = connectionHelp,
                )
            }
        }
        if (!twoPane) FileSheetHost(opener = fileSheet, graph = graph, handlers = sheetHandlers)
    }
}

/** Saved-state key on the shares entry: text to search everywhere for, handed over by a browser. */
private const val KEY_SEARCH_ALL = "search_all"

/**
 * Goes back to the shares screen of [hostId] (or opens it) and searches every share for [text].
 * The browser's own search stays scoped to its folder; this is its "Search all shares" chip.
 */
private fun NavController.searchAllShares(hostId: String, text: String) {
    val previous = previousBackStackEntry
    if (previous?.destination?.route == Routes.SHARES && previous.arguments?.getString(Routes.ARG_HOST_ID) == hostId) {
        previous.savedStateHandle[KEY_SEARCH_ALL] = text
        popBackStack()
    } else {
        navigate(Routes.shares(hostId))
        currentBackStackEntry?.savedStateHandle?.set(KEY_SEARCH_ALL, text)
    }
}

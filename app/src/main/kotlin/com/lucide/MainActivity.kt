package com.lucide

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.InterceptPlatformTextInput
import androidx.compose.ui.platform.PlatformTextInputInterceptor
import androidx.compose.ui.platform.PlatformTextInputMethodRequest
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import com.lucide.bridge.MessageNotifier
import com.lucide.data.ChatKind
import com.lucide.data.LocalChatStore
import com.lucide.ui.components.LocalMediaDecryptor
import com.lucide.ui.components.MediaDecryptor
import com.lucide.ui.screens.AppLockScreen
import com.lucide.ui.screens.ChatListScreen
import com.lucide.ui.screens.ChatScreen
import com.lucide.ui.screens.ContactsScreen
import com.lucide.ui.screens.CreateChatDialog
import com.lucide.ui.screens.OnboardingScreen
import com.lucide.ui.screens.ProfileScreen
import com.lucide.ui.screens.SettingsScreen
import com.lucide.ui.theme.LocalLucideTokens
import com.lucide.ui.theme.LucideFloatingBottomBar
import com.lucide.ui.theme.LucideTheme
import com.lucide.viewmodel.AppViewModel
import com.lucide.viewmodel.CoreStatus
import com.lucide.viewmodel.MainTab

class MainActivity : ComponentActivity() {
    private var viewModelRef: AppViewModel? = null

    override fun onStart() {
        super.onStart()
        viewModelRef?.setAppInForeground(true)
    }

    override fun onStop() {
        viewModelRef?.setAppInForeground(false)
        super.onStop()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        intent.getStringExtra(MessageNotifier.EXTRA_OPEN_CHAT_ID)?.let { chatId ->
            viewModelRef?.openChatFromNotification(chatId)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Varsayilan olarak ekran goruntusu / ekran kaydi engelli; Ayarlar'dan kapatilabilir.
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
        )
        val viewModel = ViewModelProvider(
            this,
            object : ViewModelProvider.Factory {
                @Suppress("UNCHECKED_CAST")
                override fun <T : ViewModel> create(modelClass: Class<T>): T {
                    return AppViewModel(application) as T
                }
            },
        )[AppViewModel::class.java]
        viewModelRef = viewModel
        intent?.getStringExtra(MessageNotifier.EXTRA_OPEN_CHAT_ID)?.let { chatId ->
            viewModel.openChatFromNotification(chatId)
        }

        setContent {
            val state by viewModel.uiState.collectAsState()
            val mediaDecryptor = remember(viewModel) {
                MediaDecryptor(
                    readBytes = viewModel::decryptMediaBytes,
                    resolvePlayableFile = viewModel::resolvePlayableMediaFile,
                )
            }
            LucideTheme(
                uiStyle = state.uiStyle,
                expressiveAccent = state.expressiveAccent,
            ) {
                IncognitoKeyboardHost(enabled = state.incognitoKeyboardEnabled) {
                CompositionLocalProvider(LocalMediaDecryptor provides mediaDecryptor) {
                    val notifPermissionLauncher = rememberLauncherForActivityResult(
                        contract = ActivityResultContracts.RequestPermission(),
                    ) { _ -> }
                    LaunchedEffect(state.initialized, state.onboardingVisible, state.notificationsEnabled) {
                        if (state.initialized && !state.onboardingVisible && state.notificationsEnabled &&
                            Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU
                        ) {
                            val granted = ContextCompat.checkSelfPermission(
                                this@MainActivity,
                                Manifest.permission.POST_NOTIFICATIONS,
                            ) == PackageManager.PERMISSION_GRANTED
                            if (!granted) {
                                notifPermissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
                            }
                        }
                        if (state.initialized) {
                            intent?.getStringExtra(MessageNotifier.EXTRA_OPEN_CHAT_ID)?.let { chatId ->
                                intent.removeExtra(MessageNotifier.EXTRA_OPEN_CHAT_ID)
                                viewModel.openChatFromNotification(chatId)
                            }
                        }
                    }
                    LaunchedEffect(state.secureScreenEnabled) {
                        if (state.secureScreenEnabled) {
                            window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
                        } else {
                            window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
                        }
                    }

                    when {
                        state.appLocked -> AppLockScreen(
                            initialLockoutMs = viewModel.pinLockoutRemainingMs(),
                            onVerifyPin = viewModel::unlockWithPinAsync,
                        )
                        !state.initialized -> LoadingScreen()
                        state.onboardingVisible -> OnboardingScreen(
                            core = state.core,
                            seedPhrase = state.seedPhrase,
                            restoreInProgress = state.restoreInProgress,
                            restoreError = state.restoreError,
                            restoreSuccess = state.restoreSuccess,
                            onRevealSeed = viewModel::revealSeed,
                            onHideSeed = viewModel::hideSeed,
                            onRestore = viewModel::restoreAccount,
                            onContinue = viewModel::completeOnboarding,
                            onRetry = viewModel::retryCore,
                        )
                        else -> AnimatedContent(
                            targetState = state.activeChatId,
                            transitionSpec = {
                                val enteringChat = targetState != null && initialState == null
                                val leavingChat = targetState == null && initialState != null
                                when {
                                    enteringChat -> (slideInHorizontally(
                                        animationSpec = tween(270, easing = FastOutSlowInEasing),
                                        initialOffsetX = { fullWidth -> fullWidth / 3 },
                                    ) + fadeIn(tween(220))) togetherWith (slideOutHorizontally(
                                        animationSpec = tween(240, easing = FastOutSlowInEasing),
                                        targetOffsetX = { fullWidth -> -fullWidth / 8 },
                                    ) + fadeOut(tween(180)))

                                    leavingChat -> (slideInHorizontally(
                                        animationSpec = tween(260, easing = FastOutSlowInEasing),
                                        initialOffsetX = { fullWidth -> -fullWidth / 8 },
                                    ) + fadeIn(tween(220))) togetherWith (slideOutHorizontally(
                                        animationSpec = tween(240, easing = FastOutSlowInEasing),
                                        targetOffsetX = { fullWidth -> fullWidth / 3 },
                                    ) + fadeOut(tween(170)))

                                    else -> fadeIn(tween(180)) togetherWith fadeOut(tween(150))
                                }
                            },
                            label = "chatScreenTransition",
                        ) { activeChatId ->
                            if (activeChatId != null) {
                                val chat = state.chats.firstOrNull { it.id == activeChatId }
                                if (chat != null) {
                                    val ownSenderId = (state.core as? CoreStatus.Ready)?.accountId
                                        ?: LocalChatStore.LOCAL_SENDER_ID
                                    val knownIds = buildSet {
                                        addAll(state.peerNames.keys)
                                        state.chats.mapNotNullTo(this) {
                                            if (it.id != LocalChatStore.SAVED_CHAT_ID) it.accountId else null
                                        }
                                    }
                                    val senderLabels = knownIds.associateWith { id ->
                                        LocalChatStore.resolvePeerLabel(
                                            accountId = id,
                                            peerNames = state.peerNames,
                                            ownAccountId = ownSenderId,
                                            ownDisplayName = state.displayName.ifBlank { null },
                                        )
                                    }
                                    ChatScreen(
                                        chat = chat,
                                        messages = state.messages.filter { it.chatId == chat.id },
                                        ownSenderId = ownSenderId,
                                        senderLabels = senderLabels,
                                        sendError = state.sendError,
                                        onDismissSendError = viewModel::clearSendError,
                                        onRetryMessage = viewModel::retryMessage,
                                        onRetryQueued = { viewModel.retryQueuedForChat(chat.id) },
                                        onBack = viewModel::closeChat,
                                        onSend = { body, replyToId -> viewModel.sendMessage(chat.id, body, replyToId) },
                                        onSendAttachment = { path, name, mime, size, dur, wave, caption, replyToId ->
                                            viewModel.sendAttachment(chat.id, path, name, mime, size, dur, wave, caption, replyToId)
                                        },
                                        onTogglePin = viewModel::togglePin,
                                        onToggleReaction = viewModel::toggleReaction,
                                        onEdit = viewModel::editMessage,
                                        onSetTtl = { ttlSec -> viewModel.setChatTtl(chat.id, ttlSec) },
                                        onDelete = viewModel::deleteMessage,
                                        onPurgeExpired = viewModel::purgeExpiredMessages,
                                        safetyNumberState = state.safetyNumber,
                                        onOpenSafetyNumber = viewModel::loadSafetyNumber,
                                        onDismissSafetyNumber = viewModel::clearSafetyNumber,
                                        groupE2eeState = state.groupE2ee,
                                        onOpenGroupE2ee = viewModel::loadGroupE2ee,
                                        onRotateGroupKey = viewModel::rotateGroupKey,
                                        onDismissGroupE2ee = viewModel::clearGroupE2ee,
                                        peerOnline = chat.accountId?.lowercase()?.let { it in state.onlinePeers } == true,
                                        peerLastSeenMs = chat.accountId?.lowercase()?.let { state.lastSeenPeers[it] },
                                        peerTyping = chat.accountId?.lowercase()?.let { it in state.typingPeers } == true,
                                        onTypingChanged = { text -> viewModel.onComposerTextChanged(chat.id, text) },
                                        forwardTargets = state.chats.filter { target ->
                                            target.kind != ChatKind.CHANNEL ||
                                                target.ownerId.isNullOrBlank() ||
                                                target.ownerId.equals(ownSenderId, ignoreCase = true)
                                        },
                                        onForwardMessage = viewModel::forwardMessage,
                                    )
                                } else {
                                    LaunchedEffect(activeChatId) { viewModel.closeChat() }
                                    LoadingScreen()
                                }
                            } else {
                                BackHandler(enabled = state.mainTab != MainTab.CHATS) {
                                    viewModel.selectMainTab(MainTab.CHATS)
                                }
                                val totalUnread = remember(state.chats) {
                                    state.chats.sumOf { it.unreadCount }
                                }
                                val profileLabel = state.displayName.ifBlank {
                                    state.registeredUsername ?: "S"
                                }
                                val profileSeed = (state.core as? CoreStatus.Ready)?.accountId ?: profileLabel

                                Box(modifier = Modifier.fillMaxSize()) {
                                    AnimatedContent(
                                        targetState = state.mainTab,
                                        transitionSpec = {
                                            val forward = targetState.ordinal >= initialState.ordinal
                                            val offsetDiv = 7
                                            (slideInHorizontally(
                                                animationSpec = tween(250, easing = FastOutSlowInEasing),
                                                initialOffsetX = { w -> if (forward) w / offsetDiv else -w / offsetDiv },
                                            ) + fadeIn(tween(210))) togetherWith (slideOutHorizontally(
                                                animationSpec = tween(220, easing = FastOutSlowInEasing),
                                                targetOffsetX = { w -> if (forward) -w / offsetDiv else w / offsetDiv },
                                            ) + fadeOut(tween(160)))
                                        },
                                        label = "mainTabTransition",
                                    ) { tab ->
                                        when (tab) {
                                            MainTab.CHATS -> ChatListScreen(
                                                state = state,
                                                onQueryChange = viewModel::onQueryChange,
                                                onFolderSelect = viewModel::onFolderSelect,
                                                onOpenCreate = viewModel::openCreateDialog,
                                                onDismissCreate = viewModel::dismissCreateDialog,
                                                onClearCreateError = viewModel::clearCreateError,
                                                onCreateChat = viewModel::createChat,
                                                onJoinInvite = viewModel::joinByInvite,
                                                onLookupPeer = viewModel::lookupPeerProfile,
                                                onOpenSettings = viewModel::openSettings,
                                                onRetryCore = viewModel::retryCore,
                                                onOpenChat = viewModel::openChat,
                                                onToggleChatPin = viewModel::toggleChatPin,
                                                onToggleChatMute = viewModel::toggleChatMute,
                                                onMarkChatRead = viewModel::markChatRead,
                                                onClearChatHistory = viewModel::clearChatHistory,
                                                onDeleteChat = viewModel::deleteChat,
                                                onBlockPeer = viewModel::blockPeer,
                                                onUnblockPeer = viewModel::unblockPeer,
                                                renderCreateDialog = false,
                                            )
                                            MainTab.CONTACTS -> ContactsScreen(
                                                state = state,
                                                onOpenChat = viewModel::openChat,
                                                onOpenCreate = viewModel::openCreateDialog,
                                            )
                                            MainTab.SETTINGS -> SettingsScreen(
                                                core = state.core,
                                                seedPhrase = state.seedPhrase,
                                                restoreInProgress = state.restoreInProgress,
                                                restoreError = state.restoreError,
                                                restoreSuccess = state.restoreSuccess,
                                                transportMode = state.transportMode,
                                                p2pStatus = (state.core as? CoreStatus.Ready)?.p2pStatus,
                                                onSelectTransportMode = viewModel::setTransportMode,
                                                onRefreshNetwork = viewModel::refreshNetwork,
                                                onRevealSeed = viewModel::revealSeed,
                                                onHideSeed = viewModel::hideSeed,
                                                onRestore = viewModel::restoreAccount,
                                                onBack = viewModel::closeSettings,
                                                onShowOnboarding = viewModel::reopenOnboarding,
                                                onRetryCore = viewModel::retryCore,
                                                secureScreenEnabled = state.secureScreenEnabled,
                                                onToggleSecureScreen = viewModel::setSecureScreenEnabled,
                                                incognitoKeyboardEnabled = state.incognitoKeyboardEnabled,
                                                onToggleIncognitoKeyboard = viewModel::setIncognitoKeyboardEnabled,
                                                presenceEnabled = state.presenceEnabled,
                                                onTogglePresence = viewModel::setPresenceEnabled,
                                                uiStyle = state.uiStyle,
                                                expressiveAccent = state.expressiveAccent,
                                                onSelectUiStyle = viewModel::setUiStyle,
                                                onSelectExpressiveAccent = viewModel::setExpressiveAccent,
                                                notificationsEnabled = state.notificationsEnabled,
                                                notificationPreviewEnabled = state.notificationPreviewEnabled,
                                                onToggleNotifications = viewModel::setNotificationsEnabled,
                                                onToggleNotificationPreview = viewModel::setNotificationPreviewEnabled,
                                                appLockEnabled = state.appLockEnabled,
                                                onEnableAppLock = viewModel::enableAppLock,
                                                onDisableAppLock = viewModel::disableAppLockWithPin,
                                                blockedPeers = state.blockedPeers,
                                                peerNames = state.peerNames,
                                                onUnblockPeer = viewModel::unblockPeer,
                                                backupStatusMessage = state.backupStatusMessage,
                                                onExportBackup = viewModel::exportEncryptedBackup,
                                                onImportBackup = viewModel::importEncryptedBackup,
                                                displayName = state.displayName,
                                                onSaveDisplayName = viewModel::updateDisplayName,
                                                serviceNodes = state.serviceNodes,
                                                registeredUsername = state.registeredUsername,
                                                usernameBusy = state.usernameBusy,
                                                usernameMessage = state.usernameMessage,
                                                mailboxSyncMessage = state.mailboxSyncMessage,
                                                onAddServiceNode = viewModel::addServiceNode,
                                                onRemoveServiceNode = viewModel::removeServiceNode,
                                                onRegisterUsername = viewModel::registerUniqueUsername,
                                                onSyncMailbox = viewModel::syncMailboxNow,
                                            )
                                            MainTab.PROFILE -> ProfileScreen(
                                                state = state,
                                                onSaveDisplayName = viewModel::updateDisplayName,
                                                onOpenSettings = { viewModel.selectMainTab(MainTab.SETTINGS) },
                                                onOpenChat = viewModel::openChat,
                                                onShowOnboarding = viewModel::reopenOnboarding,
                                            )
                                        }
                                    }

                                    LucideFloatingBottomBar(
                                        selectedTab = state.mainTab,
                                        totalUnread = totalUnread,
                                        profileName = profileLabel,
                                        profileSeed = profileSeed,
                                        onSelectTab = viewModel::selectMainTab,
                                        modifier = Modifier.align(Alignment.BottomCenter),
                                    )
                                }

                                if (state.createDialogVisible) {
                                    CreateChatDialog(
                                        error = state.createError,
                                        peerLookup = state.peerLookup,
                                        onDismiss = viewModel::dismissCreateDialog,
                                        onClearError = viewModel::clearCreateError,
                                        onLookupPeer = viewModel::lookupPeerProfile,
                                        onCreate = viewModel::createChat,
                                        onJoinInvite = viewModel::joinByInvite,
                                    )
                                }
                            }
                        }
                    }
                }
                }
            }
        }
    }
}

@OptIn(ExperimentalComposeUiApi::class)
@Composable
private fun IncognitoKeyboardHost(
    enabled: Boolean,
    content: @Composable () -> Unit,
) {
    val interceptor = remember(enabled) {
        PlatformTextInputInterceptor { request, nextHandler ->
            val wrapped = if (enabled) {
                object : PlatformTextInputMethodRequest {
                    override fun createInputConnection(outAttributes: EditorInfo): InputConnection {
                        val connection = request.createInputConnection(outAttributes)
                        outAttributes.imeOptions =
                            outAttributes.imeOptions or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
                        return connection
                    }
                }
            } else {
                request
            }
            nextHandler.startInputMethod(wrapped)
        }
    }
    InterceptPlatformTextInput(
        interceptor = interceptor,
        content = content,
    )
}

@Composable
private fun LoadingScreen() {
    val tokens = LocalLucideTokens.current
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(tokens.background),
        contentAlignment = Alignment.Center,
    ) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            CircularProgressIndicator(
                modifier = Modifier.size(26.dp),
                color = tokens.accent,
                strokeWidth = 2.dp,
            )
            Spacer(Modifier.height(14.dp))
            Text(
                text = "Lucide başlatılıyor…",
                color = tokens.textSecondary,
                fontSize = 13.sp,
            )
        }
    }
}

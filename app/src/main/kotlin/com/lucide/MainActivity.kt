package com.lucide

import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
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
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import com.lucide.ui.screens.ChatListScreen
import com.lucide.ui.screens.OnboardingScreen
import com.lucide.ui.screens.SettingsScreen
import com.lucide.ui.theme.LucidePalette
import com.lucide.ui.theme.LucideTheme
import com.lucide.viewmodel.AppViewModel

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
        )
        val viewModel = ViewModelProvider(
            this,
            object : ViewModelProvider.Factory {
                @Suppress("UNCHECKED_CAST")
                override fun <T : ViewModel> create(modelClass: Class<T>): T {
                    return AppViewModel(filesDir) as T
                }
            },
        )[AppViewModel::class.java]

        setContent {
            LucideTheme {
                val state by viewModel.uiState.collectAsState()
                when {
                    !state.initialized -> LoadingScreen()
                    state.onboardingVisible -> OnboardingScreen(
                        core = state.core,
                        onContinue = viewModel::completeOnboarding,
                        onRetry = viewModel::retryCore,
                    )
                    state.settingsVisible -> SettingsScreen(
                        core = state.core,
                        onBack = viewModel::closeSettings,
                        onShowOnboarding = viewModel::reopenOnboarding,
                        onRetryCore = viewModel::retryCore,
                    )
                    else -> ChatListScreen(
                        state = state,
                        onQueryChange = viewModel::onQueryChange,
                        onFolderSelect = viewModel::onFolderSelect,
                        onOpenCreate = viewModel::openCreateDialog,
                        onDismissCreate = viewModel::dismissCreateDialog,
                        onClearCreateError = viewModel::clearCreateError,
                        onCreateChat = viewModel::createChat,
                        onOpenSettings = viewModel::openSettings,
                        onRetryCore = viewModel::retryCore,
                    )
                }
            }
        }
    }
}

@Composable
private fun LoadingScreen() {
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(LucidePalette.Background),
        contentAlignment = Alignment.Center,
    ) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            CircularProgressIndicator(
                modifier = Modifier.size(26.dp),
                color = LucidePalette.Accent,
                strokeWidth = 2.dp,
            )
            Spacer(Modifier.height(14.dp))
            Text(
                text = "Lucide başlatılıyor…",
                color = LucidePalette.TextSecondary,
                fontSize = 13.sp,
            )
        }
    }
}

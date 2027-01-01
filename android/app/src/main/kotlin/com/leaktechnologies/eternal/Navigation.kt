package com.leaktechnologies.eternal

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import com.leaktechnologies.eternal.ui.main.MainScreen
import com.leaktechnologies.eternal.ui.theme.FontChoice
import com.leaktechnologies.eternal.ui.theme.ThemeChoice

@Composable
fun MainNavigation(
  initialHost: String = "",
  initialCode: String = "",
  fontChoice: FontChoice = FontChoice.Default,
  themeChoice: ThemeChoice = ThemeChoice.EternalDark,
  openPlayerRequest: Int = 0,
  onFontChoiceChange: (FontChoice) -> Unit = {},
  onThemeChoiceChange: (ThemeChoice) -> Unit = {},
) {
  // The phone and TV shells own their own single-root navigation and detail
  // stacks. Wrapping that root in a second NavDisplay left the connected
  // phone surface measured in a partial viewport on Android 16.
  MainScreen(
    initialHost = initialHost,
    initialCode = initialCode,
    fontChoice = fontChoice,
    themeChoice = themeChoice,
    openPlayerRequest = openPlayerRequest,
    onFontChoiceChange = onFontChoiceChange,
    onThemeChoiceChange = onThemeChoiceChange,
    modifier = Modifier.fillMaxSize(),
  )
}


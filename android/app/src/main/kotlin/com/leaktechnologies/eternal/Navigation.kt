package com.leaktechnologies.eternal

import androidx.compose.runtime.Composable
import androidx.navigation3.runtime.entryProvider
import androidx.navigation3.runtime.rememberNavBackStack
import androidx.navigation3.ui.NavDisplay
import com.leaktechnologies.eternal.ui.main.MainScreen
import com.leaktechnologies.eternal.ui.theme.FontChoice
import com.leaktechnologies.eternal.ui.theme.ThemeChoice

@Composable
fun MainNavigation(
  initialHost: String = "",
  initialCode: String = "",
  fontChoice: FontChoice = FontChoice.Roboto,
  themeChoice: ThemeChoice = ThemeChoice.EternalDark,
  openPlayerRequest: Int = 0,
  onFontChoiceChange: (FontChoice) -> Unit = {},
  onThemeChoiceChange: (ThemeChoice) -> Unit = {},
) {
  val backStack = rememberNavBackStack(Main)

  NavDisplay(
    backStack = backStack,
    onBack = { backStack.removeLastOrNull() },
    entryProvider =
      entryProvider {
        entry<Main> {
          MainScreen(
            initialHost = initialHost,
            initialCode = initialCode,
            fontChoice = fontChoice,
            themeChoice = themeChoice,
            openPlayerRequest = openPlayerRequest,
            onFontChoiceChange = onFontChoiceChange,
            onThemeChoiceChange = onThemeChoiceChange,
          )
        }
      },
  )
}


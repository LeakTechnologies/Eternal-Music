package com.leaktechnologies.eternal.ui.main

import android.content.Context
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import org.junit.Before
import org.junit.Rule
import org.junit.Test

/** UI test for the first-run entry screen. */
class MainScreenTest {

  @get:Rule val composeTestRule = createAndroidComposeRule<ComponentActivity>()

  @Before
  fun setup() {
    composeTestRule.activity
      .getSharedPreferences("eternal.connection", Context.MODE_PRIVATE)
      .edit()
      .clear()
      .commit()
    composeTestRule.setContent { MainScreen() }
  }

  @Test
  fun theEntryScreenIsShown() {
    composeTestRule.onNodeWithText("ETERNAL").assertExists()
    composeTestRule.onNodeWithText("Your music, on your phone").assertExists()
    composeTestRule.onNodeWithText("Looking for your desktop").assertExists()
  }
}


package com.leaktechnologies.eternal.ui.theme

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties

/**
 * A compact catalogue dialog. The swatches are the actual semantic colours the
 * selected theme will supply, rather than decorative approximations.
 */
@Composable
fun ThemePickerDialog(
  current: ThemeChoice,
  onSelect: (ThemeChoice) -> Unit,
  onDismiss: () -> Unit,
) {
  val firstFocus = remember { FocusRequester() }
  LaunchedEffect(Unit) { runCatching { firstFocus.requestFocus() } }
  Dialog(
    onDismissRequest = onDismiss,
    properties = DialogProperties(usePlatformDefaultWidth = false),
  ) {
    Surface(
      color = MaterialTheme.colorScheme.surface,
      contentColor = MaterialTheme.colorScheme.onSurface,
      shape = RoundedCornerShape(18.dp),
      tonalElevation = 6.dp,
      modifier = Modifier
        .fillMaxWidth(0.9f)
        .widthIn(max = 880.dp)
        .fillMaxHeight(0.82f)
        .heightIn(max = 680.dp),
    ) {
      Column(Modifier.padding(24.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
          Column(Modifier.weight(1f)) {
            Text("Appearance theme", fontSize = 28.sp, fontWeight = FontWeight.Bold)
          }
          Button(onClick = onDismiss) { Text("Close") }
        }
        Spacer(Modifier.height(18.dp))
        LazyColumn(
          Modifier.fillMaxWidth().weight(1f),
          verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
          itemsIndexed(ThemeChoice.entries, key = { _, choice -> choice.id }) { index, choice ->
            ThemePickerRow(
              choice = choice,
              selected = choice == current,
              first = index == 0,
              firstFocus = firstFocus,
              onSelect = onSelect,
            )
          }
        }
      }
    }
  }
}

@Composable
private fun ThemePickerRow(
  choice: ThemeChoice,
  selected: Boolean,
  first: Boolean,
  firstFocus: FocusRequester,
  onSelect: (ThemeChoice) -> Unit,
) {
  var focused by remember { mutableStateOf(false) }
  val swatches = themePreviewColors(choice)
  Row(
    Modifier.fillMaxWidth()
      .then(if (first) Modifier.focusRequester(firstFocus) else Modifier)
      .onFocusChanged { focused = it.isFocused }
      .onPreviewKeyEvent { event ->
        if (event.type == KeyEventType.KeyDown &&
          (event.key == Key.DirectionCenter || event.key == Key.Enter)
        ) {
          onSelect(choice)
          true
        } else {
          false
        }
      }
      .background(
        if (selected) MaterialTheme.colorScheme.primaryContainer
        else if (focused) MaterialTheme.colorScheme.surfaceVariant
        else MaterialTheme.colorScheme.surface,
        RoundedCornerShape(12.dp),
      )
      .border(
        if (focused) 2.dp else 1.dp,
        if (focused) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant,
        RoundedCornerShape(12.dp),
      )
      .clickable { onSelect(choice) }
      .padding(horizontal = 18.dp, vertical = 12.dp),
    verticalAlignment = Alignment.CenterVertically,
  ) {
    Column(Modifier.weight(1f)) {
      Text(
        choice.label,
        fontSize = 20.sp,
        fontWeight = if (selected) FontWeight.Bold else FontWeight.SemiBold,
      )
      Text(
        if (choice.isDark) "Dark" else "Light",
        fontSize = 13.sp,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
      )
    }
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
      swatches.forEach { color ->
        Spacer(
          Modifier.size(26.dp)
            .background(color, RoundedCornerShape(7.dp))
            .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(7.dp)),
        )
      }
    }
  }
}

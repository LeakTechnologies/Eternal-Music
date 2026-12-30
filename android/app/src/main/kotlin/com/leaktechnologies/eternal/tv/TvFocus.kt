package com.leaktechnologies.eternal.tv

import androidx.compose.foundation.border
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.unit.dp

/**
 * TV focus ring shared by remote-visible controls. The transparent border is
 * always present so focus never changes the control's measured size.
 */
@Composable
internal fun Modifier.tvFocusRing(
  shape: Shape,
  color: Color = MaterialTheme.colorScheme.primary,
): Modifier = composed {
  var focused by remember { mutableStateOf(false) }
  this
    .onFocusChanged { focused = it.isFocused }
    .border(2.dp, if (focused) color else Color.Transparent, shape)
}

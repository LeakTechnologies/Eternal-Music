package com.leaktechnologies.eternal.ui.main

import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Explicit
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** Material explicit marker for recordings the library classifies as explicit lyrics. */
@Composable
internal fun ExplicitBadge(
  modifier: Modifier = Modifier,
  size: Dp = 16.dp,
  tint: Color = MaterialTheme.colorScheme.onSurfaceVariant,
) {
  Icon(
    imageVector = Icons.Filled.Explicit,
    contentDescription = "Explicit lyrics",
    tint = tint,
    modifier = modifier.size(size),
  )
}
